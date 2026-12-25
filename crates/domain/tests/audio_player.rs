use diva_domain::{Command::*, *};
use serde_json::json;

fn asset(name: &str) -> Asset {
    let id = Id::new();
    Asset {
        id,
        kind: AssetKind::Recording,
        path: format!("Assets/{id}/{name}.wav"),
        bytes: 48,
        checksum: "a".repeat(64),
        patches: vec![],
    }
}

#[test]
fn a_portable_player_round_trips_alternating_recordings_on_one_row() {
    let empty = serde_json::to_value(Project::new("Mix")).unwrap();
    assert!(empty.get("audioPlacements").is_none());
    let mut doc = empty;
    let a = asset("A");
    let b = asset("B");
    let player = Id::new();
    doc["nodes"].as_array_mut().unwrap().push(json!({
        "id": player, "kind": "audioPlayer", "name": "Voice", "patch": null,
        "recordings": [a.id, b.id], "x": 20., "y": 10., "color": 0,
        "controls": {"volume":0., "pan":0., "mute":0., "solo":0.}
    }));
    doc["assets"] = json!([a, b]);
    doc["audioPlacements"] = json!([a.id, b.id, a.id].map(|recording| json!({
        "id": Id::new(), "player": player, "recording": recording,
        "start": Time::ZERO, "duration": Time::ONE, "offsetNanos": 0
    })));
    doc["audioPlacements"][1]["start"] = json!(Time::ONE);
    doc["audioPlacements"][2]["start"] = json!(Time::bars(2));
    doc["audioPlacements"][2]["offsetNanos"] = json!(250_000_000);
    let project: Project = serde_json::from_value(doc.clone()).unwrap();
    project.validate().unwrap();
    assert_eq!(serde_json::to_value(project).unwrap(), doc);
}

fn player() -> (Session, Id, Id, Id) {
    let mut project = Project::new("Mix");
    project.bpm = 120.;
    let player = Node::new(NodeKind::AudioPlayer, "Voice", 0., 0.);
    let id = player.id;
    let (a, b) = (asset("A"), asset("B"));
    let takes = (a.id, b.id);
    let mut s = Session::new(project).unwrap();
    s.execute(Compound(vec![
        AddNode(player),
        SetRecordings(id, vec![takes.0, takes.1], vec![a, b]),
    ]))
    .unwrap();
    (s, id, takes.0, takes.1)
}

#[test]
fn players_have_no_input_and_share_instrument_solo_and_stereo_taps() {
    let (mut session, id, _, _) = player();
    let source = session.project().node(id).unwrap().clone();
    assert_eq!(source.kind.input(), None);
    assert_eq!(source.kind.output(Port::Out), Some(Signal::Audio));
    assert_eq!(source.kind.output(Port::A), None);
    assert!(!source.controls.contains_key(&Param::Attack));
    let midi = Node::new(NodeKind::Oscillator, "Notes", 0., 0.);
    let keys = Node::new(NodeKind::Instrument, "Keys", 0., 0.);
    let echo = Node::new(NodeKind::Effect(Effect::Delay), "Return", 0., 0.);
    let link = Connection::new(&source, Port::Out, &echo, 0);
    assert!(link.controls.contains_key(&Param::Tap));
    session
        .execute(Compound(vec![
            AddNode(midi.clone()),
            AddNode(keys.clone()),
            AddNode(echo.clone()),
            Connect(link),
            SetColor(id, 3),
            SetValue(Target::Node(id, Param::Solo), 1.),
        ]))
        .unwrap();
    let project = session.project();
    assert_eq!(project.branch_color(echo.id), Some(3));
    assert!(project.audible(id, Time::ZERO));
    assert!(project.audible(midi.id, Time::ZERO));
    assert!(!project.audible(keys.id, Time::ZERO));
    for connection in [
        Connection::new(&source, Port::Out, &keys, 0),
        Connection::new(&keys, Port::Out, &source, 0),
        Connection::new(&midi, Port::Out, &source, 0),
    ] {
        assert!(session.execute(Connect(connection)).is_err());
    }
    session
        .execute(SetValue(Target::Node(id, Param::Mute), 1.))
        .unwrap();
    assert!(!session.project().audible(id, Time::ZERO));
}

