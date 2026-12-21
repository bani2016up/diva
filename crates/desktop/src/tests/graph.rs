use super::*;
use diva_domain::{Effect, Node, NodeKind, Time};

#[test]
fn first_oscillator_is_ready_for_notes_and_undo_removes_the_entire_edit() {
    let mut rt = run_workspace();
    click(&mut rt, "first");
    let p = rt.state.project();
    let osc = p.nodes.last().unwrap();
    assert_eq!(osc.kind, NodeKind::Oscillator);
    assert_eq!(p.patterns[0].name, "MIDI 1");
    assert_eq!(p.patterns[0].length, Time::ONE);
    let slice = p.active_placement(osc.id, Time::ZERO).unwrap();
    assert_eq!(slice.pattern, p.patterns[0].id);
    assert_eq!(slice.duration, Time::ONE);
    assert!(rt.find("first").is_none());
    click(&mut rt, "next-instrument");
    assert_eq!(
        rt.state.project().nodes.last().unwrap().kind,
        NodeKind::Instrument
    );
    assert_eq!(rt.state.project().placements.len(), 1);
    assert!(rt.find("next-instrument").is_none());
    click(&mut rt, "undo");
    click(&mut rt, "undo");
    let p = rt.state.project();
    assert_eq!(p.nodes.len(), 1);
    assert!(p.patterns.is_empty() && p.placements.is_empty());
    assert!(rt.find("first").is_some());
}

#[test]
fn add_menu_places_every_supported_kind_without_covering_another_node() {
    use NodeKind as K;
    let mut rt = run_workspace();
    for (key, kind) in [
        ("osc", K::Oscillator),
        ("combiner", K::MidiCombiner),
        ("arp", K::Arpeggiator),
        ("inst", K::Instrument),
        ("eq", K::Effect(Effect::Eq)),
        ("reverb", K::Effect(Effect::Reverb)),
        ("delay", K::Effect(Effect::Delay)),
        ("compressor", K::Effect(Effect::Compressor)),
        ("saturator", K::Effect(Effect::Saturator)),
        ("splitter", K::Splitter),
        ("blender", K::Blender),
        ("osc", K::Oscillator),
        ("inst", K::Instrument),
    ] {
        click(&mut rt, "add");
        assert!(rt.find("add-master").is_none());
        click(&mut rt, &format!("add-{key}"));
        let node = rt.state.project().nodes.last().unwrap();
        assert_eq!(node.kind, kind);
    }
    let p = rt.state.project();
    assert_eq!(p.placements.len(), 2);
    assert_eq!(p.patterns[1].name, "MIDI 2");
    let rects: Vec<_> = p
        .nodes
        .iter()
        .map(|n| rt.presented(&format!("node-{}", n.id)).unwrap().0)
        .collect();
    for (idx, &[x, y, w, h]) in rects.iter().enumerate() {
        assert!(x >= 0. && y >= 40. && x + w <= 1512. && y + h <= 683.);
        for [u, v, a, b] in rects.iter().take(idx) {
            assert!(
                u + a <= x || v + b <= y || x + w <= *u || y + h <= *v,
                "nodes overlap near {x} {y}"
            );
        }
    }
}

#[test]
fn node_menu_renames_and_deletes_without_losing_pattern_catalog_or_master() {
    let mut rt = run_workspace();
    click(&mut rt, "first");
    let id = rt.state.project().nodes[1].id;
    let header = format!("header-{id}");
    secondary(&mut rt, &header);
    click(&mut rt, "rename-node");
    enter(&mut rt, "Upright");
    assert_eq!(rt.state.project().node(id).unwrap().name, "Upright");
    secondary(&mut rt, &header);
    click(&mut rt, "rename-node");
    key(&mut rt, rune::Key::Text("Ignored".into()), rune::Mods::NONE);
    key_event_escape(&mut rt);
    assert_eq!(rt.state.project().node(id).unwrap().name, "Upright");
    secondary(&mut rt, &header);
    click(&mut rt, "delete-node");
    assert_eq!(rt.state.project().patterns.len(), 1);
    assert!(rt.state.project().placements.is_empty());
    click(&mut rt, "undo");
    assert_eq!(rt.state.project().node(id).unwrap().name, "Upright");
    let master = rt.state.project().master().id;
    secondary(&mut rt, &format!("header-{master}"));
    assert!(rt.find("delete-node").is_none());
}

#[test]
fn drag_preview_and_escape_leave_the_committed_node_and_camera_intact() {
    let mut p = Project::new("Drag");
    let inst = Node::new(NodeKind::Instrument, "Keys", 100., 100.);
    let id = inst.id;
    p.nodes.push(inst);
    let mut rt = project_window(p);
    let start = rt.state.canvas.camera();
    let header = format!("header-{id}");
    let (x, y) = rt.find(&header).unwrap();
    rt.pointer_down(x, y);
    rt.pointer_move(x + 54., y + 18.);
    rt.frame(0.);
    assert_eq!(rt.state.session.project().node(id).unwrap().x, 100.);
    let expected = 100. + f64::from(54. / start.zoom);
    assert!((rt.state.project().node(id).unwrap().x - expected).abs() < 0.01);
    assert_eq!(rt.state.canvas.camera(), start);
    key_event_escape(&mut rt);
    rt.pointer_up(x + 54., y + 18.);
    rt.frame(0.);
    assert_eq!(rt.state.project().node(id).unwrap().x, 100.);
    assert!(!rt.state.session.can_undo());
    drag(&mut rt, &header, 54., 18., false);
    assert_eq!(rt.state.session.revision(), 1);
    assert!((rt.state.project().node(id).unwrap().x - expected).abs() < 0.01);
    click(&mut rt, "undo");
    assert_eq!(rt.state.project().node(id).unwrap().x, 100.);
    assert_eq!(rt.state.canvas.camera(), start);
}

#[test]
fn dark_glyphs_keep_readable_contrast_on_hover_and_press() {
    let mut low = Vec::new();
    for target in [
        "first",
        "play",
        "pause",
        "prompt-ok",
        "audio-apply",
        "Mute",
        "master-clip",
    ] {
        let mut rt = run_workspace();
        let mut key = target.to_owned();
        match target {
            "pause" => click(&mut rt, "play"),
            "prompt-ok" => {
                click(&mut rt, "project");
                click(&mut rt, "project-rename");
            }
            "audio-apply" => click(&mut rt, "output-status"),
            "Mute" => {
                click(&mut rt, "first");
                let id = rt.state.project().nodes[1].id;
                key = format!("lane-Mute-{id}");
                click(&mut rt, &key);
            }
            "master-clip" => {
                rt.update(|s, tx| {
                    s.status.device = Some(diva_engine::DeviceInfo::default());
                    s.status.master.clip = [true, false];
                    tx.instant();
                });
                rt.frame(0.);
            }
            _ => {}
        }
        let (x, y) = rt.find(&key).unwrap();
        rt.pointer_move(x, y);
        for state in ["hover", "pressed"] {
            if state == "pressed" {
                rt.pointer_down(x, y);
            }
            for _ in 0..15 {
                rt.frame(0.03);
            }
            let fill = rt
                .elements()
                .iter()
                .find(|e| e.key.as_deref() == Some(key.as_str()))
                .unwrap()
                .effective_fill
                .unwrap();
            let contrast =
                (fill.luminance() + 0.05) / (crate::ui::rgb(crate::ui::WELL).luminance() + 0.05);
            if contrast < 4.5 {
                low.push((target, state, fill.hex(), contrast));
            }
        }
        rt.cancel_pointer();
    }
    assert!(low.is_empty(), "{low:?}");
}
