use super::*;

fn open(rt: &mut Runtime<Workspace>, osc: Id, all: bool) {
    if all {
        click(rt, &format!("note-menu-{osc}"));
        click(rt, "note-action-all");
    }
    click(rt, &format!("note-menu-{osc}"));
    click(rt, "note-action-humanize");
    assert!(rt.find("note-preview").is_some());
}

fn amount(rt: &mut Runtime<Workspace>, axis: &str, value: u8) {
    let [x, y, w, h] = rt.presented(&format!("humanize-{axis}")).unwrap().0;
    rt.pointer_down(x + w * 0.5, y + h * 0.5);
    let at = x + w * f32::from(value) / 100.;
    rt.pointer_move(at, y + h * 0.5);
    rt.pointer_up(at, y + h * 0.5);
    rt.frame(0.);
}

fn notes(rt: &Runtime<Workspace>, pid: Id) -> &[Note] {
    &rt.state.project().pattern(pid).unwrap().notes
}

#[test]
fn humanize_only_the_selected_hat_row_and_reroll_without_drift() {
    // A custom kit maps kick, snare and hats onto C4, E4 and G4.
    let mut source = vec![
        c4(0, 1),
        Note::new(64, Time::new(1, 4), Time::new(1, 16), 110),
    ];
    for i in 0..8 {
        source.push(Note::new(
            67,
            Time::new(2 * i + 1, 16),
            Time::new(1, 32),
            90,
        ));
    }
    let (mut rt, osc, pid) = keyboard(source.clone(), 1);
    let before = rt.state.project().clone();
    click(&mut rt, &format!("note-select-{osc}"));
    gesture(&mut rt, osc, (0.005, 0.34), (0.99, 0.07), false);
    key(&mut rt, Key::Text(" ".into()), Mods::NONE);
    open(&mut rt, osc, false);
    amount(&mut rt, "velocity", 0);
    amount(&mut rt, "timing", 100);
    let timing = notes(&rt, pid).to_vec();
    assert_eq!(&timing[..2], &source[..2]);
    for (after, original) in timing[2..].iter().zip(&source[2..]) {
        assert_eq!(after.velocity, original.velocity);
        let shift = after.start - original.start;
        assert_ne!(shift, Time::ZERO);
        assert!(shift >= Time::new(-1, 32) && shift <= Time::new(1, 32));
        assert_eq!(after.duration, original.duration);
    }
    amount(&mut rt, "velocity", 100);
    let take = rt.state.project().clone();
    assert_eq!(&notes(&rt, pid)[..2], &source[..2]);
    for (note, timed) in notes(&rt, pid)[2..].iter().zip(&timing[2..]) {
        assert_eq!(note.start, timed.start);
        assert!((1..=32).contains(&note.velocity.abs_diff(timed.velocity)));
    }
    for _ in 0..2 {
        click(&mut rt, "note-preview-original");
        assert_eq!(rt.state.project(), &before);
        click(&mut rt, "note-preview-result");
        assert_eq!(rt.state.project(), &take);
    }
    assert!(rt.state.status.playing);
    click(&mut rt, "humanize-again");
    let accepted = rt.state.project().clone();
    assert_ne!(accepted, take);
    assert_eq!(rt.state.session.project(), &before);
    click(&mut rt, "note-preview-apply");
    assert_eq!(rt.state.session.project(), &accepted);
    key(&mut rt, Key::Command('z'), Mods::CMD);
    assert_eq!(rt.state.project(), &before);
    assert!(!rt.state.session.can_undo());
    key(&mut rt, Key::Command('z'), Mods::CMD | Mods::SHIFT);
    assert_eq!(rt.state.project(), &accepted);
}

#[test]
fn humanize_preserves_chords_and_gates_at_both_ends_and_respects_neighbors() {
    let mut source = vec![c4(0, 2), c4(2, 2), c4(4, 2), c4(14, 2)];
    for i in 0..3 {
        for key in [61, 64, 67, 70] {
            source.push(Note::new(
                key,
                Time::new(7 + 2 * i, 16),
                Time::new(1, 16),
                if i == 0 { 1 } else { 127 },
            ));
        }
    }
    let (mut rt, osc, pid) = keyboard(source.clone(), 1);
    open(&mut rt, osc, true);
    amount(&mut rt, "timing", 100);
    amount(&mut rt, "velocity", 100);
    for _ in 0..6 {
        assert!(rt.find("note-preview-error").is_none());
        let next = notes(&rt, pid);
        assert_eq!(next[0].start, Time::ZERO);
        assert_eq!(next[1].start, source[1].start);
        for (old, new) in source.iter().zip(next) {
            assert!(new.start >= Time::ZERO && new.end() <= Time::ONE);
            assert_eq!(old.duration, new.duration);
            assert!((1..=127).contains(&new.velocity));
        }
        let (chords, remainder) = next[4..].as_chunks::<4>();
        assert!(remainder.is_empty());
        for chord in chords {
            assert!(chord.iter().all(|n| n.start == chord[0].start));
        }
        click(&mut rt, "humanize-again");
    }
    click(&mut rt, "humanize-separate");
    assert!(
        notes(&rt, pid)[4..]
            .as_chunks::<4>()
            .0
            .iter()
            .any(|chord| chord.iter().any(|n| n.start != chord[0].start))
    );
    key(&mut rt, Key::Escape, Mods::NONE);
    assert_eq!(notes(&rt, pid), source);
    assert!(!rt.state.session.can_undo());
}

