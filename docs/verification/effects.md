# Registering audio effects

Give each distinct processor its own Library entry. Group related entries under one category.
Keep presets and alternate settings inside the same processor.

## Availability and identity

Standalone effects sum the connections to each input separately and produce one stereo output.
Compressor, Gate and Drum Gate have a Program input and a separate Sidechain detector. The detector never enters the Program mix.
[Vocoder](vocoder.md) accepts Carrier and Modulator audio on separate inputs. Only the Carrier supplies the dry path.
An audio Splitter accepts a Program source and an optional Sidechain, then produces two stereo outputs.
Its A and B outputs reconstruct the aligned Program signal, including when a key is connected.

| Library name | Project ID | Saved Splitter value | Standalone | Splitter | Technical latency |
| --- | --- | ---: | --- | --- | ---: |
| [EQ](../graphical-eq.md) | `eq` | 0 | Yes | Yes | 0 frames |
| [Auto Filter](../auto-filter.md) | `auto-filter` | 30 | Yes | Yes | 0 frames |
| [Compressor](compressor.md) | `compressor` | 3 | Yes | Yes | 0 frames with lookahead off |
| [Gate](gate.md) | `gate` | 24 | Yes | Yes | 0 frames |
| [Drum Gate](gate.md) | `drum-gate` | 25 | Yes | Yes | 0 frames |
| [Multiband Dynamics](../multiband-dynamics.md) | `multiband-dynamics` | 17 | Yes | Yes | 516 frames at 48 kHz |
| Saturator | `saturator` | 4 | Yes | Yes | 0 frames |
| [Tremolo](rhythm-effects.md) | `tremolo` | 27 | Yes | Yes | 0 frames |
| [Auto Pan](rhythm-effects.md) | `auto-pan` | 28 | Yes | Yes | 0 frames |
| [Bitcrusher](bitcrusher.md) | `bitcrusher` | 5 | Yes | Yes | 0 frames |
| [Guitar Amp](guitars.md) | `guitar-amp` | 15 | Yes | Yes | 0 frames |
| [Guitar Cabinet](guitars.md) | `guitar-cabinet` | 16 | Yes | Yes | 0 frames |
| [Flanger](flanger.md) | `flanger` | 22 | Yes | Yes | 0 frames |
| [Through-Zero Flanger](flanger.md) | `through-zero-flanger` | 23 | Yes | Yes | 6 ms, rounded to frames |
| Delay | `delay` | 2 | Yes | Yes | 0 frames |
| Tape Delay | `tape-delay` | 7 | Yes | Yes | 0 frames |
| Diffuse Delay | `diffuse-delay` | 8 | Yes | Yes | 0 frames |
| Rhythm Delay | `rhythm-delay` | 9 | Yes | Yes | 0 frames |
| Lo-Fi Delay | `lofi-delay` | 10 | Yes | Yes | 0 frames |
| Reverb | `reverb` | 1 | Yes | Yes | 0 frames |
| [Utility](../utility.md) | `utility` | 6 | Yes | Yes | 0 frames |
| [Room Reverb](reverb-spaces.md) | `reverb-room` | 11 | Yes | Yes | 0 frames |
| [Hall Reverb](reverb-spaces.md) | `reverb-hall` | 12 | Yes | Yes | 0 frames |
| [Plate Reverb](reverb-spaces.md) | `reverb-plate` | 13 | Yes | Yes | 0 frames |
| [Modulated Reverb](reverb-spaces.md) | `reverb-modulated` | 14 | Yes | Yes | 0 frames |
| [Convolution Reverb](../convolution-reverb.md) | `convolution-reverb` | — | Yes | No | 128 frames |
| [Classic Chorus](chorus.md) | `chorus-classic` | 18 | Yes | Yes | 0 frames |
| [Ensemble Chorus](chorus.md) | `chorus-ensemble` | 19 | Yes | Yes | 0 frames |
| [Pitch Shifter](../pitch-shifter.md) | `pitch-shifter` | 20 | Yes | Yes | 2,048 frames at 48 kHz |
| [Vocal Pitch Shifter](../pitch-shifter.md) | `vocal-pitch-shifter` | 21 | Yes | Yes | 2,048 frames at 48 kHz |
| [Phaser](phaser.md) | `phaser` | 26 | Yes | Yes | 0 frames |
| [Vocoder](vocoder.md) | `vocoder` | — | Yes | No | 0 frames |
| [Frequency Shifter](frequency-shifter.md) | `frequency-shifter` | 29 | Yes | Yes | 768 frames at 48 kHz |

