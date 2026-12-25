use crate::fixtures::wave;
use crate::{
    inspect_patch,
    sampler::{Instrument, Layout, Sampler},
};
use std::fs;
use std::path::PathBuf;
use tempfile::{TempDir, tempdir};

fn patch(channels: u16, definition: &str) -> (TempDir, PathBuf) {
    let temp = tempdir().unwrap();
    wave(&temp.path().join("A 4.wav"), channels, 440.0, 0.5);
    let path = temp.path().join("Gentle Bell.sfz");
    fs::write(&path, definition).unwrap();
    (temp, path)
}
fn render(s: &mut dyn Instrument, len: usize) -> Vec<[f32; 2]> {
    let mut out = vec![[f32::NAN; 2]; len];
    for block in out.chunks_mut(128) {
        s.render(block);
    }
    assert!(out.iter().flatten().all(|v| v.is_finite()));
    out
}
fn peak(block: &[[f32; 2]]) -> f32 {
    block.iter().map(|frame| frame[0].abs()).fold(0., f32::max)
}
fn cycles(block: &[[f32; 2]]) -> usize {
    block
        .windows(2)
        .filter(|pair| pair[0][0] > 0.0 && pair[1][0] <= 0.0)
        .count()
}
const SIMPLE: &str = "<region> sample=A 4.wav pitch_keycenter=69 lokey=57 hikey=81";

#[test]
fn loads_local_stereo_patch_and_renders_pitch_velocity_and_independent_voices() {
    let (_temp, path) = patch(2, SIMPLE);
    let info = inspect_patch(&path).unwrap();
    assert_eq!((info.regions, info.samples), (1, 1));
    let mut a = Sampler::load(&path, 48_000).unwrap();
    let mut b = Sampler::load(&path, 48_000).unwrap();
    assert_eq!(a.layout(), Layout::Stereo);
    a.note_on(69, 127, 0., 0.);
    let high = render(&mut a, 4800);
    assert!((43..=45).contains(&cycles(&high)));
    assert!(peak(&high) > 0.05);
    assert_eq!(a.active_voices(), 1);
    // sfizz uses approximate trigonometric coefficients twice in the stereo pan stage.
    let error = high
        .iter()
        .map(|[l, r]| (l - 2. * r).abs())
        .fold(0., f32::max);
    assert!(error < peak(&high) * 0.002, "{error}");
    assert_eq!(peak(&render(&mut b, 128)), 0.);
    b.note_on(57, 64, 0., 0.);
    let low = render(&mut b, 4800);
    assert!((21..=23).contains(&cycles(&low)));
    assert!(peak(&low) < peak(&high) * 0.8);
    b.reset();
    assert_eq!(peak(&render(&mut b, 128)), 0.);
    assert_eq!(b.active_voices(), 0);
    assert!(peak(&render(&mut a, 128)) > 0.);
}

#[test]
fn instrument_attack_and_release_override_sfz_envelope_while_preserving_note_gates() {
    let (_temp, path) = patch(
        1,
        &format!("<global> ampeg_release=3.0 ampeg_attack=2.0\n{SIMPLE}"),
    );
    let mut synth = Sampler::load(&path, 48_000).unwrap();
    assert_eq!(synth.layout(), Layout::Mono);
    synth.note_on(69, 110, 0., 0.);
    let fast = peak(&render(&mut synth, 480));
    assert!(fast > 0.05, "{fast}");
    synth.note_off(69);
    render(&mut synth, 2400);
    assert!(peak(&render(&mut synth, 128)) < 1e-5);
    synth.note_on(69, 110, 250., 800.);
    let slow = peak(&render(&mut synth, 480));
    assert!(slow < fast * 0.2, "{slow}/{fast}");
    render(&mut synth, 12_000);
    synth.note_off(69);
    render(&mut synth, 2400);
    assert!(peak(&render(&mut synth, 128)) > 0.01);
}

#[test]
fn rejects_partial_missing_invalid_and_unsupported_replacements_without_disturbing_sound() {
    let (_temp, path) = patch(1, SIMPLE);
    let mut active = Sampler::load(&path, 48_000).unwrap();
    active.note_on(69, 127, 0., 0.);
    for (extra, expected) in [
        ("<region> sample=lost.wav", "lost.wav"),
        ("<region> sample=broken.wav", "broken.wav"),
        ("bad_opcode=8", "bad_opcode"),
    ] {
        fs::write(path.with_file_name("broken.wav"), b"broken").unwrap();
        fs::write(&path, format!("{SIMPLE}\n{extra}")).unwrap();
        let err = inspect_patch(&path).unwrap_err().to_string();
        assert!(err.contains(expected), "{err}");
        assert!(peak(&render(&mut active, 256)) > 0.01);
    }
}