#[test]
fn choose_recording_trim_restore_and_tempo_change_preserve_other_uses() {
    let (mut s, id, a, b) = player();
    let voice = |recording, bar| AudioPlacement::new(id, recording, Time::bars(bar), Time::ONE);
    let [first, second, last] = [voice(a, 0), voice(b, 1), voice(a, 2)];
    s.execute(Compound(vec![
        AddAudioPlacement(first.clone()),
        AddAudioPlacement(second.clone()),
        AddAudioPlacement(last.clone()),
        SetRecordingOffset(second.id, 100_000_000),
    ]))
    .unwrap();
    let old = s.snapshot();
    s.execute(ReplaceRecording(second.id, a)).unwrap();
    let middle = s.project().audio_placement(second.id).unwrap();
    assert_eq!(
        (middle.recording, middle.offset_nanos, middle.duration),
        (a, 0, Time::ONE)
    );
    assert_eq!(s.project().audio_placement(first.id), Some(&first));
    assert_eq!(s.project().audio_placement(last.id), Some(&last));
    assert!(s.undo());
    assert_eq!(s.snapshot(), old);
    s.execute(Trim(last.id, Time::new(9, 4), Time::bars(3)))
        .unwrap();
    assert_eq!(
        s.project().audio_placement(last.id).unwrap().offset_nanos,
        500_000_000
    );
    s.execute(SetTempo(60.)).unwrap();
    s.execute(Trim(last.id, Time::new(9, 4), Time::bars(40)))
        .unwrap();
    let clipped = s.project().audio_placement(last.id).unwrap();
    assert_eq!(
        (clipped.offset_nanos, clipped.end()),
        (500_000_000, Time::bars(40))
    );
    assert_eq!(s.project().length, Time::bars(40));
    s.execute(Trim(last.id, Time::new(17, 8), Time::bars(3)))
        .unwrap();
    assert_eq!(
        s.project().audio_placement(last.id).unwrap().offset_nanos,
        0
    );
    assert!(
        s.execute(Trim(last.id, Time::bars(2), Time::bars(3)))
            .is_err()
    );
    assert!(s.execute(SetRate(last.id, Time::bars(2))).is_err());
    assert!(s.execute(SetRecordings(id, vec![a], vec![])).is_err());
    assert!(s.execute(ReplaceRecording(last.id, Id::new())).is_err());
    let mut wrong = last;
    wrong.player = s.project().master().id;
    wrong.id = Id::new();
    assert!(s.execute(AddAudioPlacement(wrong)).is_err());
}

#[test]
fn mixed_selections_share_collisions_copy_repeat_and_one_revision_of_history() {
    let (mut s, id, a, b) = player();
    let midi = Node::new(NodeKind::Oscillator, "MIDI", 0., 0.);
    let pattern = Pattern::new("Part", Time::ONE);
    let notes = Placement::new(midi.id, &pattern, Time::ONE);
    let sound = AudioPlacement::new(id, a, Time::ZERO, Time::ONE);
    let next = AudioPlacement::new(id, b, Time::bars(3), Time::ONE);
    let ids = vec![notes.id, sound.id];
    s.execute(Compound(vec![
        AddNode(midi),
        AddPattern(pattern),
        AddPlacement(notes),
        AddAudioPlacement(sound.clone()),
        AddAudioPlacement(next.clone()),
    ]))
    .unwrap();
    assert_eq!(
        s.project().selection_span(&ids),
        Some((Time::ZERO, Time::bars(2)))
    );
    let before = s.snapshot();
    for edit in [
        MovePlacements(ids.clone(), Time::bars(3)),
        CopyPlacements(ids.clone(), Time::bars(3)),
        CopyPlacements(ids.clone(), Time::bars(-1)),
        AddAudioPlacement(sound.clone()),
    ] {
        assert!(s.execute(edit).is_err());
        assert_eq!(s.snapshot(), before);
    }
    s.execute(CopyPlacements(ids.clone(), Time::ONE)).unwrap();
    assert_eq!(s.project().placements.len(), 2);
    let copy = &s.project().audio_placements[2];
    assert_eq!(
        (copy.player, copy.recording, copy.start),
        (id, a, Time::ONE)
    );
    assert_ne!(copy.id, sound.id);
    let copied = s.snapshot();
    assert!(s.undo());
    assert_eq!(s.snapshot(), before);
    assert!(s.redo());
    assert_eq!(s.snapshot(), copied);
    s.execute(Repeat(next.id)).unwrap();
    assert_eq!(s.project().audio_placements[3].start, Time::bars(4));
    s.execute(DeletePlacements(ids)).unwrap();
    assert_eq!(s.project().audio_placements.len(), 3);
    s.execute(DeleteNode(id)).unwrap();
    assert!(s.project().audio_placements.is_empty() && s.project().assets.is_empty());
    assert!(s.undo());
    assert_eq!(s.project().audio_placements.len(), 3);
}

