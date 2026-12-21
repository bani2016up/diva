//! A small worker-generated display of a verified recording. Never serialized.
use diva_engine::{RecordingInfo, decode_verified_recording};
use std::io;
use std::path::Path;
use std::sync::Arc;

#[derive(Clone, Debug)]
pub struct RecordingWaveform {
    pub info: RecordingInfo,
    pub frames_per_bin: u64,
    /// Minimum and maximum across the original channels in each consecutive bin.
    pub peaks: Arc<[[f32; 2]]>,
}

impl RecordingWaveform {
    pub(crate) fn read(asset: &diva_domain::Asset, path: &Path) -> io::Result<Self> {
        const LIMIT: usize = 1024;
        let mut peaks: Vec<[f32; 2]> = Vec::with_capacity(LIMIT);
        let mut frames_per_bin = 1;
        let mut count = 0u64;
        let info = decode_verified_recording(asset, path, |chunk| {
            for &[left, right] in chunk {
                if count.is_multiple_of(frames_per_bin) {
                    // Unknown duration (including FLAC without a sample count).
                    // Merge adjacent extrema instead of discarding short transients.
                    if peaks.len() == LIMIT {
                        for i in 0..LIMIT / 2 {
                            let [a, b] = peaks[i * 2];
                            let [c, d] = peaks[i * 2 + 1];
                            peaks[i] = [a.min(c), b.max(d)];
                        }
                        peaks.truncate(LIMIT / 2);
                        frames_per_bin *= 2;
                    }
                    peaks.push([left.min(right), left.max(right)]);
                } else {
                    let peak = peaks.last_mut().unwrap();
                    peak[0] = peak[0].min(left).min(right);
                    peak[1] = peak[1].max(left).max(right);
                }
                count += 1;
            }
        })?;
        Ok(Self {
            info,
            frames_per_bin,
            peaks: peaks.into(),
        })
    }
}
