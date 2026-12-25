use super::*;
use diva_domain::{Effect, NodeKind, Param, Target};
use rune::{Key, Mods};

fn open(kind: NodeKind) -> (Runtime<Workspace>, Id) {
    let (mut rt, node) = processors::processor(kind);
    click(&mut rt, &format!("eq-open-{node}"));
    assert!(rt.find("eq-plot").is_some());
    (rt, node)
}

fn add(rt: &mut Runtime<Workspace>, x: f32, y: f32) {
    rt.frame(1.);
    for _ in 0..2 {
        at(rt, "eq-plot", (x, y), (0., 0.), false);
    }
}

#[test]
fn both_hosts_offer_direct_manipulation_entry_and_reversible_deletion() {
    for kind in [NodeKind::Effect(Effect::Eq), NodeKind::Splitter] {
        let (mut rt, id) = open(kind);
        add(&mut rt, 0.58, 0.4);
        let band = rt.state.project().node(id).unwrap().bands[0].id;
        let frequency = Target::Band(id, band, Param::Frequency);
        let gain = Target::Band(id, band, Param::Gain);
        let before = rt.state.project().clone();
        assert!(rt.state.value(gain) > 0.);
        drag(&mut rt, &format!("eq-band-{band}"), 70., 45., true);
        assert_eq!(rt.state.project(), &before);
        drag(&mut rt, &format!("eq-band-{band}"), 70., 45., false);
        assert!(rt.state.value(frequency) > before.base(frequency).unwrap());
        assert!(rt.state.value(gain) < before.base(gain).unwrap());
        click(&mut rt, "undo");
        assert_eq!(rt.state.project(), &before);
        click(&mut rt, "eq-entry-Frequency");
        enter(&mut rt, "3141.59");
        assert_eq!(rt.state.value(frequency), 3141.59);
        secondary(&mut rt, "eq-entry-Gain");
        let curve = rt.state.project().curve(gain).unwrap().id;
        click(&mut rt, "eq-band-bypass");
        assert_eq!(rt.state.value(Target::Band(id, band, Param::Bypass)), 1.);
        click(&mut rt, "eq-delete");
        assert!(rt.state.project().curve(gain).is_none());
        click(&mut rt, "undo");
        assert_eq!(rt.state.project().curve(gain).unwrap().id, curve);
        key(&mut rt, Key::Escape, Mods::NONE);
        assert!(rt.find("eq-plot").is_none());
    }
}

#[test]
fn pulling_the_response_and_moving_a_selection_each_cost_one_undo() {
    let (mut rt, node) = open(NodeKind::Effect(Effect::Eq));
    let before = rt.state.project().clone();
    at(&mut rt, "eq-plot", (0.5, 0.5), (0., 0.18), false);
    let first = rt.state.project().node(node).unwrap().bands[0].id;
    let gain = Target::Band(node, first, Param::Gain);
    assert!(rt.state.value(gain) < 0.);
    click(&mut rt, "undo");
    assert_eq!(rt.state.project(), &before);
    click(&mut rt, "redo");
    add(&mut rt, 0.75, 0.45);
    let second = rt.state.project().node(node).unwrap().bands[1].id;
    let before = rt.state.project().clone();
    modifiers(&mut rt, Mods::SHIFT);
    click(&mut rt, &format!("eq-band-{first}"));
    modifiers(&mut rt, Mods::NONE);
    drag(&mut rt, &format!("eq-band-{second}"), -50., -10., false);
    for id in [first, second] {
        let frequency = Target::Band(node, id, Param::Frequency);
        assert!(rt.state.value(frequency) < before.base(frequency).unwrap());
    }
    click(&mut rt, "undo");
    assert_eq!(rt.state.project(), &before);
}