#[test]
fn repeated_left_trims_and_one_restore_return_to_the_same_source_at_fractional_tempos() {
    let (mut s, id, a, _) = player();
    let clip = AudioPlacement::new(id, a, Time::ONE, Time::ONE);
    s.execute(AddAudioPlacement(clip.clone())).unwrap();
    for bpm in [110., 111., 123., 127., 117.5] {
        s.execute(SetTempo(bpm)).unwrap();
        for start in [Time::new(5, 4), Time::new(6, 4), Time::new(7, 4), Time::ONE] {
            s.execute(Trim(clip.id, start, Time::bars(2))).unwrap();
        }
        assert_eq!(s.project().audio_placement(clip.id), Some(&clip));
    }
}

#[test]
fn the_left_audio_limit_uses_source_zero_independently_of_the_current_grid() {
    let (mut session, id, a, _) = player();
    let clip = AudioPlacement::new(id, a, Time::new(1_234_567, 1_000_000), Time::new(8, 5));
    session.execute(AddAudioPlacement(clip.clone())).unwrap();
    for tempo in [40., 110., 123.45, 240.] {
        session.execute(SetTempo(tempo)).unwrap();
        session
            .execute(Trim(clip.id, clip.end() - Time::new(1, 4), clip.end()))
            .unwrap();
        let p = session.project();
        let start = p.audio_start_limit(p.audio_placement(clip.id).unwrap());
        assert_eq!(start, clip.start, "tempo {tempo}");
        session.execute(Trim(clip.id, start, clip.end())).unwrap();
        assert_eq!(session.project().audio_placement(clip.id), Some(&clip));
        session
            .execute(SetRecordingOffset(clip.id, 123_456_789))
            .unwrap();
        let p = session.project();
        let start = p.audio_start_limit(p.audio_placement(clip.id).unwrap());
        session.execute(Trim(clip.id, start, clip.end())).unwrap();
        assert_eq!(
            session
                .project()
                .audio_placement(clip.id)
                .unwrap()
                .offset_nanos,
            0
        );
        assert!(session.undo());
        assert!(session.undo());
    }
}

#[test]
fn an_untrimmed_fractional_start_is_already_the_source_limit() {
    for num in [1, 2] {
        let (mut session, id, a, _) = player();
        let clip = AudioPlacement::new(id, a, Time::new(num, 3), Time::ONE);
        session.execute(AddAudioPlacement(clip.clone())).unwrap();
        assert_eq!(session.project().audio_start_limit(&clip), clip.start);
    }
}

#[test]
fn moved_and_copied_recordings_restore_zero_exactly_next_to_a_neighbor() {
    for (tempo, copy, length) in [
        (124., false, Time::new(5, 4)),
        (124., true, Time::new(5, 4)),
        (110., false, Time::new(5, 4)),
        (110., true, Time::new(5, 4)),
        (124., true, Time::new(4, 3)),
    ] {
        let (mut session, id, a, b) = player();
        let voice = AudioPlacement::new(id, a, Time::ZERO, Time::ONE);
        let neighbor = AudioPlacement::new(id, b, Time::ONE, length);
        session
            .execute(Compound(vec![
                SetTempo(tempo),
                AddAudioPlacement(voice.clone()),
                AddAudioPlacement(neighbor.clone()),
                Trim(voice.id, Time::new(1, 4), Time::ONE),
            ]))
            .unwrap();
        let by = neighbor.end();
        session
            .execute(if copy {
                CopyPlacements(vec![voice.id], by)
            } else {
                MovePlacements(vec![voice.id], by)
            })
            .unwrap();
        let target = session.project().audio_placements[if copy { 2 } else { 0 }].clone();
        assert_eq!(target.start, by + Time::new(1, 4));
        session
            .execute(Trim(target.id, neighbor.end(), target.end()))
            .unwrap();
        assert_eq!(
            session
                .project()
                .audio_placement(target.id)
                .unwrap()
                .offset_nanos,
            0
        );
        assert!(session.undo());
        assert_eq!(session.project().audio_start_limit(&target), neighbor.end());
        session
            .execute(DeletePlacements(vec![neighbor.id]))
            .unwrap();
        if length == Time::new(5, 4) {
            assert_eq!(session.project().audio_start_limit(&target), by);
        }
        assert!(
            session
                .execute(Trim(
                    target.id,
                    neighbor.end() - Time::new(1, 4),
                    target.end()
                ))
                .is_err()
        );
    }
}

fn reopen(session: &Session) -> Session {
    let saved = serde_json::to_string(session.project()).unwrap();
    let value: serde_json::Value = serde_json::from_str(&saved).unwrap();
    for placement in value["audioPlacements"].as_array().unwrap() {
        let fields = placement.as_object().unwrap();
        assert_eq!(
            fields.len(),
            6 + usize::from(fields.contains_key("trimDelta"))
        );
        assert!(placement["offsetNanos"].is_u64());
    }
    let project = serde_json::from_str(&saved).unwrap();
    assert_eq!(session.project(), &project);
    Session::new(project).unwrap()
}

