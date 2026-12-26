use diva_domain::{
    Command, Id, Node, NodeKind, Project, Requirement, Session, Target, Time, VstBus,
    VstInstrument, VstParameter,
};

fn instance(session: &mut Session) -> Id {
    let node = Node::new(NodeKind::Instrument, "Fixture", 0., 0.);
    let id = node.id;
    session
        .execute(Command::Compound(vec![
            Command::AddNode(node),
            Command::BindVstInstrument(
                id,
                VstInstrument {
                    outputs: vec![VstBus {
                        id: Id::new(),
                        index: 0,
                        name: "Stereo".into(),
                        channels: 2,
                        arrangement: 3,
                    }],
                },
                Box::new(Requirement {
                    kind: "VST3".into(),
                    product_id: "11223344556677889900112233445566".into(),
                    name: "Fixture".into(),
                    vendor: "Diva".into(),
                    version: "1".into(),
                    nodes: vec![id],
                    state: Some("portable opaque state".into()),
                }),
            ),
            Command::ConfigureVstParameters(
                id,
                [
                    (31, parameter("Gain", "dB", 0, true, 0.6)),
                    (7, parameter("Mode", "", 4, true, 0.5)),
                    (101, parameter("Preset", "", 3, false, 0.0)),
                ]
                .into(),
            ),
        ]))
        .unwrap();
    id
}

fn parameter(name: &str, units: &str, steps: u32, automatable: bool, value: f64) -> VstParameter {
    VstParameter {
        name: name.into(),
        units: units.into(),
        steps,
        automatable,
        default: value,
        value,
    }
}

#[test]
fn parameter_automation_uses_instance_and_plugin_parameter_identity() {
    let mut session = Session::new(Project::new("Stable VST3 automation")).unwrap();
    let first = instance(&mut session);
    let second = instance(&mut session);
    let gain = Target::Vst3(first, 31);
    let neighbor = Target::Vst3(second, 31);
    session.execute(Command::AddCurve(gain)).unwrap();
    session
        .execute(Command::SetPoint(gain, Time::ONE, 1.))
        .unwrap();
    assert_eq!(session.project().value(gain, Time::ONE), Some(1.));
    assert_eq!(session.project().value(neighbor, Time::ONE), Some(0.6));
    let before = session.snapshot();
    session.execute(Command::SetValue(gain, 0.25)).unwrap();
    assert_eq!(session.project().value(gain, Time::ONE), Some(0.25));
    assert_eq!(session.project().curve(gain).unwrap().points[1].value, 1.);
    assert!(session.undo());
    assert_eq!(session.snapshot(), before);
    assert!(session.redo());
    session
        .execute(Command::ResumeAutomation(Some(gain)))
        .unwrap();
    assert_eq!(session.snapshot(), before);

    // Updating or losing an inventory entry preserves existing bindings.
    session
        .execute(Command::ConfigureVstParameters(
            first,
            [
                (17, parameter("Gain", "dB", 0, true, 0.9)),
                (7, parameter("Mode", "", 4, true, 0.75)),
            ]
            .into(),
        ))
        .unwrap();
    let project = session.project();
    assert_eq!(project.value(gain, Time::ONE), Some(1.));
    assert_eq!(project.value(Target::Vst3(first, 17), Time::ONE), Some(0.9));
    let saved = serde_json::to_string(project).unwrap();
    let relocated: Project = serde_json::from_str(&saved).unwrap();
    relocated.validate().unwrap();
    assert_eq!(&relocated, project);
    assert_eq!(
        relocated.vst_requirement(first).unwrap().state.as_deref(),
        Some("portable opaque state")
    );
}

