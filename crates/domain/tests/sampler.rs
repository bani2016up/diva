use diva_domain::{Command::*, *};
use serde_json::json;

fn recording(name: &str) -> Asset {
    let id = Id::new();
    Asset {
        id,
        kind: AssetKind::Recording,
        path: format!("Assets/{id}/{name}.wav"),
        bytes: 2048,
        checksum: "a".repeat(64),
        patches: vec![],
    }
}

#[test]
fn sampler_layers_are_the_only_saved_binding_and_legacy_instruments_stay_unchanged() {
    let mut p = Project::new("Layers");
    p.nodes
        .push(Node::new(NodeKind::Instrument, "Sampler", 0., 0.));
    let take = recording("hit");
    let mut doc = serde_json::to_value(&p).unwrap();
    assert!(doc["nodes"][1].get("sampler").is_none());
    doc["nodes"][1]["sampler"] = json!({"layers": [{
        "id": Id::new(), "recording": take.id, "root": 60,
        "keys": [0, 60], "velocity": [1, 63], "start": 2, "end": 100,
        "loopRange": {"start": 4, "end": 80, "crossfade": 3},
        "controls": {"tune": 12., "layerGain": -4., "ampDecay": 200., "sustain": 80.}
    }]});
    doc["assets"] = json!([take]);
    let project: Project = serde_json::from_value(doc.clone()).unwrap();
    project.validate().unwrap();
    assert_eq!(serde_json::to_value(&project).unwrap(), doc);
    assert!(project.nodes[1].recordings.is_empty());
    assert_eq!(project.nodes[1].kind.input(), Some(Signal::Midi));
    assert_eq!(project.nodes[1].kind.output(Port::Out), Some(Signal::Audio));
    assert!(!project.nodes[1].kind.has_placements());
}

#[test]
fn exact_zone_boundaries_overlaps_and_silent_gaps() {
    let mut layers = Vec::new();
    for keys in [[0, 59], [60, 127]] {
        for velocity in [[1, 63], [64, 127]] {
            let mut l = SampleLayer::new(Id::new(), 100);
            l.keys = keys;
            l.velocity = velocity;
            layers.push(l);
        }
    }
    let hits = |layers: &[SampleLayer], note, velocity| {
        layers
            .iter()
            .enumerate()
            .filter(|(_, l)| l.matches(note, velocity))
            .map(|(i, _)| i)
            .collect::<Vec<_>>()
    };
    for (note, vel, hit) in [
        (0, 1, 0),
        (59, 63, 0),
        (59, 64, 1),
        (60, 63, 2),
        (60, 64, 3),
        (127, 127, 3),
    ] {
        assert_eq!(hits(&layers, note, vel), [hit]);
    }
    assert!(hits(&layers, 60, 0).is_empty());
    layers[0].keys[1] = 60;
    layers[1].keys[1] = 58;
    assert_eq!(hits(&layers, 60, 63), [0, 2]);
    assert!(hits(&layers, 59, 64).is_empty());
}

fn sampler() -> (Session, Id, SampleLayer, Asset) {
    let node = Node::sampler("Play", 0., 0.);
    let id = node.id;
    let a = recording("A");
    let mut layer = SampleLayer::new(a.id, 100);
    layer.loop_range = Some(SampleLoop {
        start: 10,
        end: 90,
        crossfade: 8,
    });
    let mut s = Session::new(Project::new("Takes")).unwrap();
    s.execute(Compound(vec![
        AddNode(node),
        AddSampleLayer(id, layer.clone(), Some(a.clone())),
    ]))
    .unwrap();
    (s, id, layer, a)
}

