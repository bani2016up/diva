use super::*;

fn dense_phrase(enabled: bool, notes: u8) -> (Project, Id) {
    use diva_domain::{Connection, Node, NodeKind, Note, Pattern, Placement, Port};
    let mut p = Project::new("One-frame chorus");
    p.bpm = 120.;
    p.loop_range.enabled = enabled;
    p.loop_range.end = Time::new(1, 96_000);
    let source = Node::new(NodeKind::Oscillator, "Phrases", 30., 90.);
    let inst = Node::new(NodeKind::Instrument, "Keys", 850., 90.);
    let mut pattern = Pattern::new("Voicing", Time::ONE);
    let id = source.id;
    for pitch in 60..60 + notes {
        pattern
            .notes
            .push(Note::new(pitch, Time::ZERO, Time::new(1, 4), 97));
    }
    p.placements
        .push(Placement::new(source.id, &pattern, Time::ZERO));
    p.patterns.push(pattern);
    p.connections.extend([
        Connection::new(&source, Port::Out, &inst, 0),
        Connection::new(&inst, Port::Out, p.master(), 0),
    ]);
    p.nodes.extend([source, inst]);
    (p, id)
}

#[test]
fn enabling_an_overloaded_one_frame_loop_keeps_the_existing_score_playing() {
    let mut rt = project_window(dense_phrase(false, 9).0);
    click(&mut rt, "play");
    let original = rt.state.project().clone();
    click(&mut rt, "loop");
    assert_eq!(rt.state.project(), &original);
    assert!(rt.state.status.playing);
    assert!(rt.state.notice.is_some());
}

#[test]
fn a_ninth_pitch_cannot_overload_an_active_loop_or_leave_playback_stale() {
    let (project, source) = dense_phrase(true, 8);
    let mut rt = project_window(project);
    click(&mut rt, &format!("fit-node-{source}"));
    click(&mut rt, "play");
    assert!(rt.state.status.playing);
    at(
        &mut rt,
        &format!("roll-{source}"),
        (0.25 / 16., 3.5 / 12.),
        (0., 0.),
        false,
    );
    assert_eq!(rt.state.project().patterns[0].notes.len(), 8);
    assert!(rt.state.status.playing);
    assert!(!rt.state.session.can_undo());
    assert!(rt.state.notice.is_some());
}

#[test]
fn a_loaded_over_budget_loop_remains_editable_and_can_be_repaired() {
    use diva_domain::Command;
    let mut rt = project_window(dense_phrase(true, 9).0);
    click(&mut rt, "play");
    assert!(!rt.state.status.playing);
    assert!(rt.state.apply(Command::RenameProject("Repair".into())));
    click(&mut rt, "loop");
    click(&mut rt, "play");
    assert!(rt.state.status.playing);
    click(&mut rt, "undo");
    assert!(!rt.state.status.playing);
}

#[test]
fn an_overloaded_mute_preview_and_cancel_preserve_live_playback() {
    use diva_domain::{Curve, Param, Target};
    let (mut p, source) = dense_phrase(true, 9);
    let target = Target::Node(source, Param::Mute);
    let mut mute = Curve::new(target, 0.);
    mute.points[0].value = 1.;
    let point = mute.points[0].id;
    let row = mute.id;
    p.curves.push(mute);
    let mut rt = project_window(p);
    click(&mut rt, "play");
    assert!(rt.state.status.playing);
    let h = rt.presented(&format!("curve-{row}")).unwrap().0[3];
    let (x, y) = rt.find(&format!("point-{point}")).unwrap();
    rt.pointer_down(x + 1., y + 1.);
    rt.pointer_move(x + 1., y + h * 0.88);
    rt.frame(0.);
    assert!(rt.state.status.playing);
    rt.cancel_pointer();
    rt.frame(0.);
    assert_eq!(rt.state.project().value(target, Time::ZERO), Some(1.));
    assert_eq!(rt.state.session.revision(), 0);
    assert!(rt.state.status.playing);
    assert!(rt.state.notice.is_none());
}

#[test]
fn disabling_loop_does_not_hide_linear_density_errors_or_prevent_repair() {
    use diva_domain::{Command, Connection, Node, NodeKind, Note, Port};
    let (mut p, src) = dense_phrase(false, 0);
    p.patterns[0].notes = (0..128)
        .map(|pitch| Note::new(pitch, Time::ZERO, Time::new(1, 4), 88))
        .collect();
    for index in 1..32 {
        let inst = Node::new(
            NodeKind::Instrument,
            format!("Layer {index}"),
            820.,
            f64::from(index) * 250.,
        );
        p.connections.extend([
            Connection::new(p.node(src).unwrap(), Port::Out, &inst, 0),
            Connection::new(&inst, Port::Out, p.master(), 0),
        ]);
        p.nodes.push(inst);
    }
    // One visible MIDI track + 31 receiving Instruments. The final route exceeds 4096.
    let last = p.connections.pop().unwrap();
    let mut s = Workspace::for_project(p.clone());
    s.status.playing = true;
    assert!(!s.apply(Command::Connect(last.clone())));
    assert!(s.status.playing);
    assert!(!s.session.can_undo());
    assert!(
        s.notice
            .as_deref()
            .is_some_and(|text| text.contains("4096"))
    );
    p.connections.push(last.clone());
    let mut loaded = Workspace::for_project(p);
    loaded.refresh_audio();
    assert!(
        loaded
            .notice
            .as_deref()
            .is_some_and(|text| text.contains("4096"))
    );
    assert!(loaded.apply(Command::Disconnect(last.id)));
    assert!(loaded.notice.is_none());
}

#[test]
fn sampled_loop_rejects_excessive_attacks_below_the_midi_limit() {
    use diva_domain::{Command, LoopRange, NodeKind, Note, Session};
    let mut s = Workspace::demo("Night Drive");
    let mut p = s.project().clone();
    p.bpm = 120.;
    p.loop_range = LoopRange {
        enabled: false,
        start: Time::ZERO,
        end: Time::new(1, 96_000),
    };
    let chosen = p
        .placements
        .iter()
        .find(|slice| {
            slice.start == Time::ZERO
                && p.node(slice.oscillator)
                    .is_some_and(|n| n.kind == NodeKind::Oscillator)
        })
        .unwrap()
        .clone();
    p.placements = vec![chosen.clone()];
    let pattern = p
        .patterns
        .iter_mut()
        .find(|pat| pat.id == chosen.pattern)
        .unwrap();
    pattern.notes = (60..68)
        .map(|pitch| Note::new(pitch, Time::ZERO, Time::new(1, 4), 95))
        .collect();
    s.session = Session::new(p.clone()).unwrap();
    s.status.playing = true;
    p.loop_range.enabled = true;
    assert!(!s.apply(Command::SetLoop(p.loop_range)));
    assert!(s.status.playing);
    assert!(
        s.notice
            .as_deref()
            .is_some_and(|text| text.contains("Loop overload")),
        "{:?}",
        s.notice
    );
    assert!(!s.session.can_undo());
    s.session = Session::new(p).unwrap();
    s.refresh_audio();
    assert!(!s.status.playing);
    assert!(s.apply(Command::SetLoop(LoopRange {
        enabled: true,
        start: Time::ZERO,
        end: Time::new(16, 96_000)
    })));
    assert!(s.notice.is_none());
}
