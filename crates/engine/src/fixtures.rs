//! Small, deterministic local PCM fixtures. No network, external sound bank or output device.
use std::fs;
use std::path::Path;

pub fn wave(path: &Path, channels: u16, hz: f32, gain: f32) {
    let count = 48_000_u32;
    let size = count * u32::from(channels) * 2;
    let mut bytes = b"RIFF".to_vec();
    bytes.extend((36 + size).to_le_bytes());
    bytes.extend(b"WAVEfmt ");
    bytes.extend(16_u32.to_le_bytes());
    bytes.extend(1_u16.to_le_bytes());
    bytes.extend(channels.to_le_bytes());
    bytes.extend(count.to_le_bytes());
    bytes.extend(size.to_le_bytes());
    bytes.extend((channels * 2).to_le_bytes());
    bytes.extend(16_u16.to_le_bytes());
    bytes.extend(b"data");
    bytes.extend(size.to_le_bytes());
    for i in 0..count {
        let signal = (std::f32::consts::TAU * hz * i as f32 / count as f32).cos();
        for channel in 0..channels {
            let gain = gain / f32::from(channel + 1);
            bytes.extend(((signal * gain * 32_767.0) as i16).to_le_bytes());
        }
    }
    fs::write(path, bytes).unwrap();
}
