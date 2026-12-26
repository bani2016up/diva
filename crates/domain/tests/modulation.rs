#![cfg(feature = "registry-fixtures")]

use diva_domain::*;

fn source(audio: bool) -> Node {
    Node::new(
        NodeKind::ModulationFixture {
            audio,
            bipolar: !audio,
        },
        "Control",
        0.,
        0.,
    )
}

#[test]
fn modulation_routes_are_typed_and_transactional_even_on_disconnected_branches() {
    let mut p = Project::new("Patch");
    let a = source(false);
    let b = source(true);
    let fx = Node::new(NodeKind::Effect(Effect::Eq), "Filter", 0., 0.);
    let cutoff = Target::Node(fx.id, Param::LowCut);
    let shelf = Target::Node(fx.id, Param::HighShelf);
    let route = Connection::modulation(&a, &fx, cutoff, -0.5);
    assert_eq!(a.output(Port::Out), Some(Signal::Modulation));
    assert_eq!(route.target, Some(cutoff));
    assert_eq!(route.controls[&Param::Depth], -0.5);
    p.nodes.extend([a.clone(), b.clone(), fx.clone()]);
    p.connections.extend([
        route,
        Connection::modulation(&a, &fx, shelf, 0.1),
        Connection::modulation(&b, &fx, cutoff, 0.3),
    ]);
    let mut session = Session::new(p.clone()).unwrap();
    let mut malformed = Connection::modulation(&b, &fx, shelf, 1.);
    malformed.input = 1;
    for invalid in [
        malformed,
        Connection::modulation(&a, &fx, cutoff, 0.),
        Connection::modulation(&b, &fx, Target::Node(fx.id, Param::Bypass), 0.1),
        Connection::modulation(&b, &fx, Target::Node(fx.id, Param::Volume), 0.1),
        Connection::modulation(&b, &fx, Target::Node(p.master().id, Param::Volume), 1.),
        Connection::modulation(&b, &fx, shelf, -1.01),
        Connection::modulation(&b, &fx, shelf, f64::NAN),
        Connection::modulation(
            &fx,
            p.master(),
            Target::Node(p.master().id, Param::Volume),
            1.,
        ),
        Connection::new(&a, Port::Out, &fx, 0),
    ] {
        assert!(session.execute(Command::Connect(invalid)).is_err());
        assert_eq!(session.project(), &p);
    }
    let feedback = Connection::new(&fx, Port::Out, &b, 0);
    let error = session.execute(Command::Connect(feedback)).unwrap_err();
    assert!(error.to_string().contains("cycle"));
    assert_eq!(session.project(), &p);
    assert!(!session.can_undo());
}

#[test]
fn deletion_prunes_only_orphaned_routes_and_preserves_depth_and_target_automation_on_undo() {
    let mut p = Project::new("Destinations");
    let mut eq = Node::new(NodeKind::Effect(Effect::Eq), "EQ", 0., 0.);
    eq.bands.extend([EqBand::default(), EqBand::default()]);
    let src = source(false);
    let output = Connection::new(&eq, Port::Out, p.master(), 0);
    let band = eq.bands[0].id;
    let gain = Target::Band(eq.id, band, Param::Gain);
    let send = Target::Connection(output.id, Param::Send);
    let a = Connection::modulation(&src, &eq, gain, 0.125);
    let b = Connection::modulation(&src, p.master(), send, -0.25);
    let depth = Target::Connection(a.id, Param::Depth);
    let first = a.id;
    let second = b.id;
    p.nodes.extend([eq.clone(), src.clone()]);
    p.connections.extend([a, b, output.clone()]);
    let mut session = Session::new(p).unwrap();
    session
        .execute(Command::Compound(vec![
            Command::AddCurve(gain),
            Command::SetPoint(gain, Time::ONE, 2.),
            Command::AddCurve(depth),
            Command::SetPoint(depth, Time::ONE, -1.),
            Command::AddCurve(send),
            Command::MoveBand(eq.id, band, 1),
        ]))
        .unwrap();
    let saved = session.snapshot();
    let loaded: Project =
        serde_json::from_slice(&serde_json::to_vec(saved.as_ref()).unwrap()).unwrap();
    loaded.validate().unwrap();
    assert_eq!(loaded, *saved);
    assert_eq!(loaded.connection(first).unwrap().target, Some(gain));

    session.execute(Command::SetValue(depth, 1.)).unwrap();
    assert_eq!(session.project().value(depth, Time::ONE), Some(1.));
    assert!(session.undo());
    assert_eq!(session.project().value(depth, Time::ONE), Some(-1.));
    session.execute(Command::DeleteBand(eq.id, band)).unwrap();
    assert!(session.project().connection(first).is_none());
    assert!(session.project().curve(depth).is_none());
    assert!(session.project().connection(second).is_some());
    assert!(session.undo());
    assert_eq!(session.project(), &*saved);
    session.execute(Command::Disconnect(output.id)).unwrap();
    assert!(session.project().connection(second).is_none());
    assert!(session.project().connection(first).is_some());
    assert!(session.undo());
    session.execute(Command::DeleteNode(src.id)).unwrap();
    assert_eq!(session.project().connections, [output]);
    assert_eq!(session.project().curve(gain), saved.curve(gain));
    assert_eq!(session.project().curve(send), saved.curve(send));
    assert!(session.undo());
    assert_eq!(session.project(), &*saved);
    assert!(session.redo());
    assert!(session.project().connection(first).is_none());
}