#[test]
fn respects_velocity_layers_round_robin_and_unmapped_keys() {
    let (temp, path) = patch(
        1,
        "<group> key=69 seq_length=2 hivel=80
        <region> sample=A 4.wav seq_position=1
        <region> sample=other.wav seq_position=2
        <group> key=69 lovel=81
        <region> sample=other.wav",
    );
    wave(&temp.path().join("other.wav"), 1, 220., 0.5);
    let mut sampler = Sampler::load(&path, 48_000).unwrap();
    for (velocity, note, expected) in [(64, 69, 44), (64, 69, 22), (90, 69, 22), (120, 60, 0)] {
        sampler.note_on(note, velocity, 0., 0.);
        let block = render(&mut sampler, 4800);
        let got = cycles(&block);
        assert!(got.abs_diff(expected) <= 1, "{note} {velocity} {got}");
        sampler.note_off(note);
        // Allow the exponential stage and sfizz’s 50 ms final fade to finish.
        render(&mut sampler, 3_072);
        assert_eq!(sampler.active_voices(), 0);
    }
}

#[test]
fn minimum_release_is_shortest_and_a_second_voice_keeps_sounding() {
    let (_temp, path) = patch(1, SIMPLE);
    let mut synth = Sampler::load(&path, 48_000).unwrap();
    let mut lengths = Vec::new();
    for release in [0., 1., 6., 50.] {
        synth.note_on(69, 127, 0., release);
        let reference = peak(&render(&mut synth, 4800));
        synth.note_off(69);
        let tail = render(&mut synth, 6000);
        let count = tail
            .iter()
            .rposition(|p| p[0].abs() > reference * 0.001)
            .map_or(0, |i| i + 1);
        lengths.push(count);
        synth.reset();
    }
    assert!(
        lengths.windows(2).all(|p| p[0] <= p[1]),
        "release frames above -60 dB {lengths:?}"
    );
    assert!(lengths[0] <= 288, "{lengths:?}");
    synth.note_on(69, 127, 0., 0.);
    synth.note_on(57, 127, 0., 350.);
    render(&mut synth, 4800);
    synth.note_off(69);
    render(&mut synth, 3072);
    assert_eq!(synth.active_voices(), 1);
    assert!(peak(&render(&mut synth, 480)) > 0.01);
    synth.reset();
    assert_eq!(peak(&render(&mut synth, 1)), 0.);
}

#[test]
fn preparation_reads_all_sample_data_before_the_source_disappears() {
    let (temp, path) = patch(1, SIMPLE);
    let mut synth = Sampler::load(&path, 48_000).unwrap();
    drop(temp);
    synth.note_on(69, 127, 0., 0.);
    let audio = render(&mut synth, 44_000);
    assert!(peak(&audio[40_000..]) > 0.05);
}

#[test]
fn accepts_an_explicit_patch_filename_without_a_parent_directory() {
    use std::io::Write;
    let audio = tempfile::Builder::new()
        .suffix(".wav")
        .tempfile_in(".")
        .unwrap();
    wave(audio.path(), 1, 330., 0.4);
    let mut sfz = tempfile::Builder::new()
        .suffix(".sfz")
        .tempfile_in(".")
        .unwrap();
    writeln!(
        sfz,
        "<region> key=60 sample={}",
        audio.path().file_name().unwrap().to_string_lossy()
    )
    .unwrap();
    let name = std::path::Path::new(sfz.path().file_name().unwrap());
    assert_eq!(inspect_patch(name).unwrap().regions, 1);
}

#[test]
fn parallel_sampler_lifecycle_is_safe_at_cold_start_and_during_playback() {
    // sfizz 1.2.3 initializes a process-global silence wavetable on the first
    // Synth construction. A static initialized by another test masks that race.
    let binary = std::env::current_exe().unwrap();
    for trial in 0..5 {
        let run = std::process::Command::new(&binary)
            .args([
                "--ignored",
                "--exact",
                "sampler_tests::parallel_sampler_child",
            ])
            .output()
            .unwrap();
        assert!(
            run.status.success(),
            "Cold start {trial} failed with {}\n{}\n{}",
            run.status,
            String::from_utf8_lossy(&run.stdout),
            String::from_utf8_lossy(&run.stderr)
        );
        assert!(String::from_utf8_lossy(&run.stdout).contains("1 passed"));
    }
}