fn restore_after_two_moves(initial: Time, first_move: Time, second_cut: Time, second_move: Time) {
    let (mut session, id, a, b) = player();
    let clip = AudioPlacement::new(id, a, initial, Time::bars(2));
    let half = Time::new(1, 2);
    let zero = initial + first_move + second_move;
    let neighbor = AudioPlacement::new(id, b, Time::ZERO, zero);
    session
        .execute(Compound(vec![
            SetTempo(124.),
            AddAudioPlacement(clip.clone()),
            Trim(clip.id, initial + half, clip.end()),
            MovePlacements(vec![clip.id], first_move),
            Trim(clip.id, second_cut, clip.end() + first_move),
            MovePlacements(vec![clip.id], second_move),
            AddAudioPlacement(neighbor.clone()),
        ]))
        .unwrap();
    let mut session = reopen(&session);
    let before = session.snapshot();
    let trimmed = before.audio_placement(clip.id).unwrap();
    let limit = before.audio_start_limit(trimmed);
    assert_eq!(limit, zero);
    session.execute(Trim(clip.id, zero, trimmed.end())).unwrap();
    let restored = session.project().audio_placement(clip.id).unwrap();
    assert_eq!(
        (restored.start, restored.duration, restored.offset_nanos),
        (zero, clip.duration, 0)
    );
    assert_eq!(
        session.project().audio_placement(neighbor.id),
        Some(&neighbor)
    );
    assert!(session.undo());
    assert_eq!(session.snapshot(), before);
}

#[test]
fn two_moves_never_leave_the_source_before_the_neighbor() {
    restore_after_two_moves(
        Time::new(1, 2),
        Time::new(1, 2),
        Time::new(9, 4),
        Time::new(1, 4),
    );
}

#[test]
fn two_moves_never_leave_the_source_after_the_neighbor() {
    restore_after_two_moves(
        Time::ZERO,
        Time::new(3, 4),
        Time::new(3, 2),
        Time::new(3, 4),
    );
}

#[test]
fn repeated_moves_copies_and_trims_keep_the_exact_source_duration() {
    for bpm in [124., 110., 123.45] {
        let (mut session, id, a, _) = player();
        let start = Time::new(1, 3);
        let clip = AudioPlacement::new(id, a, start, Time::bars(64));
        session
            .execute(Compound(vec![
                SetTempo(bpm),
                AddAudioPlacement(clip.clone()),
            ]))
            .unwrap();
        let mut current = clip.id;
        let mut origin = start;
        let mut trimmed = Time::ZERO;
        for i in 0..96 {
            let previous = session.project().audio_placement(current).unwrap().clone();
            let step = Time::new(1 + i % 3, 8);
            let shift = Time::new(1 + i % 5, 8);
            trimmed = trimmed + step;
            origin = origin + shift;
            let end = previous.end() + Time::new(1, 4);
            session
                .execute(Compound(vec![
                    Trim(current, previous.start, end),
                    Trim(current, previous.start + step, end),
                    MovePlacements(vec![current], shift),
                ]))
                .unwrap();
            if i == 31 {
                let by = Time::bars(128);
                session.execute(CopyPlacements(vec![current], by)).unwrap();
                current = session.project().audio_placements.last().unwrap().id;
                origin = origin + by;
            }
            if i % 16 == 15 {
                session = reopen(&session);
            }
            let p = session.project();
            let moved = p.audio_placement(current).unwrap();
            let nanos = (trimmed.as_f64() * p.seconds_per_bar() * 1e9).round() as u64;
            assert_eq!(moved.offset_nanos, nanos, "tempo {bpm} step {i}");
            assert_eq!(p.audio_start_limit(moved), origin, "tempo {bpm} step {i}");
        }
        let end = session.project().audio_placement(current).unwrap().end();
        session.execute(Trim(current, origin, end)).unwrap();
        assert_eq!(
            session
                .project()
                .audio_placement(current)
                .unwrap()
                .offset_nanos,
            0
        );
    }
}

