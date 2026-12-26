use diva_domain::*;
use diva_storage::*;
use std::f64::consts::TAU;
use std::{fs, path::Path};
use tempfile::tempdir;

const RATE: u32 = 48_000;
const FRAMES: u32 = RATE * 4;

#[derive(Clone, Copy)]
enum Input {
    SweptTone,
    DrumLoop,
}

impl Input {
    fn name(self) -> &'static str {
        match self {
            Self::SweptTone => "swept-tone",
            Self::DrumLoop => "drum-loop",
        }
    }

    fn frame(self, i: u32) -> [f64; 2] {
        let t = f64::from(i) / f64::from(RATE);
        match self {
            Self::SweptTone => {
                let fade = (t / 0.02).min((4. - t) / 0.04).min(1.);
                let phase = TAU * (90. * t + 490. * t * t);
                let tone = (0.25 * phase.sin() + 0.075 * (2. * phase).sin()) * fade;
                [tone; 2]
            }
            Self::DrumLoop => {
                let beat = t * 2.;
                let step = beat.floor() as u32;
                let within = beat.fract() / 2.;
                let strike = (within / 0.002).min(1.);
                let noise = |frame: u32| {
                    let mut state = frame.wrapping_add(1).wrapping_mul(0x9E37_79B9);
                    state ^= state.rotate_right(13);
                    state = state.wrapping_mul(0x85EB_CA6B);
                    f64::from(state >> 8) / 8_388_608. - 1.
                };
                let burst = noise(i) - noise(i.wrapping_sub(1));
                let kick = if step.is_multiple_of(2) {
                    let phase = TAU * (45. * within + 3. * (1. - (-within * 32.).exp()));
                    0.48 * phase.sin() * (-within / 0.085).exp() * strike
                } else {
                    0.13 * burst * (-within / 0.06).exp() * strike
                        + 0.22 * (TAU * 170. * within).sin() * (-within / 0.045).exp() * strike
                };
                let tick = (t * 8.).fract() / 8.;
                let hat = 0.055 * burst * (-tick / 0.016).exp() * (tick / 0.001).min(1.);
                [kick + hat, kick + 0.55 * hat]
            }
        }
    }
}

fn source_wav(input: Input) -> Vec<u8> {
    let mut wav = b"RIFF".to_vec();
    wav.extend((36 + 4 * FRAMES).to_le_bytes());
    wav.extend(b"WAVEfmt \x10\0\0\0\x01\0\x02\0");
    wav.extend(RATE.to_le_bytes());
    wav.extend((RATE * 4).to_le_bytes());
    wav.extend(b"\x04\0\x10\0data");
    wav.extend((4 * FRAMES).to_le_bytes());
    for i in 0..FRAMES {
        for sample in input.frame(i) {
            wav.extend(((sample * 32767.).round() as i16).to_le_bytes());
        }
    }
    wav
}

fn fixture(dir: &Path, input: Input) -> (ProjectFiles, Project, Node) {
    let path = dir.join(format!("{}.wav", input.name()));
    fs::write(&path, source_wav(input)).unwrap();
    let mut files = ProjectFiles::scratch();
    let recording = files.collect_recording(&path).unwrap();
    let mut p = Project::new(input.name());
    p.bpm = 120.;
    let mut player = Node::new(NodeKind::AudioPlayer, "Exercise", 0., 0.);
    player.recordings.push(recording.id);
    p.audio_placements.push(AudioPlacement::new(
        player.id,
        recording.id,
        Time::ZERO,
        Time::bars(2),
    ));
    p.assets.push(recording);
    p.nodes.push(player.clone());
    p.connections
        .push(Connection::new(&player, Port::Out, p.master(), 0));
    (files, p, player)
}

fn route(p: &Project, player: &Node, effect: Effect) -> (Project, Node) {
    let mut p = p.clone();
    let mut fx = Node::new(NodeKind::Effect(effect), effect.info().name, 0., 0.);
    let key = effect.flanger_keys().unwrap();
    fx.controls.insert(
        key.feedback,
        if effect == Effect::Flanger { 33. } else { -18. },
    );
    p.connections = vec![
        Connection::new(player, Port::Out, &fx, 0),
        Connection::new(&fx, Port::Out, p.master(), 0),
    ];
    p.nodes.push(fx.clone());
    (p, fx)
}

fn output(files: &ProjectFiles, p: &Project, path: &Path, format: WaveFormat) -> Vec<u8> {
    let options = ExportOptions {
        end: Time::bars(2),
        rate: RATE,
        format,
        ..ExportOptions::defaults(p, &[])
    };
    let report = files
        .export(
            p,
            path,
            &options,
            ExportConsent {
                replace: true,
                ..Default::default()
            },
            |_| true,
        )
        .unwrap();
    assert_eq!(report.frames, u64::from(FRAMES));
    fs::read(path).unwrap()
}

