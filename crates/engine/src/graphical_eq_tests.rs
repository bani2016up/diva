use crate::{
    AudioStatus, PatchPaths,
    fixtures::node_mut,
    live::{Action, Controller},
    live_tests::no_heap,
    render_tests::shelf_project,
};
use diva_domain::*;

#[test]
fn adding_moving_and_removing_a_band_never_interrupts_the_running_transport() {
    for kind in [NodeKind::Effect(Effect::Eq), NodeKind::Splitter] {
        let (mut project, _, target) = shelf_project(kind, true, 440., -6.);
        let (mut ui, mut callback) = Controller::channel(48_000).unwrap();
        let paths = PatchPaths::new();
        ui.update(&project, &paths).unwrap();
        ui.action(Action::Play);
        let mut block = [[0.; 2]; 128];
        no_heap(|| callback.render(&mut block));
        let id = target.owner();
        for step in 0..3 {
            let node = node_mut(&mut project, id);
            match step {
                0 => node.bands.push(EqBand::default()),
                1 => node.bands.swap(0, 1),
                _ => {
                    node.bands.remove(0);
                }
            }
            ui.update(&project, &paths).unwrap();
            no_heap(|| callback.render(&mut block));
            let mut status = AudioStatus::default();
            ui.poll(&mut status);
            assert!(
                status.playing && status.error.is_none(),
                "interrupted at step {step}"
            );
            assert_eq!(status.position, (step + 2) as f64 * 128. / 96000.);
        }
    }
}

use crate::dsp::{EffectUnit, EffectValues, Splitter};
use std::f64::consts::TAU;

impl EffectValues for &Node {
    fn value(self, key: Param) -> f64 {
        self.controls[&key]
    }
    fn band(self, index: usize, key: Param) -> f64 {
        self.bands[index].controls[&key]
    }
}

fn flat(shape: EqShape, gain: f64) -> Node {
    let mut node = Node::new(NodeKind::Splitter, "Filter", 0., 0.);
    node.controls.insert(Param::EqCutBypass, 1.);
    node.controls.insert(Param::EqShelfBypass, 1.);
    node.bands.push(EqBand::new(shape, 1500., gain));
    node
}

fn tone(rate: u32, hz: f64, sample: usize) -> f32 {
    (TAU * hz * sample as f64 / f64::from(rate)).sin() as f32
}

fn measure(node: &Node, rate: u32, hz: f64) -> f64 {
    let mut eq = EffectUnit::new(Effect::Eq, rate, node.bands.len());
    let mut power = [0.; 2];
    let span = rate as usize / 5;
    for i in 0..2 * span {
        let x = tone(rate, hz, i);
        let y = eq.process([x, 0.], node, false);
        assert_eq!(y[1], 0.);
        if i >= span {
            power[0] += f64::from(x).powi(2);
            power[1] += f64::from(y[0]).powi(2);
        }
    }
    10. * (power[1] / power[0]).log10()
}

#[test]
fn a_narrow_bell_can_cross_two_tones_and_bypass_exactly() {
    let mut node = flat(EqShape::Bell, -8.);
    node.bands[0].controls.insert(Param::EqQ, 14.);
    for hz in [600., 2100.] {
        node.bands[0].controls.insert(Param::Frequency, hz);
        assert!((measure(&node, 48000, hz) + 8.).abs() < 0.01);
        assert!(measure(&node, 48000, 2700. - hz).abs() < 0.02);
    }
    node.bands[0].controls.insert(Param::Bypass, 1.);
    assert_eq!(measure(&node, 48000, 2100.), 0.);
}

#[test]
fn cuts_keep_their_corner_as_slope_changes_and_notch_nulls_the_center() {
    for shape in [EqShape::LowCut, EqShape::HighCut] {
        let mut node = flat(shape, 0.);
        for slope in 0..4 {
            node.bands[0].controls.insert(Param::EqSlope, slope as f64);
            let stop = if shape == EqShape::LowCut {
                750.
            } else {
                3000.
            };
            let measured = measure(&node, 96000, stop);
            assert!(
                (measured + 12. * (slope + 1) as f64).abs() < 0.75,
                "{measured}"
            );
            assert!((measure(&node, 96000, 1500.) + 3.0103).abs() < 0.02);
        }
    }
    let notch = flat(EqShape::Notch, 4.);
    assert!(measure(&notch, 48000, 1500.) < -100.);
}

