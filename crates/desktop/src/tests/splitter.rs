use super::*;
use diva_domain::{
    Command, Connection, Effect, Node, NodeKind, Param, Port, SignalDisplay, Target,
};

fn direct_pair() -> (Runtime<Workspace>, Id, Id, Id, Id) {
    direct_pair_with_bands(0)
}

fn direct_pair_with_bands(count: usize) -> (Runtime<Workspace>, Id, Id, Id, Id) {
    let mut p = Project::new("Parallel");
    let mut split = Node::new(NodeKind::Splitter, "Split", 500., 0.);
    for _ in 0..count {
        let mut band = diva_domain::EqBand::default();
        band.controls.insert(Param::Frequency, 20.);
        band.controls.insert(Param::Gain, 9.);
        split.bands.push(band);
    }
    // Five grid cells leave enough cable for the spectrum before the bend.
    let blend = Node::new(NodeKind::Blender, "Mix", 960., 0.);
    let a = Connection::new(&split, Port::A, &blend, 0);
    let b = Connection::new(&split, Port::B, &blend, 0);
    let ids = (split.id, blend.id, a.id, b.id);
    p.nodes.extend([split, blend]);
    p.connections.extend([a, b]);
    let mut rt = project_window(p);
    click(&mut rt, &format!("fit-node-{}", ids.0));
    (rt, ids.0, ids.1, ids.2, ids.3)
}

#[test]
fn splitter_uses_the_engine_preview_and_keeps_each_processors_settings() {
    let (mut rt, split, blend, _, _) = direct_pair();
    let selector = format!("split-effect-{split}");
    let cutoff = Target::Node(split, Param::MultibandLowerCrossover);
    let default_cutoff = rt.state.value(cutoff);
    for effect in Effect::SPLITTER {
        click(&mut rt, &selector);
        click(&mut rt, &format!("split-{effect:?}"));
        if effect == Effect::Utility {
            super::utility::exercise_controls(&mut rt, split);
        } else if effect == Effect::MultibandDynamics {
            super::multiband::exercise_controls(&mut rt, split);
            let name = crate::controls::control_id("crossover", cutoff);
            at(&mut rt, &name, (0.8, 0.5), (0., 0.), false);
            assert!(rt.state.value(cutoff) > default_cutoff);
        } else if effect == Effect::AutoFilter {
            super::auto_filter::exercise_controls(&mut rt, split);
        } else {
            for page in effect.params().chunks(2).rev() {
                if effect.params().len() > 2 {
                    click(&mut rt, &format!("fx-page-{split}"));
                    click(&mut rt, &format!("fx-choose-{split}-{:?}", page[0]));
                }
                for key in page {
                    assert!(rt.find(&format!("node-{split}-{key:?}")).is_some());
                }
            }
            let dial = format!("node-{split}-{:?}", effect.params()[0]);
            drag(&mut rt, &dial, 0., -23., false);
        }
        assert!(rt.find(&format!("matches-{blend}")).is_some(), "{effect:?}");
    }
    let saved_cutoff = rt.state.value(cutoff);
    click(&mut rt, &selector);
    click(&mut rt, "split-MultibandDynamics");
    assert_eq!(rt.state.value(cutoff), saved_cutoff);
    assert!(rt.find(&format!("matches-{blend}")).is_some());

    let old = rt.state.value(Target::Node(split, Param::LowCut));
    assert!(old > 90.);
    click(&mut rt, &selector);
    click(&mut rt, "split-Eq");
    assert_eq!(rt.state.value(Target::Node(split, Param::LowCut)), old);
    click(&mut rt, &format!("bypass-{split}"));
    assert!(rt.find(&format!("silent-B-{split}")).is_some());
    assert!(rt.find(&format!("matches-{blend}")).is_some());
}

#[test]
fn invalid_comparison_hides_all_three_plots_and_recovers_on_bypass() {
    let (mut rt, split, blend, _, _) = direct_pair_with_bands(100);
    for (step, unavailable) in [true, false, true].into_iter().enumerate() {
        if step > 0 {
            click(&mut rt, &format!("bypass-{split}"));
        }
        let view = rt.a11y_json();
        for channel in ["A", "B", "Sum"] {
            assert_eq!(
                view.contains(&format!("{channel} comparison · ")),
                !unavailable
            );
        }
        assert_eq!(view.contains("Preview unavailable"), unavailable);
        assert_eq!(rt.find(&format!("matches-{blend}")).is_some(), !unavailable);
        assert!(rt.find(&format!("modified-{blend}")).is_none());
    }
}

