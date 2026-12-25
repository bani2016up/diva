# Bass comparison and distribution decision

Keep Finger Bass and Picked Bass. Add three contrasting sounds in the existing Bass category on the regular Instrument.

- **Hollow Bass** covers fingerstyle five-string lines down to B0.
- **Growl Bass** brings out fret and string noise on hard accents.
- **Upright Bass** adds acoustic pizzicato with a faster natural decay.

Babyblue competes with the existing clean pick sound. Leave it out to keep the library small.

## Listening comparison before integration

The [comparison phrase](../../crates/library/examples/compare-basses.rs) plays repeated eighths, two syncopated bars, a three-second low E and short accents.
It uses MIDI 28–43, within all six mappings. Short gates approximate a mute. The trial maps contain finger or pick attacks and pizzicato. Their source banks may provide other articulations.
Each trial map uses two dynamics and two successive recordings per root and dynamic.
The first comparison used 236 individual notes verified against the pinned Git object IDs.

Each native stereo render lasts 12 seconds at 48 kHz. Match the solo to −23 LUFS with a constant gain.
Use that gain again in the mix, with a kick on beats one and three at 120 BPM. Use no other processing.

| Sound | Solo | With the kick |
| --- | --- | --- |
| Finger Bass | Round and even. The same attack returns on every eighth. | Steady low end with a soft edge. |
| Picked Bass | Distinct pick at the front of the note. | The syncopated line cuts through cleanly. |
| Darkblack | Woody, full notes with a pronounced pluck. The repeated E varies in tone. | The pluck stays distinct even when the low end overlaps the kick. |
| Babyblue | Cleaner, lighter attack than Darkblack with a narrow, bright middle. | Fills a similar role to Picked Bass. |
| Growlybass | An emphatic string rattle and sharper high end, especially on accents. | Its attack is the easiest of these six to pick out against the kick. |
| Meatbass | Short woody thump followed by a much softer sustained note. | The kick dominates simultaneous attacks. Short notes work well in the gaps. |

### Signal checks

| Sound | Matched solo dBTP | Mix LUFS | Spread across eight attacks in dB |
| --- | ---: | ---: | ---: |
| Finger Bass | −10.1 | −21.9 | 0.00 |
| Picked Bass | −7.9 | −22.0 | 0.00 |
| Darkblack | −4.4 | −22.0 | 0.37 |
| Babyblue | −8.2 | −22.1 | 0.33 |
| Growlybass | −5.4 | −22.0 | 0.25 |
| Meatbass | −7.9 | −22.7 | 0.03 |

Spread measures the difference between the highest and lowest RMS levels in the first 162.5 ms of each repeated note.
In every trial the left and right channels had correlation 1.000, rounded to three decimals. The last second was silent.
Median onset at 5% of peak was 22–24 ms for Darkblack and under 1 ms for Growlybass and Meatbass.
The first Growlybass hard low E was about half a semitone sharp. The soft Meatbass low C was about half a semitone flat.
The delivered maps adjust tuning and lead-in while preserving differences between strikes.

### Cost of the trial maps

One debug process per sound on Apple Silicon. Load and render are elapsed milliseconds. Rendering covers 12 seconds in blocks of up to 128 frames.
CPU and peak resident memory cover the whole process, including file output. Local load is variable. These runs give no callback time guarantee.
Size counts the SFZ and its referenced files, the main cost of collecting a patch in a project.

| Trial | Load ms | Render ms | CPU user + system seconds | Peak RSS MiB | SFZ + samples MiB |
| --- | ---: | ---: | ---: | ---: | ---: |
| Finger Bass | 225 | 26 | 0.17 + 0.04 | 25 | 3.19 |
| Picked Bass | 146 | 56 | 0.18 + 0.04 | 24 | 2.79 |
| Darkblack | 321 | 29 | 0.14 + 0.09 | 72 | 40.39 |
| Babyblue | 346 | 31 | 0.14 + 0.08 | 68 | 37.86 |
| Growlybass | 447 | 58 | 0.13 + 0.08 | 68 | 42.55 |
| Meatbass | 159 | 35 | 0.12 + 0.05 | 55 | 27.76 |

## Rights by component

For each [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/) recording below, personal use, edits, commercial distribution and copies inside portable projects are permitted.
These recordings require neither attribution nor source disclosure. Each bank keeps source notes for provenance.

