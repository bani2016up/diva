use super::{Frame, PatchPaths, Plan, Player};
use crate::{
    AudioStatus, Instrument, Layout, MasterMeter,
    fixtures::{automation, collected, node_mut, reference},
    live::{Action, Controller, Edit},
    live_tests::no_heap,
    render_tests::plan_at_rate,
};
use diva_domain::{Connection, Node, NodeKind, Param, Port, Project, Target, Time};
use std::f64::consts::{PI, TAU};

fn set(p: &mut Project, key: Param, value: f64) {
    let master = p.master().id;
    let node = node_mut(p, master);
    node.sync.remove(&key);
    node.controls.insert(key, value);
}

fn render(player: &mut Player, count: usize) -> Vec<Frame> {
    let mut frames = vec![[0.; 2]; count];
    no_heap(|| player.render(&mut frames, &mut ()).unwrap());
    frames
}

struct Signal(Vec<Frame>, usize);

impl Instrument for Signal {
    fn layout(&self) -> Layout {
        Layout::Stereo
    }
    fn note_on(&mut self, _: u8, _: u8, _: f32, _: f32) {}
    fn note_off(&mut self, _: u8) {}
    fn active_voices(&self) -> u32 {
        1
    }
    fn reset(&mut self) {
        self.1 = 0;
    }
    fn render(&mut self, out: &mut [Frame]) {
        for frame in out {
            *frame = self.0.get(self.1).copied().unwrap_or_default();
            self.1 += 1;
        }
    }
}

fn process(p: &Project, rate: u32, signal: &[Frame], block: usize) -> Vec<Frame> {
    let plan = Plan::with_factory(p, rate, None, |_| {
        Ok(Some(Box::new(Signal(signal.to_vec(), 0))))
    })
    .unwrap();
    let mut player = Player::new(plan);
    player.play();
    let latency = (rate as usize * 5 + 500) / 1000;
    let mut output = vec![[0.; 2]; latency + signal.len()];
    for frames in output.chunks_mut(block) {
        no_heap(|| player.render(frames, &mut ()).unwrap());
    }
    assert!(output[..latency].iter().all(|f| *f == [0.; 2]));
    output.split_off(latency)
}

// Independent 32x, 96-tap Hann-windowed reconstruction. Inspect both
// zero-padded boundaries as well as every interval inside the signal.
fn reconstructed_db(frames: &[Frame]) -> f64 {
    let mut padded = vec![[0.; 2]; 95];
    padded.extend_from_slice(frames);
    padded.extend([[0.; 2]; 95]);
    let mut peak = 0_f64;
    for phase in 0..32 {
        let taps: [f64; 96] = std::array::from_fn(|i| {
            let t = PI * (i as f64 - 47. - phase as f64 / 32.);
            if t == 0. {
                1.
            } else {
                t.sin() / t * 0.5 * (1. + (t / 48.).cos())
            }
        });
        for window in padded.windows(taps.len()) {
            let mut l = 0.;
            let mut r = 0.;
            for (&[a, b], &tap) in window.iter().zip(&taps) {
                l += f64::from(a) * tap;
                r += f64::from(b) * tap;
            }
            peak = peak.max(l.abs()).max(r.abs());
        }
    }
    20. * peak.log10()
}

#[test]
fn limiter_bounds_independently_reconstructed_peaks_and_links_stereo() {
    let (mut p, _, _) = reference();
    set(&mut p, Param::Limiter, 1.);
    for rate in [44_100, 48_000] {
        for fixture in ["intersample", "impulses", "bass", "dense"] {
            let signal: Vec<Frame> = (0..2048)
                .map(|i| {
                    let sine = |hz: f64| (TAU * hz * i as f64 / rate as f64).sin();
                    let x = match fixture {
                        "intersample" => {
                            if i % 4 < 2 {
                                0.78
                            } else {
                                -0.78
                            }
                        }
                        "impulses" if matches!(i, 0 | 850 | 2047) => 2.,
                        "impulses" => 0.,
                        "bass" => 1.4 * sine(52.),
                        _ => {
                            0.9 * sine(70.)
                                + 0.6 * sine(419.)
                                + 0.5 * sine(990.)
                                + 0.5 * sine(5780.)
                                + 0.4 * sine(14213.)
                        }
                    } as f32;
                    [-0.5 * x, x]
                })
                .collect();
            let out = process(&p, rate, &signal, 257);
            assert_eq!(out, process(&p, rate, &signal, 17));
            assert!(out.iter().all(|&[l, r]| l == -0.5 * r));
            let independent = reconstructed_db(&out);
            let mut meter = MasterMeter::new(rate);
            meter.push(&out);
            let measured = meter.finish().true_peak_db[1];
            eprintln!(
                "{fixture} @ {rate}: {independent:.3} dBTP independent, {measured:.3} dBTP Diva"
            );
            assert!(
                (-1.8..=-0.95).contains(&independent),
                "{fixture}: {independent}"
            );
            assert!(measured <= -0.95);
            if fixture == "impulses" {
                assert!(out[0][1] > 0.8 && out[2047][1] > 0.8);
            }
        }
    }
}

