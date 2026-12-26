# Guitar library and processing comparison

The Guitar category includes **Direct Electric Guitar** for an amp chain and **Archtop Acoustic** for a microphone-recorded sound. Clean Electric Guitar, Jazz Guitar, Nylon Guitar and Ukulele retain their existing patches.

```mermaid
flowchart LR
    O[Oscillator] -->|MIDI| D[Direct Electric Guitar]
    D -->|Audio| A[Guitar Amp]
    A --> C[Guitar Cabinet]
    C --> M[Master]
```

Set Guitar Amp to **Clean**, **Edge of breakup** or **Driven**. Use **Drive** to set preamp gain and **Trim** to match levels between settings.
Set Guitar Cabinet to **Open back** for stronger upper mids or **Closed back** for more low-mid body and a darker top. The cabinet has its own **Trim**.
Each effect has bypass and independent automation. Use a Splitter to send its processed audio and the signed remainder to different destinations.
Route Clean Electric Guitar and Jazz Guitar straight to the mix for their recorded amp tones. Route Archtop Acoustic or Nylon Guitar straight to the mix for the recorded microphone sound.

The Amp is a stereo preamp filter and asymmetric soft knee with input gain, makeup and output DC filtering.
The Cabinet shapes each stereo channel with minimum-phase enclosure, cone and presence filters. Those filters are original DSP with two parameter sets.
Both declare zero technical latency. The filters still shift phase. Driven settings at high input gain can introduce aliasing.
Mode and Voicing changes settle over a few milliseconds. Bypass and transport reset clear processing history.
Both effects use Diva's existing native graph, with permanent IDs `guitar-amp` and `guitar-cabinet`.

## Recordings, licenses and portability