#[test]
fn a_manual_source_offset_survives_moving_trimming_and_changing_the_clock() {
    let (mut session, id, a, _) = player();
    let clip = AudioPlacement::new(id, a, Time::ONE, Time::bars(20));
    let manual = 123_456_789;
    session
        .execute(Compound(vec![
            SetTempo(124.),
            AddAudioPlacement(clip.clone()),
            SetRecordingOffset(clip.id, manual),
        ]))
        .unwrap();
    let quarter = Time::new(1, 4);
    for _ in 0..32 {
        let p = session.project().audio_placement(clip.id).unwrap().clone();
        session
            .execute(Compound(vec![
                Trim(clip.id, p.start + quarter, p.end()),
                MovePlacements(vec![clip.id], quarter),
                Trim(clip.id, p.start + quarter, p.end() + quarter),
            ]))
            .unwrap();
    }
    let last = session.project().audio_placement(clip.id).unwrap().clone();
    assert_eq!(last.offset_nanos, manual);
    session
        .execute(Compound(vec![
            SetTempo(120.),
            SetMeter(Meter {
                beats: 7,
                denominator: 8,
            }),
            MovePlacements(vec![clip.id], quarter),
        ]))
        .unwrap();
    let mut session = reopen(&session);
    let p = session.project().audio_placement(clip.id).unwrap().clone();
    assert_eq!(p.offset_nanos, manual);
    session
        .execute(Trim(clip.id, p.start + quarter, p.end()))
        .unwrap();
    let changed = session.project().audio_placement(clip.id).unwrap();
    assert_eq!(changed.offset_nanos, manual + 437_500_000);
    let zero = session.project().audio_start_limit(changed);
    session.execute(Trim(clip.id, zero, p.end())).unwrap();
    assert_eq!(
        session
            .project()
            .audio_placement(clip.id)
            .unwrap()
            .offset_nanos,
        0
    );
}

#[test]
fn sub_tick_offsets_are_reversible_even_one_nanosecond_from_the_source_edge() {
    for bpm in [124., 110., 123.45] {
        for manual in [1, 2, 8748, 12000, 29999, 30000, 30001, 33871, 123456789] {
            let (mut session, id, a, _) = player();
            let clip = AudioPlacement::new(id, a, Time::ONE, Time::bars(2));
            let quarter = Time::new(1, 4);
            session
                .execute(Compound(vec![
                    SetTempo(bpm),
                    AddAudioPlacement(clip.clone()),
                    SetRecordingOffset(clip.id, manual),
                    Trim(clip.id, clip.start + quarter, clip.end()),
                    MovePlacements(vec![clip.id], quarter),
                ]))
                .unwrap();
            let mut session = reopen(&session);
            session
                .execute(Trim(clip.id, clip.start + quarter, clip.end() + quarter))
                .unwrap();
            let restored = session.project().audio_placement(clip.id).unwrap();
            assert_eq!(restored.offset_nanos, manual, "tempo {bpm} offset {manual}");
            let zero = session.project().audio_start_limit(restored);
            assert!(zero < restored.start);
            session
                .execute(Trim(clip.id, zero, clip.end() + quarter))
                .unwrap();
            assert_eq!(
                session
                    .project()
                    .audio_placement(clip.id)
                    .unwrap()
                    .offset_nanos,
                0
            );
        }
    }
}

#[test]
fn the_trim_delta_round_trips_and_rebases_when_source_time_changes() {
    let (mut session, id, a, b) = player();
    let clip = AudioPlacement::new(id, a, Time::ONE, Time::bars(3));
    let quarter = Time::new(1, 4);
    let shifted = clip.start + quarter;
    session
        .execute(Compound(vec![
            SetTempo(124.),
            AddAudioPlacement(clip.clone()),
            SetRecordingOffset(clip.id, 30000),
            Trim(clip.id, shifted, clip.end()),
            SetTempo(124.),
            SetMeter(Meter {
                beats: 4,
                denominator: 4,
            }),
            Trim(clip.id, shifted, clip.end() + quarter),
        ]))
        .unwrap();
    let project = session.project();
    let current = project.audio_placement(clip.id).unwrap().offset_nanos;
    assert_eq!(current, 30000 + 483_870_968);
    let saved = serde_json::to_value(project).unwrap();
    assert_eq!(saved["audioPlacements"][0]["trimDelta"], json!(quarter));
    for command in [
        SetTempo(120.),
        SetMeter(Meter {
            beats: 7,
            denominator: 8,
        }),
        SetRecordingOffset(clip.id, 30000),
        ReplaceRecording(clip.id, b),
    ] {
        let expected = match command {
            SetRecordingOffset(..) => 30000,
            ReplaceRecording(..) => 0,
            _ => current,
        };
        let mut edited = reopen(&session);
        edited.execute(command).unwrap();
        let data = serde_json::to_value(edited.project()).unwrap();
        let placement = &data["audioPlacements"][0];
        assert_eq!(placement["offsetNanos"], json!(expected));
        assert!(placement.get("trimDelta").is_none());
        assert!(edited.undo());
        assert_eq!(edited.snapshot(), session.snapshot());
    }
    let mut legacy = saved;
    legacy["audioPlacements"][0]
        .as_object_mut()
        .unwrap()
        .remove("trimDelta");
    let old: Project = serde_json::from_value(legacy.clone()).unwrap();
    old.validate().unwrap();
    assert_eq!(serde_json::to_value(old).unwrap(), legacy);
}

