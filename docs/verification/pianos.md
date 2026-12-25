# Piano comparison and distribution decision

## What the recording adds

Keep Upright Piano and FM Piano unchanged. Add **Concert Grand** for a clear attack within an arrangement and **Soft Piano** for exposed, muted parts.
Both are local acoustic Instruments with differently recorded soft and hard strikes. They use Diva's existing SFZ voice engine and the Keys category.
The original recordings and the redistribution rules below were reviewed before adding these patches.

## Listening comparison

[The comparison phrase](../../crates/library/examples/compare-pianos.rs) repeats the same rising figure at three octaves, then rolls a chord and holds a seven-note accent.
Each two-second figure contains quiet notes, repeated notes at equal velocity, a harder repeat and a chord.
Render at 48 kHz with the same 640 ms note release. Match each stereo solo to −23 LUFS with a constant gain.
Use the same backing part for each mix. It contains a bass following C and F, a kick, a snare and an eighth-note hat.
The mix level can vary with masking. Do not separately normalize the piano in each mix.

The following are listening impressions from the initial SFZ trials, including two-second excerpts at matching levels.
They apply to the specific microphone choices and mappings, not to all patches from these projects.

| Trial | Exposed passage | With the same backing |
| --- | --- | --- |
| Upright Piano | A rounded attack with a restrained bottom octave. | The middle stays distinct. The single-note repeats are quite similar. |
| FM Piano | Very even, with a bright bell-like edge. | The attack cuts through and sounds distinctly electric. |
| Osiris, una corda, microphone A | Soft edges and a short, muted high end. | The chord sits behind the hat and bass. A useful contrast for quiet sections. |
| Salamander, sampled subset | A clearly defined hammer attack on accents. | Chord tones stay distinct. Similar role to the VCSL trial. |
| VCSL grand, close, without sustain pedal | Bright onset and a more open chord with a damped release. | Clear accents above the bass without the electronic edge of the FM patch. |

### Resource and signal measurements before editing

Each row is one local process running the native sampler. Render time is elapsed time for rendering 12 seconds into memory at 128 frames per call.
The number includes voice activity polling. System load and file cache affect both times. Footprint is the peak for the entire process.
The trial uses a reduced selection of source files. The final patch sizes and checks are recorded separately.

| Trial | Load ms | Render ms | Peak MiB | Max active voices | Matched solo dBTP | Mix LUFS |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Upright | 650 | 60 | 131 | 14 | −3.0 | −22.0 |
| FM | 197 | 50 | 42 | 14 | −7.2 | −22.2 |
| Osiris | 2,398 | 158 | 431 | 18 | −1.6 | −21.5 |
| Salamander subset | 1,042 | 243 | 174 | 19 | −2.8 | −21.9 |
| VCSL | 1,426 | 133 | 423 | 31 | −4.8 | −21.5 |

The following process CPU times include loading the patch, rendering the comparison and running the subsequent velocity probes.
They come from `/usr/bin/time -l`. Size is the local trial directory in MiB, before trimming or collection.

| Trial | Files MiB | User CPU s | System CPU s |
| --- | ---: | ---: | ---: |
| Upright | 31.29 | 0.63 | 0.08 |
| FM | 8.79 | 0.28 | 0.03 |
| Osiris | 25.39 | 1.62 | 0.18 |
| Salamander subset | 40.44 | 0.89 | 0.11 |
| VCSL | 273.40 | 0.31 | 0.28 |

The comparison checked 244 files against upstream Git blob IDs. VCSL used 63 normal and 51 release files. Osiris used 103. Salamander used 27.
Osiris has about 27 ms of lead-in at the median 5% onset. VCSL has less than one millisecond. Salamander has about 14 ms.
Velocity 63 to 64 at middle C changed by 0.13 dB on the VCSL prototype and 0.16 dB on Osiris, using 250 ms of stereo energy.
Wider overlaps occasionally softened a higher velocity. For example, VCSL lost 0.88 dB from 56 to 63.
Reduce these overlaps and avoid keeping a long silent ending in RAM.