The table lists the built-in processors. A standalone node saves the permanent ID.
The [Library](../../crates/desktop/src/library/registry.rs) prefixes that ID with `add-` for pins and recent choices.
The numeric selector identifies a Splitter effect in saved controls, curve bases, overrides and points.
Names and display order may change independently.

Each instance owns its processor state. Curves address the node ID and parameter key.
Each selectable implementation needs distinct keys so switching back restores its settings and automation.
EQ also addresses repeated bands by ID.

[Convolution Reverb](../convolution-reverb.md) uses the project-owned recording resolver and has 128 frames of technical latency. Its standalone catalog entry has no saved Splitter value.

## Add a processor

1. Define the control keys and their specifications in [parameter.rs](../../crates/domain/src/parameter.rs).
   Add one entry to the [effect catalog](../../crates/domain/src/effects.rs) with a permanent ID, Library metadata and the keys in dial order.
2. Use `Some(Slot::Saved(n))` for the next unused selector. Keep published slots permanent and contiguous.
   The compiler rejects duplicate and missing slots. Use `None` when an effect needs a different input layout or its own assets.
3. Add a module in [dsp](../../crates/engine/src/dsp) and one `Variant => module,` entry in [processors](../../crates/engine/src/dsp/mod.rs).
   Its `Processor` provides `new(rate)`, `latency(rate)`, `reset()` and `process(input, aligned, controls)`.
   Processors in the `keyed` group also receive the aligned Sidechain frame when connected.
   The second frame is the dry signal aligned to the declared latency. Musical echoes belong to the sound.
   Allocate in `new`. Keep `reset` and `process` free of allocation, disposal and blocking work.
4. Draw the response in [the editor](../../crates/desktop/src/processors/effects.rs). A custom Library glyph is optional.
   The catalog supplies the Library entry, selector choices, parameter pages and preview controls.
5. Record the input layout and latency above. Exercise old documents, independent instances, automation, playback, preview and WAV export.

## Switching and latency

Only inexpensive processors marked `warm` stay ready in every Splitter. Currently these are EQ, Compressor and Saturator.
The [Splitter](../../crates/engine/src/dsp/splitter.rs) also prepares the current choice, curve base, manual override and every automated choice.
Delay and Reverb therefore reserve storage only where needed.

The longest prepared delay sets a common alignment. Shorter processors receive correspondingly delayed input.
Changing the selection resets the newly active wet state and preserves the common dry history.

```text
input ─┬─ padding ─▶ selected processor ─┬──▶ A
       │                                │
       │                                ▼ (−)
       └─ common delay ──────────────▶ subtract ─▶ B
```

Bypass sends the aligned input to A and silence to B. Otherwise B carries the signed difference between the aligned input and A.
At unity gain, A + B recovers that input within floating-point precision.
The [preview](../../crates/engine/src/dsp/preview.rs) prepares the displayed processor and compares against its aligned input.

The control thread prepares missing processors before a live edit.
If the alignment stays constant, the callback swaps them at a block boundary and returns retired processors for disposal.
Changing the maximum latency on a path to Master requires a new plan and pauses playback.
Automated choices already share their maximum latency from the first frame.

Queued frames keep their musical position across loop wraps.
[WAV export](../../crates/engine/src/render/offline.rs) discards the initial technical delay and flushes queued samples at the end.
The file keeps its requested range and tail length.

## Flanger fixtures

Enable `registry-fixtures` only with disposable documents.
Normal builds omit the two test processors. Their temporary selector values move as production effects are added.

| Flanger | ID | Test slot | Standalone and Splitter | Technical latency |
| --- | --- | --- | --- | ---: |
| Hollow | `hollow` | Last | Stereo, inverted comb with a sinusoidal sweep | 11 frames |
| Jet | `jet` | Penultimate | Stereo, positive comb with a triangular sweep | 0 frames |

```sh
cargo test --locked --offline --workspace --all-features registry_fixture
cargo test --locked --offline --workspace
```

- [Domain tests](../../crates/domain/tests/effect_registry.rs) lock published IDs and selector values and exercise independent curves, Undo and Redo.
- [Library tests](../../crates/desktop/src/library/tests.rs) add both variants and reverse the catalog before testing recall, sorting and project reopening.
- [DSP tests](../../crates/engine/src/dsp_tests.rs) check separate histories, live edits, bypass, reconstruction and preview. They detect heap operations in the callback.
- [Transport tests](../../crates/engine/src/transport_tests.rs) cover loop wraps and playback shorter than the processing delay.
- [WAV tests](../../crates/storage/tests/export.rs) compare aligned samples across different block sizes and automation changes.
- [Starter song checks](release.md) give the expected render hashes for First Light and Night Drive.

[Delay controls and comparisons](delay.md) cover tempo, stereo routing, and the five algorithms.
