use super::*;
use std::f64::consts::TAU;

fn phrase(dir: &Path, lead: u32) -> (Project, PatchPaths) {
    // A stereo 220 Hz tone. Negative right channel catches mono cancellation.
    recording(dir, lead + 96_000, |i| {
        if i < lead as usize {
            0
        } else {
            let time = (i - lead as usize) as f64 / 24_000.;
            (12_000. * (TAU * 220. * time).cos()).round() as i16
        }
    })
}

fn recording(dir: &Path, frames: u32, signal: impl Fn(usize) -> i16) -> (Project, PatchPaths) {
    let (mut p, mut paths) = song(dir);
    p.bpm = 100.;
    let take = marked(dir, &mut p, &mut paths, "Phrase", 1, frames);
    let path = &paths[&take];
    let mut wav = fs::read(path).unwrap();
    for (i, sample) in wav[44..].as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let v = signal(i);
        sample[..2].copy_from_slice(&v.to_le_bytes());
        sample[2..].copy_from_slice(&(-v).to_le_bytes());
    }
    fs::write(path, &wav).unwrap();
    p.assets.last_mut().unwrap().checksum = format!("{:x}", Sha256::digest(&wav));
    let player = &mut p.nodes[1];
    player.recordings.push(take);
    p.audio_placements = vec![AudioPlacement::new(
        player.id,
        take,
        Time::ZERO,
        Time::bars(3),
    )];
    (p, paths)
}

fn warped(mut p: Project, first: u64) -> Project {
    let take = p.audio_placements[0].recording;
    let mut node = serde_json::to_value(&p.nodes[1]).unwrap();
    node["audioWarps"] = serde_json::json!({take.to_string():{
        "enabled":true, "sourceBpm":120., "firstBeat":first
    }});
    p.nodes[1] = serde_json::from_value(node).unwrap();
    p
}

fn live(p: &Project, paths: &PatchPaths, rate: u32, frames: usize) -> Vec<[f32; 2]> {
    let mut player = Player::new(Plan::new(p, paths, rate, None).unwrap());
    player.play();
    let mut out = vec![[f32::NAN; 2]; frames];
    for block in out.chunks_mut(511) {
        no_heap(|| player.render(block, &mut ()).unwrap());
    }
    out
}

fn pitch(audio: &[[f32; 2]], rate: usize) -> f64 {
    let crossings = audio
        .windows(2)
        .filter(|pair| pair[0][0] <= 0. && pair[1][0] > 0.)
        .count();
    crossings as f64 * rate as f64 / audio.len() as f64
}

#[test]
fn audio_warp_two_bars_preserve_pitch_and_match_live_seek_and_selection() {
    let dir = tempdir().unwrap();
    let (original, paths) = phrase(dir.path(), 0);
    let p = warped(original.clone(), 0);
    for rate in [44_100, 48_000] {
        let n = rate as usize;
        let raw = live(&original, &paths, rate, 5 * n);
        assert!(raw[4 * n..].iter().all(|s| *s == [0.; 2]));
        assert!((pitch(&raw[..4 * n], n) - 220.).abs() < 0.5);

        let out = live(&p, &paths, rate, 5 * n);
        let end = n * 24 / 5;
        assert_eq!(out[0], expected(12_000));
        assert!(out[end - 20..end].iter().any(|s| s[0].abs() > 0.1));
        assert!(out[end..].iter().all(|s| *s == [0.; 2]));
        assert!(out.iter().all(|s| s[0] == -s[1]));
        assert!((pitch(&out[..end], n) - 220.).abs() < 0.5);
        let from = Time::new(3, 4);
        let at = n * 9 / 5;
        let mut player = Player::new(Plan::new(&p, &paths, rate, None).unwrap());
        player.seek(from);
        player.play();
        let mut block = [[0.; 2]; 301];
        no_heap(|| player.render(&mut block, &mut ()).unwrap());
        assert_eq!(block, out[at..][..301]);
        let mut export = Offline::new(&p, &paths, rate, from, Time::bars(2), 0.).unwrap();
        assert_eq!(export.frames() as usize, end - at);
        for span in out[at..end].chunks(73) {
            assert_eq!(export.read(&mut block[..73]).unwrap(), span.len());
            assert_eq!(&block[..span.len()], span);
        }
    }
}