fn samples(files: &ProjectFiles, p: &Project, dir: &Path) -> Vec<f32> {
    let wav = output(files, p, &dir.join("Float export.wav"), WaveFormat::Float32);
    let bytes = (FRAMES * 8) as usize;
    let data_offset = wav.len() - bytes;
    assert_eq!(&wav[..4], b"RIFF");
    assert_eq!(&wav[data_offset - 8..data_offset - 4], b"data");
    assert_eq!(
        &wav[data_offset - 4..data_offset],
        &(FRAMES * 8).to_le_bytes()
    );
    wav[data_offset..]
        .as_chunks::<4>()
        .0
        .iter()
        .map(|bytes| f32::from_le_bytes(*bytes))
        .collect()
}

fn close(a: &[f32], b: &[f32]) {
    assert_eq!(a.len(), b.len());
    let difference = a
        .iter()
        .zip(b)
        .map(|(&x, &y)| (x - y).abs())
        .fold(0., f32::max);
    assert!(difference < 4e-7, "peak error {difference}");
}

#[test]
fn flanger_wav_export_reopens_tracks_and_aligns_parallel_and_splitter_routes() {
    let dir = tempdir().unwrap();
    for effect in [Effect::Flanger, Effect::ThroughZeroFlanger] {
        let (mut files, original, source) = fixture(dir.path(), Input::DrumLoop);
        let (p, fx) = route(&original, &source, effect);
        let dry = samples(&files, &original, dir.path());
        let wet = samples(&files, &p, dir.path());
        assert_ne!(wet, dry);
        files.save_as(&p, dir.path(), effect.info().id).unwrap();
        let (files, p) = ProjectFiles::open(files.root().unwrap()).unwrap();
        assert_eq!(samples(&files, &p, dir.path()), wet);
        let mut session = Session::new(p).unwrap();
        session
            .execute(Command::SetValue(Target::Node(fx.id, Param::Bypass), 1.))
            .unwrap();
        close(&samples(&files, session.project(), dir.path()), &dry);
        assert!(session.undo());
        assert_eq!(samples(&files, session.project(), dir.path()), wet);

        let mut p = session.project().clone();
        p.connections
            .push(Connection::new(&source, Port::Out, p.master(), 0));
        let expected = wet.iter().zip(&dry).map(|(x, y)| x + y).collect::<Vec<_>>();
        close(&samples(&files, &p, dir.path()), &expected);

        let mut split = Node::new(NodeKind::Splitter, "Pair", 0., 0.);
        split
            .controls
            .insert(Param::Effect, effect.selector().unwrap() as f64);
        split
            .controls
            .extend(effect.params().iter().map(|key| (*key, fx.controls[key])));
        let blend = Node::new(NodeKind::Blender, "Sum", 0., 0.);
        p.nodes.retain(|node| node.id != fx.id);
        p.connections = vec![
            Connection::new(&source, Port::Out, &split, 0),
            Connection::new(&split, Port::A, &blend, 0),
            Connection::new(&split, Port::B, &blend, 0),
            Connection::new(&blend, Port::Out, p.master(), 0),
        ];
        p.nodes.extend([split, blend]);
        close(&samples(&files, &p, dir.path()), &dry);
    }
}

fn rms(samples: &[f32]) -> f64 {
    let power = samples.iter().map(|&x| f64::from(x).powi(2)).sum::<f64>();
    (power / samples.len() as f64).sqrt()
}

#[test]
fn flanger_examples_level_match_dry_classic_and_through_zero() {
    let dir = tempdir().unwrap();
    let output_dir = std::env::var_os("DIVA_FLANGER_EXAMPLES").map(std::path::PathBuf::from);
    if let Some(output_dir) = &output_dir {
        fs::create_dir_all(output_dir).unwrap();
    }
    let target_rms = 10_f64.powf(-24. / 20.);
    for input in [Input::SweptTone, Input::DrumLoop] {
        let (files, dry, source) = fixture(dir.path(), input);
        let classic = route(&dry, &source, Effect::Flanger).0;
        let through_zero = route(&dry, &source, Effect::ThroughZeroFlanger).0;
        for (name, mut p) in [
            ("dry", dry),
            ("classic", classic),
            ("through-zero", through_zero),
        ] {
            let trial = rms(&samples(&files, &p, dir.path()));
            let trim = 20. * (target_rms / trial).log10();
            assert!(Param::Volume.spec().accepts(trim));
            p.nodes[0]
                .controls
                .entry(Param::Volume)
                .and_modify(|v| *v += trim);
            let matched = samples(&files, &p, dir.path());
            assert!((rms(&matched) - target_rms).abs() < 1e-6);
            assert!(matched.iter().all(|x| x.abs() < 1.));
            if let Some(dir) = &output_dir {
                let path = dir.join(format!("{}-{name}.wav", input.name()));
                output(&files, &p, &path, WaveFormat::Pcm16);
            }
        }
    }
}
