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
