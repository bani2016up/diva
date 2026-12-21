use super::*;
use diva_domain::{
    Command, Connection, Effect, Node, NodeKind, Note, Param, Pattern, Placement, Port, Target,
    Time,
};
use rune::{Key, Mods};

pub(super) fn processor(kind: NodeKind) -> (Runtime<Workspace>, Id) {
    let mut p = Project::new("Studio");
    let node = Node::new(kind, "Processor", 840., 201.);
    let id = node.id;
    p.nodes.push(node);
    let mut rt = project_window(p);
    click(&mut rt, &format!("fit-node-{id}"));
    (rt, id)
}

fn control(id: Id, param: Param) -> String {
    format!("node-{id}-{param:?}")
}

#[test]
fn oscillator_header_and_lane_share_mute_solo_and_history_at_both_zooms() {
    let (mut rt, id, _) = super::piano::keyboard(vec![], 1);
    let original = rt.state.project().clone();
    for focused in [true, false] {
        if !focused {
            click(&mut rt, "fit-canvas");
        }
        let camera = rt.state.canvas.camera();
        assert_eq!(camera.zoom >= 0.98, focused);
        for parameter in [Param::Mute, Param::Solo] {
            let target = Target::Node(id, parameter);
            click(&mut rt, &format!("node-{parameter:?}-{id}"));
            assert_eq!(rt.state.value(target), 1.);
            click(&mut rt, &format!("lane-{parameter:?}-{id}"));
            assert_eq!(rt.state.value(target), 0.);
            click(&mut rt, "undo");
            assert_eq!(rt.state.value(target), 1.);
            click(&mut rt, "undo");
            assert_eq!(rt.state.project(), &original);
            assert_eq!(rt.state.canvas.camera(), camera);
        }
    }
}

#[test]
fn instrument_mix_faders_accept_drag_keyboard_cancel_and_one_step_undo() {
    let (mut rt, id) = processor(NodeKind::Instrument);
    let target = Target::Node(id, Param::Pan);
    let pan = control(id, Param::Pan);
    for p in [Param::Attack, Param::Release, Param::Pan, Param::Volume] {
        assert!(rt.find(&control(id, p)).is_some(), "{p:?}");
    }
    at(&mut rt, &pan, (0.5, 0.5), (0.5, 0.), true);
    assert_eq!(rt.state.value(target), 0.);
    assert!(!rt.state.session.can_undo());
    at(&mut rt, &pan, (0.5, 0.5), (0.5, 0.), false);
    assert_eq!(rt.state.value(target), 100.);
    key(&mut rt, Key::Left, Mods::NONE);
    assert_eq!(rt.state.value(target), 99.);
    click(&mut rt, "undo");
    click(&mut rt, "undo");
    assert_eq!(rt.state.value(target), 0.);
    for parameter in [Param::Mute, Param::Solo] {
        click(&mut rt, &format!("node-{parameter:?}-{id}"));
        assert_eq!(rt.state.value(Target::Node(id, parameter)), 1.);
    }
}

#[test]
fn all_effects_offer_registered_dials_and_bypass_without_discarding_their_values() {
    for effect in Effect::ALL {
        let (mut rt, id) = processor(NodeKind::Effect(effect));
        for &p in effect.params() {
            if p == Param::ShelfFrequency {
                click(&mut rt, &format!("fx-page-{id}"));
                click(&mut rt, &format!("fx-choose-{id}-ShelfFrequency"));
            }
            let key = control(id, p);
            let initial = rt.state.value(Target::Node(id, p));
            drag(&mut rt, &key, 0., -27., false);
            assert!(
                rt.state.value(Target::Node(id, p)) > initial,
                "{effect:?} {p:?}"
            );
            click(&mut rt, "undo");
            assert_eq!(rt.state.value(Target::Node(id, p)), initial);
        }
        click(&mut rt, &format!("bypass-{id}"));
        assert_eq!(rt.state.value(Target::Node(id, Param::Bypass)), 1.);
    }
}

#[test]
fn vertical_dial_fine_motion_and_double_click_restore_registered_defaults() {
    let (mut rt, id) = processor(NodeKind::Effect(Effect::Delay));
    let target = Target::Node(id, Param::Feedback);
    let key = control(id, Param::Feedback);
    let initial = rt.state.value(target);
    drag(&mut rt, &key, 0., -48., true);
    assert!(!rt.state.session.can_undo());
    drag(&mut rt, &key, 0., -48., false);
    let coarse = rt.state.value(target) - initial;
    click(&mut rt, "undo");
    modifiers(
        &mut rt,
        Mods {
            shift: true,
            ..Mods::NONE
        },
    );
    drag(&mut rt, &key, 0., -48., false);
    modifiers(&mut rt, Mods::NONE);
    let fine = rt.state.value(target) - initial;
    assert!(coarse > fine && fine > 0., "{coarse} vs {fine}");
    rt.frame(1.);
    click(&mut rt, &key);
    click(&mut rt, &key);
    assert_eq!(rt.state.value(target), initial);
}

#[test]
fn oscillator_and_master_faders_share_the_same_registry_behavior() {
    let (mut rt, id) = processor(NodeKind::Oscillator);
    at(
        &mut rt,
        &control(id, Param::VelocityScale),
        (0.999, 0.5),
        (0., 0.),
        false,
    );
    assert_eq!(rt.state.value(Target::Node(id, Param::VelocityScale)), 150.);
    let master = rt.state.project().master().id;
    rt.update(|s, tx| {
        s.focus_node(master);
        tx.instant();
    });
    rt.frame(0.);
    at(
        &mut rt,
        &control(master, Param::Volume),
        (0.01, 0.5),
        (0., 0.),
        false,
    );
    assert!(rt.state.value(Target::Node(master, Param::Volume)) < -28.);
}