#[test]
fn legacy_audio_and_midi_cables_keep_their_serialized_shape() {
    let mut p = Project::new("Legacy");
    let a = Node::new(NodeKind::Oscillator, "Notes", 0., 0.);
    let b = Node::new(NodeKind::Instrument, "Instrument", 0., 0.);
    p.connections.extend([
        Connection::new(&a, Port::Out, &b, 0),
        Connection::new(&b, Port::Out, p.master(), 0),
    ]);
    p.nodes.extend([a, b]);
    let json = serde_json::to_value(&p).unwrap();
    for connection in json["connections"].as_array().unwrap() {
        assert!(connection.get("target").is_none());
    }
    let loaded: Project = serde_json::from_value(json).unwrap();
    loaded.validate().unwrap();
    assert_eq!(loaded, p);
}

#[test]
fn modulation_does_not_change_a_splitters_signal_type() {
    let mut p = Project::new("Splitters");
    let source = source(false);
    let audio = Node::new(NodeKind::Splitter, "Audio Splitter", 0., 0.);
    let mut midi = Node::new(NodeKind::Splitter, "MIDI Splitter", 0., 0.);
    midi.midi_split.enabled = true;
    p.nodes
        .extend([source.clone(), audio.clone(), midi.clone()]);
    assert!(p.modulation_targets(midi.id).next().is_none());

    let mut session = Session::new(p.clone()).unwrap();
    let target = Target::Node(midi.id, Param::LowCut);
    assert!(
        session
            .execute(Command::Connect(Connection::modulation(
                &source, &midi, target, 0.5
            )))
            .is_err()
    );
    assert_eq!(session.project(), &p);

    let target = Target::Node(audio.id, Param::LowCut);
    session
        .execute(Command::Connect(Connection::modulation(
            &source, &audio, target, 0.5,
        )))
        .unwrap();
    assert!(!session.project().node(audio.id).unwrap().midi_split.enabled);
    assert!(session.project().node(midi.id).unwrap().midi_split.enabled);
}

#[test]
fn modulation_accepts_sampler_mix_controls_but_leaves_layer_settings_at_note_time() {
    let mut p = Project::new("Sampler modulation");
    let source = source(false);
    let mut sampler = Node::sampler("Sampler", 0., 0.);
    let recording = Id::new();
    let layer = SampleLayer::new(recording, 100);
    let gain = Target::Layer(sampler.id, layer.id, Param::LayerGain);
    let mix = Target::Node(sampler.id, Param::Volume);
    sampler.sampler.as_mut().unwrap().layers.push(layer);
    p.nodes.extend([source.clone(), sampler.clone()]);
    p.assets.push(Asset {
        id: recording,
        kind: AssetKind::Recording,
        path: format!("Assets/{recording}/take.wav"),
        bytes: 2048,
        checksum: "a".repeat(64),
        patches: vec![],
    });
    let targets: Vec<_> = p.modulation_targets(sampler.id).collect();
    assert!(targets.contains(&mix));
    assert!(!targets.contains(&gain));

    let mut session = Session::new(p.clone()).unwrap();
    assert!(
        session
            .execute(Command::Connect(Connection::modulation(
                &source, &sampler, gain, 0.5
            )))
            .is_err()
    );
    assert_eq!(session.project(), &p);
    session
        .execute(Command::Connect(Connection::modulation(
            &source, &sampler, mix, 0.5,
        )))
        .unwrap();
    assert_eq!(session.project().connections[0].target, Some(mix));
}
