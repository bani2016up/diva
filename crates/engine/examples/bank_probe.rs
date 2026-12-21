//! Check pitch coverage, sample peaks and preparation cost without an output device.
use diva_engine::{EngineError, Instrument, Sampler};
use std::path::Path;
use std::time::Instant;

fn probe(path: &Path, release_note: Option<u8>) -> Result<(), EngineError> {
    let time = Instant::now();
    let mut synth = Sampler::load(path, 48_000)?;
    let took = time.elapsed();
    let mut audio = [[0.; 2]; 4800];
    let mut peaks = Vec::new();
    for pitch in 0..=127 {
        synth.note_on(pitch, 100, 0., 120.);
        synth.render(&mut audio);
        assert!(audio.iter().flatten().all(|x| x.is_finite()));
        let peak = audio.iter().flatten().map(|x| x.abs()).fold(0., f32::max);
        if peak > 1e-6 {
            peaks.push((pitch, peak));
        }
        synth.reset();
    }
    let peak = peaks.iter().map(|p| p.1).fold(0., f32::max);
    let stem = path.file_stem().unwrap_or_default();
    let name = if stem == "patch" {
        path.parent().and_then(Path::file_name).unwrap_or(stem)
    } else {
        stem
    }
    .to_string_lossy();
    println!(
        "{name}\t{:?}\t{:.1}\t{}-{}\t{}\t{:.1}",
        synth.layout(),
        took.as_secs_f64() * 1000.,
        peaks.first().map_or(0, |p| p.0),
        peaks.last().map_or(0, |p| p.0),
        peaks.len(),
        20. * peak.log10()
    );
    assert!(
        peak > 1e-6,
        "{} produced no audible pitches",
        path.display()
    );
    if let Some(pitch) = release_note {
        let mut tail = vec![[0.; 2]; 48_000];
        for ms in [0., 1., 6., 50., 350.] {
            synth.note_on(pitch, 100, 0., ms);
            synth.render(&mut audio[..960]);
            let peak = audio[..960]
                .iter()
                .flatten()
                .map(|x| x.abs())
                .fold(0., f32::max);
            assert!(peak > 1e-6, "the requested key has no attack");
            synth.note_off(pitch);
            synth.render(&mut tail);
            let end = tail
                .iter()
                .rposition(|sample| sample.iter().any(|x| x.abs() > peak * 0.001))
                .map_or(0, |i| i + 1);
            println!("Note {pitch}, Release {ms} ms, last frame above -60 dB after note-off {end}");
            synth.reset();
            synth.render(&mut audio[..128]);
            assert!(audio[..128].iter().flatten().all(|v| *v == 0.));
        }
    }
    Ok(())
}

fn main() -> std::process::ExitCode {
    println!("Bank\tSource\tLoad ms\tFirst–last\tKeys\tPeak dBFS");
    let mut result = std::process::ExitCode::SUCCESS;
    let mut release_note = None;
    for path in std::env::args_os().skip(1) {
        if let Some(note) = path.to_string_lossy().strip_prefix("--release=") {
            release_note = Some(note.parse().expect("expected a MIDI note number"));
            continue;
        }
        if let Err(error) = probe(Path::new(&path), release_note) {
            eprintln!("{error}");
            result = std::process::ExitCode::FAILURE;
        }
    }
    result
}