#[test]
fn both_editors_report_precision_loss_for_finite_outputs_until_bypass() {
    for bands in [16, 17, 86] {
        let (mut rt, split, blend, _, _) = direct_pair_with_bands(bands);
        let view = rt.a11y_json();
        assert!(!view.contains("A + B = Input"));
        assert!(!view.contains("Matches input"));
        assert!(!view.contains("Modified sum"));
        for node in [split, blend] {
            assert!(rt.find(&format!("precision-loss-{node}")).is_some());
        }
        for channel in ["A", "B", "Sum"] {
            assert!(view.contains(&format!("{channel} comparison · ")));
        }
        click(&mut rt, &format!("bypass-{split}"));
        let view = rt.a11y_json();
        assert!(!view.contains("Precision loss"));
        assert!(view.contains("A + B = Input"));
        assert!(rt.find(&format!("matches-{blend}")).is_some());
    }
}

#[test]
fn overflow_in_both_sends_hides_only_the_blender_comparison() {
    let (mut rt, split, blend, a, b) = direct_pair_with_bands(86);
    rt.update(|s, tx| {
        for cable in [a, b] {
            s.apply(Command::SetValue(
                Target::Connection(cable, Param::Send),
                12.,
            ));
        }
        tx.instant();
    });
    rt.frame(0.);
    let view = rt.a11y_json();
    assert!(rt.find(&format!("precision-loss-{split}")).is_some());
    assert!(rt.find(&format!("precision-loss-{blend}")).is_none());
    assert!(view.contains("Preview unavailable"));
    assert!(!view.contains("Sum comparison · "));
    for channel in ["A", "B"] {
        assert!(view.contains(&format!("{channel} comparison · ")));
    }
}

#[test]
fn blender_gain_and_inspector_send_share_one_parameter_and_restore_sample_identity() {
    let (mut rt, _, blend, a, _) = direct_pair();
    let gain = Target::Connection(a, Param::Send);
    let key = format!("blender-{a}-Send");
    assert!(rt.find(&format!("matches-{blend}")).is_some());
    at(&mut rt, &key, (0.5, 0.5), (0., 0.), false);
    assert!((rt.state.value(gain) + 18.).abs() < 0.5);
    assert!(rt.find(&format!("modified-{blend}")).is_some());
    click(&mut rt, &format!("wire-{a}"));
    let inspector = format!("inspector-{a}-Send");
    at(&mut rt, &inspector, (0.5, 0.5), (0.5, 0.), false);
    assert_eq!(rt.state.value(gain), 12.);
    click(&mut rt, "automate-send");
    assert!(rt.state.project().curve(gain).is_some());
    click(&mut rt, "close-inspector");
    click(&mut rt, &format!("unity-{a}"));
    assert_eq!(rt.state.value(gain), 0.);
    assert!(rt.find(&format!("matches-{blend}")).is_some());
    rt.update(|s, tx| {
        s.apply(Command::Disconnect(a));
        tx.instant();
    });
    rt.frame(0.);
    assert!(rt.find(&format!("matches-{blend}")).is_none());
    assert!(rt.find(&format!("modified-{blend}")).is_none());
}

#[test]
fn per_connection_display_wins_over_the_local_default_and_instrument_taps_are_exposed() {
    let mut p = Project::new("Sends");
    let inst = Node::new(NodeKind::Instrument, "Keys", 920., 380.);
    let edge = Connection::new(&inst, Port::Out, p.master(), 0);
    let id = edge.id;
    p.nodes.push(inst);
    p.connections.push(edge);
    let mut rt = project_window(p);
    click(&mut rt, "signals");
    click(&mut rt, "signals-Wire");
    assert!(!rt.state.session.is_dirty());
    click(&mut rt, &format!("wire-{id}"));
    click(&mut rt, "tap-point");
    let tap = Target::Connection(id, Param::Tap);
    assert_eq!(rt.state.value(tap), 1.);
    click(&mut rt, "cable-display");
    click(&mut rt, "view-SpectrumPeak");
    click(&mut rt, "signals");
    click(&mut rt, "signals-Peak");
    assert_eq!(
        rt.state.project().connection(id).unwrap().display,
        Some(SignalDisplay::SpectrumPeak)
    );
    assert!(rt.find(&format!("signal-spectrum-{id}")).is_some());
    click(&mut rt, "undo");
    assert_eq!(rt.state.project().connection(id).unwrap().display, None);
    assert!(rt.find(&format!("signal-spectrum-{id}")).is_none());
}

