use diva_domain::*;
use diva_engine::decode_recording;
use diva_storage::*;
use std::fs;
use tempfile::tempdir;

fn clipped_take(rate: u32) -> (tempfile::TempDir, ProjectFiles, Project) {
    let dir = tempdir().unwrap();
    let mut files = ProjectFiles::scratch();
    let path = dir.path().join("markers.wav");
    let frames = rate / 25;
    let size = frames * 2;
    let mut bytes = b"RIFF".to_vec();
    bytes.extend((size + 36).to_le_bytes());
    bytes.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
    bytes.extend(rate.to_le_bytes());
    bytes.extend((rate * 2).to_le_bytes());
    bytes.extend(b"\x02\0\x10\0data");
    bytes.extend(size.to_le_bytes());
    for i in 0..frames {
        let marker: i16 = if i == 0 || i == frames / 2 - 1 {
            24576
        } else if i == frames / 2 {
            -30000 // Excluded by the selected range.
        } else {
            0
        };
        bytes.extend(marker.to_le_bytes());
    }
    fs::write(&path, bytes).unwrap();
    let take = files.collect_recording(&path).unwrap();
    let mut p = Project::new("Marker mix");
    p.bpm = 120.;
    let mut player = Node::new(NodeKind::AudioPlayer, "Hits", 0., 0.);
    player.recordings.push(take.id);
    let mut echo = Node::new(NodeKind::Effect(Effect::Delay), "Echo", 0., 0.);
    echo.sync.remove(&Param::Time);
    echo.controls
        .extend([(Param::Time, 10.), (Param::Feedback, 0.)]);
    p.audio_placements.push(AudioPlacement::new(
        player.id,
        take.id,
        Time::ONE,
        Time::new(1, 50),
    ));
    p.assets.push(take);
    p.connections.extend([
        Connection::new(&player, Port::Out, p.master(), 0),
        Connection::new(&player, Port::Out, &echo, 0),
        Connection::new(&echo, Port::Out, p.master(), 0),
    ]);
    p.nodes.extend([player, echo]);
    p.nodes[0].controls.extend([
        (Param::Limiter, 1.),
        (Param::LimiterDrive, 10.),
        (Param::LimiterCeiling, -4.),
    ]);
    files.save_as(&p, dir.path(), "Portable").unwrap();
    let (reopened, copy) = ProjectFiles::open(files.root().unwrap()).unwrap();
    assert_eq!(copy, p);
    (dir, reopened, copy)
}

#[test]
fn limiter_preserves_selection_and_last_echo_and_precedes_wav_normalization() {
    for rate in [44_100, 48_000] {
        let (dir, files, p) = clipped_take(rate);
        for (i, (format, normalize, tail)) in [
            (WaveFormat::Float32, false, 0.),
            (WaveFormat::Float32, false, 0.01),
            (WaveFormat::Pcm16, false, 0.01),
            (WaveFormat::Pcm24, false, 0.01),
            (WaveFormat::Pcm24, true, 0.01),
        ]
        .into_iter()
        .enumerate()
        {
            let path = dir.path().join(format!("master-{i}.wav"));
            let options = ExportOptions {
                start: Time::ONE,
                end: Time::new(101, 100),
                rate,
                format,
                normalize,
                tail_seconds: tail,
            };
            let report = files
                .export(&p, &path, &options, ExportConsent::default(), |_| true)
                .unwrap();
            let mut out = Vec::new();
            decode_recording(&path, |chunk| out.extend_from_slice(chunk)).unwrap();
            let echo = rate as usize / 100;
            let main = echo * 2;
            let count = if tail == 0. { main } else { main + echo };
            assert_eq!(out.len(), count);
            assert_eq!(report.frames, count as u64);
            for (frame, &[l, r]) in out.iter().enumerate() {
                assert_eq!(l, r);
                if [0, echo, main - 1, main + echo - 1].contains(&frame) {
                    assert!(l > 0.5, "lost sample {frame}: {l}");
                } else {
                    assert_eq!(l, 0., "unexpected onset at {frame}");
                }
            }
            assert!(report.peak < 0.632);
            if normalize {
                assert!(report.gain > 1.);
                assert!((report.sample_peak_db[0] + 1.).abs() < 0.001);
                assert!(report.true_peak_db[0] > -2.);
            } else {
                assert_eq!(report.gain, 1.);
                assert!(report.true_peak_db[0] <= -3.95);
            }
        }
    }
}