#[test]
fn stepped_plugin_parameters_snap_manual_edits_and_hold_automated_steps() {
    let mut session = Session::new(Project::new("Stepped VST3 automation")).unwrap();
    let id = instance(&mut session);
    let mode = Target::Vst3(id, 7);
    session.execute(Command::SetValue(mode, 0.68)).unwrap();
    assert_eq!(session.project().base(mode), Some(0.75));
    session.execute(Command::AddCurve(mode)).unwrap();
    assert!(session.project().curve(mode).unwrap().stepped());
    session
        .execute(Command::SetPoint(mode, Time::ONE, 0.19))
        .unwrap();
    assert_eq!(session.project().value(mode, Time::new(1, 2)), Some(0.75));
    assert_eq!(session.project().value(mode, Time::ONE), Some(0.25));
    assert!(session.execute(Command::SetValue(mode, f64::NAN)).is_err());
    assert!(
        session
            .execute(Command::AddCurve(Target::Vst3(id, 6)))
            .is_err()
    );
    assert!(
        session
            .execute(Command::AddCurve(Target::Vst3(id, 101)))
            .is_err()
    );
    assert!(
        session
            .execute(Command::SetValue(Target::Vst3(id, 101), 1.))
            .is_ok()
    );
}

#[test]
fn parameter_bindings_cannot_attach_to_a_non_vst3_node() {
    let mut session = Session::new(Project::new("VST3 bindings")).unwrap();
    let master = session.project().master().id;
    let before = session.snapshot();
    assert!(
        session
            .execute(Command::ConfigureVstParameters(
                master,
                [(31, parameter("Gain", "", 0, true, 0.5))].into()
            ))
            .is_err()
    );
    assert_eq!(session.snapshot(), before);
}

#[test]
fn native_state_update_is_reversible_and_cannot_rebind_an_instance() {
    let mut session = Session::new(Project::new("VST3 preset edits")).unwrap();
    let id = instance(&mut session);
    let target = Target::Vst3(id, 31);
    session.execute(Command::AddCurve(target)).unwrap();
    let before = session.snapshot();
    let mut edited = before.vst_requirement(id).unwrap().clone();
    edited.state = Some("new processor and controller streams".into());
    let mut mismatched = edited.clone();
    mismatched.version = "different version".into();
    assert!(
        session
            .execute(Command::SetVstState(id, Box::new(mismatched)))
            .is_err()
    );
    session
        .execute(Command::SetVstState(id, Box::new(edited.clone())))
        .unwrap();
    assert_eq!(session.project().vst_requirement(id), Some(&edited));
    assert_eq!(session.project().curve(target), before.curve(target));
    assert!(session.undo());
    assert_eq!(session.snapshot(), before);
    assert!(session.redo());
    assert_eq!(session.project().vst_requirement(id), Some(&edited));
}

#[test]
fn replacing_a_vst3_keeps_only_compatible_ports_and_parameter_mappings() {
    use diva_domain::Connection;

    let mut session = Session::new(Project::new("VST3 replacement")).unwrap();
    let id = instance(&mut session);
    let node = session.project().node(id).unwrap();
    let cable = Connection::new(
        node,
        node.output_ports().next().unwrap(),
        session.project().master(),
        0,
    );
    let route = cable.id;
    let gain = Target::Vst3(id, 31);
    let mode = Target::Vst3(id, 7);
    session
        .execute(Command::Compound(vec![
            Command::Connect(cable),
            Command::AddCurve(gain),
            Command::AddCurve(mode),
            Command::SetDisabled(id, true),
        ]))
        .unwrap();
    let original = session.snapshot();
    let old = original.node(id).unwrap().vst_instrument.as_ref().unwrap();
    let mut candidate = old.clone();
    candidate.outputs[0].id = Id::new();
    candidate.outputs[0].name = "Main output".into();
    let mut requirement = original.vst_requirement(id).unwrap().clone();
    requirement.version = "2".into();
    requirement.state = Some("new opaque state".into());
    let parameters = [
        (31, parameter("Gain", "dB", 0, true, 0.1)),
        (7, parameter("Mode", "", 2, true, 0.)),
    ];
    let replacement = |requirement| {
        Command::ReplaceVst(
            Box::new(Command::BindVstInstrument(
                id,
                candidate.clone(),
                Box::new(requirement),
            )),
            parameters.clone().into(),
        )
    };
    let prepared = session.prepare(replacement(requirement.clone())).unwrap();
    let mapped = prepared.project();
    let output = &mapped
        .node(id)
        .unwrap()
        .vst_instrument
        .as_ref()
        .unwrap()
        .outputs[0];
    assert_eq!(output.id, old.outputs[0].id);
    assert_eq!(output.name, "Main output");
    assert_eq!(mapped.connection(route), original.connection(route));
    assert_eq!(mapped.curve(gain), original.curve(gain));
    assert_eq!(mapped.base(gain), original.base(gain));
    assert!(mapped.curve(mode).is_none());
    assert_eq!(mapped.base(mode), Some(0.));
    assert_eq!(session.snapshot(), original);
    session.commit(prepared).unwrap();
    let after = session.snapshot();
    assert!(session.undo());
    assert_eq!(session.snapshot(), original);
    assert!(session.redo());
    assert_eq!(session.snapshot(), after);
    assert!(session.undo());

    requirement.product_id = "22334455667788990011223344556677".into();
    session.execute(replacement(requirement)).unwrap();
    assert!(session.project().curve(gain).is_none());
    assert_eq!(session.project().base(gain), Some(0.1));
    assert_eq!(
        session.project().connection(route),
        original.connection(route)
    );
}