#[test]
fn master_input_reaches_a_short_route_and_tap_is_absent_for_noninstrument_sources() {
    let mut p = Project::new("Short wire");
    let eq = Node::new(NodeKind::Effect(Effect::Eq), "EQ", 1690., 453.);
    let edge = Connection::new(&eq, Port::Out, p.master(), 0);
    let id = edge.id;
    p.nodes.push(eq);
    p.connections.push(edge);
    let mut rt = project_window(p);
    click(&mut rt, &format!("master-input-{id}"));
    assert!(rt.find("inspector").is_some());
    assert!(rt.find("tap-point").is_none());
    assert!(rt.find("inspection-spectrum").is_some());
}

#[test]
fn inspector_reads_midi_time_pitch_and_velocity_from_the_schedule() {
    let (mut rt, source, _, _, _) = super::catalog::arrangement();
    let dest = Node::new(NodeKind::Instrument, "Keys", 850., 103.);
    let conn = Connection::new(
        rt.state.project().node(source).unwrap(),
        Port::Out,
        &dest,
        0,
    );
    let id = conn.id;
    rt.update(|s, tx| {
        s.apply(Command::Compound(vec![
            Command::AddNode(dest),
            Command::Connect(conn),
        ]));
        tx.instant();
    });
    rt.frame(0.);
    key_event_escape(&mut rt);
    click(&mut rt, &format!("wire-{id}"));
    assert!(rt.find("inspection-midi").is_some());
    assert!(rt.find("midi-pitch-64-85").is_some());
}

#[test]
fn unavailable_silence_and_channel_peaks_are_distinct_and_clip_is_click_resettable() {
    let (mut rt, _, _, a, _) = direct_pair();
    click(&mut rt, &format!("wire-{a}"));
    assert!(rt.find("analysis-unavailable").is_some());
    rt.update(|s, tx| {
        s.status
            .signals
            .insert(a, diva_engine::MeterReading::default());
        tx.instant();
    });
    rt.frame(0.);
    assert!(rt.find("analysis-silent").is_some());
    rt.update(|s, tx| {
        let reading = diva_engine::MeterReading {
            peak_db: [-17., 1.4],
            clip: [false, true],
            spectrum_db: vec![-50.; 64],
            waveform: vec![0.1; 256],
        };
        s.status.signals.insert(a, reading.clone());
        s.status.master = reading;
        s.status.device = Some(diva_engine::DeviceInfo::default());
        tx.instant();
    });
    rt.frame(0.);
    assert!(rt.find("analysis-silent").is_none());
    assert!(rt.find("analysis-unavailable").is_none());
    assert_eq!(crate::signals::peak(&rt.state.status.signals[&a]), 1.4);
    click(&mut rt, "cable-clip");
    assert_eq!(rt.state.status.signals[&a].clip, [false, false]);
    assert_eq!(rt.state.status.master.clip, [false, false]);
}

#[test]
fn live_instrument_inspector_distinguishes_a_held_midi_gate_from_the_release_tail() {
    use diva_engine::{MeterReading, MidiGate};
    let mut p = Project::new("Tail");
    let osc = Node::new(NodeKind::Oscillator, "Phrases", 0., 40.);
    let inst = Node::new(NodeKind::Instrument, "Keys", 920., 380.);
    let midi = Connection::new(&osc, Port::Out, &inst, 0);
    let send = Connection::new(&inst, Port::Out, p.master(), 0);
    let (a, b, id) = (osc.id, inst.id, send.id);
    p.nodes.extend([osc, inst]);
    p.connections.extend([midi, send]);
    let mut rt = project_window(p);
    click(&mut rt, &format!("wire-{id}"));
    rt.update(|s, tx| {
        s.status.signals.insert(
            id,
            MeterReading {
                peak_db: [-18., -20.],
                ..Default::default()
            },
        );
        s.status.midi.insert(
            a,
            vec![MidiGate {
                pitch: 62,
                velocity: 91,
                start: 0.,
                end: 2.,
            }],
        );
        s.status.voices.insert(b, 1);
        tx.instant();
    });
    rt.frame(0.);
    assert!(rt.find("analysis-sounding").is_some());
    assert!(
        rt.elements()
            .iter()
            .any(|e| e.text.as_deref() == Some("Sounding    ·    1 active voice"))
    );
    rt.update(|s, tx| {
        s.status.midi.clear();
        tx.instant();
    });
    rt.frame(0.);
    assert!(rt.find("analysis-decaying").is_some());
}

