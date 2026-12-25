//! Render an optional external SFZ or a bundled patch through the native sampler.
//! Usage: cargo run -p diva-library --example compare-pianos -- PATCH.sfz OUTPUT.f32
//! Output is interleaved stereo, float32 little-endian, 48 kHz. No normalization.
use diva_engine::{Instrument, Sampler};
use std::io::{BufWriter, Write};
use std::path::Path;
use std::time::Instant;

const STEP: usize = 6_000;
const RATE: u32 = 48_000;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args_os().collect();
    if args.len() != 3 {
        return Err("Supply an SFZ definition and a new output file".into());
    }
    let started = Instant::now();
    let mut voice = Sampler::load(Path::new(&args[1]), RATE)?;
    let load = started.elapsed();
    let mut out = vec![[0.; 2]; 96 * STEP];
    // Sixteenth notes at 120 BPM. Use the same pitch, dynamic and release
    // curves on the low, middle and high registers for every instrument.
    let mut events = Vec::new();
    for (bar, root) in [(0, 36), (1, 48), (2, 60)] {
        for (start, delta, duration, vel) in [
            (0, 0, 5, 35),
            (3, 7, 3, 51),
            (6, 12, 1, 68),
            (8, 12, 1, 68),
            (10, 12, 1, 112),
            (12, 0, 3, 89),
            (12, 7, 3, 84),
            (12, 16, 3, 100),
        ] {
            events.push((bar * 16 + start, root + delta, duration, vel));
        }
    }
    for (i, key) in [41, 48, 57, 60, 64, 69, 72].iter().enumerate() {
        events.push((48 + i, *key, 15 - i, 63 + i as u8 * 8));
    }
    for key in [36, 43, 52, 59, 62, 67, 72] {
        events.push((64, key, 17, 114));
    }
    let mut maximum = 0;
    let started = Instant::now();
    for (step, dst) in out.chunks_mut(STEP).enumerate() {
        for &(start, key, length, velocity) in &events {
            if step == start + length {
                voice.note_off(key);
            }
            if step == start {
                voice.note_on(key, velocity, 0., 640.);
            }
        }
        for block in dst.chunks_mut(128) {
            voice.render(block);
            maximum = maximum.max(voice.active_voices());
        }
    }
    let duration = started.elapsed();
    let mut file = BufWriter::new(std::fs::File::create_new(&args[2])?);
    let mut peak = 0f32;
    for sample in out.iter().flatten() {
        assert!(sample.is_finite());
        peak = peak.max(sample.abs());
        file.write_all(&sample.to_le_bytes())?;
    }
    file.flush()?;
    println!(
        "load_ms {:.2} render_ms {:.2} voices {maximum} peak {:.4}",
        load.as_secs_f64() * 1000.,
        duration.as_secs_f64() * 1000.,
        peak
    );
    for pitch in [36, 60, 72] {
        for velocity in [24, 40, 48, 56, 63, 64, 72, 80, 88, 96, 104, 120, 127] {
            voice.reset();
            voice.note_on(pitch, velocity, 0., 640.);
            let mut energy = 0f64;
            let mut first = None;
            for (i, block) in out[..12000].chunks_mut(128).enumerate() {
                voice.render(block);
                for (j, frame) in block.iter().enumerate() {
                    for &v in frame {
                        if v.abs() > 0.0001 {
                            first.get_or_insert(i * 128 + j);
                        }
                        energy += f64::from(v).powi(2);
                    }
                }
            }
            voice.note_off(pitch);
            println!(
                "key {pitch} velocity {velocity} rms_db {:.2} onset {}",
                10. * (energy / 24000.).log10(),
                first.unwrap_or(12000)
            );
        }
    }
    Ok(())
}
