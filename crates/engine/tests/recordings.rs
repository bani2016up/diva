use diva_engine::{Layout, decode_recording, inspect_recording};
use std::fs;
use std::path::Path;
use tempfile::tempdir;

fn wave(encoding: u16, channels: u16, bits: u16, samples: &[u8]) -> Vec<u8> {
    let len = samples.len() as u32;
    let stride = channels * (bits / 8);
    let mut wav = b"RIFF".to_vec();
    wav.extend((36 + len + len % 2).to_le_bytes());
    wav.extend(b"WAVEfmt \x10\0\0\0");
    wav.extend(encoding.to_le_bytes());
    wav.extend(channels.to_le_bytes());
    wav.extend(48_000_u32.to_le_bytes());
    wav.extend((48_000 * u32::from(stride)).to_le_bytes());
    wav.extend(stride.to_le_bytes());
    wav.extend(bits.to_le_bytes());
    wav.extend(b"data");
    wav.extend(len.to_le_bytes());
    wav.extend(samples);
    if len % 2 == 1 {
        wav.push(0);
    }
    wav
}

#[test]
fn signed_pcm_unsigned_eight_bit_and_float_keep_native_rate_channels_and_sample_values() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("take.WAV");
    for (encoding, bits, bytes) in [
        (1, 8, vec![64, 160]),
        (1, 16, vec![0, 192, 0, 32]),
        (1, 24, vec![0, 0, 192, 0, 0, 32]),
        (1, 32, vec![0, 0, 0, 192, 0, 0, 0, 32]),
        (
            3,
            32,
            [-0.5_f32, 0.25]
                .into_iter()
                .flat_map(f32::to_le_bytes)
                .collect(),
        ),
        (
            3,
            64,
            [-0.5_f64, 0.25]
                .into_iter()
                .flat_map(f64::to_le_bytes)
                .collect(),
        ),
    ] {
        for channels in [1, 2] {
            fs::write(&path, wave(encoding, channels, bits, &bytes)).unwrap();
            let mut out = vec![];
            let info = decode_recording(&path, |data| out.extend_from_slice(data)).unwrap();
            assert_eq!(inspect_recording(&path).unwrap(), info);
            assert_eq!(info.sample_rate, 48_000);
            assert_eq!(info.frames, out.len() as u64);
            if channels == 1 {
                assert_eq!(info.layout, Layout::Mono);
                assert_eq!(out, [[-0.5; 2], [0.25; 2]]);
            } else {
                assert_eq!(info.layout, Layout::Stereo);
                assert_eq!(out, [[-0.5, 0.25]]);
            }
        }
    }
}

#[test]
fn complete_decoding_uses_bounded_chunks_and_rejects_nonfinite_audio_even_at_the_end() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("voice.wav");
    let mut samples = 1.25_f32.to_le_bytes().repeat(100_001);
    fs::write(&path, wave(3, 1, 32, &samples)).unwrap();
    let mut count = 0;
    let info = decode_recording(&path, |chunk| {
        assert!(!chunk.is_empty() && chunk.len() <= 4096);
        assert!(chunk.iter().all(|frame| *frame == [1.25; 2]));
        count += chunk.len();
    })
    .unwrap();
    assert_eq!(count, 100_001);
    assert_eq!(info.frames, 100_001);
    samples.extend(f32::NAN.to_le_bytes());
    fs::write(&path, wave(3, 1, 32, &samples)).unwrap();
    assert!(inspect_recording(&path).is_err());
    for bytes in [
        wave(3, 1, 64, &f64::INFINITY.to_le_bytes()),
        wave(3, 1, 64, &f64::MAX.to_le_bytes()),
        wave(1, 3, 16, &[0; 6]),
        wave(1, 2, 16, &[0; 5]),
        wave(1, 1, 16, &[]),
        wave(7, 1, 8, &[10, 20]),
    ] {
        fs::write(&path, bytes).unwrap();
        assert!(inspect_recording(&path).is_err());
    }
}

