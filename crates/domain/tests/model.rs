use diva_domain::*;

#[test]
fn new_project_has_native_defaults_and_opaque_string_ids() {
    let project = Project::new("Étude");
    let encoded = serde_json::to_value(&project).unwrap();
    assert_eq!(encoded["format"], "Diva");
    assert_eq!(encoded["schemaVersion"], 1);
    assert_eq!(
        encoded["id"].as_str(),
        Some(project.id.to_string().as_str())
    );
    assert_eq!(project.name, "Étude");
    assert_eq!(project.length, Time::bars(32));
    assert_eq!(project.bpm, 124.0);
    assert_eq!(
        project.meter,
        Meter {
            beats: 4,
            denominator: 4
        }
    );
    assert_eq!(
        project.loop_range,
        LoopRange {
            enabled: false,
            start: Time::ZERO,
            end: project.length
        }
    );
    assert_eq!(
        project.scale,
        Scale {
            enabled: false,
            root: 9,
            mode: Mode::Minor
        }
    );
    assert_eq!(
        project.metronome,
        Metronome {
            enabled: false,
            rhythm: Rhythm::Auto
        }
    );
    assert_eq!(project.nodes.len(), 1);
    assert!(project.patterns.is_empty() && project.placements.is_empty());
    assert!(project.assets.is_empty() && project.requirements.is_empty());
    assert_eq!(project.master().kind, NodeKind::Master);
    assert_eq!(project.master().controls[&Param::Volume], 0.0);
    assert_ne!(project.id, Project::new("Étude").id);
    assert_eq!(serde_json::from_value::<Project>(encoded).unwrap(), project);
}

