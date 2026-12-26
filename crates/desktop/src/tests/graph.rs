use super::*;
use diva_domain::{Effect, Node, NodeKind, Time};

mod movement;
mod sampler;

#[test]
fn first_oscillator_is_ready_for_notes_and_undo_removes_the_entire_edit() {
    let mut rt = run_workspace();
    add_at(&mut rt, "osc", 350., 320.);
    let p = rt.state.project();
    let osc = p.nodes.last().unwrap();
    assert_eq!(osc.kind, NodeKind::Oscillator);
    assert_eq!(p.patterns[0].name, "MIDI 1");
    assert_eq!(p.patterns[0].length, Time::ONE);
    let slice = p.active_placement(osc.id, Time::ZERO).unwrap();
    assert_eq!(slice.pattern, p.patterns[0].id);
    assert_eq!(slice.duration, Time::ONE);
    assert!(rt.presented("blank-hint").is_none());
    assert!(rt.find("next-instrument").is_none());
    add_at(&mut rt, "inst", 810., 320.);
    assert_eq!(
        rt.state.project().nodes.last().unwrap().kind,
        NodeKind::Instrument
    );
    assert_eq!(rt.state.project().placements.len(), 1);
    click(&mut rt, "undo");
    click(&mut rt, "undo");
    let p = rt.state.project();
    assert_eq!(p.nodes.len(), 1);
    assert!(p.patterns.is_empty() && p.placements.is_empty());
    click(&mut rt, "fit-canvas");
    assert!(rt.presented("blank-hint").is_some());
}

#[test]
fn add_menu_places_every_supported_kind_without_covering_another_node() {
    use NodeKind as K;
    let mut rt = run_workspace();
    for _ in 0..4 {
        click(&mut rt, "zoom-out");
    }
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
        add_at(&mut rt, key, 510., 320.);
        let node = rt.state.project().nodes.last().unwrap();
        assert_eq!(node.kind, kind);
        assert_eq!((node.x % 12., node.y % 12.), (0., 0.));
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
    add_at(&mut rt, "osc", 350., 320.);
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
    assert_eq!(rt.state.session.project().node(id).unwrap().x, 96.);
    let expected = 96. + f64::from((54. / start.zoom / 12.).round() * 12.);
    assert!((rt.state.project().node(id).unwrap().x - expected).abs() < 0.01);
    assert_eq!(rt.state.canvas.camera(), start);
    key_event_escape(&mut rt);
    rt.pointer_up(x + 54., y + 18.);
    rt.frame(0.);
    assert_eq!(rt.state.project().node(id).unwrap().x, 96.);
    assert!(!rt.state.session.can_undo());
    drag(&mut rt, &header, 54., 18., false);
    assert_eq!(rt.state.session.revision(), 1);
    assert!((rt.state.project().node(id).unwrap().x - expected).abs() < 0.01);
    click(&mut rt, "undo");
    assert_eq!(rt.state.project().node(id).unwrap().x, 96.);
    assert_eq!(rt.state.canvas.camera(), start);
}