#[test]
fn edits_keep_other_instances_audio_players_and_layer_automation_independent() {
    let (mut s, id, first, a) = sampler();
    let two = Node::sampler("Two", 0., 0.);
    let second = SampleLayer::new(a.id, 100);
    let player = Node::new(NodeKind::AudioPlayer, "A", 0., 0.);
    let (other, audio) = (two.id, player.id);
    let gain = Target::Layer(id, first.id, Param::LayerGain);
    let tune = Target::Layer(id, first.id, Param::Tune);
    s.execute(Compound(vec![
        AddNode(two),
        AddSampleLayer(other, second.clone(), None),
        AddNode(player),
        SetRecordings(audio, vec![a.id], vec![]),
        SetValue(tune, 100.),
        AddCurve(gain),
        SetPoint(gain, Time::ONE, -12.),
    ]))
    .unwrap();
    let before = s.snapshot();
    assert_eq!(before.base(tune), Some(100.));
    assert_eq!(before.value(gain, Time::new(1, 2)), Some(-6.));
    assert_eq!(before.node(id).unwrap().targets().count(), 10);
    let mut layer = before.node(id).unwrap().layer(first.id).unwrap().clone();
    let b = recording("B");
    layer.keys = [50, 70];
    layer.retarget(b.id, 23);
    assert_eq!((layer.start, layer.end, layer.loop_range), (0, 23, None));
    s.execute(EditSampleLayer(id, layer.clone(), Some(b.clone())))
        .unwrap();
    let after = s.snapshot();
    assert_eq!(after.assets.len(), 2);
    assert_eq!(after.node(id).unwrap().layer(first.id), Some(&layer));
    assert_eq!(after.node(other).unwrap().layers(), &[second]);
    assert_eq!(after.node(audio), before.node(audio));
    assert_eq!(after.curve(gain), before.curve(gain));
    assert!(s.undo());
    assert_eq!(s.snapshot(), before);
    assert!(s.redo());
    assert_eq!(s.snapshot(), after);
    s.execute(DeleteSampleLayer(id, first.id)).unwrap();
    assert!(s.project().curve(gain).is_none());
    assert!(s.project().node(id).unwrap().layers().is_empty());
    assert_eq!(s.project().assets, [a]);
    assert!(s.execute(AddSampleLayer(id, layer, Some(b))).is_err());
    assert!(s.undo());
    assert_eq!(s.snapshot(), after);
    let roundtrip: Project =
        serde_json::from_slice(&serde_json::to_vec(s.project()).unwrap()).unwrap();
    assert_eq!(&roundtrip, s.project());
    roundtrip.validate().unwrap();
}

#[test]
fn sampler_rejects_bad_bindings_regions_and_ranges_without_changing_history() {
    let (mut s, id, layer, a) = sampler();
    let before = s.snapshot();
    let revision = s.revision();
    let other = recording("B");
    let mut forged = a.clone();
    forged.bytes += 1;
    for command in [
        AddSampleLayer(id, layer.clone(), None),
        AddSampleLayer(s.project().master().id, SampleLayer::new(a.id, 40), None),
        SetRecordings(id, vec![a.id], vec![]),
        EditSampleLayer(id, layer.clone(), Some(other)),
        EditSampleLayer(id, layer.clone(), Some(forged)),
        DeleteSampleLayer(id, Id::new()),
        SetValue(Target::Layer(id, layer.id, Param::Tune), 2401.),
        SetValue(Target::Layer(id, layer.id, Param::Volume), 1.),
    ] {
        assert!(s.execute(command.clone()).is_err(), "{command:?}");
    }
    for edit in [
        SampleLayer {
            keys: [65, 64],
            ..layer.clone()
        },
        SampleLayer {
            velocity: [0, 127],
            ..layer.clone()
        },
        SampleLayer {
            velocity: [10, 128],
            ..layer.clone()
        },
        SampleLayer {
            root: 128,
            ..layer.clone()
        },
        SampleLayer {
            start: 11,
            ..layer.clone()
        },
        SampleLayer {
            end: 89,
            ..layer.clone()
        },
        SampleLayer {
            start: 100,
            loop_range: None,
            ..layer.clone()
        },
        SampleLayer {
            recording: Id::new(),
            ..layer.clone()
        },
        SampleLayer {
            loop_range: Some(SampleLoop {
                start: 10,
                end: 90,
                crossfade: 41,
            }),
            ..layer.clone()
        },
        SampleLayer {
            loop_range: Some(SampleLoop {
                start: 99,
                end: 9,
                crossfade: u64::MAX,
            }),
            ..layer.clone()
        },
    ] {
        assert!(
            s.execute(EditSampleLayer(id, edit.clone(), None)).is_err(),
            "{edit:?}"
        );
    }
    assert_eq!(s.snapshot(), before);
    assert_eq!(s.revision(), revision);
    let mut invalid = s.project().clone();
    invalid.nodes[0].sampler = invalid.nodes[1].sampler.take();
    assert!(invalid.validate().is_err());
}

