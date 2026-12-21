use super::*;
use diva_domain::{Connection, Effect, Node, NodeKind, Port};
use rune::{Key, Mods};

fn oscillator_fixture() -> (Runtime<Workspace>, Id, Id, Id) {
    let mut p = Project::new("Connect");
    let osc = Node::new(NodeKind::Oscillator, "Phrases", 0., 40.);
    let inst = Node::new(NodeKind::Instrument, "Keys", 894., 104.);
    let ids = (osc.id, inst.id, p.master().id);
    p.nodes.extend([osc, inst]);
    (project_window(p), ids.0, ids.1, ids.2)
}

fn connect(rt: &mut Runtime<Workspace>, source: Id, port: Port, dest: Id, index: u8) {
    click(rt, &format!("out-{source}-{port:?}"));
    click(rt, &format!("in-{dest}-{index}"));
}

#[test]
fn pending_ports_recover_from_a_type_mismatch_and_cancel_before_camera_escape() {
    let (mut rt, osc, inst, master) = oscillator_fixture();
    let source = format!("out-{osc}-Out");
    let size = rt.presented(&source).expect("extended MIDI target").0[2];
    assert!(size >= 20.);
    assert!(rt.find(&format!("out-{master}-Out")).is_none());
    connect(&mut rt, osc, Port::Out, master, 0);
    let error = rt.state.notice.clone().expect("invalid route");
    for term in ["Phrases", "Master", "Instrument"] {
        assert!(error.contains(term), "{error}");
    }
    assert!(rt.find("cancel-connection").is_some());
    assert!(rt.state.project().connections.is_empty());
    assert!(!rt.state.session.can_undo());
    click(&mut rt, &format!("in-{inst}-0"));
    assert_eq!(rt.state.project().connections.len(), 1);
    assert!(rt.find("cancel-connection").is_none());
    assert!(rt.state.notice.is_none());
    click(&mut rt, "zoom-in");
    click(&mut rt, &format!("out-{inst}-Out"));
    key_event_escape(&mut rt);
    assert!(rt.find("cancel-connection").is_none());
    assert!(rt.find("back-to-graph").is_some());
    key_event_escape(&mut rt);
    connect(&mut rt, inst, Port::Out, master, 0);
    assert_eq!(rt.state.project().connections.len(), 2);
}

#[test]
fn drag_across_different_world_coordinates_and_disconnect_in_the_inspector() {
    let (mut rt, osc, inst, _) = oscillator_fixture();
    let from = format!("out-{osc}-Out");
    let (x, y) = rt.find(&from).expect("output");
    let (u, v) = rt.find(&format!("in-{inst}-0")).unwrap();
    drag(&mut rt, &from, u - x, v - y, true);
    assert!(rt.state.project().connections.is_empty());
    drag(&mut rt, &from, u - x, v - y, false);
    let id = rt.state.project().connections[0].id;
    let (x, y) = rt.find(&from).unwrap();
    rt.pointer_down(x + 26., y);
    rt.pointer_up(x + 26., y);
    rt.frame(0.);
    assert!(
        rt.find("inspector").is_some(),
        "the entire path must respond"
    );
    key_event_escape(&mut rt);
    assert!(rt.find("inspector").is_none());
    click(&mut rt, &format!("wire-{id}"));
    click(&mut rt, "disconnect");
    assert!(rt.state.project().connections.is_empty());
    assert!(rt.find("inspector").is_none());
    click(&mut rt, "undo");
    assert_eq!(rt.state.project().connections[0].id, id);
}

#[test]
fn insertion_preserves_the_original_combiner_input_and_undo_restores_the_route() {
    let mut p = Project::new("Arpeggios");
    let a = Node::new(NodeKind::Oscillator, "Chords", 0., 0.);
    let b = Node::new(NodeKind::MidiCombiner, "Merge", 890., 80.);
    let c = Connection::new(&a, Port::Out, &b, 1);
    let edge = c.id;
    let dest = b.id;
    p.nodes.extend([a, b]);
    p.connections.push(c);
    let mut rt = project_window(p);
    click(&mut rt, &format!("wire-{edge}"));
    click(&mut rt, "insert-arp");
    let p = rt.state.project();
    let arp = p
        .nodes
        .iter()
        .find(|n| n.kind == NodeKind::Arpeggiator)
        .unwrap();
    assert_eq!(p.connections.len(), 2);
    assert!(
        p.connections
            .iter()
            .any(|e| e.from == arp.id && e.to == dest && e.input == 1)
    );
    click(&mut rt, "undo");
    assert_eq!(rt.state.project().connections.len(), 1);
    assert_eq!(rt.state.project().connections[0].id, edge);
}

#[test]
fn fan_in_contacts_remain_distinct_and_cycles_preserve_the_old_graph() {
    let mut p = Project::new("Parallel");
    let a = Node::new(NodeKind::Splitter, "Split", 500., 0.);
    let b = Node::new(NodeKind::Blender, "Mix", 930., 0.);
    let c = Node::new(NodeKind::Effect(Effect::Eq), "EQ", 1270., 0.);
    let (x, y, z) = (a.id, b.id, c.id);
    p.nodes.extend([a, b, c]);
    let mut rt = project_window(p);
    connect(&mut rt, x, Port::A, y, 0);
    connect(&mut rt, x, Port::B, y, 0);
    let lower = rt.find(&format!("in-{y}-1")).expect("second contact").1;
    assert!(lower > rt.find(&format!("in-{y}-0")).unwrap().1);
    connect(&mut rt, y, Port::Out, z, 0);
    let prior = rt.state.project().clone();
    connect(&mut rt, z, Port::Out, x, 0);
    assert_eq!(rt.state.project(), &prior);
    assert!(
        rt.state
            .notice
            .as_deref()
            .is_some_and(|s| s.contains("cycle"))
    );
    key(&mut rt, Key::Escape, Mods::NONE);
    assert!(rt.find("cancel-connection").is_none());
}