#[test]
fn audio_warp_phase_survives_loop_trim_tempo_edit_and_unavailable_source_beat() {
    let dir = tempdir().unwrap();
    let (original, paths) = phrase(dir.path(), 2400);
    let p = warped(original.clone(), 2400);
    let take = p.audio_placements[0].recording;
    let clip = p.audio_placements[0].id;
    let (mut controller, mut callback) = Controller::channel(48_000).unwrap();
    controller.update(&original, &paths).unwrap();
    controller.action(Action::PlayFrom(Time::ZERO));
    let mut block = [[0.; 2]; 511];
    no_heap(|| callback.render(&mut block));
    assert_eq!(block[0], [0.; 2]);
    assert_eq!(controller.update(&p, &paths).unwrap(), Edit::Score);
    controller.action(Action::Seek(Time::ZERO));
    no_heap(|| callback.render(&mut block));
    assert_eq!(block[0], expected(12_000));
    let cycle = loop_source(p, take, 2400, 26_400, false);
    let whole = live(&cycle, &paths, 48_000, 120_000);
    assert!(whole[..57_600] == whole[57_600..115_200]);
    let mut s = Session::new(cycle).unwrap();
    s.execute(Command::Trim(clip, Time::new(3, 4), Time::bars(2)))
        .unwrap();
    let cut = live(s.project(), &paths, 48_000, 120_000);
    assert!(cut[..86_400].iter().all(|s| *s == [0.; 2]));
    assert!(cut[86_400..] == whole[86_400..]);
    s.execute(Command::SetTempo(150.)).unwrap();
    assert_eq!(controller.update(s.project(), &paths).unwrap(), Edit::Score);
    controller.action(Action::Seek(Time::new(3, 4)));
    no_heap(|| callback.render(&mut block));
    let fast = live(s.project(), &paths, 48_000, 140_000);
    assert_eq!(block, fast[57_600..][..511]);
    assert!(fast[57_600..96_000] == fast[96_000..134_400]);
    assert!((pitch(&fast[57_600..134_400], 48_000) - 220.).abs() < 1.);
    assert!(
        controller
            .update(&warped(original, 98_400), &paths)
            .is_err()
    );
    no_heap(|| callback.render(&mut block));
    assert_eq!(block, fast[57_600 + 511..][..511]);
}

#[test]
fn audio_warp_keeps_isolated_attacks_on_beats_and_parallel_players_in_phase() {
    let dir = tempdir().unwrap();
    let (original, paths) = recording(
        dir.path(),
        96_000,
        |i| if i % 12_000 == 0 { 9000 } else { 0 },
    );
    for (bpm, beat) in [(100., 14_400), (150., 9600)] {
        let mut p = warped(original.clone(), 0);
        p.bpm = bpm;
        let warped_only = live(&p, &paths, 24_000, 8 * beat);
        let attacks: Vec<_> = warped_only
            .iter()
            .enumerate()
            .filter_map(|(i, s)| (s[0] != 0.).then_some(i))
            .collect();
        assert_eq!(attacks, (0..8).map(|i| beat * i).collect::<Vec<_>>());

        // Two players share one asset. Only one follows the song.
        let mut natural = Node::new(NodeKind::AudioPlayer, "Parallel", 0., 0.);
        let take = p.audio_placements[0].recording;
        natural.recordings.push(take);
        p.audio_placements.push(AudioPlacement::new(
            natural.id,
            take,
            Time::ZERO,
            Time::bars(3),
        ));
        p.connections
            .push(Connection::new(&natural, Port::Out, p.master(), 0));
        p.nodes.push(natural);
        let both = live(&p, &paths, 24_000, 8 * beat);
        assert_eq!(both[0], expected(18_000));
        assert_eq!(both[beat], expected(9000));
        assert_eq!(both[12_000], expected(9000));
    }
}

#[test]
fn audio_warp_retains_fractional_loop_phase_after_wraps_and_seek() {
    let dir = tempdir().unwrap();
    let (p, paths) = recording(dir.path(), 12_001, |i| if i == 0 { 9000 } else { 0 });
    let take = p.audio_placements[0].recording;
    let p = loop_source(warped(p, 0), take, 0, 12_001, false);
    // Each loop lasts 14,401.2 output frames. Five passes reach a full frame.
    let exact = 72_006;
    let out = live(&p, &paths, 24_000, exact + 512);
    assert_eq!(out[exact], expected(9000));
    assert_eq!(out[exact + 1], [0.; 2]);
    assert!((out[14_402][0] - expected(9000)[0] * 0.2).abs() < 1e-6);
    let mut player = Player::new(Plan::new(&p, &paths, 24_000, None).unwrap());
    player.seek(Time::new(exact as i64, 57_600));
    player.play();
    let mut block = [[0.; 2]; 512];
    no_heap(|| player.render(&mut block, &mut ()).unwrap());
    assert_eq!(block, out[exact..]);
}
