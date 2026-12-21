use diva_engine::{Instrument, Sampler};
use std::path::Path;

fn sample_bank(id: &str) -> Sampler {
    let path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../assets/sounds/{id}/patch.sfz"));
    Sampler::load(&path, 48_000).unwrap()
}

fn strike(voice: &mut Sampler, pitch: u8) -> Vec<f32> {
    voice.reset();
    voice.note_on(pitch, 100, 0., 80.);
    let mut frames = vec![[0.; 2]; 4_800];
    for block in frames.chunks_mut(128) {
        voice.render(block);
    }
    voice.note_off(pitch);
    frames.into_iter().map(|frame| frame[0]).collect()
}

fn power(values: &[f32]) -> f32 {
    values.iter().map(|value| value * value).sum()
}

#[test]
fn glass_keys_plays_every_pitch_in_the_chords_and_bridge_octave() {
    let mut glass = sample_bank("glass-keys");
    for pitch in 60..=71 {
        assert!(
            power(&strike(&mut glass, pitch)) > 1e-4,
            "silent Glass Keys pitch {pitch}"
        );
    }
}

#[test]
fn studio_kit_covers_the_entire_demo_octave() {
    let mut drums = sample_bank("studio-kit");
    for pitch in 60..=71 {
        assert!(
            power(&strike(&mut drums, pitch)) > 1e-4,
            "silent Studio Kit pitch {pitch}"
        );
    }
}

#[test]
fn studio_kit_voices_the_demo_kick_snare_and_hat_with_the_original_transients() {
    let mut drums = sample_bank("studio-kit");
    for (demo, source) in [(61, 48), (64, 51), (66, 52)] {
        let a = strike(&mut drums, demo);
        let b = strike(&mut drums, source);
        let similarity =
            a.iter().zip(&b).map(|(x, y)| x * y).sum::<f32>() / (power(&a) * power(&b)).sqrt();
        assert!(
            similarity > 0.995,
            "{demo} did not trigger hit {source}: {similarity}"
        );
    }
}