#[test]
fn one_recording_can_fill_every_zone_without_asset_aliasing_or_unbounded_layers() {
    let (mut s, id, _, a) = sampler();
    s.execute(Compound(
        (1..64)
            .map(|_| AddSampleLayer(id, SampleLayer::new(a.id, 100), None))
            .collect(),
    ))
    .unwrap();
    assert_eq!(s.project().node(id).unwrap().layers().len(), 64);
    assert_eq!(s.project().assets.len(), 1);
    assert!(
        s.execute(AddSampleLayer(id, SampleLayer::new(a.id, 100), None))
            .is_err()
    );
    s.execute(DeleteNode(id)).unwrap();
    assert!(s.project().assets.is_empty());
    assert!(s.undo());
    assert_eq!(s.project().node(id).unwrap().layers().len(), 64);
}

#[test]
fn sampler_decay_follows_the_layer_id_through_tempo_edits_automation_and_replacement() {
    let (mut s, id, first, asset) = sampler();
    let second = SampleLayer::new(asset.id, 100);
    let decay = Target::Layer(id, second.id, Param::AmpDecay);
    let other = Target::Layer(id, first.id, Param::AmpDecay);
    let dotted = Division::try_from([3, 64]).unwrap();
    let quarter = Division::try_from([1, 4]).unwrap();
    s.execute(Compound(vec![
        SetTempo(128.),
        AddSampleLayer(id, second.clone(), None),
    ]))
    .unwrap();
    assert_eq!(s.project().base_division(decay), Some(dotted));
    assert_eq!(s.project().value(decay, Time::ZERO), Some(87.890625));
    s.execute(Compound(vec![
        SetDivision(decay, quarter),
        AddCurve(decay),
        SetPoint(decay, Time::ONE, 1. / 12.),
        SetMeter(Meter {
            beats: 7,
            denominator: 8,
        }),
    ]))
    .unwrap();
    let saved = s.snapshot();
    assert!(saved.curve(decay).unwrap().stepped());
    assert_eq!(saved.value(decay, Time::new(999, 1000)), Some(468.75));
    assert_eq!(saved.value(decay, Time::ONE), Some(156.25));
    assert_eq!(saved.base_division(other), Some(dotted));
    assert!(s.execute(SetPoint(decay, Time::ONE, 0.123)).is_err());
    let json = serde_json::to_value(s.project()).unwrap();
    let serialized = &json["nodes"][1]["sampler"]["layers"][1];
    assert_eq!(serialized["sync"], json!({ "ampDecay": [1, 4] }));
    assert_eq!(serialized["controls"]["ampDecay"], json!(100.));
    let mut s = Session::new(serde_json::from_value(json).unwrap()).unwrap();
    s.execute(SetValue(decay, 92.123456)).unwrap();
    s.execute(SetTempo(64.)).unwrap();
    assert_eq!(s.project().value(decay, Time::ONE), Some(92.123456));
    assert_eq!(s.project().division(decay, Time::ONE), None);
    assert_eq!(s.project().value(other, Time::ZERO), Some(175.78125));
    s.execute(ResumeAutomation(Some(decay))).unwrap();
    assert_eq!(s.project().value(decay, Time::ONE), Some(312.5));
    s.execute(DeleteSampleLayer(id, first.id)).unwrap();
    let replacement = recording("New");
    let mut edited = s.project().node(id).unwrap().layers()[0].clone();
    edited.retarget(replacement.id, 80);
    s.execute(EditSampleLayer(id, edited, Some(replacement)))
        .unwrap();
    assert_eq!(s.project().curve(decay), saved.curve(decay));
    assert_eq!(s.project().value(decay, Time::ONE), Some(312.5));
    s.execute(RemoveCurve(decay)).unwrap();
    assert_eq!(s.project().value(decay, Time::ONE), Some(937.5));
    assert!(s.undo());
    assert_eq!(s.project().value(decay, Time::ONE), Some(312.5));
    assert!(s.redo());
    assert_eq!(s.project().base_division(decay), Some(quarter));
}