#[test]
fn flac_uses_the_bundled_decoder_and_checks_the_final_frame() {
    let source = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../assets/sounds/clean-guitar/samples/bridge/small/C3_s2_02.flac");
    let mut decoded = 0;
    let mut peak = 0_f32;
    let info = decode_recording(&source, |data| {
        assert!(!data.is_empty() && data.len() <= 4096);
        decoded += data.len() as u64;
        for &[l, r] in data {
            assert_eq!(l, r);
            peak = peak.max(l.abs());
        }
    })
    .unwrap();
    assert_eq!(info, inspect_recording(&source).unwrap());
    assert_eq!(info.layout, Layout::Mono);
    assert_eq!(info.frames, 551_894);
    assert_eq!(info.sample_rate, 44_100);
    assert_eq!(decoded, info.frames);
    assert!((0.01..=1.).contains(&peak));
    let dir = tempdir().unwrap();
    let path = dir.path().join("truncated.flac");
    let mut broken = fs::read(source).unwrap();
    broken.pop();
    fs::write(&path, broken).unwrap();
    assert!(inspect_recording(&path).is_err());
}

#[test]
fn stereo_flac_keeps_distinct_channels() {
    let source = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../assets/sounds/upright-piano/samples/C8vL.flac");
    let mut different = false;
    let info = decode_recording(&source, |data| {
        different |= data.iter().any(|frame| frame[0] != frame[1]);
    })
    .unwrap();
    assert!(different);
    assert_eq!(info.layout, Layout::Stereo);
    assert_eq!(info.frames, 17_369);
}

#[test]
fn metadata_after_data_must_have_a_complete_chunk_header() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("metadata.wav");
    let mut data = wave(1, 1, 16, &[0, 64]);
    data.extend(b"JUNK\x02\0\0\0ab");
    data[4..8].copy_from_slice(&48_u32.to_le_bytes());
    fs::write(&path, &data).unwrap();
    let mut out = vec![];
    decode_recording(&path, |frames| out.extend_from_slice(frames)).unwrap();
    assert_eq!(out, [[0.5; 2]]);
    data.truncate(50);
    data[4..8].copy_from_slice(&42_u32.to_le_bytes());
    fs::write(&path, data).unwrap();
    assert!(inspect_recording(&path).is_err());
}

// Four mono, constant-value subframes with valid CRCs. Their headers encode
// 48 kHz via STREAMINFO, then in kHz, Hz and tens of Hz (RFC 9639 §9.1.2).
fn variable_flac(last_frame: &[u8]) -> Vec<u8> {
    let mut bytes = b"fLaC\x80\0\0\x22".to_vec();
    bytes.extend(16_u16.to_be_bytes());
    bytes.extend(32_u16.to_be_bytes());
    bytes.extend([0; 6]); // No frame byte bounds.
    bytes.extend(((48_000_u64 << 44) | (15 << 36) | 103).to_be_bytes());
    bytes.extend([0; 16]); // Optional stream digest omitted.
    bytes.extend(b"\xff\xf9\x60\x08\x00\x1f\x84\x00\x10\x00\xa7\x63");
    bytes.extend(b"\xff\xf9\x6c\x08\x20\x1f\x30\xd0\x00\x20\x00\xdc\x56");
    bytes.extend(b"\xff\xf9\x6d\x08\x40\x1f\xbb\x80\xea\x00\x30\x00\x4e\x27");
    bytes.extend(last_frame);
    bytes
}

#[test]
fn variable_flac_uses_sample_offsets_and_accepts_a_short_final_frame() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("variable.flac");
    let last = b"\xff\xf9\x6e\x08\x60\x06\x12\xc0\xa5\x00\x40\x00\xbc\xff";
    fs::write(&path, variable_flac(last)).unwrap();
    let mut output = vec![];
    let info = decode_recording(&path, |data| output.extend_from_slice(data)).unwrap();
    assert_eq!(info.sample_rate, 48_000);
    assert_eq!(info.frames, 103);
    assert_eq!(output[0], [0.125; 2]);
    assert_eq!(output[32], [0.25; 2]);
    assert_eq!(output[64], [0.375; 2]);
    assert_eq!(output[96..], [[0.5; 2]; 7]);
}

#[test]
fn variable_flac_cannot_change_sample_rate_or_number_its_last_block_as_a_frame() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("variable.flac");
    let wrong_rate = b"\xff\xf9\x69\x08\x60\x06\x98\x00\x40\x00\x63\x0b";
    let wrong_offset = b"\xff\xf9\x6e\x08\x03\x06\x12\xc0\xca\x00\x40\x00\x41\xb0";
    for last in [wrong_rate.as_slice(), wrong_offset] {
        fs::write(&path, variable_flac(last)).unwrap();
        let mut decoded = 0;
        let result = decode_recording(&path, |chunk| decoded += chunk.len());
        assert!(result.is_err());
        assert_eq!(decoded, 96);
    }
}
