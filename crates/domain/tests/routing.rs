use diva_domain::{Command::*, *};

struct Phrase {
    session: Session,
    osc: Id,
    keys: Id,
    cable: Id,
    group: Id,
}

fn phrase() -> Phrase {
    let mut session = Session::new(Project::new("Song")).unwrap();
    let osc = Node::new(NodeKind::Oscillator, "Chords", 0., 0.);
    let keys = Node::new(NodeKind::Instrument, "Keys", 600., 100.);
    let midi = Connection::new(&osc, Port::Out, &keys, 0);
    let audio = Connection::new(&keys, Port::Out, session.project().master(), 0);
    let group = Group::new("Pair", 1, vec![osc.id, keys.id]);
    let pattern = Pattern::new("MIDI 1", Time::ONE);
    let placement = Placement::new(osc.id, &pattern, Time::ZERO);
    session
        .execute(Compound(vec![
            AddNode(osc.clone()),
            AddNode(keys.clone()),
            Connect(midi),
            Connect(audio.clone()),
            AddGroup(group.clone()),
            AddPattern(pattern),
            AddPlacement(placement),
            AddCurve(Target::Node(osc.id, Param::VelocityScale)),
            AddCurve(Target::Node(keys.id, Param::Volume)),
            AddCurve(Target::Connection(audio.id, Param::Send)),
        ]))
        .unwrap();
    Phrase {
        session,
        osc: osc.id,
        keys: keys.id,
        cable: audio.id,
        group: group.id,
    }
}

#[test]
fn disconnect_and_delete_cascade_owned_data_in_one_reversible_edit() {
    let Phrase {
        mut session,
        osc,
        cable,
        keys,
        ..
    } = phrase();
    let before = session.snapshot();
    session.execute(Disconnect(cable)).unwrap();
    assert_eq!(session.project().connections.len(), 1);
    assert_eq!(session.project().curves.len(), 2);
    assert!(
        session
            .project()
            .curve(Target::Connection(cable, Param::Send))
            .is_none()
    );
    session.undo();
    assert_eq!(session.snapshot(), before);
    session.execute(DeleteNode(keys)).unwrap();
    assert!(session.project().connections.is_empty());
    assert!(session.project().groups.is_empty());
    assert_eq!(session.project().curves.len(), 1);
    assert_eq!(session.project().placements.len(), 1);
    session.undo();
    assert_eq!(session.snapshot(), before);
    session.execute(DeleteNode(osc)).unwrap();
    assert!(session.project().placements.is_empty());
    assert_eq!(session.project().patterns, before.patterns);
    assert_eq!(session.project().connections.len(), 1);
    session.undo();
    assert_eq!(session.snapshot(), before);
}

#[test]
fn visual_edits_preserve_routing_musical_references_and_group_boundaries() {
    let Phrase {
        mut session,
        osc,
        cable,
        keys,
        group,
    } = phrase();
    let before = session.snapshot();
    session
        .execute(Compound(vec![
            MoveNode(keys, 620., 110.),
            RenameNode(osc, "Intro".into()),
            SetColor(keys, 8),
            RenameGroup(group, "Layer".into()),
            SetGroupColor(group, 31),
            ResizeGroup(group, 10., 20.),
            MoveGroup(group, -40., -20.),
            SetDisplay(cable, Some(SignalDisplay::Peak)),
        ]))
        .unwrap();
    let after = session.snapshot();
    assert_eq!(after.node(osc).unwrap().name, "Intro");
    assert_eq!(after.node(osc).unwrap().x, -40.);
    assert_eq!(
        (after.node(keys).unwrap().x, after.node(keys).unwrap().y),
        (580., 90.)
    );
    assert_eq!(after.branch_color(osc), Some(8));
    let frame = after.group(group).unwrap();
    assert_eq!(frame.name, "Layer");
    assert_eq!((frame.right, frame.bottom, frame.color), (10., 20., 31));
    let connection = after.connection(cable).unwrap();
    assert_eq!(connection.display, Some(SignalDisplay::Peak));
    assert_eq!(connection.from, before.connection(cable).unwrap().from);
    assert_eq!(after.placements, before.placements);
    assert_eq!(after.curves, before.curves);
    session.execute(Ungroup(group)).unwrap();
    assert_eq!(session.project().nodes, after.nodes);
    assert_eq!(session.project().connections, after.connections);
    assert!(session.project().groups.is_empty());
    session.undo();
    assert_eq!(session.snapshot(), after);
    session.undo();
    assert_eq!(session.snapshot(), before);
    session.redo();
    assert_eq!(session.snapshot(), after);
}

