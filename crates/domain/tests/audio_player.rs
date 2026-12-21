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