#[test]
fn all_node_kinds_offer_only_their_registered_controls_with_v1_defaults() {
    use Param::*;
    let cases: &[(NodeKind, &[(Param, f64)])] = &[
        (
            NodeKind::Oscillator,
            &[(VelocityScale, 100.), (Mute, 0.), (Solo, 0.)],
        ),
        (
            NodeKind::Arpeggiator,
            &[
                (ArpStyle, 0.),
                (ArpRate, 250.),
                (ArpGate, 100.),
                (ArpHold, 0.),
                (ArpDistance, 12.),
                (ArpUnit, 0.),
                (ArpSteps, 0.),
                (ArpFollowScale, 0.),
                (ArpRoot, 0.),
                (ArpScale, 0.),
                (ArpOffset, 0.),
                (ArpGroove, 0.),
                (ArpGrooveAmount, 100.),
                (ArpRetrigger, 0.),
                (ArpInterval, 0.),
                (ArpRepeats, 0.),
                (ArpVelocity, 0.),
                (ArpTarget, 64.),
                (ArpDecay, 1000.),
                (ArpVelocityReset, 0.),
                (Bypass, 0.),
            ],
        ),
        (
            NodeKind::Instrument,
            &[
                (Volume, 0.),
                (Pan, 0.),
                (Attack, 40.),
                (Release, 640.),
                (Mute, 0.),
                (Solo, 0.),
            ],
        ),
        (
            NodeKind::Master,
            &[
                (Volume, 0.),
                (Limiter, 0.),
                (LimiterDrive, 0.),
                (LimiterCeiling, -1.),
                (LimiterRelease, 125.),
            ],
        ),
        (
            NodeKind::Effect(diva_domain::Effect::Eq),
            &[
                (LowCut, 86.),
                (HighShelf, 3.),
                (ShelfFrequency, 5000.),
                (EqCutBypass, 0.),
                (EqShelfBypass, 0.),
                (Bypass, 0.),
            ],
        ),
        (
            NodeKind::Effect(diva_domain::Effect::Reverb),
            &[(Decay, 2.4), (ReverbMix, 38.), (Bypass, 0.)],
        ),
        (
            NodeKind::Effect(diva_domain::Effect::Delay),
            &[
                (Time, 324.),
                (Feedback, 42.),
                (DelayMix, 100.),
                (DelayStereo, 0.),
                (DelayRightTime, 324.),
                (DelayTransition, 0.),
                (DelayLowCut, 0.),
                (DelayHighCut, 0.),
                (DelayModDepth, 0.),
                (DelayModRate, 0.8),
                (Bypass, 0.),
            ],
        ),
        (
            NodeKind::Effect(diva_domain::Effect::Compressor),
            &[
                (Threshold, -18.),
                (Ratio, 3.),
                (CompressorAttack, 2.),
                (CompressorRelease, 80.),
                (CompressorKnee, 0.),
                (CompressorResponse, 0.),
                (CompressorMakeup, 0.),
                (CompressorMix, 100.),
                (SidechainHighPass, 0.),
                (CompressorLookahead, 0.),
                (Bypass, 0.),
            ],
        ),
        (
            NodeKind::Effect(diva_domain::Effect::Saturator),
            &[
                (Drive, 6.),
                (SaturatorMix, 67.),
                (SaturatorCurve, 0.),
                (SaturatorOutput, 0.),
                (SaturatorBass, 0.),
                (SaturatorTreble, 0.),
                (SaturatorBand, 0.),
                (SaturatorCrossover, 300.),
                (SaturatorLowDrive, 0.),
                (SaturatorQuality, 0.),
                (Bypass, 0.),
            ],
        ),
        (NodeKind::MidiCombiner, &[]),
        (NodeKind::Blender, &[]),
    ];
    for (kind, expected) in cases {
        let node = Node::new(*kind, "A", 0., 0.);
        assert_eq!(node.controls, expected.iter().copied().collect());
        for &(param, value) in *expected {
            let spec = param.spec();
            assert!(!spec.name.is_empty());
            assert_eq!(spec.default, value);
            assert!(spec.accepts(value) && spec.accepts(spec.min) && spec.accepts(spec.max));
            assert!(!spec.accepts(spec.min - 1.) && !spec.accepts(spec.max + 1.));
            assert!(!spec.accepts(f64::NAN));
        }
    }
    let splitter = Node::new(NodeKind::Splitter, "Split", 0., 0.);
    assert_eq!(
        splitter.controls.len(),
        2 + diva_domain::Effect::SPLITTER
            .iter()
            .map(|fx| fx.params().len())
            .sum::<usize>()
    );
    assert_eq!(splitter.controls[&LowCut], 90.);
    assert_eq!(splitter.controls[&HighShelf], 0.);
    for effect in diva_domain::Effect::SPLITTER {
        for key in effect.params() {
            assert!(splitter.controls.contains_key(key));
        }
    }
    assert_eq!(
        &Effect.spec().choices[..5],
        ["EQ", "Reverb", "Delay", "Compressor", "Saturator"]
    );
    assert!(Tap.stepped() && !Tap.spec().accepts(0.5));
    assert!(Direction.stepped() && Bypass.stepped() && Mute.stepped());
    assert_eq!(Send.spec().min, -48.);
    assert_eq!(Send.spec().max, 12.);
    assert_eq!(Volume.spec().units, "dB");
    assert_eq!(Tap.spec().choices, ["Post", "Pre"]);
    assert!(!Decay.stepped() && Decay.spec().accepts(0.2));
}

#[test]
fn only_audio_cables_offer_send_and_only_instruments_offer_tap() {
    let osc = Node::new(NodeKind::Oscillator, "Chords", 0., 0.);
    let keys = Node::new(NodeKind::Instrument, "Keys", 0., 0.);
    let eq = Node::new(NodeKind::Effect(Effect::Eq), "EQ", 0., 0.);
    let midi = Connection::new(&osc, Port::Out, &keys, 0);
    let audio = Connection::new(&keys, Port::Out, &eq, 0);
    let out = Connection::new(&eq, Port::Out, Project::new("Song").master(), 0);
    assert!(midi.controls.is_empty());
    assert_eq!(audio.controls.len(), 2);
    assert_eq!(audio.controls[&Param::Tap], 0.);
    assert_eq!(audio.controls[&Param::Send], 0.);
    assert_eq!(out.controls.len(), 1);
    assert_eq!(out.controls[&Param::Send], 0.);
    assert_eq!(out.display, None);
    assert_eq!(NodeKind::Master.output(Port::Out), None);
    assert_eq!(NodeKind::Splitter.output(Port::A), Some(Signal::Audio));
    assert_eq!(NodeKind::Splitter.output(Port::B), Some(Signal::Audio));
    assert_eq!(NodeKind::Splitter.output(Port::Out), None);
    assert_eq!(NodeKind::Instrument.input(), Some(Signal::Midi));
    assert_eq!(NodeKind::Oscillator.input(), None);
}

