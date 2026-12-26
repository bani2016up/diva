# Built-in synthesizer

Circuit Bass, Pulse Lead and Drift Pad play offline through the Instrument graph. They use the oscillators, filters and envelopes of Diva's bundled sfizz build.

| Sound | Library category | Saved preset ID | Voice design |
| --- | --- | --- | --- |
| Circuit Bass | Bass | `circuit-bass` | Filtered saw, sine sub and quick filter envelope |
| Pulse Lead | Synth | `pulse-lead` | Square and detuned saw, with delayed vibrato |
| Drift Pad | Pads | `drift-pad` | Opposed detuned saws and a triangle, with independent filter motion |

Pick a sound from **Instruments** in the Library or from an existing Instrument's sound selector. Connect an Oscillator to the Instrument and its audio output to Master or the rest of the graph. Use the connected Oscillator keyboard to audition pitches.

**Cutoff** opens the preset's filter across its musical range. **Motion** sets filter movement on the bass and pad, or vibrato depth on the lead. Both controls affect held notes and accept automation. Attack and Release start in Sync, with preset-specific note values. The shared timing menu also supports Free milliseconds. The engine reads the envelope at note onset.

The three presets share sfizz's limit of 64 region voices per instance. A key uses two region voices on the bass and lead and three on the pad. Release tails overlap new notes and count toward that limit. The controls cover filter position, motion depth, attack and release. All three presets respond to sustain and ±2 semitones of pitch bend from the [piano roll performance lanes](../midi-expression.md). CC1 adds vibrato on Pulse Lead alongside its Motion control. The other factory presets have no CC1 destination, and none of these presets map pressure. Oscillator or LFO editing and legato glide remain outside this preset set.

A saved node stores the preset ID and its controls. It adds no asset files or plugin requirements. Choosing another built-in preset keeps the node, cables, and linked automation. A switch to a sampled or VST3 Instrument requires removal of its Cutoff and Motion automation.

## Listening comparison

Each file plays the existing sample bank first and the new oscillator preset second. The split is at **0:09**. Both passes use the same original MIDI notes and Free envelopes. The lead's held note and the pad's first held chord demonstrate a change in Motion and Cutoff, respectively.

| Exercise | First pass | Second pass | Compared at |
| --- | --- | --- | --- |
| [Bass solo](audio/synth-bass.mp3) | Lately Bass | Circuit Bass | −25 LUFS |
| [Lead solo](audio/synth-lead.mp3) | Synth Bass & Lead | Pulse Lead | −25 LUFS |
| [Pad solo](audio/synth-pad.mp3) | Sweep Pad | Drift Pad | −29 LUFS |
| [Three-part mix](audio/synth-mix.mp3) | Existing banks | Built-in presets | −22 LUFS |

Lately Bass has a short FM attack and a different low-end contour. Circuit Bass keeps a sustained sine sub under its saw and a velocity-sensitive filter attack. The level-matched bass excerpt peaks at −8.5 dBFS, compared with −13.7 dBFS for Lately Bass.

Pulse Lead has a buzzy square tone with a delayed vibrato, which can deepen after the key is held. Synth Bass & Lead plays back the animation in its recorded waveform. Sweep Pad has a fixed recorded sweep. Drift Pad's detuned oscillators move independently left and right. During the chord, increasing its Cutoff raised high-pass analysis energy by about 10 dB through four cascaded 2.4 kHz sections. The two mixes use the base controls.

To recreate full-length WAVs and measure the same passages, run `python3 scripts/compare-synths.py` from the checkout. The probe uses the pinned patched sfizz dylib, Python 3 and FFmpeg. It writes the stereo files under `target/synth-comparison/audio`. The table reports one Apple silicon run. Setup includes sfizz creation and loading. Render time sums the native processing calls for nine seconds at 48 kHz. RSS is growth in process peak through setup.

| Sound | Peak region voices | Setup (ms) | Render (ms) | RSS growth (MiB) | Project audio and definition files |
| --- | ---: | ---: | ---: | ---: | ---: |
| Lately Bass | 2 | 68 | 15 | 13.5 | 1.22 MiB |
| Circuit Bass | 4 | 21 | 25 | 5.7 | 0 |
| Synth Bass & Lead | 2 | 66 | 14 | 25.2 | 3.96 MiB |
| Pulse Lead | 4 | 21 | 28 | 5.8 | 0 |
| Sweep Pad | 8 | 65 | 33 | 21.7 | 2.97 MiB |
| Drift Pad | 24 | 21 | 137 | 5.6 | 0 |