#[test]
#[ignore = "spawned by the cold-start lifecycle regression"]
fn parallel_sampler_child() {
    use crate::{
        Offline, PatchPaths,
        fixtures::{collected, reference},
    };
    use diva_domain::Time;
    use std::{sync::Barrier, thread};
    let temp = tempdir().unwrap();
    let (mut project, _, id) = reference();
    let path = collected(&mut project, id, temp.path());
    let patches = PatchPaths::from([(id, path.clone())]);
    let barrier = Barrier::new(12);
    thread::scope(|scope| {
        for worker in 0..12 {
            let (path, barrier, project, patches) = (&path, &barrier, &project, &patches);
            scope.spawn(move || {
                barrier.wait();
                if worker == 0 {
                    let mut live = Sampler::load(path, 48_000).unwrap();
                    live.note_on(60, 110, 0., 0.);
                    for _ in 0..260 {
                        assert!(peak(&render(&mut live, 128)) > 0.01);
                    }
                    live.reset();
                } else if worker < 4 {
                    let mut offline =
                        Offline::new(project, patches, 44_100, Time::ZERO, Time::ONE, 0.).unwrap();
                    let mut block = [[0.; 2]; 127];
                    while offline.read(&mut block).unwrap() > 0 {
                        assert!(block.iter().flatten().all(|v| v.is_finite()));
                    }
                    assert!(offline.peak() > 0.01);
                } else {
                    for _ in 0..3 {
                        let mut voice = Sampler::load(path, 48_000).unwrap();
                        voice.note_on(60, 100, 0., 0.);
                        assert!(peak(&render(&mut voice, 128)) > 0.01);
                        voice.note_off(60);
                    }
                }
            });
        }
    });
}

const RANDOM: &str = "<group> pitch_keycenter=60
    <region> sample=tone.wav lorand=0 hirand=0.5
    <region> sample=low.wav lorand=0.5 hirand=1";

#[test]
fn random_takes_advance_per_synth_even_when_renderers_share_a_thread() {
    let temp = tempdir().unwrap();
    let path = temp.path().join("takes.sfz");
    fs::write(&path, RANDOM).unwrap();
    wave(&temp.path().join("tone.wav"), 1, 440., 0.4);
    wave(&temp.path().join("low.wav"), 1, 220., 0.4);
    let mut a = Sampler::load(&path, 48_000).unwrap();
    let mut b = Sampler::load(&path, 48_000).unwrap();
    let take = |s: &mut Sampler| {
        s.note_on(60, 127, 0., 0.);
        let count = cycles(&render(s, 4800));
        s.note_off(60);
        render(s, 3072);
        count
    };
    let mut first = Vec::new();
    let mut second = Vec::new();
    for _ in 0..16 {
        first.extend([take(&mut a), take(&mut a)]);
        second.extend([take(&mut b), take(&mut b)]);
    }
    assert!(first.iter().any(|&count| count > 40));
    assert!(first.iter().any(|&count| (20..24).contains(&count)));
    assert_eq!(first, second);
}

#[test]
fn concurrent_live_and_offline_random_takes_match_an_isolated_export() {
    use crate::{
        Offline, PatchPaths,
        fixtures::*,
        render::{Plan, Player},
    };
    use diva_domain::{Note, Time};
    use std::{sync::Barrier, thread};

    let temp = tempdir().unwrap();
    let (mut project, _, id) = reference();
    let path = collected(&mut project, id, temp.path());
    wave(&path.with_file_name("low.wav"), 2, 220., 0.4);
    fs::write(
        &path,
        RANDOM.replace("<group>", "<group> amp_random=1 pitch_random=12"),
    )
    .unwrap();
    project.patterns[0].notes = (0..32)
        .map(|n| Note::new(60, Time::new(n, 32), Time::new(1, 64), 100))
        .collect();
    let patches = PatchPaths::from([(id, path)]);
    let offline = || Offline::new(&project, &patches, 48_000, Time::ZERO, Time::ONE, 0.).unwrap();
    let mut reference = offline();
    let mut expected = vec![[0.; 2]; reference.frames() as usize];
    assert_eq!(reference.read(&mut expected).unwrap(), expected.len());
    assert!(peak(&expected) > 0.05);
    let barrier = Barrier::new(4);
    thread::scope(|scope| {
        for worker in 0..4 {
            let mut export = offline();
            let mut live = Player::new(Plan::new(&project, &patches, 48_000, None).unwrap());
            live.play();
            let (barrier, expected) = (&barrier, &expected);
            scope.spawn(move || {
                let mut out = vec![[0.; 2]; expected.len()];
                barrier.wait();
                if worker % 2 == 0 {
                    live.render(&mut out, &mut ()).unwrap();
                } else {
                    assert_eq!(export.read(&mut out).unwrap(), out.len());
                }
                let mismatch = expected.iter().zip(out).position(|(a, b)| *a != b);
                assert_eq!(mismatch, None, "renderer {worker}");
            });
        }
    });
}

