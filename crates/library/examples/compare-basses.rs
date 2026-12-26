//! Play the bass comparison passage at 120 BPM. Supply an SFZ and a fresh output file.
//! Rendered data is little-endian stereo float32 at 48 kHz, before loudness matching.
use diva_engine::{Instrument, Sampler};
use std::io::{BufWriter, Write};
use std::path::Path;
use std::time::Instant;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args_os().collect();
    if args.len() != 3 {
        return Err("Supply a patch path and a new output file".into());
    }
    let started = Instant::now();
    let mut synth = Sampler::load(Path::new(&args[1]), 48_000)?;
    let load = started.elapsed();
    let mut frames = vec![[0.; 2]; 12 * 48_000];
    // Positions and lengths in 32nd notes. The existing Finger and Picked
    // patches both cover this range. Short notes use a short gate only.
    let mut notes = Vec::new();
    for i in 0..8 {
        notes.push((i * 4, 28, 3, 88));
    }
    for section in [32, 64] {
        for (start, key, len, vel) in [
            (0, 28, 5, 111),
            (6, 35, 1, 54),
            (9, 40, 2, 98),
            (12, 33, 3, 110),
            (15, 33, 1, 42),
            (18, 36, 2, 77),
            (21, 38, 1, 68),
            (23, 40, 4, 112),
            (28, 43, 1, 80),
            (30, 40, 1, 72),
        ] {
            notes.push((section + start, key, len, vel));
        }
    }
    notes.extend([(96, 28, 48, 100), (148, 33, 6, 56), (156, 40, 4, 114)]);
    let mut maximum = 0;
    let started = Instant::now();
    for (step, dst) in frames.chunks_mut(3000).enumerate() {
        for &(at, pitch, length, velocity) in &notes {
            if step == at + length {
                synth.note_off(pitch);
            }
            if step == at {
                synth.note_on(pitch, velocity, 0., 95.);
            }
        }
        for block in dst.chunks_mut(128) {
            synth.render(block);
            maximum = maximum.max(synth.active_voices());
        }
    }
    let elapsed = started.elapsed();
    let mut file = BufWriter::new(std::fs::File::create_new(&args[2])?);
    let mut peak = 0f32;
    for sample in frames.iter().flatten() {
        assert!(sample.is_finite());
        peak = peak.max(sample.abs());
        file.write_all(&sample.to_le_bytes())?;
    }
    file.flush()?;
    println!(
        "load_ms {:.2} render_ms {:.2} voices {maximum} peak {peak:.4}",
        load.as_secs_f64() * 1000.,
        elapsed.as_secs_f64() * 1000.
    );
    Ok(())
}