#[test]
fn master_and_inspector_log_frequency_legends_do_not_overlap_at_working_size() {
    let (mut rt, _, _, a, _) = direct_pair();
    key_event_escape(&mut rt);
    click(&mut rt, &format!("wire-{a}"));
    for prefix in ["master", "inspection"] {
        let mut right = 0.;
        for name in ["20", "100", "1k", "10k", "20k"] {
            let key = format!("{prefix}-frequency-{name}");
            let [x, _, w, _] = rt.presented(&key).expect("log axis label").0;
            assert!(x > right + 1., "{key} starts at {x}, prior edge {right}");
            right = x + w;
        }
    }
}

#[test]
fn wire_direction_and_audio_peaks_remain_visible_next_to_the_live_plot() {
    let (rt, _, _, a, _) = direct_pair();
    let (_, middle) = rt.find(&format!("wire-{a}")).unwrap();
    let [_, y, _, h] = rt.presented(&format!("signal-spectrum-{a}")).unwrap().0;
    assert!(y + h < middle, "spectrum covers the cable");
    let [_, y, _, _] = rt.presented(&format!("signal-peak-{a}")).unwrap().0;
    assert!(y > middle, "peak covers the cable");
}

#[test]
fn a_quiet_instrument_gets_a_labeled_display_scale_without_changing_samples_or_meter_values() {
    let mut p = Project::new("Soft bass");
    let mut bass = Node::new(NodeKind::Instrument, "Bass", 510., 434.);
    bass.color = 1;
    let edge = Connection::new(&bass, Port::Out, p.master(), 0);
    let id = edge.id;
    let key = format!("wave-scale-{}", bass.id);
    p.nodes.push(bass);
    p.connections.push(edge);
    let mut rt = project_window(p);
    assert!(rt.find(&key).is_none());
    for (sample, scaled) in [(0.01, true), (0., false), (1e-7, false), (0.9, false)] {
        rt.update(|s, tx| {
            s.status.signals.insert(
                id,
                diva_engine::MeterReading {
                    peak_db: [-32.; 2],
                    waveform: vec![-sample, sample, 0.],
                    ..Default::default()
                },
            );
            tx.instant();
        });
        rt.frame(0.);
        assert_eq!(rt.find(&key).is_some(), scaled, "{sample}");
        let reading = &rt.state.status.signals[&id];
        assert_eq!(reading.peak_db, [-32.; 2]);
        assert_eq!(reading.waveform, vec![-sample, sample, 0.]);
    }
}

#[test]
fn the_three_direct_comparison_plots_cover_the_same_interval_for_each_effect() {
    let (mut rt, split, _, _, _) = direct_pair();
    for effect in Effect::SPLITTER {
        click(&mut rt, &format!("split-effect-{split}"));
        click(&mut rt, &format!("split-{effect:?}"));
        let millis = if effect == Effect::Reverb
            || effect.delay_parameters().is_some()
            || effect.reverb_keys().is_some()
        {
            1500
        } else {
            158
        };
        let view = rt.a11y_json();
        for channel in ["A", "B", "Sum"] {
            let comparison = format!("{channel} comparison · {millis} ms");
            assert!(
                view.contains(&comparison),
                "missing {comparison} for {effect:?}"
            );
        }
    }
}

