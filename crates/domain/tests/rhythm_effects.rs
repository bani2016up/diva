use diva_domain::*;

#[test]
fn legacy_splitter_keeps_its_selector_and_gets_two_synced_rhythms() {
    let split = Node::new(NodeKind::Splitter, "Existing Splitter", 0., 0.);
    let id = split.id;
    let mut previous = serde_json::to_value(split).unwrap();
    previous["controls"]["effect"] = 17.into();
    for effect in [Effect::Tremolo, Effect::AutoPan] {
        let keys = effect.rhythm_parameters().unwrap();
        for param in keys.all() {
            let name = serde_json::to_value(param).unwrap();
            let name = name.as_str().unwrap();
            previous["controls"].as_object_mut().unwrap().remove(name);
            previous["sync"].as_object_mut().unwrap().remove(name);
        }
    }
    let mut session = Session::new(Project::new("Previous project")).unwrap();
    session
        .execute(Command::AddNode(serde_json::from_value(previous).unwrap()))
        .unwrap();
    let selector = Target::Node(id, Param::Effect);
    assert_eq!(session.project().value(selector, Time::ZERO), Some(17.));
    assert_eq!(Effect::from_selector(17), Some(Effect::MultibandDynamics));
    assert_eq!(Effect::Tremolo.selector(), Some(27));
    assert_eq!(Effect::AutoPan.selector(), Some(28));
    for effect in [Effect::Tremolo, Effect::AutoPan] {
        let keys = effect.rhythm_parameters().unwrap();
        let rate = Target::Node(id, keys.rate);
        let reference = keys.rate.timing().unwrap();
        assert_eq!(reference.default.parts(), (1, 4));
        assert_eq!(
            session.project().base_division(rate),
            Some(reference.default)
        );
        for bpm in [40., 240.] {
            for &division in Division::ALL {
                let frequency = reference.unit.resolve(Some(division), 0., bpm);
                assert!(
                    keys.rate.spec().accepts(frequency),
                    "{bpm} BPM at {division:?}"
                );
            }
        }
        for key in [keys.depth, keys.rate, keys.phase, keys.smoothness] {
            assert!(
                session
                    .project()
                    .modulation_targets(id)
                    .any(|t| t == Target::Node(id, key))
            );
        }
        for key in [keys.waveform, keys.restart] {
            assert!(
                !session
                    .project()
                    .modulation_targets(id)
                    .any(|t| t == Target::Node(id, key))
            );
        }
        session
            .execute(Command::SetValue(
                selector,
                effect.selector().unwrap() as f64,
            ))
            .unwrap();
        assert_eq!(
            Effect::from_value(session.project().value(selector, Time::ZERO).unwrap()),
            Some(effect)
        );
    }
    let tremolo = Effect::Tremolo.rhythm_parameters().unwrap();
    let auto_pan = Effect::AutoPan.rhythm_parameters().unwrap();
    assert!(
        tremolo
            .all()
            .iter()
            .all(|key| !auto_pan.all().contains(key))
    );
}

#[test]
fn copying_a_rhythm_preserves_the_shape_sync_curve_override_and_undo() {
    use Command::*;
    let split = Node::new(NodeKind::Splitter, "Shared rhythm", 0., 0.);
    let id = split.id;
    let tremolo = Effect::Tremolo.rhythm_parameters().unwrap();
    let pan = Effect::AutoPan.rhythm_parameters().unwrap();
    let target = |key| Target::Node(id, key);
    let source = target(tremolo.rate);
    let destination = target(pan.rate);
    let mut session = Session::new(Project::new("Copy rhythm")).unwrap();
    session
        .execute(Compound(vec![
            AddNode(split),
            SetValue(target(tremolo.waveform), 3.),
            SetValue(target(tremolo.depth), 63.),
            AddCurve(source),
            SetPoint(source, Time::ONE, 1. / 8.),
            SetValue(source, 2.8),
            SetValue(destination, 4.),
            AddCurve(destination),
            SetPoint(destination, Time::ONE, 9.),
        ]))
        .unwrap();
    let before = session.snapshot();
    session.execute(CopyRhythm(id, Effect::Tremolo)).unwrap();
    let copied = session.project();
    let source_curve = copied.curve(source).unwrap();
    let destination_curve = copied.curve(destination).unwrap();
    assert_ne!(source_curve.id, destination_curve.id);
    assert_eq!(source_curve.synced, destination_curve.synced);
    assert_eq!(
        source_curve.override_synced,
        destination_curve.override_synced
    );
    assert_eq!(
        source_curve.override_value,
        destination_curve.override_value
    );
    assert_eq!(
        copied.base_division(source),
        copied.base_division(destination)
    );
    assert_eq!(
        copied.value(source, Time::ONE),
        copied.value(destination, Time::ONE)
    );
    for (a, b) in source_curve.points.iter().zip(&destination_curve.points) {
        assert_ne!(a.id, b.id);
        assert_eq!(a.time, b.time);
        assert_eq!(a.value, b.value);
    }
    assert_eq!(copied.value(target(pan.waveform), Time::ZERO), Some(3.));
    assert_eq!(copied.value(target(pan.depth), Time::ZERO), Some(63.));
    let after = session.snapshot();
    assert!(session.undo());
    assert_eq!(session.project(), before.as_ref());
    assert!(session.redo());
    assert_eq!(session.project(), after.as_ref());
}