| Material | Exact source and terms | Delivery |
| --- | --- | --- |
| Finger Bass and Picked Bass | FreePats [Bass Guitar YR 2019-09-30](https://freepats.zenvoid.org/ElectricGuitar/clean-electric-bass.html), [CC0 archives](../../assets/sounds/README.md) | Preserve the recordings, definitions, versions and IDs. |
| Darkblack and Babyblue | Karoryfer Samples, [Black and Blue Basses 6e7d674](https://github.com/sfzinstruments/karoryfer.black-and-blue-basses/tree/6e7d674cdb41be7a54dbccb15472401ad01099b9), [CC0](https://github.com/sfzinstruments/karoryfer.black-and-blue-basses/blob/6e7d674cdb41be7a54dbccb15472401ad01099b9/license) | Only [Darkblack finger plucks](https://shop.karoryfer.com/pages/free-black-and-blue-basses). Exclude Babyblue recordings. |
| Growlybass | Karoryfer Samples, [4f48326](https://github.com/sfzinstruments/karoryfer.growlybass/tree/4f483268fc66b5a6d5781d421c0d11b8d08d3fc6), [CC0](https://github.com/sfzinstruments/karoryfer.growlybass/blob/4f483268fc66b5a6d5781d421c0d11b8d08d3fc6/LICENSE) | Sustain recordings only. Exclude scrapes, staccato and separate release samples. |
| Meatbass | Karoryfer Samples, [ac9e859](https://github.com/sfzinstruments/karoryfer.meatbass/tree/ac9e859564bda286ab5ec672d00ff1aa2fef2895), [CC0](https://github.com/sfzinstruments/karoryfer.meatbass/blob/ac9e859564bda286ab5ec672d00ff1aa2fef2895/LICENSE) | Pizzicato recordings only. Exclude bowing and percussive noises. |
| Source mappings, presets and artwork | Third-party data from the three revisions above | Exclude all original SFZ maps, XML banks, presets, manuals and GUI assets. No dependency on Sforzando or an account. |
| New mappings | Diva SFZ definitions, tuning, velocity transitions and level trims | Collected with each song. There is no separate public grant for these definitions in this repository. |
| Native engine | [sfizz 1.2.3](https://github.com/sfztools/sfizz/tree/1.2.3), [BSD 2-Clause](https://github.com/sfztools/sfizz/blob/1.2.3/LICENSE) | Personal use, adaptation and commercial distribution with copyright, license and disclaimer notices. No source disclosure. Engine code stays outside project folders. |

For the Diva maps, recipient rights to personal use, modification, commercial redistribution and project sharing remain unspecified.
Attribution and source obligations for recipients are also unspecified. The recording licenses cover the source audio.

### User-installed alternative

[Surge XT 1.3.4](https://github.com/surge-synthesizer/releases-xt/releases/tag/1.3.4) offers a different performance option.
The [String oscillator](https://surge-synth-team.org/surge-xt/) models plucked or bowed strings with two waveguides.
[Fingered portamento](https://surge-synth-team.org/surge-xt/manual/scene-controls/) can glide between overlapping notes.
This option requires a compatible VST3 host and a local installation on every computer. The review used documentation only.

The [engine source](https://github.com/surge-synthesizer/surge/tree/f7b97c682ade0b87da85ca5968b63d5c7c98e68d) uses [GPL 3 or later](https://github.com/surge-synthesizer/surge/blob/f7b97c682ade0b87da85ca5968b63d5c7c98e68d/LICENSE).
Private use and modification are permitted. Commercial redistribution requires compliance with the GPL, including notices and corresponding source for distributed binaries.
Rights to redistribute the factory presets, recordings and wavetables were not assessed.
No Surge code or data ships with these banks or their collected projects.


## Delivered patches

The shipped maps use 176 mono 44.1 kHz FLAC files. Each bank includes a source table for its two dynamics and alternating takes.
Velocity blends the two recorded dynamics from 66 to 93. The patch also applies normal velocity tracking.
The notes play their natural decay and respond to the Instrument's Attack and Release. Growl Bass sustains up to six seconds.

The loudest Growlybass takes and one Meatbass E♭1 strike had audible distortion during the comparison.
Source PCM checks found 623 full-scale samples in the selected Growlybass `ff` takes and 39 in Meatbass `eb1_vl4_rr3.wav`.
Growl Bass uses the cleaner `f` recordings. Upright Bass replaces the affected take and pairs it with a different soft strike.
The final files have no full-scale PCM samples. Each starts at zero and ends within one 16-bit step of zero.
Tune, level, onset and polarity edits are documented with the exact source takes in each bank.

| Patch | MIDI range | Recorded roots | Files | Bank MiB | Solo dBTP | Mix LUFS | Repeated attack spread dB |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Hollow Bass | 23–64 | 16 | 64 | 7.79 | −5.1 | −22.0 | 0.02 |
| Growl Bass | 25–63 | 14 | 56 | 7.51 | −3.6 | −22.1 | 0.11 |
| Upright Bass | 21–60 | 14 | 56 | 3.34 | −7.9 | −22.6 | 0.06 |

The final comparison matches each solo to −23 LUFS and uses the same kick part as the trials.
All three sounds are centered and the final second is silent. The notes still vary across successive takes.
Pitch measured across every supported key and both takes of each layer was within 10 cents of equal temperament.
The latest onset at 5% of peak was 3.21 ms.

| Patch | Load ms | Render ms | CPU user + system seconds | Peak RSS MiB |
| --- | ---: | ---: | ---: | ---: |
| Finger Bass | 108 | 29 | 0.148 + 0.023 | 25.2 |
| Picked Bass | 110 | 30 | 0.143 + 0.028 | 23.9 |
| Hollow Bass | 447 | 27 | 0.373 + 0.065 | 71.9 |
| Growl Bass | 599 | 34 | 0.420 + 0.075 | 74.5 |
| Upright Bass | 475 | 41 | 0.293 + 0.061 | 54.9 |

Medians of five debug processes per bank on Apple Silicon. The new patches reached four simultaneous voices in the phrase.
The FLAC banks take less disk space than the WAV trials. Their load time and process CPU were higher.
Collecting all three patches adds about 18.63 MiB of definitions and samples to a project, plus records in its manifest.

The [library tests](../../crates/library/tests/basses.rs) exercise every playable pitch across the velocity transition and compare WAV bytes before and after each project moves.
They remove the import copy before reopening. The [engine test](../../crates/engine/src/sampler_tests.rs) exercises audition and live playback through relocated SFZ banks.

The delivered patches expose velocity, standard note gates and the Instrument envelope. They have no dedicated hand mutes, slide recordings, articulation switches or separate release samples.
Use short notes for the syncopated muted feel. The presets stay playable with ordinary notes and require no hosted plug-in.

To repeat the phrase, run `cargo run --locked --offline -p diva-library --example compare-basses -- assets/sounds/growl-bass/patch.sfz /tmp/growl-bass.f32`.
Choose a fresh output path and read the output as 48 kHz stereo little-endian float32.
Measure integrated loudness before applying the constant gain. Use the same gain when mixing the ten kick hits spaced one second apart.