#[test]
fn a_blender_without_a_direct_pair_shows_its_measured_output_when_available() {
    let mut p = Project::new("Live sum");
    let single = Node::new(NodeKind::Instrument, "Bass", 320., 430.);
    let blend = Node::new(NodeKind::Blender, "Mix", 880., 430.);
    let id = blend.id;
    let input = Connection::new(&single, Port::Out, &blend, 0);
    let output = Connection::new(&blend, Port::Out, p.master(), 0);
    let cable = output.id;
    p.nodes.extend([single, blend]);
    p.connections.extend([input, output]);
    let mut rt = project_window(p);
    click(&mut rt, &format!("fit-node-{id}"));
    assert!(rt.find(&format!("sum-unavailable-{id}")).is_some());
    rt.update(|s, tx| {
        s.status.signals.insert(
            cable,
            diva_engine::MeterReading {
                peak_db: [-6., -8.],
                waveform: vec![0.1, 0., 0.4, -0.05],
                ..Default::default()
            },
        );
        tx.instant();
    });
    rt.frame(0.);
    assert!(rt.find(&format!("sum-live-{id}")).is_some());
    assert!(rt.find(&format!("sum-unavailable-{id}")).is_none());
    assert!(!rt.a11y_json().contains("Matches input"));
}

#[test]
fn equal_swatch_colors_never_hide_distinct_instruments_feeding_a_shared_processor() {
    let mut p = Project::new("Return");
    let mut keys = Node::new(NodeKind::Instrument, "Copper Keys", 270., 50.);
    let mut bass = Node::new(NodeKind::Instrument, "Muted Bass", 270., 440.);
    keys.color = 2;
    bass.color = keys.color;
    let eq = Node::new(NodeKind::Effect(Effect::Eq), "EQ", 650., 50.);
    let room = Node::new(NodeKind::Effect(Effect::Reverb), "Room", 1080., 320.);
    let id = room.id;
    p.connections.extend([
        Connection::new(&keys, Port::Out, &eq, 0),
        Connection::new(&eq, Port::Out, &room, 0),
        Connection::new(&bass, Port::Out, &room, 0),
    ]);
    p.nodes.extend([keys, bass, eq, room]);
    let mut rt = project_window(p);
    click(&mut rt, &format!("fit-node-{id}"));
    assert_eq!(rt.state.project().branch_color(id), None);
    assert!(rt.a11y_json().contains("Room · Copper Keys + Muted Bass"));
    assert!(rt.find(&format!("shared-sources-{id}")).is_some());
}

#[test]
fn short_diagonals_do_not_overprint_the_peak_and_retain_a_clickable_inspector() {
    let mut p = Project::new("Short bends");
    let eq = Node::new(NodeKind::Effect(Effect::Eq), "EQ", 1022., 121.);
    let delay = Node::new(NodeKind::Effect(Effect::Delay), "Delay", 1262., 39.);
    let room = Node::new(NodeKind::Effect(Effect::Reverb), "Room", 1262., 203.);
    p.connections.extend([
        Connection::new(&eq, Port::Out, &delay, 0),
        Connection::new(&eq, Port::Out, &room, 0),
    ]);
    let edges: Vec<_> = p.connections.iter().map(|e| e.id).collect();
    p.nodes.extend([eq, delay, room]);
    let mut rt = project_window(p);
    for edge in edges {
        assert!(rt.find(&format!("signal-spectrum-{edge}")).is_none());
        assert!(rt.find(&format!("signal-peak-{edge}")).is_none());
        click(&mut rt, &format!("wire-{edge}"));
        assert!(rt.find("inspection-spectrum").is_some());
        click(&mut rt, "close-inspector");
    }
}

#[test]
fn tempo_sync_splitter_and_blender_show_the_step_at_the_active_output_rate() {
    use diva_domain::{Meter, Time};
    let (mut rt, split, _, _, _) = direct_pair();
    let target = Target::Node(split, Param::Time);
    rt.update(|s, tx| {
        assert!(s.apply(Command::Compound(vec![
            Command::SetTempo(143.),
            Command::SetMeter(Meter {
                beats: 7,
                denominator: 8
            }),
            Command::SetValue(Target::Node(split, Param::Effect), 2.),
            Command::AddCurve(target),
            Command::SetPoint(target, Time::ONE, 1.),
        ])));
        s.status.device = Some(diva_engine::DeviceInfo {
            rate: 44_100,
            ..Default::default()
        });
        s.status.playing = true;
        // Frame 64,762 at 44.1 kHz. At 48 kHz this would be one frame early.
        s.seek(Time::new(999_996_329, 1_000_000_000));
        tx.instant();
    });
    rt.frame(0.);
    let view = rt.a11y_json();
    for channel in ["A", "B", "Sum"] {
        assert!(
            view.contains(&format!("{channel} comparison · 2178 ms")),
            "{channel}"
        );
    }
    assert_eq!(rt.state.value(target), 240_000. / 143.);
    click(&mut rt, &format!("node-timing-{split}-Time"));
    click(&mut rt, "timing-entry");
    assert_eq!(rt.state.input.text, (240_000f64 / 143.).to_string());
}