#[test]
fn sampler_legacy_free_ms_and_curve_survive_a_tempo_synced_override() {
    let (s, id, first, _) = sampler();
    let target = Target::Layer(id, first.id, Param::AmpDecay);
    let mut doc = serde_json::to_value(s.project()).unwrap();
    let raw = &mut doc["nodes"][1]["sampler"]["layers"][0];
    raw.as_object_mut().unwrap().remove("sync");
    raw["controls"]["ampDecay"] = json!(123.125);
    let mut s = Session::new(serde_json::from_value(doc.clone()).unwrap()).unwrap();
    assert_eq!(serde_json::to_value(s.project()).unwrap(), doc);
    s.execute(Compound(vec![
        SetTempo(128.),
        AddCurve(target),
        SetPoint(target, Time::ONE, 125.125),
    ]))
    .unwrap();
    assert!(!s.project().curve(target).unwrap().stepped());
    let middle = Time::new(1, 2);
    assert_eq!(s.project().value(target, middle), Some(124.125));
    s.execute(SetDivision(target, Division::try_from([1, 4]).unwrap()))
        .unwrap();
    let data = serde_json::to_vec(s.project()).unwrap();
    let mut s = Session::new(serde_json::from_slice(&data).unwrap()).unwrap();
    assert_eq!(s.project().value(target, middle), Some(468.75));
    s.execute(SetTempo(64.)).unwrap();
    assert_eq!(s.project().value(target, middle), Some(937.5));
    s.execute(ResumeAutomation(None)).unwrap();
    assert_eq!(s.project().value(target, middle), Some(124.125));
}

#[test]
fn sampler_layer_sync_rejects_unrelated_or_invalid_targets_and_mapping_edits() {
    let (mut s, id, first, _) = sampler();
    let saved = s.snapshot();
    let quarter = Division::try_from([1, 4]).unwrap();
    for target in [
        Target::Layer(id, first.id, Param::Tune),
        Target::Layer(id, first.id, Param::Attack),
        Target::Layer(id, first.id, Param::LayerGain),
        Target::Layer(id, first.id, Param::Sustain),
        Target::Layer(id, Id::new(), Param::AmpDecay),
        Target::Node(id, Param::AmpDecay),
    ] {
        assert!(
            s.execute(SetDivision(target, quarter)).is_err(),
            "{target:?}"
        );
    }
    for key in ["attack", "tune", "sustain", "layerGain"] {
        let mut doc = serde_json::to_value(s.project()).unwrap();
        doc["nodes"][1]["sampler"]["layers"][0]["sync"] = json!({ key: [1, 4] });
        let invalid: Project = serde_json::from_value(doc).unwrap();
        assert!(invalid.validate().is_err(), "{key}");
    }
    let mut forged = serde_json::to_value(first).unwrap();
    forged["sync"] = json!({ "ampDecay": [1, 4] });
    assert!(
        s.execute(EditSampleLayer(
            id,
            serde_json::from_value(forged).unwrap(),
            None
        ))
        .is_err()
    );
    assert_eq!(s.snapshot(), saved);
}