#[test]
fn linked_dynamics_follow_only_the_selected_range_then_recover_and_recombine() {
    for range in [-9., 7.] {
        let mut node = flat(EqShape::Bell, 0.);
        let band = &mut node.bands[0].controls;
        band.insert(Param::EqRange, range);
        band.insert(Param::EqQ, 15.);
        band.insert(Param::EqThreshold, -24.);
        let mut splitter = Splitter::for_node(&Project::new("Monitor"), &node, 48000);
        for (amplitude, hz, expected) in [
            (0.01, 1500., 0.),
            (0.75, 6000., 0.),
            (0.75, 1500., range),
            (0.01, 1500., 0.),
        ] {
            let mut power = [0.; 2];
            for i in 0..48000 {
                let x = [
                    amplitude * tone(48000, hz, i),
                    -0.003 * tone(48000, 1500., i),
                ];
                let (a, b) = splitter.process(x, Effect::Eq, &node, false);
                for ch in 0..2 {
                    assert!((a[ch] + b[ch] - x[ch]).abs() < 1e-6);
                }
                if i > 43200 {
                    power[0] += f64::from(x[1]).powi(2);
                    power[1] += f64::from(a[1]).powi(2);
                }
            }
            let measured = 10. * (power[1] / power[0]).log10();
            assert!(
                (measured - expected).abs() < 0.05,
                "{range}/{amplitude}/{hz}: {measured} vs {expected}"
            );
        }
    }
}

#[test]
fn response_matches_filtered_tones_across_shapes_and_output_rates() {
    for rate in [8000, 44_100, 48_000, 96_000] {
        for shape in EqShape::ALL {
            for gain in [-7., 6.] {
                let mut node = flat(shape, gain);
                let band = &mut node.bands[0].controls;
                band.insert(Param::EqSlope, 2.);
                if shape != EqShape::HighShelf {
                    band.insert(Param::EqQ, 1.8);
                }
                check_transfer(&node, rate);
            }
        }
        let mut original = flat(EqShape::HighShelf, -6.);
        original.controls.insert(Param::EqCutBypass, 0.);
        original.controls.insert(Param::EqShelfBypass, 0.);
        original.controls.insert(Param::HighShelf, 7.);
        check_transfer(&original, rate);
    }
}

fn check_transfer(node: &Node, rate: u32) {
    let response = crate::EqResponse::new(
        node,
        rate,
        |target| match target {
            Target::Node(_, key) => node.controls[&key],
            Target::Band(_, _, key) => node.bands[0].controls[&key],
            _ => unreachable!(),
        },
        |_| 0.,
    );
    for hz in [600., 1500., 2600.] {
        let measured = measure(node, rate, hz);
        let plotted = response.gain_db(hz);
        assert!(
            (measured - plotted).abs() < 0.02 || measured.max(plotted) < -100.,
            "{rate} Hz, {hz} Hz, shape {}: measured {measured}, plotted {plotted}",
            node.bands[0].controls[&Param::EqShape]
        );
    }
}

#[derive(Default)]
struct TwoTones(usize);

impl crate::Instrument for TwoTones {
    fn layout(&self) -> crate::Layout {
        crate::Layout::Stereo
    }
    fn note_on(&mut self, _: u8, _: u8, _: f32, _: f32) {}
    fn note_off(&mut self, _: u8) {}
    fn active_voices(&self) -> u32 {
        1
    }
    fn reset(&mut self) {
        self.0 = 0;
    }
    fn render(&mut self, frames: &mut [[f32; 2]]) {
        for sample in frames {
            let x = 0.35 * tone(48_000, 600., self.0) + 0.2 * tone(48_000, 2200., self.0);
            *sample = [x, -x];
            self.0 += 1;
        }
    }
}

fn tone_graph(kind: NodeKind) -> (Project, crate::EffectListen) {
    let (mut project, _, source) = crate::fixtures::reference();
    let mut node = Node::new(kind, "Filter", 0., 0.);
    node.controls.insert(Param::EqCutBypass, 1.);
    node.controls.insert(Param::EqShelfBypass, 1.);
    let mut bell = EqBand::new(EqShape::Bell, 600., -8.);
    bell.controls.insert(Param::EqQ, 14.);
    let target = crate::EffectListen {
        node: node.id,
        effect: Effect::Eq,
        band: Some(bell.id),
    };
    node.bands.push(bell);
    project.connections.retain(|c| c.from != source);
    project.connections.extend([
        Connection::new(project.node(source).unwrap(), Port::Out, &node, 0),
        Connection::new(
            &node,
            if kind == NodeKind::Splitter {
                Port::A
            } else {
                Port::Out
            },
            project.master(),
            0,
        ),
    ]);
    project.nodes.push(node);
    (project, target)
}