fn split_window() -> (Runtime<Workspace>, Id, Id) {
    use diva_domain::{Note, Pattern, Placement, Time};
    let mut p = Project::new("Studio");
    let osc = Node::new(NodeKind::Oscillator, "Phrases", 0., 160.);
    let split = Node::new(NodeKind::Splitter, "Drums", 650., 180.);
    let ids = (osc.id, split.id);
    let mut pattern = Pattern::new("Beat", Time::ONE);
    for (n, v) in [(61, 110), (64, 78), (68, 95), (69, 115), (80, 81)] {
        pattern
            .notes
            .push(Note::new(n, Time::ZERO, Time::new(1, 8), v));
    }
    p.placements
        .push(Placement::new(osc.id, &pattern, Time::ZERO));
    p.patterns.push(pattern);
    p.nodes.extend([osc, split]);
    (project_window(p), ids.0, ids.1)
}

fn group_input(rt: &mut Runtime<Workspace>, command: &str, text: &str) {
    use rune::{Key, Mods};
    click(rt, command);
    assert!(rt.find("prompt-field").is_some());
    key(rt, Key::Text(text.into()), Mods::NONE);
    key(rt, Key::Enter, Mods::NONE);
}

#[test]
fn midi_splitter_switches_on_a_connection_and_edits_groups_without_overlapping_outputs() {
    let (mut rt, osc, id) = split_window();
    click(&mut rt, &format!("out-{osc}-Out"));
    click(&mut rt, &format!("in-{id}-0"));
    assert!(rt.state.project().node(id).unwrap().midi_split.enabled);
    assert!(rt.find(&format!("out-{id}-A")).is_none());
    let rest = format!("out-{id}-Remainder");
    assert!(rt.find(&rest).is_some());
    click(&mut rt, &format!("fit-node-{id}"));
    let add = format!("split-add-{id}");
    group_input(&mut rt, &add, "Kick = C#4");
    group_input(&mut rt, &add, "Snare = E4-G#4, 80");
    let groups = rt
        .state
        .project()
        .node(id)
        .unwrap()
        .midi_split
        .groups
        .clone();
    assert_eq!(groups.len(), 2);
    let (low, mid) = (groups[0].id, groups[1].id);
    let out = |group| format!("out-{id}-{:?}", Port::MidiGroup(group));
    let y_low = rt.find(&out(low)).unwrap().1;
    let y_mid = rt.find(&out(mid)).unwrap().1;
    assert!(y_low < y_mid && y_mid < rt.find(&rest).unwrap().1);
    let before = rt.state.project().clone();
    group_input(&mut rt, &add, "Hats = 68-72");
    assert_eq!(rt.state.project(), &before);
    assert!(
        rt.state
            .notice
            .as_deref()
            .is_some_and(|text| text.contains("68")
                && text.contains("Snare")
                && text.contains("Hats"))
    );
    group_input(&mut rt, &format!("split-edit-{low}"), "Low = D♭4");
    assert_eq!(
        rt.state.project().node(id).unwrap().midi_split.groups[0].name,
        "Low"
    );
    click(&mut rt, &format!("split-options-{mid}"));
    click(&mut rt, "split-move-up");
    assert!(rt.find(&out(mid)).unwrap().1 < rt.find(&out(low)).unwrap().1);
    click(&mut rt, &format!("split-options-{mid}"));
    click(&mut rt, "split-remove");
    assert!(rt.find(&out(mid)).is_none());
    click(&mut rt, "undo");
    assert!(rt.find(&out(mid)).is_some());
    click(&mut rt, &format!("split-mode-{id}"));
    assert!(rt.state.project().node(id).unwrap().midi_split.enabled);
    assert!(
        rt.state
            .notice
            .as_deref()
            .is_some_and(|s| s.contains("Disconnect"))
    );
}