#[test]
fn tempo_sync_sfz_envelope_can_exceed_the_old_300_and_1200_ms_limits() {
    let (_temp, path) = patch(
        1,
        &format!("{SIMPLE} loop_mode=loop_continuous loop_start=0 loop_end=47999"),
    );
    let mut sampler = Sampler::load(&path, 48_000).unwrap();
    sampler.note_on(69, 127, 3000., 3000.);
    let attack = render(&mut sampler, 150_000);
    let at = |n: usize| peak(&attack[n - 480..n]);
    let full = at(148_000);
    assert!(full > 0.05);
    assert!(
        (0.08..0.12).contains(&(at(14_400) / full)),
        "attack ratio {}",
        at(14_400) / full
    );
    assert!((0.48..0.52).contains(&(at(72_000) / full)));
    sampler.note_off(69);
    let tail = render(&mut sampler, 90_000);
    assert!(peak(&tail[72_000..]) > 0.001 * full);
}

#[test]
fn piano_library_audition_and_live_playback_use_the_native_stereo_banks() {
    for id in ["concert-grand", "soft-piano"] {
        check_library_audition_and_live_playback_after_relocation(id, 60, true);
    }
}

#[test]
fn bass_library_audition_and_live_playback_work_after_relocation() {
    for id in ["hollow-bass", "growl-bass", "upright-bass"] {
        check_library_audition_and_live_playback_after_relocation(id, 28, false);
    }
}

fn check_library_audition_and_live_playback_after_relocation(id: &str, pitch: u8, stereo: bool) {
    use crate::{
        fixtures::reference,
        live_tests::no_heap,
        render::{Plan, Player},
    };
    let (mut p, osc, instrument) = reference();
    p.patterns[0].notes[0].pitch = pitch;
    let dir = tempdir().unwrap();
    let original = dir.path().join("Original");
    let path = crate::fixtures::collected(&mut p, instrument, &original);
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(format!("../../assets/sounds/{id}/patch.sfz"));
    let bank = diva_sfz::collect(&source).unwrap();
    for file in bank.files {
        let dest = path.parent().unwrap().join(file.relative);
        fs::create_dir_all(dest.parent().unwrap()).unwrap();
        if let Some(text) = file.definition {
            fs::write(dest, text).unwrap();
        } else {
            fs::copy(file.source, dest).unwrap();
        }
    }
    let moved = dir.path().join("Moved");
    fs::rename(&original, &moved).unwrap();
    let resolved = moved.join(path.strip_prefix(&original).unwrap());
    assert!(!path.exists());
    let paths = crate::PatchPaths::from([(instrument, resolved)]);
    let mut player = Player::new(Plan::new(&p, &paths, 44100, None).unwrap());
    for preview in [true, false] {
        if preview {
            player.audition(osc, pitch, 100);
        } else {
            player.play();
        }
        let mut out = vec![[0.; 2]; 12000];
        for block in out.chunks_mut(127) {
            no_heap(|| player.render(block, &mut ()).unwrap());
        }
        assert!(
            out.iter().any(|[l, r]| l.abs().max(r.abs()) > 1e-5),
            "{id} silent in preview={preview}"
        );
        if stereo {
            assert!(
                out.iter().any(|[l, r]| (l - r).abs() > 1e-5),
                "{id} lost stereo in preview={preview}"
            );
        } else {
            let side: f32 = out.iter().map(|[l, r]| (l - r).powi(2)).sum();
            let mid: f32 = out.iter().map(|[l, r]| (l + r).powi(2)).sum();
            assert!(side < mid * 1e-6, "{id} off center in preview={preview}");
        }
        assert!(out.iter().flatten().all(|s| s.is_finite()));
        player.release();
        player.stop();
    }
}