fn level(samples: &[[f32; 2]], hz: f64) -> f64 {
    let (sin, cos) = samples
        .iter()
        .enumerate()
        .fold((0., 0.), |(sin, cos), (i, sample)| {
            let (s, c) = (TAU * hz * i as f64 / 48_000.).sin_cos();
            (
                sin + f64::from(sample[0]) * s,
                cos + f64::from(sample[0]) * c,
            )
        });
    2. * sin.hypot(cos) / samples.len() as f64
}

#[test]
fn held_bell_solo_isolates_the_target_tone_and_release_recovers_the_mix() {
    use crate::render::{Plan, Player};
    const RATE: u32 = 48_000;
    let size = RATE as usize / 5;
    for kind in [NodeKind::Effect(Effect::Eq), NodeKind::Splitter] {
        let (project, target) = tone_graph(kind);
        let create = || {
            Player::new(
                Plan::with_factory(&project, RATE, None, |_| {
                    Ok(Some(Box::<TwoTones>::default()))
                })
                .unwrap(),
            )
        };
        let mut reference = create();
        let mut solo = create();
        reference.play();
        solo.play();
        solo.listen_effect(Some(target));
        let mut programme = vec![[0.; 2]; size];
        let mut heard = programme.clone();
        for _ in 0..2 {
            no_heap(|| {
                solo.render(&mut heard, &mut ()).unwrap();
                reference.render(&mut programme, &mut ()).unwrap();
            });
        }
        assert!((level(&heard, 600.) - 0.35).abs() < 0.002);
        assert!(level(&heard, 2200.) < 0.006);
        assert!((level(&programme, 600.) - 0.35 * 10f64.powf(-8. / 20.)).abs() < 0.002);
        assert!((level(&programme, 2200.) - 0.2).abs() < 0.002);
        solo.listen_effect(None);
        no_heap(|| solo.render(&mut heard, &mut ()).unwrap());
        reference.render(&mut programme, &mut ()).unwrap();
        assert_eq!(heard, programme);
    }
}

#[test]
fn equalizer_spectra_publish_measured_input_output_peaks_and_movement() {
    use crate::{
        Analysis, BLOCK,
        analysis::{Feed, Levels, SpectrumReader},
        render::{Plan, Player},
    };
    use std::time::{Duration, Instant};

    let (mut project, target) = tone_graph(NodeKind::Splitter);
    let node = node_mut(&mut project, target.node);
    let band = &mut node.bands[0];
    let band_id = band.id;
    band.controls.insert(Param::Gain, 0.);
    band.controls.insert(Param::EqRange, -8.);
    let mut live = Player::new(
        Plan::with_factory(&project, 48_000, None, |_| {
            Ok(Some(Box::<TwoTones>::default()))
        })
        .unwrap(),
    );
    live.play();
    let (mut feed, rx) = Feed::channel(2048);
    let reader = SpectrumReader::start(48_000, rx).unwrap();
    feed.select(Analysis::Equalizer(target.node));
    let mut levels = Levels::new(&project, 48_000);
    let mut out = [[0.; 2]; BLOCK];
    for _ in 0..112 {
        no_heap(|| {
            live.render(&mut out, &mut levels.observe(&mut feed))
                .unwrap()
        });
    }
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        if let Some(reading) = reader.equalizer(feed.epoch())
            && !reading.input_db.is_empty()
            && !reading.output_db.is_empty()
        {
            assert_eq!(reading.node, target.node);
            assert!(reading.peaks.iter().any(|peak| (peak.hz - 600.).abs() < 2.));
            assert!(
                reading
                    .peaks
                    .iter()
                    .any(|peak| (peak.hz - 2200.).abs() < 2.)
            );
            assert!((reading.movement_db[&band_id] + 8.).abs() < 0.01);
            let bin = |hz: f32| ((hz / 20.).log10() * 21.).round() as usize;
            let filtered = |hz| reading.output_db[bin(hz)] - reading.input_db[bin(hz)];
            assert!((filtered(600.) + 8.).abs() < 0.1);
            assert!(filtered(2200.).abs() < 0.03);
            break;
        }
        assert!(
            Instant::now() < deadline,
            "the spectrum worker did not publish aligned EQ taps"
        );
        std::thread::sleep(Duration::from_millis(4));
    }
    feed.select(Analysis::All);
    assert!(reader.equalizer(feed.epoch()).is_none());
}

