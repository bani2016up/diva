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