#[test]
fn humanize_zero_does_not_dirty_the_project_and_cancel_restores_the_original() {
    let (mut rt, osc, pid) = keyboard(vec![c4(5, 1), c4(8, 1)], 1);
    let before = rt.state.project().clone();
    open(&mut rt, osc, true);
    amount(&mut rt, "timing", 0);
    amount(&mut rt, "velocity", 100);
    assert_ne!(rt.state.project(), &before);
    assert_eq!(notes(&rt, pid)[0].start, Time::new(5, 16));
    click(&mut rt, "note-preview-cancel");
    assert_eq!(rt.state.project(), &before);
    open(&mut rt, osc, true);
    amount(&mut rt, "timing", 0);
    amount(&mut rt, "velocity", 0);
    click(&mut rt, "humanize-again");
    click(&mut rt, "note-preview-apply");
    assert_eq!(rt.state.project(), &before);
    assert!(!rt.state.session.can_undo());
    assert!(!rt.state.session.is_dirty());
}

#[test]
fn humanize_velocity_scales_the_same_take_instead_of_drawing_new_accents() {
    let source = (0..32)
        .map(|step| Note::new(67, Time::new(step, 32), Time::new(1, 64), 74))
        .collect();
    let (mut rt, osc, pid) = keyboard(source, 1);
    open(&mut rt, osc, true);
    amount(&mut rt, "velocity", 100);
    let full = notes(&rt, pid).to_vec();
    amount(&mut rt, "velocity", 50);
    for (a, b) in full.iter().zip(notes(&rt, pid)) {
        let accent = i16::from(a.velocity) - 74;
        let half = i16::from(b.velocity) - 74;
        assert_eq!(a.start, b.start);
        assert_eq!(half, accent.signum() * ((accent.abs() + 1) / 2));
    }
}

#[test]
fn humanize_cannot_move_a_selected_note_across_fixed_same_pitch_neighbors() {
    let source = vec![c4(0, 4), c4(4, 4), c4(8, 4)];
    let (mut rt, osc, pid) = keyboard(source.clone(), 1);
    click(&mut rt, &format!("note-select-{osc}"));
    gesture(&mut rt, osc, (0.31, C4), (0., 0.), false);
    open(&mut rt, osc, false);
    amount(&mut rt, "velocity", 100);
    amount(&mut rt, "timing", 100);
    for _ in 0..4 {
        let next = notes(&rt, pid);
        assert_eq!(next[0], source[0]);
        assert_eq!(next[2], source[2]);
        assert_eq!(next[1].start, source[1].start);
        assert_ne!(next[1].velocity, source[1].velocity);
        assert!(rt.find("note-preview-error").is_none());
        click(&mut rt, "humanize-again");
    }
}

#[test]
fn live_humanize_and_groove_previews_refresh_the_arpeggiator_schedule() {
    use diva_domain::{Command, Connection, Port};

    let (mut rt, osc, _) = keyboard(vec![Note::new(60, Time::new(1, 8), Time::new(1, 2), 90)], 1);
    let arpeggiator = Node::new(NodeKind::Arpeggiator, "Pattern", 960., 0.);
    let id = arpeggiator.id;
    rt.update(|workspace, tx| {
        let connection = Connection::new(
            workspace.project().node(osc).unwrap(),
            Port::Out,
            &arpeggiator,
            0,
        );
        assert!(workspace.apply(Command::Compound(vec![
            Command::AddNode(arpeggiator),
            Command::Connect(connection),
        ])));
        tx.instant();
    });
    rt.frame(0.);
    key(&mut rt, Key::Text(" ".into()), Mods::NONE);

    let scheduled = |preview: &diva_engine::MidiPreview| {
        (preview.gates[&id].clone(), preview.restarts[&id].clone())
    };
    let original = rt.state.session.project().clone();
    let revision = rt.state.session.revision();
    let straight = scheduled(&rt.state.scheduled);

    open(&mut rt, osc, true);
    amount(&mut rt, "timing", 100);
    amount(&mut rt, "velocity", 100);
    let humanized = scheduled(&rt.state.scheduled);
    assert_ne!(humanized, straight);
    let candidate = diva_engine::midi_preview_with_restarts(rt.state.project()).unwrap();
    assert_eq!(humanized, scheduled(&candidate));
    assert_eq!(rt.state.session.project(), &original);
    click(&mut rt, "note-preview-original");
    assert_eq!(scheduled(&rt.state.scheduled), straight);
    click(&mut rt, "note-preview-result");
    assert_eq!(scheduled(&rt.state.scheduled), humanized);
    key(&mut rt, Key::Escape, Mods::NONE);
    assert_eq!(scheduled(&rt.state.scheduled), straight);
    assert_eq!(rt.state.session.revision(), revision);

    click(&mut rt, &format!("note-menu-{osc}"));
    click(&mut rt, "note-action-grooves");
    click(&mut rt, "groove-swing");
    assert!(rt.find("note-preview").is_some());
    let swung = scheduled(&rt.state.scheduled);
    assert_eq!(swung.1, [Time::new(1, 6)]);
    assert_eq!(swung.0[0].start, 1. / 6.);
    assert_eq!(swung.0[0].velocity, 80);
    let candidate = diva_engine::midi_preview_with_restarts(rt.state.project()).unwrap();
    assert_eq!(swung, scheduled(&candidate));
    assert_eq!(rt.state.session.project(), &original);
    assert!(rt.state.status.playing);
    click(&mut rt, "note-preview-apply");
    assert_eq!(scheduled(&rt.state.scheduled), swung);
    assert_ne!(rt.state.session.project(), &original);
    assert_eq!(rt.state.session.revision(), revision + 1);
    click(&mut rt, "undo");
    assert_eq!(scheduled(&rt.state.scheduled), straight);
    assert_eq!(rt.state.session.project(), &original);
}