#[test]
fn continuous_eq_edits_keep_the_same_live_voice_and_never_allocate_in_processing() {
    use crate::{
        BLOCK,
        render::{Plan, Player, Recordings, Score},
    };
    use std::time::Instant;

    let (mut project, target) = tone_graph(NodeKind::Effect(Effect::Eq));
    let eq = node_mut(&mut project, target.node);
    let main = target.band.unwrap();
    for hz in [125., 250., 500., 1000., 2000., 4000., 8000.] {
        let mut band = EqBand::new(EqShape::Bell, hz, 1.);
        band.controls.insert(Param::EqRange, -3.);
        eq.bands.push(band);
    }
    let automation = Target::Band(target.node, eq.bands[4].id, Param::Gain);
    let mut curve = Curve::new(automation, 1.);
    curve.points.push(Point::new(Time::ONE, 4.));
    project.curves.push(curve);
    let mut player = Player::new(
        Plan::with_factory(&project, 48_000, None, |_| {
            Ok(Some(Box::<TwoTones>::default()))
        })
        .unwrap(),
    );
    player.play();
    let mut output = [[0.; 2]; BLOCK];
    let mut prep_us = Vec::new();
    let mut callback_us = Vec::new();
    player.render(&mut output, &mut ()).unwrap();
    let media = Recordings::default();
    for step in 0..240 {
        let mut next = project.clone();
        let node = node_mut(&mut next, target.node);
        let band = node.bands.iter_mut().find(|band| band.id == main).unwrap();
        band.controls
            .insert(Param::Frequency, 300. + f64::from(step) * 8.);
        let start = Instant::now();
        let mut score = Score::revision(&project, &next, 48_000, &media).unwrap();
        prep_us.push(start.elapsed().as_micros());
        let start = Instant::now();
        no_heap(|| {
            player.refresh(&mut score).unwrap();
            player.render(&mut output, &mut ()).unwrap();
        });
        callback_us.push(start.elapsed().as_micros());
        assert_eq!(
            player.position(),
            f64::from(step + 2) * BLOCK as f64 / 96000.
        );
        assert!(output.iter().all(|sample| sample[0].is_finite()));
        project = next;
    }
    prep_us.sort_unstable();
    callback_us.sort_unstable();
    eprintln!(
        "240 score refreshes, eight EQ bands, 128 frames at 48 kHz. Preparation p50={} μs p95={} μs. Refresh + render p50={} μs p95={} μs max={} μs.",
        prep_us[120], prep_us[227], callback_us[120], callback_us[227], callback_us[239],
    );
}

#[test]
fn dynamic_gain_and_separate_band_automation_follow_independent_inputs() {
    use crate::render::{Plan, Player};

    let (mut project, target) = tone_graph(NodeKind::Effect(Effect::Eq));
    let node = node_mut(&mut project, target.node);
    node.bands[0].controls.insert(Param::Gain, 0.);
    node.bands[0].controls.insert(Param::EqRange, -8.);
    let mut automated = EqBand::new(EqShape::Bell, 2200., 0.);
    automated.controls.insert(Param::EqQ, 14.);
    let gain = Target::Band(node.id, automated.id, Param::Gain);
    node.bands.push(automated);
    let mut curve = Curve::new(gain, 0.);
    curve.points.extend([
        Point::new(Time::new(1, 8), 0.),
        Point::new(Time::new(1, 4), 6.),
    ]);
    project.curves.push(curve);
    let mut player = Player::new(
        Plan::with_factory(&project, 48_000, None, |_| {
            Ok(Some(Box::<TwoTones>::default()))
        })
        .unwrap(),
    );
    player.play();
    let mut out = vec![[0.; 2]; 33_600];
    no_heap(|| player.render(&mut out, &mut ()).unwrap());
    let before = &out[4800..9600];
    let after = &out[28_800..33_600];
    let dynamic = 0.35 * 10f64.powf(-8. / 20.);
    assert!((level(before, 600.) - dynamic).abs() < 0.003);
    assert!((level(after, 600.) - dynamic).abs() < 0.003);
    assert!((level(before, 2200.) - 0.2).abs() < 0.002);
    assert!((level(after, 2200.) - 0.2 * 10f64.powf(6. / 20.)).abs() < 0.003);
}