#[test]
fn arp_direction_bypass_and_overlap_are_backed_by_the_real_midi_schedule() {
    let mut p = Project::new("MIDI");
    let source = Node::new(NodeKind::Oscillator, "Phrases", 0., 20.);
    let merge = Node::new(NodeKind::MidiCombiner, "Merge", 598., 110.);
    let arp = Node::new(NodeKind::Arpeggiator, "Sequence", 964., 110.);
    let mut pattern = Pattern::new("Triad", Time::ONE);
    for pitch in [60, 64, 67] {
        pattern
            .notes
            .push(Note::new(pitch, Time::ZERO, Time::new(1, 4), 100));
    }
    p.placements
        .push(Placement::new(source.id, &pattern, Time::ZERO));
    p.patterns.push(pattern);
    p.connections.extend([
        Connection::new(&source, Port::Out, &merge, 0),
        Connection::new(&merge, Port::Out, &arp, 0),
    ]);
    let id = arp.id;
    let merge_id = merge.id;
    p.nodes.extend([source, merge, arp]);
    let mut rt = project_window(p);
    assert!(rt.find(&format!("overlap-{merge_id}")).is_some());
    click(&mut rt, &format!("fit-node-{id}"));
    for key in ["midi-input", "midi-output"] {
        assert!(rt.find(&format!("{key}-{id}")).is_some());
    }
    click(&mut rt, &format!("direction-{id}"));
    click(&mut rt, "direction-down");
    assert_eq!(rt.state.value(Target::Node(id, Param::Direction)), 1.);
    let gates = diva_engine::midi_preview(rt.state.project()).unwrap();
    assert_eq!(gates[&id][0].pitch, 67);
    click(&mut rt, &format!("bypass-{id}"));
    let gates = diva_engine::midi_preview(rt.state.project()).unwrap();
    assert!(gates[&id].iter().all(|n| n.start == 0.));
}

#[test]
fn right_clicking_the_fader_is_a_project_curve_shortcut() {
    let (mut rt, id) = processor(NodeKind::Instrument);
    let target = Target::Node(id, Param::Volume);
    secondary(&mut rt, &control(id, Param::Volume));
    assert!(rt.state.project().curve(target).is_some());
    assert!(rt.state.apply(Command::SetValue(target, -4.)));
    assert_eq!(
        rt.state.project().curve(target).unwrap().override_value,
        Some(-4.)
    );
}

#[test]
fn shelf_frequency_and_band_editor_are_available_on_both_eq_surfaces() {
    for kind in [NodeKind::Effect(Effect::Eq), NodeKind::Splitter] {
        let (mut rt, id) = processor(kind);
        let page = format!("fx-page-{id}");
        click(&mut rt, &page);
        click(&mut rt, &format!("fx-choose-{id}-ShelfFrequency"));
        assert!(
            rt.find(&format!("node-{id}-ShelfFrequency")).is_some(),
            "{kind:?}"
        );
        click(&mut rt, &page);
        click(&mut rt, "add-eq-band");
        let a = rt.state.project().node(id).unwrap().bands[0].id;
        let key = format!("node-{id}-{a}-Gain");
        let gain = Target::Band(id, a, Param::Gain);
        secondary(&mut rt, &key);
        let curve = rt.state.project().curve(gain).unwrap().id;
        drag(&mut rt, &key, 0., -30., false);
        assert!(rt.state.value(gain) > 0.);
        click(&mut rt, "resume-all");
        assert_eq!(rt.state.value(gain), 0.);
        click(&mut rt, &page);
        click(&mut rt, "add-eq-band");
        let b = rt.state.project().node(id).unwrap().bands[1].id;
        click(&mut rt, &page);
        click(&mut rt, "move-band-earlier");
        assert_eq!(rt.state.project().node(id).unwrap().bands[0].id, b);
        assert!(rt.find(&format!("node-{id}-{b}-Gain")).is_some());
        assert_eq!(rt.state.project().curve(gain).unwrap().id, curve);
        click(&mut rt, "add-parameter");
        click(&mut rt, &format!("parameter-owner-{id}"));
        for band in [a, b] {
            for name in ["Gain", "Frequency"] {
                assert!(rt.find(&format!("add-{id}-{band}-{name}")).is_some());
            }
        }
        assert!(rt.a11y_json().contains("Band 2 · Gain"));
        click(&mut rt, &format!("add-{id}-{b}-Gain"));
        let other = Target::Band(id, b, Param::Gain);
        assert_ne!(rt.state.project().curve(other).unwrap().id, curve);
        if kind == NodeKind::Splitter {
            click(&mut rt, &format!("split-effect-{id}"));
            click(&mut rt, "split-Delay");
            assert!(rt.find(&format!("unused-{curve}")).is_some());
            click(&mut rt, &format!("split-effect-{id}"));
            click(&mut rt, "split-Eq");
            assert!(rt.find(&format!("unused-{curve}")).is_none());
        }
        click(&mut rt, &page);
        click(&mut rt, "delete-eq-band");
        assert!(rt.state.project().curve(other).is_none());
        assert_eq!(rt.state.project().curve(gain).unwrap().id, curve);
        click(&mut rt, "undo");
        assert!(rt.state.project().curve(other).is_some());
    }
}