#[test]
fn an_impossible_trim_delta_cannot_create_a_negative_or_overflowed_base_offset() {
    let (mut session, id, a, _) = player();
    let clip = AudioPlacement::new(id, a, Time::ONE, Time::bars(3));
    session.execute(AddAudioPlacement(clip.clone())).unwrap();
    for (offset, delta) in [
        (0, Time::ONE),
        (u64::MAX, Time::bars(-1)),
        (2, Time::bars(i64::MAX)),
    ] {
        let mut saved = serde_json::to_value(session.project()).unwrap();
        saved["audioPlacements"][0]["offsetNanos"] = json!(offset);
        saved["audioPlacements"][0]["trimDelta"] = json!(delta);
        let invalid: Project = serde_json::from_value(saved).unwrap();
        assert!(
            invalid.validate().is_err(),
            "offset {offset}, delta {delta:?}"
        );
    }
    session
        .execute(SetRecordingOffset(clip.id, u64::MAX))
        .unwrap();
    let before = session.snapshot();
    assert!(
        session
            .execute(Trim(clip.id, Time::bars(2), clip.end()))
            .is_err()
    );
    assert_eq!(session.snapshot(), before);
}

#[test]
fn restoring_to_song_zero_preserves_material_that_still_precedes_the_song() {
    let (mut session, id, a, _) = player();
    let clip = AudioPlacement::new(id, a, Time::ZERO, Time::bars(3));
    let by = Time::new(-1, 2);
    session
        .execute(Compound(vec![
            SetTempo(124.),
            AddAudioPlacement(clip.clone()),
            Trim(clip.id, Time::ONE, clip.end()),
            MovePlacements(vec![clip.id], by),
        ]))
        .unwrap();
    let mut session = reopen(&session);
    let p = session.project().audio_placement(clip.id).unwrap();
    assert_eq!(session.project().audio_start_limit(p), Time::ZERO);
    session
        .execute(Trim(clip.id, Time::ZERO, clip.end() + by))
        .unwrap();
    assert_eq!(
        session
            .project()
            .audio_placement(clip.id)
            .unwrap()
            .offset_nanos,
        967_741_935
    );
    session
        .execute(Compound(vec![
            MovePlacements(vec![clip.id], Time::new(1, 2)),
            Trim(clip.id, Time::ZERO, clip.end()),
        ]))
        .unwrap();
    assert_eq!(session.project().audio_placement(clip.id), Some(&clip));
}

#[test]
fn the_source_origin_remains_exact_when_each_trim_is_shorter_than_a_nanosecond() {
    let (mut session, id, a, _) = player();
    let clip = AudioPlacement::new(id, a, Time::ONE, Time::ONE);
    let tiny = Time::new(1, 8_000_000_000);
    session.execute(AddAudioPlacement(clip.clone())).unwrap();
    for i in 1..=4 {
        let start = clip.start + tiny * Time::bars(i);
        session.execute(Trim(clip.id, start, clip.end())).unwrap();
        session = reopen(&session);
        let p = session.project().audio_placement(clip.id).unwrap();
        assert_eq!(session.project().audio_start_limit(p), clip.start);
    }
    assert_eq!(
        session
            .project()
            .audio_placement(clip.id)
            .unwrap()
            .offset_nanos,
        1
    );
    assert!(
        session
            .execute(Trim(clip.id, clip.start - tiny, clip.end()))
            .is_err()
    );
    session
        .execute(Trim(clip.id, clip.start, clip.end()))
        .unwrap();
    assert_eq!(session.project().audio_placement(clip.id), Some(&clip));
}

#[test]
fn a_manual_second_recovers_an_exact_third_of_a_bar() {
    let (mut session, id, a, _) = player();
    let clip = AudioPlacement::new(id, a, Time::ONE, Time::ONE);
    session
        .execute(Compound(vec![
            SetTempo(80.),
            AddAudioPlacement(clip.clone()),
            SetRecordingOffset(clip.id, 1_000_000_000),
            Trim(clip.id, Time::new(5, 4), clip.end()),
            MovePlacements(vec![clip.id], Time::new(1, 3)),
        ]))
        .unwrap();
    let mut session = reopen(&session);
    let p = session.project().audio_placement(clip.id).unwrap();
    let origin = session.project().audio_start_limit(p);
    assert_eq!(origin, Time::ONE);
    session.execute(Trim(clip.id, origin, p.end())).unwrap();
    assert_eq!(
        session
            .project()
            .audio_placement(clip.id)
            .unwrap()
            .offset_nanos,
        0
    );
}