#[test]
fn placement_queries_keep_only_the_selected_source_and_measure_the_span_across_gaps() {
    let mut project = Project::new("Song");
    let osc = Node::new(NodeKind::Oscillator, "Chords", 0., 0.);
    let mut pattern = Pattern::new(project.next_pattern_name(), Time::bars(4));
    pattern
        .notes
        .push(Note::new(60, Time::ZERO, Time::ONE, 100));
    let mut first = Placement::new(osc.id, &pattern, Time::ONE);
    first.offset = Time::ONE;
    first.duration = Time::ONE;
    first.rate = Time::bars(2);
    let second = Placement::new(osc.id, &pattern, Time::bars(8));
    project.nodes.push(osc.clone());
    project.patterns.push(pattern.clone());
    project.placements.extend([first.clone(), second.clone()]);
    assert_eq!(project.next_pattern_name(), "MIDI 2");
    assert_eq!(first.source_time(Time::new(3, 2)), Time::bars(2));
    assert_eq!(project.uses(pattern.id), 2);
    assert_eq!(project.active_placement(osc.id, Time::ONE), Some(&first));
    assert_eq!(project.active_placement(osc.id, Time::bars(2)), None);
    assert_eq!(project.selection_span(&[]), None);
    assert_eq!(
        project.selection_span(&[second.id, first.id]),
        Some((Time::ONE, Time::bars(12)))
    );
    assert_eq!(project.pattern(pattern.id), Some(&pattern));
    assert_eq!(project.placement(first.id), Some(&first));
    assert_eq!(project.node(osc.id), Some(&osc));
    let json = serde_json::to_string(&project).unwrap();
    assert_eq!(serde_json::from_str::<Project>(&json).unwrap(), project);
}

#[test]
fn active_curves_interpolate_in_display_units_and_switch_at_the_exact_point() {
    let mut project = Project::new("Song");
    let keys = Node::new(NodeKind::Instrument, "Keys", 0., 0.);
    let target = Target::Node(keys.id, Param::Volume);
    project.nodes.push(keys.clone());
    assert_eq!(project.value(target, Time::ZERO), Some(0.));
    let mut curve = Curve::new(target, 0.);
    curve.points = vec![
        Point::new(Time::bars(8), -16.),
        Point::new(Time::bars(12), 0.),
    ];
    project.curves.push(curve.clone());
    assert_eq!(project.value(target, Time::bars(10)), Some(-8.));
    assert_eq!(project.value(target, Time::new(129, 16)), Some(-15.75));
    assert_eq!(curve.value(Time::ZERO), -16.);
    assert_eq!(curve.value(Time::bars(13)), 0.);
    curve.override_value = Some(-6.);
    assert_eq!(curve.value(Time::bars(10)), -6.);
    curve.override_value = None;
    curve.target = Target::Node(keys.id, Param::Solo);
    curve.points = vec![Point::new(Time::ZERO, 0.), Point::new(Time::ONE, 1.)];
    assert_eq!(curve.value(Time::new(999, 1000)), 0.);
    assert_eq!(curve.value(Time::ONE), 1.);
}

#[test]
fn palette_and_scale_preserve_visual_identity() {
    assert_eq!(PALETTE.len(), 32);
    assert_eq!(PALETTE[0], 0xAF52FF);
    assert_eq!(PALETTE[31], 0xE34B40);
    assert_eq!(Mode::ALL.len(), 7);
    assert_eq!(Mode::Dorian.intervals(), [0, 2, 3, 5, 7, 9, 10]);
    assert_eq!(Mode::Minor.intervals(), [0, 2, 3, 5, 7, 8, 10]);
}