| Candidate, exact source | Included material | Rights and obligations |
| --- | --- | --- |
| [FSBS Direct 2022-09-11](https://github.com/freepats/electric-guitar-FSBS-direct/releases/download/2022-09-11/EGuitarFSBS-direct-SFZ%2BFLAC-20220911.7z) | 60 edited mono pickup recordings and a new Diva SFZ. | [CC0 1.0](../../assets/sounds/CC0.txt) on the upstream bank recordings and SFZ permits use, modification, commercial redistribution and sharing copies in collected projects. Attribution and source delivery are optional. [Provenance](../../assets/sounds/direct-electric-guitar/Source.txt). |
| FSBS Clean and Jazz, 2026-08-07 [small and full archives](https://freepats.zenvoid.org/ElectricGuitar/clean-electric-guitar.html) | Existing small patches and their stereo or mono recordings. The full banks were compared locally. | CC0 1.0 on both releases grants the same bank and portable-project permissions as Direct. FreePats applied amp and effects processing in both recordings. |
| [Shinyguitar, revision 57243cc](https://github.com/sfzinstruments/karoryfer.shinyguitar/tree/57243cca85277dbcc120ce17c6178032f93c80f3) | 64 edited mic plucks, 16 release sounds and a new Diva SFZ. | The pinned [CC0 1.0 license](https://github.com/sfzinstruments/karoryfer.shinyguitar/blob/57243cca85277dbcc120ce17c6178032f93c80f3/LICENSE) covers the recordings used here. Use, editing, selling copies and portable collection are permitted. Attribution and source delivery are optional. [Provenance](../../assets/sounds/archtop-acoustic/Source.txt). |
| [Spanish Classical Guitar 2019-06-18](https://freepats.zenvoid.org/Guitar/acoustic-guitar.html) | Unchanged Nylon Guitar bank. | CC0 1.0 covers the recordings and SFZ, with the same bank and portable-project permissions as Direct. |
| [FSS Steel-String Acoustic Guitar 2020-05-21](https://freepats.zenvoid.org/Guitar/steel-acoustic-guitar.html) | Compared the small, filtered steel-string bank locally. | GPL-3.0-or-later with the [FreePats exception](https://freepats.zenvoid.org/licenses.html#GPLexception). Personal use, edits and commercial redistribution are allowed under the GPL. Distribute the bank or a collected project with the relevant license, notices and corresponding source. The exception covers music made using the bank. |
| [NeuralAmpModelerCore 0.6.2](https://github.com/sdatkinson/NeuralAmpModelerCore/releases/tag/v0.6.2) and [NAM VST3 0.8.2](https://github.com/sdatkinson/NeuralAmpModelerPlugin/releases/tag/v0.8.2) | Reviewed the C++ DSP library and VST3 state implementation. | [Core MIT](https://github.com/sdatkinson/NeuralAmpModelerCore/blob/v0.6.2/LICENSE) and [plug-in MIT](https://github.com/sdatkinson/NeuralAmpModelerPlugin/blob/v0.8.2/LICENSE) permit using, editing and commercially redistributing the code with its license and notice. A binary distribution also needs dependency notices. Models, IRs and presets require separate checks. |
| [ODN S-BE/S-HBE 6L6 model collection](https://www.tone3000.com/tones/odn-s-bes-hbe-6l6-49495), e.g. SBE-OD-BLUE-DI-01-12-12-G3 | A user-installed NAM capture candidate. Reviewed the publisher's documented terms and capture. | [Publisher terms](https://overdriven.fr/overdriven/index.php/nam-models/) permit commercial and personal outputs. Modification rights for the model file are unconfirmed. Commercial redistribution and shipping the model in a shared project require permission. Credit alone does not grant that permission. |
| [Overdriven.fr M-212 / GB55](https://overdriven.fr/overdriven/index.php/irdownloads/), generation 4, 2025-11-24 | User-installed cabinet IR collection. Reviewed the published terms. | [Publisher terms](https://overdriven.fr/overdriven/index.php/about/) allow personal and commercial productions using the IR. Rights to share a modified IR are unconfirmed. Redistribution with a product, preset or portable project requires permission. |
| Diva native processing and maps | Amp and Cabinet source and parameter defaults. Direct Electric Guitar and Archtop Acoustic use new Diva SFZ mappings. | Diva code uses [GPL-3.0-only](../../LICENSE). The new mappings in the two CC0 bank folders are also dedicated under CC0 1.0. Saved projects collect mapping text and referenced samples. Native effect settings are stored in the project. The Diva executable supplies the DSP. |

The two new banks omit the upstream artwork and Sforzando GUI, presets and bank registration.
The app can collect a portable copy of every required guitar sample. Native Amp and Cabinet settings need no additional files.
The original recordings and edited plucks are isolated notes. The listening excerpts use an original test pattern.

### Hosted path

A hosted NAM setup needs an installed, compatible VST3 class, matching vendor and version, and permissions for its model and cabinet files. #17 provides Diva's hosted Effect path.
NAM 0.8.2 stores model and cabinet **paths** beside its parameters. Moving a Diva project therefore also requires making those paths valid again.
The plug-in reports the loaded model plus active cabinet latency in host frames. The native effects report zero technical frames at every supported rate.
These findings come from reading the [versioned plug-in source](https://github.com/sdatkinson/NeuralAmpModelerPlugin/blob/v0.8.2/NeuralAmpModeler/NeuralAmpModeler.cpp), including `SerializeState` and `_UpdateLatencyAndTail`. Actual latency depends on the chosen assets and rate.
NAM VST3 was absent from the local scan directories. Its sound, CPU, layout negotiation, editor and recall were unverified here. The [Diva VST3 verification](vst3.md) covers the host contract independently.

## Playability and tradeoffs

**Direct Electric Guitar** (`direct-electric-guitar`) covers MIDI 35–86 from bridge pickup recordings. Keys 35–65 use separate source dynamics and two alternating picks per dynamic. Higher keys have two alternating picks and velocity gain.
It keeps up to 2.85 seconds of each natural decay. Short gates and a short Instrument Release give a muted rhythm. Dedicated palm-mute, release, string-selection, slides and bends are outside this mapping.

**Archtop Acoustic** (`archtop-acoustic`) covers MIDI 40–84. It adds two recorded dynamics, alternating plucks and one quiet recorded release per anchor. It keeps up to 2.65 seconds of each natural decay.
Diva maps microphone samples and leaves pickup blend, note noises on auxiliary keys, vibrato, damping, unison and Sforzando controls to the full upstream bank.

For both patches, use the normal Instrument Attack and Release controls. Switch them to Free and start at 0–5 ms Attack and 30–80 ms Release for short picking.

## Listening comparison

All examples use the same four-bar exercise at 120 BPM. It moves through short low-string gates, four repeated E3 picks, three staggered chords and a sustained high phrase.
The guitar has 0 ms Attack and 40 ms Release. Each stereo solo matches −25 dBFS RMS across 8.1 seconds. Each mix adds the same level-matched Finger Bass and Studio Kit stems.
There is a half-second gap between examples.

| Audio | Excerpts in order |
| --- | --- |
| [Amp and cabinet](audio/guitar-amp.mp3) | Dry Direct, Clean / Open back, Edge / Open back, Driven / Open back, Driven / Closed back |
| [Bank comparison](audio/guitar-banks.mp3) | Small Clean, full Clean, small Jazz, full Jazz, full Direct, Nylon, FSS Steel-String, Archtop |
| [In a mix](audio/guitar-mix.mp3) | Small Clean, small Jazz, Clean / Open back, Edge / Open back, Driven / Closed back, Nylon, Archtop |

The full Clean and Jazz banks add recorded dynamics and varied attacks, while their amp color remains baked into the samples.
The compact direct bank alternates two attacks and preserves the pickup sound for the native chain. Clean has little added distortion, Edge adds compression and harmonics, and Driven has the strongest saturation.
On the exercise, switching Driven from Open back to Closed back moved the median spectral centroid from 1,170 to 1,082 Hz.

Archtop had a brighter pick sound than Nylon in the matched exercise. Their median spectral centroids were 2,479 and 822 Hz. Steel-String measured 2,291 Hz and used one sample per pitch zone.
Archtop adds alternating attacks, recorded dynamics and release sounds. This made a distinct acoustic choice alongside Nylon without adding a third acoustic set.

### Playing checks

Pinned sfizz accepted all regions and produced a clean attack on every advertised pitch at velocities 35, 79 and 114.
Hard attacks at E2, G3 and E4 had 7–25 times the power of soft attacks for the direct bank and 6–25 times for the archtop bank.
Consecutive hard-pick waveform correlation ranged from −0.22 to 0.05 for Direct and 0.64 to 0.89 for Archtop. The same notes in Nylon Guitar had correlation 1.00.
At 63–167 ms after release, archtop peaks measured 0.0041–0.0115. Direct peaks were near 0.000001. All voices stopped within the checked 600 ms.

The comparison prompted a +12 dB Archtop mapping trim. It raised the unnormalized exercise level from −48.8 to −36.8 dBFS RMS. The recordings were preserved.
At the sampler output, the loudest isolated velocity-127 pick peaked at −11.2 dBFS.
A six-string open E chord staggered by 6 ms peaked at −8.8 dBFS with velocities of 102–115. The same chord at full velocity peaked at −4.6 dBFS.

### Footprint and render cost

The PCM column estimates the 32-bit decoded payload of the sample files. Actual resident memory also includes the sampler, renderer and allocator.
Preparation times include validation and decoding inside the offline engine after collection. This was one debug run on an Apple Silicon Mac at 48 kHz.

| Bank | Sample files | Collected assets | Decoded PCM | Prepare |
| --- | ---: | ---: | ---: | ---: |
| Clean Electric Guitar, small | 13 | 3.00 MiB | 20.7 MiB | 0.10 s |
| Clean Electric Guitar, full | 122 | 122.13 MiB | 856.5 MiB | 3.81 s |
| Jazz Guitar, small | 13 | 2.39 MiB | 14.8 MiB | 0.07 s |
| Jazz Guitar, full | 122 | 63.86 MiB | 700.1 MiB | 1.88 s |
| FSBS Direct, full | 122 | 74.29 MiB | 419.2 MiB | 2.06 s |
| Direct Electric Guitar | 60 | 4.09 MiB | 31.3 MiB | 0.18 s |
| Nylon Guitar | 48 | 5.05 MiB | 37.8 MiB | 0.22 s |
| FSS Steel-String Acoustic Guitar, small | 13 | 5.10 MiB | 10.2 MiB | 0.01 s |
| Archtop Acoustic | 80 | 4.73 MiB | 29.2 MiB | 0.16 s |

Rendering the 8.1-second guitar part took 0.039 s for Direct alone and 0.121–0.125 s through the native chain.
These offline wall times indicate relative processing cost in this fixture. Device callback utilization requires a separate timed live run.
Both effects add settings and no audio assets to a project. The two edited sample sets total 8.81 MiB.

### Reproduce

Extract [full Clean](https://github.com/freepats/electric-guitar-FSBS-clean/releases/download/2026-08-07/EGuitarFSBS-clean-SFZ%2BFLAC-20260807.7z), [full Jazz](https://github.com/freepats/electric-guitar-FSBS-jazz/releases/download/2026-08-07/EGuitarFSBS-jazz-SFZ%2BFLAC-20260807.7z), [full Direct](https://github.com/freepats/electric-guitar-FSBS-direct/releases/download/2022-09-11/EGuitarFSBS-direct-SFZ%2BFLAC-20220911.7z) and [small FSS Steel-String](https://freepats.zenvoid.org/Guitar/FSS-SteelStringGuitar/FSS-SteelStringGuitar-small-SFZ-20200521.tar.xz) under `target/guitar-sources`, keeping their archive directory names.
The [comparison fixture](../../crates/library/tests/guitar_comparison.rs) reads the other banks from the Library and writes interleaved stereo float32 PCM to `target/guitar-sources/render`.

```sh
cargo test --locked -p diva-library --test guitar_comparison -- --ignored --nocapture
cargo test --locked -p diva-library --test guitars
cargo test --locked -p diva-engine --lib guitar_
```

The guitar regression opens both banks, auditions and plays them, and checks for byte-identical WAV export after moving the project and removing the imported source.
