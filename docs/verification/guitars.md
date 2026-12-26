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
