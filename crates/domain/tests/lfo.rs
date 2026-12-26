use diva_domain::{Command::*, *};

#[test]
fn lfo_defaults_to_quarter_notes_and_keeps_free_rate_across_tempo_edits() {
    let mut project = Project::new("Clock");
    project.bpm = 128.;
    let oscillator = Node::new(NodeKind::Oscillator, "Notes", 0., 0.);
    let lfo = Node::new(NodeKind::Lfo, "LFO", 0., 0.);
    let rate = Target::Node(lfo.id, Param::LfoRate);
    assert_eq!(lfo.kind.input(), None);
    assert_eq!(lfo.output(Port::Out), Some(Signal::Modulation));
    assert_eq!(oscillator.output(Port::Out), Some(Signal::Midi));
    assert!(!lfo.kind.has_placements());
    assert_eq!(lfo.modulation_range(), Some(ModulationRange::Bipolar));
    project.nodes.extend([oscillator, lfo]);
    let mut editor = Session::new(project).unwrap();
    let quarter = Division::try_from([1, 4]).unwrap();
    let half = Division::try_from([1, 2]).unwrap();
    assert_eq!(editor.project().division(rate, Time::ZERO), Some(quarter));
    assert_eq!(
        1000. / editor.project().value(rate, Time::ZERO).unwrap(),
        468.75
    );
    editor
        .execute(Compound(vec![
            AddCurve(rate),
            SetPoint(rate, Time::ONE, half.fraction()),
        ]))
        .unwrap();
    let synced = editor.snapshot();
    editor.execute(SetValue(rate, 2.)).unwrap();
    editor.execute(SetTempo(64.)).unwrap();
    assert_eq!(editor.project().division(rate, Time::ZERO), None);
    assert_eq!(editor.project().value(rate, Time::ZERO), Some(2.));
    editor.execute(ResumeAutomation(Some(rate))).unwrap();
    assert_eq!(
        1000. / editor.project().value(rate, Time::ONE).unwrap(),
        1875.
    );
    for _ in 0..3 {
        assert!(editor.undo());
    }
    assert_eq!(editor.snapshot(), synced);
    assert!(editor.redo());
    assert_eq!(editor.project().value(rate, Time::ZERO), Some(2.));
}

#[test]
fn lfo_controls_and_opposing_depths_persist_and_disconnect_undo_restores_the_route() {
    let mut project = Project::new("Patch");
    let lfo = Node::new(NodeKind::Lfo, "LFO", 0., 0.);
    let filter = Node::new(NodeKind::Effect(Effect::Eq), "Filter", 0., 0.);
    let player = Node::new(NodeKind::AudioPlayer, "Voice", 0., 0.);
    let shape = Target::Node(lfo.id, Param::LfoShape);
    let phase = Target::Node(lfo.id, Param::LfoPhase);
    let polarity = Target::Node(lfo.id, Param::LfoPolarity);
    let low_cut = Target::Node(filter.id, Param::LowCut);
    let pan = Target::Node(player.id, Param::Pan);
    let a = Connection::modulation(&lfo, &filter, low_cut, 0.5);
    let b = Connection::modulation(&lfo, &player, pan, -0.5);
    let depth = Target::Connection(b.id, Param::Depth);
    let lfo_id = lfo.id;
    project.nodes.extend([lfo, filter, player]);
    let mut editor = Session::new(project).unwrap();
    editor
        .execute(Compound(vec![
            Connect(a.clone()),
            Connect(b.clone()),
            SetValue(shape, 4.),
            SetValue(polarity, 1.),
            AddCurve(phase),
            SetPoint(phase, Time::ONE, 90.),
            AddCurve(pan),
            SetPoint(pan, Time::ONE, 50.),
            AddCurve(depth),
            SetPoint(depth, Time::ONE, -0.25),
        ]))
        .unwrap();
    let saved = editor.snapshot();
    let reopened: Project =
        serde_json::from_slice(&serde_json::to_vec(saved.as_ref()).unwrap()).unwrap();
    assert_eq!(&reopened, saved.as_ref());
    assert_eq!(
        reopened.node(lfo_id).unwrap().modulation_range(),
        Some(ModulationRange::Unipolar)
    );
    assert_eq!(reopened.value(shape, Time::ZERO), Some(4.));
    assert_eq!(reopened.value(phase, Time::new(1, 2)), Some(45.));
    assert_eq!(reopened.value(depth, Time::ONE), Some(-0.25));
    editor.execute(Disconnect(b.id)).unwrap();
    assert!(editor.project().curve(depth).is_none());
    assert!(editor.project().connection(a.id).is_some());
    assert_eq!(editor.project().curve(pan), saved.curve(pan));
    assert!(editor.undo());
    assert_eq!(editor.snapshot(), saved);
}