#[test]
fn limiter_follows_master_volume_and_exact_mode_automation_after_parallel_sum() {
    let (mut p, _, instrument) = reference();
    let extra = Node::new(NodeKind::Blender, "Parallel", 0., 0.);
    p.connections.extend([
        Connection::new(p.node(instrument).unwrap(), Port::Out, &extra, 0),
        Connection::new(&extra, Port::Out, p.master(), 0),
    ]);
    p.nodes.push(extra);
    let mut dry = Player::new(plan_at_rate(&p, 48_000));
    dry.play();
    assert_eq!(render(&mut dry, 1), [[2., -1.]]);
    set(&mut p, Param::Volume, -20.);
    set(&mut p, Param::LimiterDrive, 20.);
    set(&mut p, Param::LimiterCeiling, -6.);
    let mode = Target::Node(p.master().id, Param::Limiter);
    automation(
        &mut p,
        mode,
        &[
            (Time::ZERO, 0.),
            (Time::new(1, 1000), 1.),
            (Time::new(1, 100), 2.),
        ],
    );
    let mut live = Player::new(plan_at_rate(&p, 48_000));
    live.play();
    let out = render(&mut live, 1440);
    assert_eq!(&out[240..336], &[[0.2, -0.1]; 96]);
    assert!(
        out[336..1200]
            .iter()
            .all(|&[l, r]| (0.35..=0.502).contains(&l) && l == -2. * r)
    );
    assert_eq!(&out[1200..], &[[0.2, -0.1]; 240]);
    live.seek(Time::ZERO);
    assert_eq!(render(&mut live, out.len()), out);
    live.stop();
    assert_eq!(render(&mut live, 480), [[0.; 2]; 480]);
    live.play();
    assert_eq!(render(&mut live, out.len()), out);
}

#[test]
fn limiter_release_follows_tempo_and_free_milliseconds() {
    let (mut p, _, _) = reference();
    set(&mut p, Param::Limiter, 1.);
    let mut input = vec![[0.1, 0.]; 7200];
    input[0] = [3., 0.];
    let quick = process(&p, 48_000, &input, 73);
    p.bpm = 60.;
    let slow = process(&p, 48_000, &input, 73);
    assert!(slow[4800][0] < quick[4800][0]);
    set(&mut p, Param::LimiterRelease, 125.);
    assert_eq!(quick, process(&p, 48_000, &input, 73));
}

#[test]
fn limiter_publishes_actual_reduction_and_resets_without_heap_work() {
    let root = tempfile::tempdir().unwrap();
    let (mut p, _, inst) = reference();
    let path = collected(&mut p, inst, root.path());
    let patches = PatchPaths::from([(inst, path)]);
    let (mut ui, mut audio) = Controller::channel(48_000).unwrap();
    let mut status = AudioStatus::default();
    ui.update(&p, &patches).unwrap();
    set(&mut p, Param::Limiter, 1.);
    set(&mut p, Param::LimiterDrive, 24.);
    set(&mut p, Param::LimiterCeiling, -9.);
    assert_eq!(ui.update(&p, &patches).unwrap(), Edit::Plan);
    ui.action(Action::Play);
    let mut out = [[0.; 2]; 6144];
    no_heap(|| audio.render(&mut out));
    ui.poll(&mut status);
    assert_eq!(status.programme.frames, 6144 - 240);
    assert!(status.programme.reduction_db[0] > 3.);
    assert!(status.programme.reduction_db[1] > 3.);
    assert!(status.programme.true_peak_db[0] <= -8.95);
    set(&mut p, Param::Limiter, 2.);
    assert_eq!(ui.update(&p, &patches).unwrap(), Edit::Score);
    no_heap(|| audio.render(&mut out));
    ui.poll(&mut status);
    assert!(status.playing);
    assert_eq!(status.programme.reduction_db[0], 0.);
    assert!(status.programme.reduction_db.iter().any(|&db| db > 3.));
    ui.action(Action::ResetMeter);
    no_heap(|| audio.render(&mut out));
    ui.poll(&mut status);
    assert!(status.programme.reduction_db.iter().all(|&db| db == 0.));
}

