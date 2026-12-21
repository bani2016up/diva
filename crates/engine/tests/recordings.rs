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
