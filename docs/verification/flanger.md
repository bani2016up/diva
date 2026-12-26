# Flanger

Find **Flanger** and **Through-Zero Flanger** in **Library → Audio FX → Modulation**. Both accept stereo audio and can run as inserts or in an audio Splitter.

- **Flanger** adds a swept delay to the immediate dry signal. The separation between the two paths moves the comb notches. Use it for a repeating jet sweep on a sustained sound or drum loop.
- **Through-Zero Flanger** mixes an inverted delay against a dry reference delayed by 6 ms. The swept signal can arrive before, at or after that reference. Use the crossing for tape-style cancellation.

```text
                       ┌── variable tap ── wet polarity ──┐
Input ─────────────────┤                                Mix ── Output
                       └── dry reference ────────────────┘
                  Flanger: immediate dry, positive wet
          Through-Zero Flanger: 6 ms dry, inverted wet
```

## Controls

| Page | Controls |
| --- | --- |
| Timing | Base delay sets the center of the wet sweep. Sweep depth sets the excursion as a percentage of that base. With 100% depth, the tap moves from its one-sample minimum to twice the base delay. |
| Motion | Rate sets one LFO cycle per selected note division in Sync. Stereo phase offsets the right sweep relative to the left sweep. Set phase to 0° to keep the two taps together. |
| Mix | Feedback feeds the tap back into its own channel at −90% to +90%. Its sign changes the comb emphasis. Dry/Wet blends the two paths linearly. |
| Sweep | LFO moves the tap continuously. Manual holds it at Sweep position and lets an automation curve sweep across the range. With zero stereo phase, −100% gives the shortest tap, 0% selects the base and +100% gives the longest tap. |

The editor sketch shows the dry reference as a vertical line and the left wet sweep range as a horizontal bar. Manual mode adds markers for the two taps. The sketch follows the current settings.

Base delay starts at **Sync 1/128**. It also offers **1/96** and **1/64**, the divisions that fit the delay range from 40 to 240 BPM. **Free** accepts **0.25–96 ms**.
Rate starts at **Sync 1/1**. **Free** accepts **0.05–128 Hz**. The LFO runs one cycle per interval of the selected duration.

Control dials, automation curves, Undo and saved settings share the same targets. Continuous controls also accept modulation connections. Each variant keeps its own values when changing the Splitter selection.

## Crossing and alignment

At the default through-zero depth, the wet sweep crosses the 6 ms reference at every supported tempo. The crossing moves when Base delay or Sweep depth changes.

For a fixed cancellation, use **Through-Zero Flanger** with **Free Base delay 6 ms**, **Manual**, **Sweep position 0%**, **Stereo phase 0°**, **Feedback 0%** and **Dry/Wet 50%**.
The dry and wet paths then have equal amplitude and opposite polarity at the same time. At 48 kHz their taps meet on frame 288. At other rates Diva rounds the dry reference to the closest frame. Enter the corresponding whole-frame duration for an exact null when 6 ms falls between frames.

| Processor | Technical latency at 44.1 kHz | At 48 kHz | At 192 kHz |
| --- | ---: | ---: | ---: |
| Flanger | 0 frames | 0 frames | 0 frames |
| Through-Zero Flanger | 265 frames | 288 frames | 1152 frames |

Project routing compensates for that declared latency wherever processed and direct paths meet. Bypass retains the aligned dry path. WAV export removes the initial technical wait.
Wet sweep and feedback are musical delay. The Splitter sends the processed signal to A and the signed remainder to B. The two outputs recover the aligned input at unity gain.

## Listening examples

Each comparison plays the same original synthetic source three times in order. Dry comes first, then Flanger, then Through-Zero Flanger.
The versions are RMS matched to −24 dBFS before encoding.

- [Swept tone](audio/flanger-swept-tone.mp3) exposes the different notch patterns.
- [Drum loop](audio/flanger-drum-loop.mp3) exposes the effect on transients.

The examples use the default synced timing at 120 BPM. Flanger uses +33% feedback. Through-Zero Flanger uses −18%. The [WAV tests](../../crates/storage/tests/flanger.rs) generate the sources and render the level-matched takes.
Set `DIVA_FLANGER_EXAMPLES` to an output directory when running `flanger_examples_level_match_dry_classic_and_through_zero` to save the six PCM WAVs.

## Checks

- [DSP tests](../../crates/engine/src/dsp_tests/flanger.rs) measure the notch shift, timing at two tempos, both feedback polarities and an exact null at four rates. They check bypass, Splitter reconstruction, live loop alignment and allocation-free processing.
- [Project tests](../../crates/domain/tests/flanger.rs) check stable keys, migration of existing Splitters, Sync defaults and independent automation.
- [Native tests](../../crates/desktop/src/tests/flanger.rs) exercise both editors, timing controls and manual sweep with Undo.
- [WAV tests](../../crates/storage/tests/flanger.rs) check save and reopen, bypass and Undo, parallel phase alignment, and A + B reconstruction through Blender.