#[cfg(feature = "registry-fixtures")]
#[test]
fn replacing_a_vst3_removes_only_modulation_of_disconnected_sends() {
    use diva_domain::{Connection, Param, Port};

    let mut session = Session::new(Project::new("Recover modulated sends")).unwrap();
    let id = instance(&mut session);
    let project = session.project();
    let instrument = project.node(id).unwrap();
    let master = project.master();
    let player = Node::new(NodeKind::AudioPlayer, "Healthy parallel source", 0., 0.);
    let source = Node::new(
        NodeKind::ModulationFixture {
            audio: false,
            bipolar: true,
        },
        "Control",
        0.,
        0.,
    );
    let old_route = Connection::new(
        instrument,
        instrument.output_ports().next().unwrap(),
        master,
        0,
    );
    let retained_route = Connection::new(&player, Port::Out, master, 0);
    let old_send = Target::Connection(old_route.id, Param::Send);
    let kept_send = Target::Connection(retained_route.id, Param::Send);
    let removed = Connection::modulation(&source, master, old_send, 0.25);
    let retained = Connection::modulation(&source, master, kept_send, -0.5);
    let old_depth = Target::Connection(removed.id, Param::Depth);
    let kept_depth = Target::Connection(retained.id, Param::Depth);
    let ids = (old_route.id, removed.id, retained_route.id, retained.id);
    session
        .execute(Command::Compound(vec![
            Command::AddNode(player),
            Command::AddNode(source),
            Command::Connect(old_route),
            Command::Connect(retained_route),
            Command::Connect(removed),
            Command::Connect(retained),
            Command::AddCurve(old_send),
            Command::AddCurve(old_depth),
            Command::SetPoint(old_depth, Time::ONE, 0.75),
            Command::AddCurve(kept_depth),
            Command::SetDisabled(id, true),
        ]))
        .unwrap();
    let before = session.snapshot();
    let mut replacement = before.vst_requirement(id).unwrap().clone();
    replacement.product_id = "22334455667788990011223344556677".into();
    let binding = Command::BindVstInstrument(
        id,
        VstInstrument {
            outputs: vec![VstBus {
                id: Id::new(),
                index: 0,
                name: "Mono".into(),
                channels: 1,
                arrangement: 1 << 19,
            }],
        },
        Box::new(replacement),
    );
    let prepared = session
        .prepare(Command::ReplaceVst(Box::new(binding), Default::default()))
        .unwrap();
    let after = prepared.project();
    for removed in [ids.0, ids.1] {
        assert!(after.connection(removed).is_none());
    }
    for retained in [ids.2, ids.3] {
        assert_eq!(after.connection(retained), before.connection(retained));
    }
    assert!(after.curve(old_send).is_none());
    assert!(after.curve(old_depth).is_none());
    assert_eq!(after.curve(kept_depth), before.curve(kept_depth));
    session.commit(prepared).unwrap();
    let replaced = session.snapshot();
    assert!(session.undo());
    assert_eq!(session.snapshot(), before);
    assert!(session.redo());
    assert_eq!(session.snapshot(), replaced);
}