#[test]
fn dark_glyphs_keep_readable_contrast_on_hover_and_press() {
    let mut low = Vec::new();
    for target in [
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
                add_at(&mut rt, "osc", 350., 320.);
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

fn distant_group(horizontal: bool) -> (Runtime<Workspace>, Id) {
    use diva_domain::{Group, Node, NodeKind};
    let mut p = Project::new("Distant controls");
    for i in 0..if horizontal { 2 } else { 13 } {
        let (x, y) = if horizontal {
            (-f64::from(i) * 1_000_000., 180.)
        } else {
            (160., f64::from(i) * 240.)
        };
        p.nodes
            .push(Node::new(NodeKind::Instrument, format!("Layer {i}"), x, y));
    }
    let group = Group::new("Stack", 7, p.nodes.iter().skip(1).map(|n| n.id).collect());
    let id = group.id;
    p.groups.push(group);
    let mut rt = application()
        .with_state(Workspace::for_project(p))
        .headless_runtime(
            (960., 520.),
            Env {
                system_dark: true,
                scale: 2.,
            },
        );
    rt.frame(0.);
    (rt, id)
}

#[test]
fn the_compact_camera_preserves_zoom_steps_below_eight_percent() {
    let (mut rt, _) = distant_group(false);
    let fit = rt.state.canvas.camera().zoom;
    assert!(fit < 0.08);
    click(&mut rt, "zoom-out");
    let next = rt.state.canvas.camera().zoom;
    assert!(
        (next - fit / 1.2).abs() < 0.00001,
        "zoom out moved {fit} to {next}"
    );
    click(&mut rt, "zoom-in");
    assert!((rt.state.canvas.camera().zoom - fit).abs() < 0.00001);
}

#[test]
fn fit_keeps_a_wide_group_inside_the_visible_canvas_and_never_reports_zero() {
    let (rt, id) = distant_group(true);
    let [x, y, w, h] = rt.presented(&format!("group-{id}")).unwrap().0;
    let bottom = rt.presented("canvas").unwrap().0[3] + 40.;
    assert!(
        x >= 0. && y >= 40. && x + w <= 960. && y + h <= bottom,
        "{x} {y} {w} {h} {bottom}"
    );
    assert!(
        rt.elements()
            .iter()
            .any(|e| e.text.as_deref() == Some("<1%"))
    );
}

#[test]
fn command_delete_targets_the_new_node_then_undo_restores_its_placement() {
    use rune::{Key, Mods};
    let mut rt = run_workspace();
    let id = add_at(&mut rt, "osc", 350., 320.);
    let before = rt.state.project().clone();
    key(&mut rt, Key::Delete, Mods::CMD);
    let p = rt.state.project();
    assert!(p.node(id).is_none());
    assert!(p.placements.is_empty());
    assert_eq!(p.patterns, before.patterns);
    click(&mut rt, "undo");
    assert_eq!(rt.state.project(), &before);
}

#[test]
fn command_delete_cannot_leak_into_placement_deletion_or_other_editors() {
    use rune::{Key, Mods};
    let (mut rt, id, verse, _, _) = super::catalog::arrangement();
    let header = format!("header-{id}");
    let clip = format!("clip-{verse}");
    let before = rt.state.project().clone();
    click(&mut rt, &header);
    click(&mut rt, &clip);
    key(&mut rt, Key::Backspace, Mods::CMD);
    assert_eq!(rt.state.project(), &before);
    click(&mut rt, &header);
    key(&mut rt, Key::Escape, Mods::NONE);
    key(&mut rt, Key::Backspace, Mods::CMD);
    assert_eq!(rt.state.project(), &before);
    click(&mut rt, &header);
    key(&mut rt, Key::Text("A".into()), Mods::SHIFT);
    assert!(rt.state.browser.is_some());
    key(&mut rt, Key::Backspace, Mods::CMD);
    key(&mut rt, Key::Escape, Mods::NONE);
    click(&mut rt, "bpm");
    key(&mut rt, Key::Backspace, Mods::CMD);
    key(&mut rt, Key::Escape, Mods::NONE);
    assert_eq!(rt.state.project(), &before);
    click(&mut rt, &clip);
    key(&mut rt, Key::Backspace, Mods::NONE);
    assert!(rt.state.project().placement(verse).is_none());
    assert!(rt.state.project().node(id).is_some());
}

#[test]
fn command_delete_requires_a_deliberate_press_on_the_active_selection() {
    use rune::{Key, Mods};
    let (mut rt, id, verse, _, _) = super::catalog::arrangement();
    let header = format!("header-{id}");
    click(&mut rt, &format!("clip-{verse}"));
    click(&mut rt, &header);
    let before = rt.state.project().clone();
    rt.physical_key_input(
        rune::PhysicalInput::Key {
            key: rune::PhysicalKeyCode::Backspace,
            mods: Mods::CMD,
            pressed: true,
            repeat: true,
            text: None,
            consumed_mods: Default::default(),
        },
        rune::KeyEvent {
            key: Key::Backspace,
            mods: Mods::CMD,
        },
        None,
    );
    rt.frame(0.);
    assert_eq!(rt.state.project(), &before);
    let (x, y) = rt.find(&header).unwrap();
    rt.pointer_down(x, y);
    key(&mut rt, Key::Delete, Mods::CMD);
    assert_eq!(rt.state.project(), &before);
    rt.cancel_pointer();
    rt.frame(0.);
    click(&mut rt, &header);
    key(&mut rt, Key::Backspace, Mods::CMD);
    assert!(rt.state.project().node(id).is_none());
    assert!(rt.state.selected.is_empty());
    click(&mut rt, "undo");
    assert_eq!(rt.state.project(), &before);
}

#[test]
fn command_delete_leaves_piano_focus_and_modified_shortcuts_alone() {
    use rune::{Key, Mods};
    let (mut rt, id, verse, _, _) = super::catalog::arrangement();
    click(&mut rt, &format!("clip-{verse}"));
    click(&mut rt, &format!("header-{id}"));
    let before = rt.state.project().clone();
    key(
        &mut rt,
        Key::Delete,
        Mods {
            shift: true,
            ..Mods::CMD
        },
    );
    assert_eq!(rt.state.project(), &before);
    let roll = format!("roll-{id}");
    rt.update(|_, tx| tx.focus(roll.clone(), true));
    rt.frame(0.);
    rt.update(|_, tx| assert_eq!(tx.focused(), Some(roll.as_str())));
    key(&mut rt, Key::Backspace, Mods::CMD);
    assert_eq!(rt.state.project(), &before);
}

#[test]
fn command_delete_treats_the_mac_logo_flag_as_command_for_both_keys() {
    use rune::{Key, Mods};
    for k in [Key::Backspace, Key::Delete] {
        let mut rt = run_workspace();
        let id = add_at(&mut rt, "osc", 350., 320.);
        key(&mut rt, k, Mods::CMD | Mods::LOGO);
        assert!(rt.state.project().node(id).is_none());
    }
}

#[test]
fn command_delete_never_repeats_into_a_retained_placement_after_command_is_released() {
    use rune::{Key, Mods};
    let mut rt = run_workspace();
    add_at(&mut rt, "osc", 350., 320.);
    let clip = rt.state.project().placements[0].id;
    let inst = add_at(&mut rt, "inst", 810., 320.);
    click(&mut rt, &format!("clip-{clip}"));
    click(&mut rt, &format!("header-{inst}"));
    assert_eq!(rt.state.selected, vec![clip]);
    let before = rt.state.project().clone();
    key(&mut rt, Key::Backspace, Mods::CMD);
    assert!(rt.state.project().node(inst).is_none());
    rt.physical_key_input(
        rune::PhysicalInput::Key {
            key: rune::PhysicalKeyCode::Backspace,
            mods: Mods::NONE,
            pressed: true,
            repeat: true,
            text: None,
            consumed_mods: Default::default(),
        },
        rune::KeyEvent {
            key: Key::Backspace,
            mods: Mods::NONE,
        },
        None,
    );
    rt.frame(0.);
    assert!(rt.state.project().placement(clip).is_some());
    click(&mut rt, "undo");
    assert_eq!(rt.state.project(), &before);
}

#[test]
fn command_delete_cannot_act_after_leaving_a_distant_editor_with_escape() {
    use rune::{Key, Mods};
    let mut p = Project::new("Camera");
    let keys = Node::new(NodeKind::Instrument, "Keys", 0., 0.);
    let id = keys.id;
    p.nodes.push(keys);
    let mut rt = project_window(p);
    click(&mut rt, &format!("node-{id}"));
    assert!(rt.find("back-to-graph").is_some());
    key(&mut rt, Key::Escape, Mods::NONE);
    assert!(rt.find("back-to-graph").is_none());
    key(&mut rt, Key::Backspace, Mods::CMD | Mods::LOGO);
    assert!(rt.state.project().node(id).is_some());
}

#[test]
fn command_delete_owns_the_highlighted_node_after_dragging_its_header() {
    use rune::{Key, Mods};
    let (mut rt, id, _, _, _) = super::catalog::arrangement();
    let header = format!("header-{id}");
    click(&mut rt, &header);
    let before = rt.state.project().node(id).unwrap().x;
    drag(&mut rt, &header, 54., 18., false);
    assert_ne!(before, rt.state.project().node(id).unwrap().x);
    let moved = rt.state.project().clone();
    key(&mut rt, Key::Backspace, Mods::CMD | Mods::LOGO);
    assert!(rt.state.project().node(id).is_none());
    click(&mut rt, "undo");
    assert_eq!(rt.state.project(), &moved);
}

#[test]
fn command_delete_escape_releases_only_frame_focus_and_keeps_a_fader_editable() {
    use diva_domain::{Param, Target};
    use rune::{Key, Mods};
    let (mut rt, id) = super::processors::processor(NodeKind::Instrument);
    click(&mut rt, &format!("header-{id}"));
    click(&mut rt, &format!("node-{id}-Pan"));
    let target = Target::Node(id, Param::Pan);
    let initial = rt.state.value(target);
    key(&mut rt, Key::Escape, Mods::NONE);
    key(&mut rt, Key::Right, Mods::NONE);
    assert_eq!(rt.state.value(target), initial + 1.);
    key(&mut rt, Key::Backspace, Mods::CMD | Mods::LOGO);
    assert!(rt.state.project().node(id).is_some());
}

#[test]
fn command_delete_needs_an_explicit_selection_after_keyboard_navigation() {
    use rune::{Key, Mods};
    let (mut rt, id) = super::processors::processor(NodeKind::Instrument);
    rt.update(|_, tx| tx.focus(format!("node-{id}"), true));
    rt.frame(0.);
    key(&mut rt, Key::Delete, Mods::CMD);
    assert!(rt.state.project().node(id).is_some());
    key(&mut rt, Key::Enter, Mods::NONE);
    key(&mut rt, Key::Delete, Mods::CMD);
    assert!(rt.state.project().node(id).is_none());
}