The oscillator versions loaded faster and used less memory in this comparison. Their active voices did more render work. These are isolated estimates and device callback costs depend on the complete graph.

## Candidate sources and distribution

| Exact candidate | Code and personal use | Modifications and commercial redistribution | Sound data and portable projects |
| --- | --- | --- | --- |
| [sfizz 1.2.3](https://github.com/sfztools/sfizz/tree/1.2.3), the existing pin | [BSD-2-Clause](https://github.com/sfztools/sfizz/blob/1.2.3/LICENSE) permits use and modification. Diva builds its [isolated random generator patch](../../crates/engine/patches/sfizz-instance-random.patch). | Redistribution is permitted with the copyright and license in source and the binary notices. Source publication is optional. | The three new SFZ mappings are Diva-authored. The engine generates every waveform. The project stores IDs and control values with no copied sound assets. |
| FreePats Lately Bass 2024-04-09, Synth Bass & Lead 2020-05-22 and Sweep Pad 2019-08-13 | Recorded banks already available through sfizz. See the [original archives, source notes and mappings](../../assets/sounds/README.md). | The bank authors publish their recordings and mappings under [CC0](../../assets/sounds/CC0.txt). Modification and commercial redistribution are permitted without required attribution. Diva preserves the source credits. | These banks can continue to ship inside the app or as the collected copies in a portable project. Their sampled timbres remain recorded. |
| [FunDSP 0.23.0](https://docs.rs/crate/fundsp/0.23.0/source/) | The exact [crate manifest](https://docs.rs/crate/fundsp/0.23.0/source/Cargo.toml.orig) offers MIT or Apache 2.0. It provides Rust oscillators, envelopes and filters. Diva would own the playable voice pool, timing, controls and presets. | Both licenses allow private modification and commercial redistribution. Retain the applicable notices and license. Apache 2.0 also requires marking changed files and retaining applicable NOTICE material. | A version could ship original presets without recordings. This release adds a dependency graph, even with its optional audio file and FFT features disabled. |
| [Surge XT 1.3.4](https://github.com/surge-synthesizer/releases-xt/releases/tag/1.3.4) | Hybrid oscillators, per-voice motion and deep modulation routing. The [tagged source and license](https://github.com/surge-synthesizer/surge/blob/release_xt_1.3.4/LICENSE) are GPL-3.0-or-later. Personal use and private modifications are allowed. | Commercial redistribution of the plugin is possible under the GPL, with license and notices, corresponding source and change notices for modified distributions. | [Upstream discusses separate treatment](https://github.com/surge-synthesizer/surge/issues/6741) of factory patches, skins, waveforms and template patches. Rights for copying an arbitrary factory patch with a portable project were not verified. |
| [Dexed 0.9.7](https://github.com/asb2m10/dexed/releases/tag/v0.9.7) | Editable six-operator FM with individual envelopes. The [source](https://github.com/asb2m10/dexed/tree/v0.9.7) uses the [GPLv3](https://github.com/asb2m10/dexed/blob/v0.9.7/LICENSE) plus an Apache 2.0 [msfa component](https://github.com/asb2m10/dexed/blob/v0.9.7/README.md). Personal use and private modifications are allowed. | Commercial redistribution of the plugin carries GPL source, notice and change-marking conditions. Preserve Apache 2.0 notices when distributing that component. | [The cartridge manager](https://asb2m10.github.io/dexed/) can load user or third-party SysEx. The code licenses do not establish redistribution rights for a separate cartridge collection or factory programs. |

The shipped implementation reuses the already licensed oscillator engine and keeps the existing SFZ banks available. An SFZ bank with further recorded articulations is useful for recorded timbre. The oscillator presets add direct control over timbre during a held note.

Surge XT and Dexed are user-installed [VST3 Instrument](../vst3-instruments.md) candidates. The receiving machine needs the matching plugin, plus any data the selected patch uses. Before sharing a project with embedded plugin state, confirm redistribution rights for the patch data it contains. The exact candidates were reviewed from upstream source and release information. Neither plugin was installed for listening or host compatibility checks.

## Project and playback verification

- Engine tests exercise four-note chords, release, DC and level, held-chord automation, stopped audition, live control changes, pitch bend, sustain, Pulse Lead modulation and hard reset on Stop.
- Domain tests cover preset identity and Sync and Free envelope state.
- The Library test adds a built-in synth and replaces its sound through the same picker.
- The storage test reopens a relocated project, auditions and plays it, and compares its WAV export with the original render.
