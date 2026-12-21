use diva_engine::inspect_patch;
use std::fs;
use std::path::Path;
use tempfile::tempdir;

fn rejected(file: &str, data: &[u8]) {
    let dir = tempdir().unwrap();
    let path = dir.path().join("patch.sfz");
    fs::write(&path, format!("<region> key=60 sample={file}")).unwrap();
    fs::write(dir.path().join(file), data).unwrap();
    let message = inspect_patch(&path)
        .expect_err("malformed sample was accepted")
        .to_string();
    assert!(message.contains(file), "{message}");
}

#[test]
fn rejects_empty_or_truncated_riff_before_starting_a_voice() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/sounds/studio-kit/samples");
    let wave = fs::read(root.join("ClosedHiHat01-01.wav")).unwrap();
    rejected("truncated.wav", &wave[..44]);
    rejected("truncated.wav", &wave[..wave.len() - 4]);
    let mut empty = wave[..44].to_vec();
    empty[4..8].copy_from_slice(&36_u32.to_le_bytes());
    empty[40..44].copy_from_slice(&0_u32.to_le_bytes());
    rejected("empty.wav", &empty);
}

#[test]
fn rejects_truncated_flac_even_with_complete_metadata() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../assets/sounds/clean-guitar/samples/bridge/small");
    let flac = fs::read(root.join("C3_s2_02.flac")).unwrap();
    rejected("truncated.flac", &flac[..flac.len() - 128]);
}

#[test]
fn rejects_broken_wav_format_rate_width_and_alignment() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../assets/sounds/studio-kit/samples/ClosedHiHat01-01.wav");
    let original = fs::read(path).unwrap();
    for (name, offset, len) in [
        ("encoding.wav", 20, 2),
        ("rate.wav", 24, 4),
        ("byte-rate.wav", 28, 4),
        ("alignment.wav", 32, 2),
        ("width.wav", 34, 2),
    ] {
        let mut bytes = original.clone();
        bytes[offset..offset + len].fill(0);
        rejected(name, &bytes);
    }
    let mut broken = original;
    broken[32..34].copy_from_slice(&2_u16.to_le_bytes());
    rejected("bad-frame-width.wav", &broken);
}

fn playing_patch(sample: &Path) {
    use diva_engine::{Instrument, Sampler};
    let patch = sample.with_extension("sfz");
    let file = sample.file_name().unwrap().to_str().unwrap();
    fs::write(&patch, format!("<region> key=60 sample={file}")).unwrap();
    assert_eq!(inspect_patch(&patch).unwrap().samples, 1);
    let mut instrument = Sampler::load(&patch, 48_000).unwrap();
    instrument.note_on(60, 127, 0., 0.);
    let mut audio = [[0.; 2]; 128];
    instrument.render(&mut audio);
    assert!(audio.iter().flatten().any(|sample| sample.abs() > 0.001));
}

#[test]
fn existing_sfz_can_play_flac_starting_at_frame_one() {
    let dir = tempdir().unwrap();
    // Two encodings of the same 4,096 samples. sfizz plays both.
    for (name, frame, standalone) in [
        (
            "start.flac",
            b"\xff\xf8\xc9\x08\0\x95\0\x20\0\x61\xbe",
            true,
        ),
        (
            "test.flac",
            b"\xff\xf8\xc9\x08\x01\x92\0\x20\0\x0d\xc6",
            false,
        ),
    ] {
        let path = dir.path().join(name);
        let mut bytes = b"fLaC\x80\0\0\x22\x10\0\x10\0".to_vec();
        bytes.extend([0; 6]);
        bytes.extend(b"\x0a\xc4\x40\xf0\0\0\x10\0");
        bytes.extend([0; 16]);
        bytes.extend(frame);
        fs::write(&path, bytes).unwrap();
        playing_patch(&path);
        assert_eq!(diva_engine::inspect_recording(&path).is_ok(), standalone);
    }
}

#[test]
fn existing_sfz_tolerates_a_short_riff_tail_after_complete_audio() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("test.wav");
    let source = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../assets/sounds/studio-kit/samples/ClosedHiHat01-01.wav");
    let mut bytes = fs::read(source).unwrap();
    bytes.extend(b"JUNK");
    let size = (bytes.len() - 8) as u32;
    bytes[4..8].copy_from_slice(&size.to_le_bytes());
    fs::write(&path, bytes).unwrap();
    playing_patch(&path);
    assert!(diva_engine::inspect_recording(&path).is_err());
}