#[test]
fn midi_splitter_inspects_the_correct_note_for_every_output_cable() {
    use diva_domain::{MidiGroup, PitchRange};
    let (mut rt, osc, id) = split_window();
    let kick = MidiGroup::new("Kick", vec![PitchRange::one(61)]);
    let snare = MidiGroup::new("Snare", vec![PitchRange::new(64, 68), PitchRange::one(80)]);
    let outputs = [
        (Port::MidiGroup(kick.id), "Kick", "Kick · C♯4", 61, 110),
        (
            Port::MidiGroup(snare.id),
            "Snare",
            "Snare · E4–G♯4, G♯5",
            64,
            78,
        ),
        (Port::Remainder, "Remainder", "Remainder", 69, 115),
    ];
    let p = rt.state.project();
    let mut edits = vec![
        Command::Connect(Connection::new(
            p.node(osc).unwrap(),
            Port::Out,
            p.node(id).unwrap(),
            0,
        )),
        Command::AddMidiGroup(id, kick),
        Command::AddMidiGroup(id, snare),
    ];
    let mut targets = Vec::new();
    for (pos, (port, name, _, _, _)) in outputs.iter().enumerate() {
        let mut inst = Node::new(NodeKind::Instrument, *name, 1290., 50. + pos as f64 * 240.);
        inst.color = pos as u8;
        let cable = Connection::new(p.node(id).unwrap(), *port, &inst, 0);
        targets.push((inst.id, cable.id));
        edits.extend([Command::AddNode(inst), Command::Connect(cable)]);
    }
    rt.update(|s, tx| {
        assert!(s.apply(Command::Compound(edits)));
        tx.instant();
    });
    rt.frame(0.);
    for ((dest, edge), (_, name, description, pitch, velocity)) in targets.into_iter().zip(outputs)
    {
        let p = rt.state.project();
        let key = p.connection(edge).unwrap().midi_source();
        assert_eq!(p.midi_output_color(key), p.connection_color(edge));
        assert_eq!(p.midi_output_color(key), Some(p.node(dest).unwrap().color));
        let title = rt.state.route_title(edge);
        assert!(
            rt.a11y_json()
                .contains(&format!("Drums MIDI output {description}"))
        );
        assert_eq!(title, format!("Drums · {description}  →  {name}"));
        click(&mut rt, &format!("in-{dest}-0"));
        assert!(rt.find("inspection-midi").is_some());
        assert!(
            rt.find(&format!("midi-pitch-{pitch}-{velocity}")).is_some(),
            "{title}"
        );
        key_event_escape(&mut rt);
    }
}

#[test]
fn midi_splitter_retains_disconnected_settings_across_modes_and_accepts_low_octaves() {
    let (mut rt, _, id) = split_window();
    click(&mut rt, &format!("fit-node-{id}"));
    let mode = format!("split-mode-{id}");
    click(&mut rt, &mode);
    let add = format!("split-add-{id}");
    for invalid in [
        "Empty = ",
        "Back = D4-C4",
        "No octaves = C",
        "Beyond = G#9",
        "Invalid = 128",
    ] {
        group_input(&mut rt, &add, invalid);
        assert!(
            rt.state
                .project()
                .node(id)
                .unwrap()
                .midi_split
                .groups
                .is_empty(),
            "{invalid}"
        );
    }
    group_input(&mut rt, &add, "Bounds = C-1-D#-1, G9");
    let split = &rt.state.project().node(id).unwrap().midi_split;
    assert_eq!(split.groups.len(), 1);
    let group = split.groups[0].id;
    for pitch in 0..=127 {
        assert_eq!(
            split.route(pitch) == Port::MidiGroup(group),
            pitch <= 3 || pitch == 127
        );
    }
    let before = rt.state.project().clone();
    click(&mut rt, &mode);
    assert!(rt.find(&format!("split-effect-{id}")).is_some());
    click(&mut rt, &mode);
    assert_eq!(rt.state.project(), &before);
}

#[test]
fn midi_splitter_mode_toggle_leaves_the_audio_warning_visible() {
    let (rt, id, _, _, _) = direct_pair_with_bands(16);
    let bounds = |key: &str| rt.presented(&format!("{key}-{id}")).unwrap().0;
    let [x, y, w, h] = bounds("precision-loss");
    let [a, b, c, d] = bounds("split-mode");
    assert!(
        x + w <= a || a + c <= x || y + h <= b || b + d <= y,
        "warning {:?} and mode {:?}",
        [x, y, w, h],
        [a, b, c, d]
    );
    let [x, _, w, _] = bounds("header");
    assert!(x + w <= a);
}
