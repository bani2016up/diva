# Native V1 verification map

The [delivery plan](../delivery.md#candidate-work-packages) defines the checks. The tables below link each check to its native evidence.
Commit IDs identify the first implementation or a relevant regression fix. Later tests run against the combined workspace on `main`.
The [earlier release report](release.md) records the first integrated build.
The [P1 build report](p1.md) covers the integrated workspace and relocated app.
For the expanded P1 scope, see [Writing and mixing in Diva](../writing-and-mixing.md), the [effect registry](effects.md) and [VST3 verification](vst3.md).

## What plays

| Song | Musical form | Portable delivery |
| --- | --- | --- |
| First Light | Piano and nylon guitar introduce a hang melody. Bass, strings and two percussion parts drop out and return. | Seven Instruments, 715 notes, 45 placements and 81.5 seconds of stereo audio. |
| Night Drive | Chords, Bassline and Drums share a 32-bar timeline. The Bridge occupies four source bars. | Three Instruments, 76 placements and 63.935 seconds of stereo audio. |

Open the songs from the Project menu or open either folder in `dist/Examples`. The two WAVs sit beside those folders.
The [render report](library.md#final-delivery-check) includes the manifest checks, peak measurements, listening method and comparison between Rune and command-line exports.

The [blank project test](session.md) also creates a third arrangement through Rune without a template.
It builds the graph, edits notes, adds a Volume rise, runs Undo and Redo, saves and moves the folder.
The reopened four-bar selection produces 371,613 stereo frames at 48 kHz. Both channels carry audio in all four bars.
The temporary project and its WAV belong to the test. See commit `11ae84c`.

## Foundation and first phrase

| Gate | Native evidence | Related commits |
| --- | --- | --- |
| D1 · Trace a phrase | [Workspace](desktop.md) covers the Chords piano roll, playing placements, signal displays and camera movement. Independent musician feedback is still open. | `624277b`, `44188fa` |
| D2 · Platform and timing | [Rune and Metal](desktop.md#platform-trial), [Core Audio](engine.md#core-audio-adapter) and [virtual playback](engine.md#virtual-device-trials) identify the machine and formats. | `63dd75b`, `2e5c3c0` |
| D3 · Shared contracts | [Typed ports, rational time and stable identities](domain.md#adapter-contract) feed the [portable format](storage.md#portable-projects) and [scheduler](engine.md#d4-and-d12-timing). | `2035748`, `d5544f8` |
| D3a · Command history | [Compound edits, immutable revisions and inverse operations](domain.md#test-evidence) preserve IDs and reject stale edits. | `c0b2fb9`, `fa80c41` |
| D4 · Finite scheduling | The [ordered reference events](engine.md#d4-and-d12-timing) include Off before On at frame 96,000 and one release at 192,000. | `ec58110`, `1761af6` |
| D5 · Play a patch | [Native sfizz](engine.md#local-instruments) and [rewiring](engine.md#stable-processor-transfer-and-rewiring) cover failed preparation, voice clearing and processor transfer. | `095505e`, `3fe8a4d` |
| D6 · Edit a phrase | [Rune interaction tests](desktop.md#red-and-green-evidence) cover notes, velocity, octave limits, snap, gestures and cancel. | `fe11e51`, `266c823` |
| D7 · Play while editing | [Transport](engine.md#transport-and-audition) covers loop, seek, Stop and preview priority. [The live two-bar phrase](desktop-performance.md#d7-two-bar-phrase) measures note entry. | `d7c5b98`, `dc32610` |

## Complete song

| Gate | Native evidence | Related commits |
| --- | --- | --- |
| D8 · Arrange | [Timeline tests](desktop.md#red-and-green-evidence) cover shared patterns, independence, trims, relative rates, collisions and grouped gestures. | `8e14010`, `a522d8c` |
| D9 · Route effects | [Shared processing](engine.md#shared-render-plan) sums inputs before processing. [Canvas tests](desktop.md) keep connections through grouping and ungrouping. | `2054e0d`, `07a10fe` |
| D10 · Inspect signals | [Post-send meters and spectra](engine.md#analysis) run independently of playback. The [desktop](desktop.md) shows active MIDI, shared sources and overrides. | `8f1e2be`, `1d18f8d` |
| D11 · Split and recombine | [Processor tests](engine.md#d9-d11-and-d15-processors) compare aligned input with the sum through two stages and exercise bypass and latency. | `78aafa8`, `7c19d1f` |
| D12 · Combine MIDI | [Overlap and Arpeggiator](engine.md#d4-and-d12-timing) distinguish touching notes, merged contributions and [live edits](engine.md#overlap-after-live-edits). | `ec58110`, `8ce614c` |
| D13 · Automate | [Timeline controls](desktop.md#red-and-green-evidence) use the domain registry. [Live gain changes](engine.md#live-gain-timing) cover manual intervention and return. | `6af1595`, `78f3582` |
| D14 · Save and move | [Collection, repair and cancellation](storage.md) work through [native project actions](files.md#checks). Hidden banks remain available after Save As and Undo. | `0dabbd5`, `d2c39d4` |
| D15 · Mix | [The render plan](engine.md#shared-render-plan) covers pan, Pre/Post sends, Mute and Solo. [Monitoring](engine.md#analysis) distinguishes Master and connection clipping. | `07a10fe`, `bc10cfa` |
| D16 · Export | [Storage](storage.md#stereo-wav) and [Rune](files.md) cover ranges, formats, frame count, tails, consent, silence, replacement and cancellation. | `e8a282a`, `5c30dfa` |
| D17 · Deliver an arrangement | [Two projects](library.md) moved between folders, reopened and produced matching WAVs. [First Light](desktop-performance.md#first-light-full-song) played for 32 bars. | `e91d8c2`, `dbf0639` |

## Limits

The [decision record](../native-decisions.md#evidence-boundaries) lists the equipment, listening and compatibility limits.
The [native file tests](files.md) supply chooser responses to Rune. They exercise the workers and the filesystem without driving Finder.
The evidence covers an engineering run. It leaves the musician's judgment of the workflow and sound open.
