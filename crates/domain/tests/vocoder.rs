use diva_domain::*;

// Resolve the saved ID through the same deserializer used to reopen a project.
#[test]
fn vocoder_has_stable_routes_and_synced_automation() {
    let effect: Effect = serde_json::from_str("\"vocoder\"").unwrap();
    let param = |name| serde_json::from_value::<Param>(serde_json::json!(name)).unwrap();
    let attack = param("vocoderAttack");
    let release = param("vocoderRelease");
    let shift = param("vocoderShift");
    let mut session = Session::new(Project::new("Vocoder wiring")).unwrap();
    let carrier = Node::new(NodeKind::AudioPlayer, "Chord", 0., 0.);
    let modulator = Node::new(NodeKind::AudioPlayer, "Speech", 0., 0.);
    let vocoder = Node::new(NodeKind::Effect(effect), "Vocoder", 0., 0.);
    assert_eq!(effect.info().name, "Vocoder");
    assert_eq!(effect.selector(), None);
    assert!(!Effect::SPLITTER.contains(&effect));
    assert_eq!(vocoder.audio_input(0), Some(AudioInput::Program));
    assert_eq!(vocoder.audio_input(1), Some(AudioInput::Sidechain));
    assert_eq!(vocoder.audio_input(2), None);
    for key in [attack, release] {
        let division = vocoder.sync[&key];
        let unit = key.timing().unwrap().unit;
        let at_120 = unit.resolve(Some(division), 0., 120.);
        assert_eq!(at_120, 2. * unit.resolve(Some(division), 0., 240.));
    }
    let carrier_route = Connection::new(&carrier, Port::Out, &vocoder, 0);
    let modulator_route = Connection::new(&modulator, Port::Out, &vocoder, 1);
    let id = vocoder.id;
    for node in [carrier, modulator, vocoder] {
        session.execute(Command::AddNode(node)).unwrap();
    }
    for cable in [carrier_route, modulator_route.clone()] {
        session.execute(Command::Connect(cable)).unwrap();
    }
    let target = Target::Node(id, shift);
    session.execute(Command::AddCurve(target)).unwrap();
    session
        .execute(Command::SetPoint(target, Time::ZERO, -4.))
        .unwrap();
    session
        .execute(Command::SetPoint(target, Time::ONE, 4.))
        .unwrap();
    assert_eq!(session.project().value(target, Time::new(1, 2)), Some(0.));
    let saved = serde_json::to_vec(session.project()).unwrap();
    let reopened: Project = serde_json::from_slice(&saved).unwrap();
    reopened.validate().unwrap();
    assert_eq!(reopened, *session.project());
}
