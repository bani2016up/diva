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