#[test]
fn exact_half_nanoseconds_round_once_in_the_direction_of_the_trim() {
    for whole in [0, 1_000_000_000] {
        let (mut session, id, a, _) = player();
        let clip = AudioPlacement::new(id, a, Time::ZERO, Time::bars(whole + 2));
        let span = Time::bars(whole) + Time::new(3, 4_000_000_000);
        session.execute(AddAudioPlacement(clip.clone())).unwrap();
        session.execute(Trim(clip.id, span, clip.end())).unwrap();
        let mut session = reopen(&session);
        let placement = session.project().audio_placement(clip.id).unwrap();
        let expected = 2_000_000_000 * whole as u64 + 2;
        assert_eq!(placement.offset_nanos, expected);
        session
            .execute(SetRecordingOffset(clip.id, expected + 5))
            .unwrap();
        session
            .execute(Trim(clip.id, Time::ZERO, clip.end()))
            .unwrap();
        let placement = session.project().audio_placement(clip.id).unwrap();
        assert_eq!(placement.offset_nanos, 5);
    }
}

#[test]
fn a_revealed_manual_offset_fits_the_whole_song_at_fractional_tempo() {
    for bar in [1, 5] {
        let (mut session, id, a, _) = player();
        let clip = AudioPlacement::new(id, a, Time::bars(bar), Time::ONE);
        session
            .execute(Compound(vec![
                SetTempo(123.45),
                AddAudioPlacement(clip.clone()),
                SetRecordingOffset(clip.id, 10_000_000),
            ]))
            .unwrap();
        let p = session.project();
        let start = p.audio_start_limit(p.audio_placement(clip.id).unwrap());
        assert_eq!(start, clip.start - Time::new(823, 160_000));
        session.execute(Trim(clip.id, start, clip.end())).unwrap();
        let mut session = reopen(&session);
        let p = session.project();
        let restored = p.audio_placement(clip.id).unwrap();
        assert_eq!(restored.offset_nanos, 0);
        assert!(start.checked_add(Time::ONE).is_ok());
        assert!(p.length.checked_sub(restored.duration).is_ok());
        session
            .execute(Trim(clip.id, clip.start, clip.end()))
            .unwrap();
        assert_eq!(
            session
                .project()
                .audio_placement(clip.id)
                .unwrap()
                .offset_nanos,
            10_000_000
        );
    }
}

#[test]
fn synced_delay_tracks_bpm_while_audio_placement_keeps_its_source_time() {
    let (mut session, id, a, _) = player();
    let source = session.project().node(id).unwrap().clone();
    let echo = Node::new(NodeKind::Effect(Effect::Delay), "Echo", 0., 0.);
    let target = Target::Node(echo.id, Param::Time);
    let clip = AudioPlacement::new(id, a, Time::ZERO, Time::bars(2));
    session
        .execute(Compound(vec![
            AddNode(echo.clone()),
            SetDivision(target, Division::try_from([1, 4]).unwrap()),
            Connect(Connection::new(&source, Port::Out, &echo, 0)),
            Connect(Connection::new(
                &echo,
                Port::Out,
                session.project().master(),
                0,
            )),
            AddAudioPlacement(clip.clone()),
            Trim(clip.id, Time::new(1, 4), clip.end()),
        ]))
        .unwrap();

    let document = serde_json::to_value(session.project()).unwrap();
    let mut reopened = Session::new(serde_json::from_value(document).unwrap()).unwrap();
    let check = |project: &Project, delay_ms, start_limit| {
        assert_eq!(project.value(target, Time::ZERO), Some(delay_ms));
        let take = project.audio_placement(clip.id).unwrap();
        assert_eq!(take.offset_nanos, 500_000_000);
        assert_eq!(project.audio_start_limit(take), start_limit);
    };
    check(reopened.project(), 500., Time::ZERO);
    reopened.execute(SetTempo(60.)).unwrap();
    check(reopened.project(), 1_000., Time::new(1, 8));
    assert!(reopened.undo());
    check(reopened.project(), 500., Time::ZERO);
}

