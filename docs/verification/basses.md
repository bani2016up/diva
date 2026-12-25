# Bass comparison and distribution decision

Keep Finger Bass and Picked Bass. Add three contrasting sounds in the existing Bass category on the regular Instrument.

- **Hollow Bass** covers fingerstyle five-string lines down to B0.
- **Growl Bass** brings out fret and string noise on hard accents.
- **Upright Bass** adds acoustic pizzicato with a faster natural decay.

Babyblue competes with the existing clean pick sound. Leave it out to keep the library small.

## Listening comparison before integration

The [comparison phrase](../../crates/library/examples/compare-basses.rs) plays repeated eighths, two syncopated bars, a three-second low E and short accents.
It uses MIDI 28–43, within all six mappings. Short gates approximate a mute. The samples have no recorded hand mutes or slides.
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
Correct the tuning and lead-in while preserving the differences between strikes.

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
