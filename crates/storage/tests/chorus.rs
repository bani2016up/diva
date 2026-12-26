use diva_domain::{Command::*, *};
use diva_storage::*;
use std::{f64::consts::TAU, fs};
use tempfile::tempdir;

fn collect_chord(files: &mut ProjectFiles) -> Asset {
    let folder = tempdir().unwrap();
    let path = folder.path().join("Chord.wav");
    let frames = 24_000_u32;
    let size = frames * 4;
    let mut wav = b"RIFF".to_vec();
    wav.extend((36 + size).to_le_bytes());
    wav.extend(b"WAVEfmt \x10\0\0\0\x01\0\x02\0");
    wav.extend(48_000_u32.to_le_bytes());
    wav.extend(192_000_u32.to_le_bytes());
    wav.extend(b"\x04\0\x10\0data");
    wav.extend(size.to_le_bytes());
    for i in 0..frames {
        let t = f64::from(i) / 48_000.;
        let chord = [164.81, 196., 246.94].map(|hz| (TAU * hz * t).cos());
        for channel in [chord[0] + chord[1], chord[0] + chord[2]] {
            wav.extend(((channel * 4500. * (1. - 2. * t)) as i16).to_le_bytes());
        }
    }
    fs::write(&path, wav).unwrap();
    files.collect_recording(&path).unwrap()
}

fn controls(effect: Effect, label: &str) -> Param {
    *effect
        .params()
        .iter()
        .find(|p| p.spec().name == label)
        .unwrap()
}

#[test]
fn chorus_automation_reopens_and_live_playback_matches_wav_export() {
    for id in ["chorus-classic", "chorus-ensemble"] {
        let effect = Effect::ALL
            .into_iter()
            .find(|fx| fx.info().id == id)
            .unwrap();
        let mut files = ProjectFiles::scratch();
        let asset = collect_chord(&mut files);
        let project = Project::new("Chorus chord");
        let player = Node::new(NodeKind::AudioPlayer, "Chord", 0., 0.);
        let chorus = Node::new(NodeKind::Effect(effect), effect.info().name, 0., 0.);
        let target = |label| Target::Node(chorus.id, controls(effect, label));
        let end = Time::new(1, 4);
        let mut session = Session::new(project.clone()).unwrap();
        session
            .execute(Compound(vec![
                AddNode(player.clone()),
                AddNode(chorus.clone()),
                Connect(Connection::new(&player, Port::Out, &chorus, 0)),
                Connect(Connection::new(&chorus, Port::Out, project.master(), 0)),
                SetTempo(120.),
                SetRecordings(player.id, vec![asset.id], vec![asset.clone()]),
                AddAudioPlacement(AudioPlacement::new(player.id, asset.id, Time::ZERO, end)),
                AddCurve(target("Rate")),
                SetPoint(target("Rate"), Time::new(1, 8), 0.0625),
                AddCurve(target("Depth")),
                SetPoint(target("Depth"), Time::ZERO, 25.),
                SetPoint(target("Depth"), end, 92.),
            ]))
            .unwrap();
        let active = session.snapshot();
        session
            .execute(SetValue(Target::Node(chorus.id, Param::Bypass), 1.))
            .unwrap();
        let bypassed = session.snapshot();
        assert!(session.undo());
        assert_eq!(session.project(), active.as_ref());
        session.execute(SetValue(target("Mix"), 0.)).unwrap();
        let zero = session.snapshot();
        assert!(session.undo());
        session.execute(SetValue(target("Mix"), 100.)).unwrap();
        let wet = session.snapshot();
        session
            .execute(Connect(Connection::new(
                &player,
                Port::Out,
                project.master(),
                0,
            )))
            .unwrap();
        let parallel = session.snapshot();
        assert!(session.undo());
        assert!(session.undo());

        let folder = tempdir().unwrap();
        files
            .save_as(session.project(), folder.path(), "Chorus")
            .unwrap();
        let (reopened, project) = ProjectFiles::open(files.root().unwrap()).unwrap();
        assert_eq!(project, *active);
        let paths = reopened.check(&project).render_paths();
        for rate in [44_100, 48_000] {
            let path = folder.path().join(format!("{id}-{rate}.wav"));
            let options = ExportOptions {
                rate,
                format: WaveFormat::Float32,
                start: Time::ZERO,
                end,
                tail_seconds: 0.,
                ..ExportOptions::defaults(&project, &[])
            };
            let report = reopened
                .export(&project, &path, &options, ExportConsent::default(), |_| {
                    true
                })
                .unwrap();
            assert_eq!(report.frames, u64::from(rate) / 2);
            let mut wav = Vec::new();
            diva_engine::decode_recording(&path, |samples| wav.extend_from_slice(samples)).unwrap();
            let instruments = diva_vst3::Instruments::new();
            let mut live =
                diva_engine::Live::prepare(&project, &paths, &instruments, rate).unwrap();
            live.play();
            let mut live_pcm = vec![[0.; 2]; wav.len()];
            for block in live_pcm.chunks_mut(509) {
                live.read(block).unwrap();
            }
            assert_eq!(live_pcm, wav);
            let offline = |project| {
                let mut render =
                    diva_engine::Offline::new(project, &paths, rate, Time::ZERO, end, 0.).unwrap();
                let mut pcm = vec![[0.; 2]; wav.len()];
                for block in pcm.chunks_mut(127) {
                    assert_eq!(render.read(block).unwrap(), block.len());
                }
                pcm
            };
            let dry = offline(&bypassed);
            assert_eq!(dry, offline(&zero));
            assert_ne!(dry, wav);
            let parallel_pcm = offline(&parallel);
            assert_eq!(dry[0], parallel_pcm[0]);
            for ((input, chorused), combined) in
                dry.into_iter().zip(offline(&wet)).zip(parallel_pcm)
            {
                for channel in 0..2 {
                    assert!((input[channel] + chorused[channel] - combined[channel]).abs() < 1e-7);
                }
            }
        }
    }
}