#[test]
fn audio_loop_is_local_to_the_node_and_the_selected_binding() {
    let (s, id, a, _) = player();
    let mut raw = serde_json::to_value(s.project()).unwrap();
    let node = raw["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .position(|n| n["id"] == json!(id))
        .unwrap();
    assert!(raw["nodes"][node].get("audioLoops").is_none());
    raw["nodes"][node]["audioLoops"] =
        json!({a.to_string():{"enabled":true,"start":23,"end":431,"smooth":false}});
    let project: Project = serde_json::from_value(raw.clone()).unwrap();
    project.validate().unwrap();
    assert_eq!(serde_json::to_value(project).unwrap(), raw);
    for (take, start, end) in [(Id::new(), 0, 1), (a, 0, 0), (a, 88, 7)] {
        raw["nodes"][node]["audioLoops"] =
            json!({take.to_string():{"enabled":true,"start":start,"end":end,"smooth":false}});
        let invalid: Project = serde_json::from_value(raw.clone()).unwrap();
        assert!(invalid.validate().is_err());
    }
}

#[test]
fn audio_warp_belongs_to_one_take_and_maps_trims_in_source_seconds() {
    let (mut session, id, a, b) = player();
    let clip = AudioPlacement::new(id, a, Time::ZERO, Time::bars(2));
    session
        .execute(Compound(vec![
            SetTempo(100.),
            AddAudioPlacement(clip.clone()),
            AddAudioPlacement(AudioPlacement::new(id, b, Time::bars(2), Time::ONE)),
        ]))
        .unwrap();
    let mut raw = serde_json::to_value(session.project()).unwrap();
    let index = session
        .project()
        .nodes
        .iter()
        .position(|node| node.id == id)
        .unwrap();
    assert!(raw["nodes"][index].get("audioWarps").is_none());
    let setting = |take: Id, bpm: f64| {
        json!({ take.to_string(): {
            "enabled": true, "sourceBpm": bpm, "firstBeat": 480
        }})
    };
    raw["nodes"][index]["audioWarps"] = setting(a, 120.);
    let project: Project = serde_json::from_value(raw.clone()).unwrap();
    let mut s = Session::new(project).unwrap();
    let other = s.project().audio_placements[1].id;
    let original = s.snapshot();
    s.execute(Compound(vec![
        Trim(clip.id, Time::new(1, 4), Time::bars(2)),
        Trim(other, Time::new(9, 4), Time::bars(3)),
    ]))
    .unwrap();
    assert_eq!(s.project().audio_placements[0].offset_nanos, 500_000_000);
    assert_eq!(s.project().audio_placements[1].offset_nanos, 600_000_000);
    assert!(s.undo());
    assert_eq!(s.snapshot(), original);
    assert!(s.redo());
    s.execute(SetTempo(150.)).unwrap();
    s.execute(Trim(clip.id, Time::new(1, 2), Time::bars(2)))
        .unwrap();
    let slice = &s.project().audio_placements[0];
    assert_eq!(slice.offset_nanos, 1_000_000_000);
    assert_eq!(s.project().audio_start_limit(slice), Time::ZERO);
    assert_eq!(serde_json::to_value(&*original).unwrap(), raw);
    for invalid in [setting(a, 0.), setting(a, 241.), setting(Id::new(), 120.)] {
        raw["nodes"][index]["audioWarps"] = invalid;
        let wrong: Project = serde_json::from_value(raw.clone()).unwrap();
        assert!(wrong.validate().is_err());
    }
}

#[test]
fn audio_warp_edits_restore_exact_trims_and_drop_only_the_removed_binding() {
    let (mut s, id, a, b) = player();
    let warp = AudioWarp {
        enabled: true,
        source_bpm: 123.45,
        first_beat: 12,
    };
    let clip = AudioPlacement::new(id, a, Time::ONE, Time::bars(2));
    s.execute(Compound(vec![
        SetAudioWarp(id, a, warp),
        SetAudioWarp(id, b, warp),
        AddAudioPlacement(clip.clone()),
        Trim(clip.id, Time::new(5, 4), Time::bars(3)),
        SetTempo(100.),
    ]))
    .unwrap();
    let before = s.snapshot();
    let trimmed = &before.audio_placements[0];
    assert_eq!(trimmed.trim_delta, Some(Time::new(1, 4)));
    assert_eq!(before.audio_start_limit(trimmed), Time::ONE);
    s.execute(SetAudioWarp(
        id,
        a,
        AudioWarp {
            enabled: false,
            ..warp
        },
    ))
    .unwrap();
    let now = &s.project().audio_placements[0];
    assert_eq!(now.offset_nanos, trimmed.offset_nanos);
    assert_eq!(now.trim_delta, None);
    assert!(s.undo());
    assert_eq!(s.snapshot(), before);
    s.execute(SetRecordings(id, vec![a], vec![])).unwrap();
    assert_eq!(s.project().node(id).unwrap().active_warp(a), Some(warp));
    assert_eq!(s.project().node(id).unwrap().active_warp(b), None);
    assert!(s.undo());
    assert_eq!(s.snapshot(), before);
    assert!(
        s.execute(SetAudioWarp(
            id,
            a,
            AudioWarp {
                source_bpm: f64::NAN,
                ..warp
            }
        ))
        .is_err()
    );
    assert_eq!(s.snapshot(), before);
}
