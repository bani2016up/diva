# Phaser

Add Phaser from the Library under Audio FX → Modulation. It also works as a Splitter effect. The same processor runs on both paths, with an independent state for each instance.

| Page | Controls |
| --- | --- |
| Range | **Center** sets the geometric midpoint in Hz. **Span** sets the total sweep width in octaves. |
| Sweep | **Auto** runs a sine sweep. **Manual** uses **Position** from 0% to 100%. The midpoint is 50%. Automate this control or route a Modulation cable to it. |
| Motion | **Rate** defaults to **Sync 1/1**, one sweep per whole note. Open the rate reading to select another division or switch to Free Hz. **Stereo** offsets the right Auto sweep from the left by a signed angle. At 0° the two sweeps match. |
| Stages | **4** produces two notches for a slow vintage sweep. **8** produces four. **12** produces six for a denser response. **Feedback** recirculates the wet signal with the selected polarity and emphasizes different peaks. |
| Blend | At **50%**, dry and wet form the deepest notches when Feedback is zero. At **100%** with zero Feedback, only the all-pass phase response remains. |

The editor plots static magnitude against frequency. Auto shows the center response and two sweep limits. Manual shows the response at the selected Position. To hear stepped motion, put two Position points at the same time and hold the next value with another point. Connect a Modulation source to Position in Manual to drive the same sweep range directly.

## Signal path

```mermaid
flowchart LR
    X["Stereo input"] --> Dry["Dry"]
    X --> AP["4, 8 or 12 all-pass stages"]
    AP --> Z["Feedback · one sample"]
    Z --> AP
    AP --> Blend["Blend"]
    Dry --> Blend
    Blend --> A["Output / Splitter A"]
    Dry --> B["Dry minus A · Splitter B"]
    A --> B
```

Each stage changes phase while keeping unity magnitude with stationary controls and no feedback. Mixing dry and wet cancels frequencies where the phase difference reaches an odd multiple of 180°. As the stage center moves, those notches move. Flanger instead forms its comb with a short varying delay.

Each channel keeps a separate cascade and feedback history for each stage count. Stage changes crossfade between their outputs. Frequency, blend and feedback changes use a 3 ms smoothing time constant. Sweep frequencies stay between 10 Hz and 45% of the sample rate. Feedback is limited to ±80%, with input gain reduced as feedback increases. The right phase offset only affects Auto sweep.

Technical latency is **0 frames**. The all-pass phase response is part of the sound. Bypass sends dry audio straight through. On a Splitter, B carries the signed difference and A + B reconstructs the aligned input at unity gain. The Splitter can add common alignment if another prepared setting requires latency.

## Level-matched examples

Each 4-second example starts with 2 seconds dry, then repeats the same source through Phaser. Both excerpts target 0.05 RMS (−26.0 dBFS) before encoding. The source waveforms are synthesized in the export test.

- [Electric piano · four-stage Auto sweep](audio/phaser-electric-piano-ab.mp3). Strike and decay leave space to hear both moving notches. Center 650 Hz, Span 4 octaves, Sync 1/1 at 120 BPM and Stereo +65°.
- [Sustained synth · twelve-stage Manual sweep](audio/phaser-synth-ab.mp3). Broad harmonics reveal the denser notches and abrupt Position changes. Center 950 Hz, Span 5 octaves and Feedback −18%.

Regenerate the four consecutive dry and wet WAV excerpts through Diva’s WAV exporter.

```sh
DIVA_PHASER_EXAMPLES=/tmp/diva-phaser cargo test --locked --offline -p diva-storage --test export phaser_level_matched_audio_examples
```

The [DSP tests](../../crates/engine/src/dsp_tests/phaser.rs) measure the all-pass and mixed responses, stereo timing, feedback, transition smoothing, and live and offline parity. The [export tests](../../crates/storage/tests/export/phaser.rs) cover recall, bypass, Undo, parallel alignment, Splitter reconstruction, and level matching.