#[cfg(feature = "registry-fixtures")]
#[test]
fn limiter_adds_lookahead_once_after_aligned_feeds_and_drains_a_short_last_note() {
    let (mut p, _, instrument) = reference();
    p.patterns[0].notes[1].start = Time::new(95_992, 96_000);
    p.patterns[0].notes[1].duration = Time::new(8, 96_000);
    let mut fx = Node::new(
        NodeKind::Effect(diva_domain::Effect::Hollow),
        "Latency",
        0.,
        0.,
    );
    fx.controls.insert(Param::Bypass, 1.);
    p.connections.extend([
        Connection::new(p.node(instrument).unwrap(), Port::Out, &fx, 0),
        Connection::new(&fx, Port::Out, p.master(), 0),
    ]);
    p.nodes.push(fx);
    set(&mut p, Param::Limiter, 1.);
    set(&mut p, Param::Volume, -20.);
    let mode = Target::Node(p.master().id, Param::LimiterDrive);
    automation(
        &mut p,
        mode,
        &[
            (Time::ZERO, 0.),
            (Time::new(191_996, 96_000), 0.),
            (Time::new(191_996, 96_000), 6.),
        ],
    );
    let mut live = Player::new(plan_at_rate(&p, 48_000));
    live.seek(Time::new(191_992, 96_000));
    live.play();
    let mut samples = [[f32::NAN; 2]; 265];
    for chunk in samples.chunks_mut(3) {
        no_heap(|| live.render(chunk, &mut ()).unwrap());
    }
    for (i, [l, r]) in samples.into_iter().enumerate() {
        let expected = match i {
            251..255 => 0.2,
            255..259 => 0.2 * crate::dsp::amplitude(6.),
            _ => 0.,
        };
        assert_eq!([l, r], [expected, -0.5 * expected], "frame {i}");
    }
    assert!(!live.active());
    assert_eq!(live.position(), 2.);
}

#[test]
#[ignore = "writes synthetic listening examples to DIVA_LIMITER_EXAMPLES"]
fn loudness_matched_master_examples() {
    let dir = std::path::PathBuf::from(std::env::var_os("DIVA_LIMITER_EXAMPLES").unwrap());
    std::fs::create_dir_all(&dir).unwrap();
    let (mut project, _, _) = reference();
    set(&mut project, Param::LimiterDrive, 10.);
    set(&mut project, Param::LimiterCeiling, -6.);
    for rate in [44_100, 48_000] {
        let signal: Vec<Frame> = (0..rate * 3)
            .map(|index| {
                let t = f64::from(index) / f64::from(rate);
                let burst = t % 0.43;
                let low = 0.16 * (TAU * 58. * t).sin();
                let tone = |hz: f64| 0.045 * (TAU * hz * t).cos();
                let hit = 0.72 * (TAU * 78. * burst).sin() * (-24. * burst).exp();
                let edge = (t / 0.015).min((3. - t) / 0.015).min(1.);
                [
                    ((low + hit + tone(438.) + tone(3120.) + tone(13741.)) * edge) as f32,
                    ((low + 0.88 * hit + tone(527.) + tone(2451.) - tone(12087.)) * edge) as f32,
                ]
            })
            .collect();
        let measure = |frames: &[Frame]| {
            let mut meter = MasterMeter::new(rate);
            meter.push(frames);
            meter.finish()
        };
        let mut takes = [(2., "bypass"), (1., "limited")].map(|(mode, name)| {
            set(&mut project, Param::Limiter, mode);
            let frames = process(&project, rate, &signal, 257);
            let reading = measure(&frames);
            (name, frames, reading)
        });
        // Use attenuation only. Keep at least 1 dBTP of playback headroom.
        let target = takes
            .iter()
            .map(|(_, _, meter)| {
                let tp = meter.true_peak_db[0].max(meter.true_peak_db[1]);
                meter.integrated.unwrap() - (tp + 1.).max(0.)
            })
            .fold(f32::INFINITY, f32::min);
        for (name, frames, raw) in &mut takes {
            let gain = crate::dsp::amplitude(f64::from(target - raw.integrated.unwrap()));
            for frame in frames.iter_mut() {
                *frame = frame.map(|v| v * gain);
            }
            let matched = measure(frames);
            let tp = |m: &crate::MasterReading| m.true_peak_db[0].max(m.true_peak_db[1]);
            assert!((matched.integrated.unwrap() - target).abs() <= 0.05);
            eprintln!(
                "{name} @ {rate}: raw {:.2} LUFS, {:.2} dBTP, matched {:.2} LUFS, {:.2} dBTP",
                raw.integrated.unwrap(),
                tp(raw),
                matched.integrated.unwrap(),
                tp(&matched)
            );
            let mut pcm = Vec::with_capacity(frames.len() * 8);
            for sample in frames.iter().flatten() {
                pcm.extend_from_slice(&sample.to_le_bytes());
            }
            std::fs::write(dir.join(format!("master-{name}-{rate}.f32le")), pcm).unwrap();
        }
    }
}