#[test]
fn instrument_colors_are_creation_ordinals_and_wrap_after_the_deep_tone_row() {
    let mut s = Session::new(Project::new("Song")).unwrap();
    for ordinal in 0..34 {
        let keys = Node::new(NodeKind::Instrument, "Keys", 0., 0.);
        s.execute(AddNode(keys.clone())).unwrap();
        assert_eq!(s.project().node(keys.id).unwrap().color, ordinal % 32);
        s.execute(DeleteNode(keys.id)).unwrap();
    }
}

fn bank(name: &str) -> (Patch, Asset) {
    let patch = Patch {
        id: Id::new(),
        bank: name.into(),
        version: "1".into(),
        definition: Id::new(),
    };
    let definition = Asset {
        id: patch.definition,
        kind: AssetKind::Definition,
        path: format!("Assets/{name}/patch.sfz"),
        bytes: 42,
        checksum: "0".repeat(64),
        patches: vec![patch.id],
    };
    (patch, definition)
}

#[test]
fn replacement_preserves_bindings_and_retains_shared_files_until_the_last_user_leaves() {
    let Phrase {
        mut session,
        keys,
        osc,
        ..
    } = phrase();
    let (a, asset_a) = bank("A");
    let (b, asset_b) = bank("B");
    let layer = Node::new(NodeKind::Instrument, "Layer", 0., 0.);
    session
        .execute(Compound(vec![
            SetPatch(keys, a.clone(), vec![asset_a.clone()]),
            AddNode(layer.clone()),
            SetPatch(layer.id, a.clone(), vec![asset_a.clone()]),
        ]))
        .unwrap();
    let original = session.snapshot();
    assert_eq!(original.assets.len(), 1);
    assert!(session.execute(SetPatch(keys, b.clone(), vec![])).is_err());
    assert!(
        session
            .execute(SetPatch(osc, b.clone(), vec![asset_b.clone()]))
            .is_err()
    );
    assert_eq!(session.snapshot(), original);
    session
        .execute(SetPatch(keys, b, vec![asset_b.clone()]))
        .unwrap();
    assert_eq!(session.project().assets.len(), 2);
    assert_eq!(session.project().connections, original.connections);
    assert_eq!(session.project().curves, original.curves);
    session.execute(DeleteNode(layer.id)).unwrap();
    assert_eq!(session.project().assets, [asset_b]);
    session.undo();
    session.undo();
    assert_eq!(session.snapshot(), original);
}

#[test]
fn newly_imported_patch_cannot_impersonate_an_active_definition_or_a_removed_node() {
    let Phrase {
        mut session,
        keys,
        osc,
        ..
    } = phrase();
    let (a, asset_a) = bank("A");
    session
        .execute(SetPatch(keys, a.clone(), vec![asset_a]))
        .unwrap();
    let original = session.snapshot();
    let mut renamed = a.clone();
    renamed.bank = "B".into();
    assert!(session.execute(SetPatch(keys, renamed, vec![])).is_err());
    let (mut b, mut asset_b) = bank("B");
    b.id = osc;
    asset_b.patches = vec![osc];
    assert!(
        session
            .execute(Compound(vec![
                DeleteNode(osc),
                SetPatch(keys, b, vec![asset_b])
            ]))
            .is_err()
    );
    assert_eq!(session.snapshot(), original);
}