#[cfg(feature = "registry-fixtures")]
#[test]
fn band_solo_follows_the_modulated_frequency_after_live_reordering() {
    use crate::render::{Plan, Player, Recordings, Score};

    let (mut project, listen) = tone_graph(NodeKind::Splitter);
    let node = node_mut(&mut project, listen.node);
    node.bands.push(EqBand::default());
    let target = Target::Band(node.id, listen.band.unwrap(), Param::Frequency);
    let mut source = Node::new(
        NodeKind::ModulationFixture {
            audio: false,
            bipolar: false,
        },
        "Sweep",
        0.,
        0.,
    );
    source.controls.insert(Param::FixtureLevel, 1.);
    let spec = Param::Frequency.spec();
    let depth = (2200. - 600.) / (spec.max - spec.min);
    let cable = Connection::modulation(&source, node, target, depth);
    project.connections.push(cable);
    project.nodes.push(source);
    let mut live = Player::new(
        Plan::with_factory(&project, 48_000, None, |_| {
            Ok(Some(Box::<TwoTones>::default()))
        })
        .unwrap(),
    );
    live.play();
    live.listen_effect(Some(listen));
    let mut out = vec![[0.; 2]; 9600];
    live.render(&mut out, &mut ()).unwrap();
    let mut reordered = project.clone();
    node_mut(&mut reordered, listen.node).bands.reverse();
    let mut score = Score::revision(&project, &reordered, 48_000, &Recordings::default()).unwrap();
    no_heap(|| {
        live.refresh(&mut score).unwrap();
        live.render(&mut out, &mut ()).unwrap();
    });
    assert!(live.playing);
    assert!((level(&out, 2200.) - 0.2).abs() < 0.002);
    assert!(level(&out, 600.) < 0.008);
}

#[cfg(feature = "registry-fixtures")]
#[test]
fn eq_solo_uses_modulated_master_gain_before_the_limiter_lookahead() {
    use crate::{
        dsp::master_limiter::MasterLimiter,
        fixtures::automation,
        render::{Plan, Player},
    };

    let (mut project, listen) = tone_graph(NodeKind::Splitter);
    let master = project.master().id;
    let volume = Target::Node(master, Param::Volume);
    let jump = Time::new(1, 100);
    automation(
        &mut project,
        volume,
        &[(Time::ZERO, -6.), (jump, -6.), (jump, -12.)],
    );
    let mut source = Node::new(
        NodeKind::ModulationFixture {
            audio: false,
            bipolar: false,
        },
        "Master movement",
        0.,
        0.,
    );
    source.controls.insert(Param::FixtureLevel, 0.5);
    project.connections.push(Connection::modulation(
        &source,
        project.master(),
        volume,
        0.25,
    ));
    project.nodes.push(source);

    let latency = MasterLimiter::new(48_000).latency();
    let create = |project: &Project, solo: bool| {
        let plan = Plan::with_factory(project, 48_000, None, |_| {
            Ok(Some(Box::<TwoTones>::default()))
        })
        .unwrap();
        let mut player = Player::new(plan);
        player.play();
        player.listen_effect(solo.then_some(listen));
        player
    };

    let mut dry_solo = create(&project, true);
    let mut expected = vec![[0.; 2]; 2048];
    dry_solo.render(&mut expected, &mut ()).unwrap();
    node_mut(&mut project, master).controls.extend([
        (Param::Limiter, 1.),
        (Param::LimiterDrive, 20.),
        (Param::LimiterCeiling, -10.),
    ]);
    let mut player = create(&project, true);
    let mut reference = create(&project, false);
    let mut heard = vec![[0.; 2]; expected.len() + latency];
    let mut normal = heard.clone();
    no_heap(|| {
        for block in heard.chunks_mut(71) {
            player.render(block, &mut ()).unwrap();
        }
        for block in normal.chunks_mut(103) {
            reference.render(block, &mut ()).unwrap();
        }
    });
    assert!(heard[..latency].iter().all(|frame| *frame == [0.; 2]));
    assert_eq!(heard[latency..], expected);
    assert_ne!(heard, normal);

    player.listen_effect(None);
    no_heap(|| player.render(&mut heard, &mut ()).unwrap());
    reference.render(&mut normal, &mut ()).unwrap();
    assert_eq!(heard, normal);
}
