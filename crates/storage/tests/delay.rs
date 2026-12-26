use diva_domain::{Command::*, *};
use diva_storage::*;
use std::fs;
use tempfile::tempdir;

fn collect_drums(files: &mut ProjectFiles) -> Asset {
    let dir = tempdir().unwrap();
    let path = dir.path().join("Drums.wav");
    let frames = 24_000u32;
    let size = frames * 4;
    let mut wave = b"RIFF".to_vec();
    wave.extend((36 + size).to_le_bytes());
    wave.extend(b"WAVEfmt \x10\0\0\0\x01\0\x02\0");
    wave.extend(48_000_u32.to_le_bytes());
    wave.extend(192_000_u32.to_le_bytes());
    wave.extend(b"\x04\0\x10\0data");
    wave.extend(size.to_le_bytes());
    for i in 0..frames {
        let t = (i % 6000) as f32 / 48_000.;
        let beat = 1. - 0.16 * (i / 6000) as f32;
        let body = (-66. * t).exp() * (std::f32::consts::TAU * 82. * t).sin();
        let edge = (-220. * t).exp() * (std::f32::consts::TAU * 3100. * t).sin();
        for sample in [0.28 * (body + edge * 0.45), 0.22 * (body - edge * 0.35)] {
            wave.extend(((beat * sample * 32767.) as i16).to_le_bytes());
        }
    }
    fs::write(&path, wave).unwrap();
    files.collect_recording(&path).unwrap()
}

#[test]
fn delay_automation_and_wav_tail_match_reopened_offline_render() {
    let mut files = ProjectFiles::scratch();
    let drums = collect_drums(&mut files);
    let p = Project::new("Drum echoes");
    let player = Node::new(NodeKind::AudioPlayer, "Drums", 0., 0.);
    let fx = Node::new(NodeKind::Effect(Effect::TapeDelay), "Tape Delay", 0., 0.);
    let keys = Effect::TapeDelay.delay_parameters().unwrap();
    let target = |key| Target::Node(fx.id, key);
    let end = Time::new(1, 4);
    let mut session = Session::new(p.clone()).unwrap();
    session
        .execute(Compound(vec![
            AddNode(player.clone()),
            AddNode(fx.clone()),
            Connect(Connection::new(&player, Port::Out, &fx, 0)),
            Connect(Connection::new(&fx, Port::Out, p.master(), 0)),
            SetTempo(120.),
            SetRecordings(player.id, vec![drums.id], vec![drums.clone()]),
            AddAudioPlacement(AudioPlacement::new(player.id, drums.id, Time::ZERO, end)),
            SetValue(target(keys.mix), 58.),
            SetValue(target(keys.stereo), 2.),
            SetDivision(target(keys.time), Division::try_from([1, 8]).unwrap()),
            SetDivision(
                target(keys.right_time),
                Division::try_from([3, 16]).unwrap(),
            ),
            SetValue(target(keys.mod_depth), 100. * 1.25 / 12.),
            SetValue(target(keys.feedback), 69.),
            AddCurve(target(keys.time)),
            SetPoint(target(keys.time), Time::new(1, 8), 0.0625),
            AddCurve(target(keys.high_cut)),
            SetPoint(target(keys.high_cut), Time::ZERO, 11_000.),
            SetPoint(target(keys.high_cut), Time::new(7, 32), 2_500.),
        ]))
        .unwrap();
    let snapshot = session.snapshot();
    session
        .execute(SetValue(target(Param::Bypass), 1.))
        .unwrap();
    let bypassed = session.snapshot();
    assert!(session.undo());
    assert_eq!(session.project(), snapshot.as_ref());

    let dir = tempdir().unwrap();
    files
        .save_as(session.project(), dir.path(), "Portable")
        .unwrap();
    let (reopened, project) = ProjectFiles::open(files.root().unwrap()).unwrap();
    assert_eq!(&project, snapshot.as_ref());
    let tail_seconds = 0.75;
    for rate in [44_100, 48_000] {
        let options = ExportOptions {
            rate,
            format: WaveFormat::Float32,
            start: Time::ZERO,
            end,
            tail_seconds,
            ..ExportOptions::defaults(&project, &[])
        };
        let path = dir.path().join(format!("Echo-{rate}.wav"));
        let report = reopened
            .export(&project, &path, &options, ExportConsent::default(), |_| {
                true
            })
            .unwrap();
        assert_eq!(report.frames, u64::from(rate) * 5 / 4);
        let mut wav = Vec::new();
        diva_engine::decode_recording(&path, |chunk| wav.extend_from_slice(chunk)).unwrap();
        let tail = rate as usize / 2;
        assert!(
            wav[tail..]
                .iter()
                .flatten()
                .any(|sample| sample.abs() > 0.01)
        );
        let paths = reopened.check(&project);
        let paths = paths.render_paths();
        for block in [31, 271, 1024] {
            let mut offline =
                diva_engine::Offline::new(&project, &paths, rate, Time::ZERO, end, tail_seconds)
                    .unwrap();
            let mut expected = vec![[0.; 2]; wav.len()];
            for chunk in expected.chunks_mut(block) {
                assert_eq!(offline.read(chunk).unwrap(), chunk.len());
            }
            assert_eq!(expected, wav);
        }
        let instruments = diva_vst3::Instruments::new();
        for block in [127, 511] {
            let mut live =
                diva_engine::Live::prepare(&project, &paths, &instruments, rate).unwrap();
            live.play();
            let mut playback = vec![[0.; 2]; wav.len()];
            for chunk in playback.chunks_mut(block) {
                live.read(chunk).unwrap();
            }
            assert_eq!(playback, wav);
        }
        let mut dry =
            diva_engine::Offline::new(&bypassed, &paths, rate, Time::ZERO, end, tail_seconds)
                .unwrap();
        let mut dry_pcm = vec![[0.; 2]; wav.len()];
        assert_eq!(dry.read(&mut dry_pcm).unwrap(), wav.len());
        assert!(dry_pcm[tail..].iter().all(|frame| *frame == [0.; 2]));
    }
}