## Rights by component

Read [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/) and [CC BY 3.0](https://creativecommons.org/licenses/by/3.0/) with each upstream release.
CC0 does not require credit, source disclosure or a share-alike grant. Keep provenance with each bank.
All references to piano makers identify the sources. They imply no endorsement.

| Component | Source and terms | Personal use, adaptation, paid distribution and portable copies |
| --- | --- | --- |
| Upright Piano and FM Piano | FreePats [2022-02-21](https://freepats.zenvoid.org/Piano/acoustic-grand-piano.html) and [2016-11-12](https://freepats.zenvoid.org/ElectricPiano/synthesized-piano.html). [Archive list and CC0 notice](../../assets/sounds/README.md). | The existing recordings and SFZ definitions are CC0. All four uses are allowed. |
| Grand piano recordings | Versilian Studios, [VCSL c1ea7bc](https://github.com/sgossner/VCSL/tree/c1ea7bcc3c7309650ab0da9d15c9cd1fbc4a4c7e), [CC0](https://github.com/sgossner/VCSL/blob/c1ea7bcc3c7309650ab0da9d15c9cd1fbc4a4c7e/LICENSE). | All four uses are allowed. Only selected close microphone audio is needed. No generator scripts or source mappings are bundled. |
| Muted recordings | Versilian Studios and Karoryfer Samples, [Osiris Piano 18c6afc](https://github.com/sfzinstruments/Osiris_Piano/tree/18c6afccb60cff458edbf7c394571783e074e1e9), [CC0](https://github.com/sfzinstruments/Osiris_Piano/blob/18c6afccb60cff458edbf7c394571783e074e1e9/LICENSE). | All four uses are allowed. Use microphone A alone. No third-party presets, scripts, artwork or effects are needed. |
| New definitions and preset data | Diva-authored SFZ maps with original key, velocity and gain settings. No additional code or plugin binary. | No third-party mapping or plug-in license is required. Recipient permissions are unspecified for all four uses. See below. |
| Alternative grand | Alexander Holm, [Salamander Grand Piano v3, 3382bf9](https://github.com/sfzinstruments/SalamanderGrandPiano/tree/3382bf9496bba2486f5ab0de55a264d1dfc38404), [CC BY 3.0](https://github.com/sfzinstruments/SalamanderGrandPiano/blob/3382bf9496bba2486f5ab0de55a264d1dfc38404/LICENSE). | Private evaluation, modification and paid redistribution are permitted. Retain author, title, source, license and adaptation information when distributing samples, including inside projects. No source disclosure or share-alike obligation. Excluded from the bundle. |
| Engine | [sfizz 1.2.3, BSD 2-Clause](https://github.com/sfztools/sfizz/blob/1.2.3/LICENSE). The [packager](../../scripts/package-macos.sh) keeps the dependency notices. | Use, modification and commercial redistribution are allowed with copyright, license and disclaimer retained. No source disclosure requirement for the binary. The engine is part of Diva, outside each song. |
| Hosted alternative | [Pianoteq 9](https://www.modartt.com/pianoteq) provides physical modelling and VST3. | User installation and the appropriate vendor license are required. No redistribution rights were assumed. No plug-in or preset was installed, benchmarked or bundled. |

Diva collects these maps with each song. There is no third-party mapping dependency.
No separate public grant for the Diva maps appears in this repository.
Permissions for recipients to use them privately, modify them, redistribute them commercially or share them in projects remain unspecified.
Attribution and source obligations for recipients are also unspecified. The recording licenses cover the source audio.

## Playing limits

No pedal input is needed for either new sound. The trial uses note-off and Release. Pedal-dependent resonance, half pedalling and una corda switching were not measured.
The soft microphone selection stays fixed. Repeated notes at the same velocity retrigger the same recording.
The VCSL trial includes recorded key releases. The original Salamander ARIA program and its scripted pedal behavior were outside the sample comparison.


## Delivered patches

The shipped maps use stereo FLAC. Concert Grand contains 21 sampled keys at three strike velocities and 17 keys at three release velocities.
Soft Piano contains 30 sampled keys at two velocities. The SFZ map takes the nearest key in each layer.
Both patches use gain crossfades and retain the recorded variation between strikes.
Very long recordings fade over the last 1.6 seconds of the retained sample. The length cap falls from 9.5 seconds in the bass to 3.75 seconds in the treble.
Soft Piano drops the first 20 ms of lead-in and applies a 1.5 ms raised-cosine fade at the cut to suppress onset clicks. Neither patch requires a plug-in.

| Patch | Bank MiB | Load ms | Render ms | Peak MiB | Max voices in phrase | Solo dBTP | Mix LUFS |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Concert Grand | 22.57 | 887 | 126 | 186 | 29 | −3.3 | −22.0 |
| Soft Piano | 11.39 | 663 | 68 | 160 | 18 | −4.0 | −22.0 |

Total user and system CPU time was 0.94 + 0.08 s for Concert Grand and 0.72 + 0.05 s for Soft Piano across the full process.
Bank size is the sum of file bytes. A portable song adds the referenced recordings and SFZ once, plus manifest entries.
Memory includes the sampler and comparison process. These are single runs on Apple Silicon. They do not predict callback deadlines.
The solo figures use the same −23 LUFS match as the initial comparison.

- A pitch search in two-cent increments on the original recordings estimated offsets from −14 to +2 cents for Concert Grand and −10 to +6 for Soft Piano on sampled keys 36–72.
  The maps retain natural detuning there. From key 84 they correct about 65% of the estimated deviation to reduce treble stretch.
- On keys 36, 60 and 72, the largest adjacent change in 250 ms energy across velocities 24–127 was 0.310 dB for Concert Grand and 0.373 dB for Soft Piano.
- Two Soft Piano recordings and one Concert Grand recording needed a polarity reversal on both stereo channels.
  Before correction a stronger strike at MIDI 82 lost 9.73 dB as the layers mixed.
  The [crossfade test](../../crates/library/tests/pianos.rs) checks every key at three-velocity increments plus both edges of each transition.
  The largest cumulative drop in attack energy was 0.793 dB for Concert Grand and 0.739 dB for Soft Piano after correction.
- Six overlapping 16-note chords reached 64 active voices on both patches. Note-offs produced a measurable release with 640 ms Release.
  The final 50 blocks of a six-second tail were silent, with zero remaining voices.
- The [library tests](../../crates/library/tests/pianos.rs) compare WAV bytes before and after moving the collected project.
  [Engine tests](../../crates/engine/src/sampler_tests.rs) load the relocated SFZ through the production plan and cover native audition, stereo playback and Rust heap use.
  The zero-attack test checks both channels on all 88 Soft Piano keys across two velocities.

### Noise during recorded tails

Measure each delivered FLAC before the sampler envelope. Decode both channels at the recorded rate and compute RMS over the final 100 ms.
As a second check, measure the window from 300 to 200 ms before the end.
For the high band, process each channel through a second-order Butterworth high-pass at 8 kHz starting 200 ms before the end.
Report the final 100 ms after filtering. All levels are dBFS, combining both channels at equal weight.

| Bank | Files | Earlier median | Final median | Loudest final window | Loudest high band |
| --- | ---: | ---: | ---: | ---: | ---: |
| Concert Grand | 114 | −79.96 | −91.35 | −69.33, key 94 layer 2 | −91.92 |
| Soft Piano | 60 | −80.93 | −105.53 | −78.59, key 21 layer 2 | −107.70 |

These numbers include the remaining note, room sound, dither and any applied fade.
They describe quiet passages in the delivered recordings. An isolated microphone noise floor cannot be inferred from these tails.

To repeat the phrase, run `cargo run --offline --locked -p diva-library --example compare-pianos -- assets/sounds/concert-grand/patch.sfz /tmp/grand.f32`.
Choose a fresh output path. Read the resulting stereo file as 48 kHz little-endian float32.
