use diva_domain::{Command::*, *};

fn recording() -> Asset {
    let id = Id::new();
    Asset {
        id,
        kind: AssetKind::Recording,
        path: format!("Assets/{id}/take.wav"),
        bytes: 48,
        checksum: "a".repeat(64),
        patches: vec![],
    }
}

fn pair() -> (Session, Id, Id) {
    let mut project = Project::new("Takes");
    let a = Node::new(NodeKind::Instrument, "Left", 0., 0.);
    let b = Node::new(NodeKind::Instrument, "Right", 0., 0.);
    let ids = (a.id, b.id);
    project.nodes.extend([a, b]);
    (Session::new(project).unwrap(), ids.0, ids.1)
}

#[test]
fn shared_recordings_have_independent_controls_and_live_until_the_last_consumer_leaves() {
    let (mut session, a, b) = pair();
    let take = recording();
    let second = recording();
    let original = session.snapshot();
    session
        .execute(Compound(vec![
            SetRecordings(
                a,
                vec![take.id, second.id],
                vec![take.clone(), second.clone()],
            ),
            SetRecordings(b, vec![take.id], vec![]),
            SetValue(Target::Node(a, Param::Attack), 10.),
        ]))
        .unwrap();
    let shared = session.snapshot();
    assert_eq!(shared.assets.len(), 2);
    assert_eq!(shared.node(a).unwrap().recordings, [take.id, second.id]);
    assert_eq!(shared.node(b).unwrap().recordings, [take.id]);
    assert_eq!(shared.node(a).unwrap().controls[&Param::Attack], 10.);
    assert_eq!(shared.node(b).unwrap().controls[&Param::Attack], 40.);
    assert!(session.undo());
    assert_eq!(session.snapshot(), original);
    assert!(session.redo());
    assert_eq!(session.snapshot(), shared);
    session.execute(DeleteNode(a)).unwrap();
    assert_eq!(session.project().assets, std::slice::from_ref(&take));
    session.execute(SetRecordings(b, vec![], vec![])).unwrap();
    assert!(session.project().assets.is_empty());
    assert!(
        session
            .execute(SetRecordings(b, vec![take.id], vec![take]))
            .is_err()
    );
    assert!(session.undo() && session.undo());
    assert_eq!(session.snapshot(), shared);
}

#[test]
fn invalid_recordings_fail_before_history_and_do_not_steal_a_patch_or_reuse_an_identity() {
    let (mut session, a, b) = pair();
    let take = recording();
    let mut stolen = take.clone();
    stolen.id = b;
    let mut invalid_kind = take.clone();
    invalid_kind.kind = AssetKind::Sample;
    let mut patch_owner = take.clone();
    patch_owner.patches.push(Id::new());
    let mut zero = take.clone();
    zero.bytes = 0;
    for command in [
        SetRecordings(a, vec![take.id], vec![]),
        SetRecordings(a, vec![take.id, take.id], vec![take.clone()]),
        SetRecordings(
            session.project().master().id,
            vec![take.id],
            vec![take.clone()],
        ),
        SetRecordings(a, vec![b], vec![stolen]),
        SetRecordings(a, vec![take.id], vec![invalid_kind]),
        SetRecordings(a, vec![take.id], vec![patch_owner]),
        SetRecordings(a, vec![take.id], vec![zero]),
        SetRecordings(a, vec![], vec![take.clone()]),
    ] {
        assert!(session.execute(command).is_err());
        assert!(!session.can_undo());
    }
    session
        .execute(SetRecordings(a, vec![take.id], vec![take.clone()]))
        .unwrap();
    let before = session.snapshot();
    let mut changed = take.clone();
    changed.checksum = "b".repeat(64);
    assert!(
        session
            .execute(SetRecordings(b, vec![take.id], vec![changed]))
            .is_err()
    );
    assert_eq!(session.snapshot(), before);
    let mut orphan = (*before).clone();
    orphan.nodes[1].recordings.clear();
    assert!(orphan.validate().is_err());
    let mut midi = (*before).clone();
    midi.nodes[1] = Node::new(NodeKind::Oscillator, "MIDI", 0., 0.);
    midi.nodes[1].recordings = vec![take.id];
    assert!(midi.validate().is_err());
}

#[test]
fn replacing_a_recording_source_with_an_sfz_patch_is_one_undoable_change() {
    let (mut session, a, _) = pair();
    let take = recording();
    session
        .execute(SetRecordings(a, vec![take.id], vec![take.clone()]))
        .unwrap();
    let recorded = session.snapshot();
    let patch = Patch {
        id: Id::new(),
        definition: Id::new(),
        bank: "Piano".into(),
        version: "1".into(),
    };
    let definition = Asset {
        id: patch.definition,
        kind: AssetKind::Definition,
        path: "Assets/kit/patch.sfz".into(),
        bytes: 42,
        checksum: "b".repeat(64),
        patches: vec![patch.id],
    };
    assert!(
        session
            .execute(SetPatch(
                a,
                patch.clone(),
                vec![definition.clone(), recording()]
            ))
            .is_err()
    );
    session
        .execute(SetPatch(a, patch.clone(), vec![definition.clone()]))
        .unwrap();
    assert_eq!(session.project().assets, [definition]);
    let node = session.project().node(a).unwrap();
    assert_eq!(node.patch.as_ref(), Some(&patch));
    assert!(node.recordings.is_empty());
    assert!(session.undo());
    assert_eq!(session.snapshot(), recorded);
}
