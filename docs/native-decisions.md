# Native V1 decisions

The [decision index](decisions.md) assigns each contract to one specification.
The [HTML study](../mockup/index.html) supplies the visual layout, gestures and Night Drive data.
This record explains where the native implementation needs a choice beyond either reference.
The [verification map](verification/acceptance.md) links the decisions to tests, listening notes and local commits.
The [release report](verification/release.md) records the final app, example checksums and test environment.

## What changes for a musician

| Question | Native choice | Reason and evidence |
| --- | --- | --- |
| What opens first? | Night Drive starts at 9.3.1 with the reference mix. A new song has only Master. Saved songs reopen stopped at bar 1. | The [workspace](workspace.md#desktop-mockup) shows the demo. The [project contract](project.md#manual-projects) defines New and Open. |
| How do I rehearse a passage? | Click the ruler to set the [start marker](workspace.md#start-marker). Play or Space returns there. Shift+Space resumes from the pause point. | The native editor keeps a stable start between takes. The HTML study resumes at the playhead. |
| Which file should I move? | Move the entire folder, including `project.diva.json`, `Assets/` and `Autosave/` when present. The HTML study has its own file format. | The native manifest keeps sample dependencies, stable identifiers and rational times. See [storage checks](verification/storage.md). |
| How long can a song be? | New songs start at 32 bars. Placements can extend the song to a whole bar. Deletion keeps its length. | The fixed browser length is a [mock limit](workspace.md#project-menu-and-mock-limits). |
| How short can a loop be? | Its rounded end must fall after its rounded start at the selected device rate. Use 48 kHz when offline. | [Absolute positions](verification/engine.md#loop-preflight) can round to the same frame even when rounding the duration would yield one frame. |
| Where do the sounds come from? | The bundle carries 27 [FreePats banks](../assets/sounds/README.md) with 917 local sample files. A musician can also choose a local SFZ. | [The six specified banks](instruments.md#starter-selection) cover the reference roles. Extra keys, plucked instruments, winds, pads and percussion support complete arrangements. |
| Why do Glass Keys and Studio Kit have special mappings? | Glass Keys extends to C4. Studio Kit places the four demo hits at MIDI 61, 64, 66 and 70. | The original banks left some Night Drive notes silent or played different hits. [The keyboard map](playing-sounds.md) preserves the existing MIDI. |
| Why do two SFZ definitions change level? | Glass Keys adds 6 dB. Lately Bass subtracts 5 dB. The recordings and Night Drive control values remain intact. | The original bass exceeded the other parts by 8.80 and 10.04 dB RMS. See [stem and listening results](verification/library.md#listening-and-choices). |
| How can I hear a complete arrangement? | First Light uses seven Instruments, 30 patterns and a 32-bar form at 96 BPM. Night Drive preserves the reference placements and fits the [canvas grid](workspace.md#canvas-grid-and-node-alignment). | The [song checks](verification/library.md) exercise composition, transfer and export with actual samples. |
| Is the metronome audible? | Enabling it sends an accented click to the live monitor alongside the visual pulse. It stays out of Master exports. | The mock has a visual pulse. Native [Stop](audio-engine.md#transport-boundaries) cuts the metronome and [WAV](project.md#stereo-wav) excludes it. |
| How do I mix Delay? | Delay returns the wet signal. Keep a direct route and adjust the delayed cable's Send to mix dry and wet. | The mock synth uses a fixed 40% blend. The [signed impulse example](signal-model.md#splitter) needs the echo alone at output A. |
| What happens when I rewire? | Playback continues during preparation. A successful structural change clears voices and pauses at the cursor. Use Shift+Space to continue there. | The browser can restart a preview. The [native plan contract](audio-engine.md#replacing-a-plan) protects playback if preparation fails. |
| What does Release 0 mean? | Sampler ends the voice at note-off. SFZ Instruments use sfizz's shortest controlled decay for 0 to 6 ms. Stop and seek reset the voices immediately. | A literal zero triggered a longer native anti-click fade. [Release measurements](verification/engine.md) include a short kick and a sustained tone. |

## From an edit to sound

The [blank project session](verification/session.md) follows one arrangement from piano roll input to a stereo WAV after moving the project.
The same boundary applies to changing a single note and to restoring a compound edit.

```mermaid
flowchart LR
    U["Rune editor"] -->|"Edit · Undo · Redo"| C["Session · Command dispatcher"]
    C -->|"Validated change"| P["Immutable project revision"]
    P -->|"Manual save"| S["File worker"]
    S --> F["Manual manifest and collected assets"]
    P -->|"Changed at interval"| AS["Autosave worker"]
    AS -->|"Verify shared assets"| F
    AS -->|"Publish before rotation"| V["Autosave manifests"]
    P -->|"Prepare"| B["Diva plan compiler"]
    B -->|"Live instance"| L["Playback renderer"]
    B -->|"Isolated instance"| O["Offline renderer"]
    L --> D["CPAL · Core Audio"]
    L -->|"Master measurement, peaks and clip latches"| U
    L -->|"Bounded observations"| A["Analysis worker"]
    A -->|"Spectra and waveforms"| U
    O --> W["Stereo WAV writer"]
```

The [domain](verification/domain.md) owns musical state and history. It can validate a command without a sound card or a window.
The [engine](verification/engine.md#live-control-bridge) prepares playback changes outside the audio callback.
The [file worker](verification/files.md) can finish saving an older revision while the editor accepts the next change.

## Project and editor

- **Identity.** Each entity receives an opaque UUID. Times store a reduced numerator and positive denominator in bars.
  Incoming MIDI Combiner ports have indices 0 and 1. Ordered connections preserve tie breaking. Audio Splitter ports use A and B.
  [MIDI Splitter](midi-splitter.md) ports use stable group IDs and a permanent Remainder output.
- **History.** One Command dispatcher validates the final candidate for each gesture. Inverse commands keep changed spans and previous settings.
  Canceled and stale previews leave both stacks alone. Nested edits cannot recycle retired IDs.
  An asynchronous manual save marks only the revision it actually published. [Autosaves](project.md#autosaves) leave the dirty revision unchanged. See [domain checks](verification/domain.md).
- **New objects.** An Instrument can be wired while awaiting its first patch. A new curve begins with one point at the base value.
  A continuous [automation jump](signal-model.md#parameter-curves) retains both point identities at one exact time. Stepped controls keep one value per position.
- **Playing a new sound.** An empty piano roll can start in a playable octave of its connected Instrument.
  Existing notes keep their pitches. The keyboard labels kit hits and distinguishes unmapped keys. See the [sound guide](playing-sounds.md).
- **Native window.** Standard macOS window controls sit in their own titlebar above Project.
  A shared overlay hid part of the menu on launch. At very small scales the editor keeps sockets inside their available space.
  Return cables turn around their nodes so the wire opens the expected inspector. See [the fresh project test](verification/session.md#regression-and-limits).
- **Loop resolution.** Disabled bounds keep their exact fractions. A tempo or meter change that collapses an active loop is rejected before commit.
  Incompatible bounds after a device change remain editable. Full-song and custom exports ignore the active loop.
- **Session recovery.** A machine-local lock identifies an active document. Only published project files are recovery candidates.
  The file worker [checks identity and save order](project.md#recovering-an-interrupted-session) before installing a revision. The editor keeps a recovered snapshot dirty until Save.
- **Overload recovery.** If the 64-command desktop queue fills, the editor requests a pause and retains the latest document, playhead and start marker.
  The next explicit Play or audition restores the document and playhead. Play then starts from the marker. Playback never resumes automatically.
- **Project commands.** The toolbar Project menu and native File menu share the same actions. Both example songs open in temporary storage.
  Save As uses a new or empty child folder and keeps the project name. Rename Project changes the name separately.
- **Portable imports.** Each new bank receives a unique directory. The SFZ collector resolves paths beside their declaring definition and handles nested includes.
  Collected references are local. File byte counts and SHA-256 digests let Locate verify a proposed repair before publication.
  A short SHA-256 digest identifies an imported definition without a published version.
  Save retains older assets that Undo can still need. Save As keeps removed banks in temporary storage for the session.
  Undo and Locate then work independently of the original project folder.
- **Export.** The worker streams stereo frames in blocks. With normalization, one temporary floating-point render feeds both peak measurement and encoding.
  This preserves the first pass's randomly selected takes. Both consent and cancellation happen before publishing a final file.
  A separate [measurement](verification/master-meter.md) reads final encoder bytes, including saturation or quantization.
- **Repeated hits.** Each sfizz instance owns its take selection and modulation state. A repeated hit can play a different recorded take.
  Running a simultaneous export cannot advance the other instance's sequence. [Independent renders](verification/engine.md#native-random-take-isolation) reproduced the original race and verified the correction.

## Audio and platform

| Area | Decision | Evidence |
| --- | --- | --- |
| Desktop | Rust 2024 with Rune pinned to [4c68915](https://github.com/anomalyco/rune/tree/4c689150585389105ce1f3cc3bba7e77470d7fe0). | [Rune layout, gestures and rendering](verification/desktop.md) |
| Bundle | The application, Rust executable and sfizz target macOS 13. The local bundle has an ad-hoc signature and the mock's Signals glyph. | [Package and relocation checks](verification/engine.md#local-application) |
| Sampler | Build sfizz 1.2.3 from pinned sources for Apple Silicon. Serialize native setup and teardown in control workers. | [Sampler and concurrency checks](verification/engine.md). A cold-start race reproduced with simultaneous loads. |
| Rendering | Diva compiles one acyclic plan for playback and offline output. The renderer compensates [declared processor latency](verification/effects.md#switching-and-latency). | [Signal and processor checks](verification/engine.md#d9-d11-and-d15-processors) include the effect laws and simulated lookahead. |
| Timing | Convert absolute rational positions to the nearest frame. Preserve positive gates and original overlap even when endpoints round together. | [Reference log](delivery.md#reference-event-log) and [observed events](verification/engine.md) |
| Monitoring | CPAL 0.18.2 uses Core Audio with a system-default or explicit device. Retain the current device rate and buffer by default. | [Device negotiation](verification/engine.md#core-audio-adapter) and [virtual output trials](verification/engine.md#virtual-device-trials) |
| Display | Copy bounded observations for analysis. Use the specified 8 kHz synthetic preview only for the Splitter comparison. | [Workspace display rules](workspace.md#signals-on-connections) and [analysis checks](verification/engine.md) |

### Processing and resource limits

- **Diva effects.** Built-in processors use Diva's sample clock, bypass state and reset operations directly.
  This keeps Splitter subtraction and control timing in one render plan. FunDSP was considered during design. No comparative CPU trial was run.
  Direct Core Audio input and output via AUHAL remains a candidate for a future recording workflow.
- **DSP choices.** EQ combines a second-order Butterworth low cut with a high shelf that defaults to 5 kHz at delivery rates.
  Additional bands reuse that shelf filter with independent Frequency and Gain. Existing projects start with no additional bands.
  Retuning a shelf rescales its stereo filter state before the next sample.
  [Device tuning](audio-engine.md#eq-shelf-frequencies) preserves the original main shelf reference at every sample rate. Only the synthetic comparison imposes a 2 kHz ceiling.
  Compressor links stereo gain and can use a separate sidechain. Legacy controls retain 2 ms attack and 80 ms recovery. Saturator blends dry with a selectable wet transfer curve. Tanh is the default.
  Reverb uses eight damped feedback delay lines. See the [impulse and mix tests](verification/engine.md#d9-d11-and-d15-processors).
- **Precision.** Playback and WAV rendering use stereo 32-bit floating-point frames.
  The synthetic Splitter comparison checks the double-precision reference against 10⁻¹⁰ and the actual float32 sum against the renderer's 10⁻⁶ tolerance.
  Both thresholds apply to maximum absolute sample error.
- **Work per block.** Preparation rejects more than 4,096 elementary transitions in a 128-frame window.
  Checks cover each MIDI feed and the [combined event load](verification/engine.md#held-midi-observation-and-total-event-density).
  Playback counts [every loop wrap](verification/engine.md#density-at-the-loop-boundary), including releases at the boundary.
  Dense musical material elsewhere in a song does not consume that window's budget.
- **Very short loops.** Seven samplers restarting every frame consistently missed a 48 kHz playback deadline in a release test.
  For live loops shorter than 128 frames, preparation estimates 3.7 µs per sampler render and reset plus 2.6 µs per attack and release.
  A musician can extend the loop or turn it off. This estimate leaves offline export unchanged.
  The [calibration](verification/engine.md#preflight-for-repeated-sampler-resets) covers 164 workloads on this Mac. A cheaper patch may have headroom beyond that estimate.
  In a separate unpaced run, 14 of 3,472 accepted calls still exceeded the elapsed budget. Every such call used a one-frame loop.
- **Visual detail.** The analyzer uses a 4,096-frame Hann window, 64 bands and at most 30 updates per second per signal.
  The audio thread skips analysis packets under pressure. Independent clip latches stay active.
  Quiet scopes show their magnification. Short bends keep the cable clickable and leave detailed readings in its inspector.

## Evidence boundaries

The [note entry trial](verification/release.md#live-output) distinguishes cold instrument preparation from playing a loaded patch.
The [native window trace](verification/desktop-performance.md#native-metal-presentation-trace) separates Metal presentation from visible changes to the scene.
Short live samples cannot rule out rare stalls. Longer [offscreen runs](verification/desktop-performance.md#editing-matrix) included frames above 100 ms.

The reference machine is an Apple Silicon Mac14,9 running macOS 27.2. The deployment floor was checked in binary metadata.
There was no runtime test on macOS 13 or an Intel Mac. Distribution signing and notarization are outside this personal build.
Moving a folder on this Mac tests portability of the collected resources.
Opening the same project on a second Mac remains unverified.

The physical speaker probe used an attenuated output. BlackHole 2ch is a virtual Core Audio device.
Trials kept each device's existing rate and buffer. Manual format requests go to the shared hardware and can affect other apps.
Explicit device loss, return and default changes also have deterministic tests.
There was no physical USB unplug and reconnect trial.

Both measured devices delivered 512 frames. The [smaller-block trials](verification/engine.md#fixed-callback-sizes-at-48-khz) exercised the production callback on an ordinary test thread.
Elapsed time exceeded the block duration 20 times in 172,800 calls. The paired CPU measurements stayed within budget on 69,120 calls.
Those trials measure computation and scheduling on this Mac. They cannot establish dropouts or reliability on a 64-frame device.

Listening checks used short mono excerpts plus separate stereo measurements.
These results cannot establish an independent musician's preference or a live monitoring round-trip time.
[VST3 checks](verification/vst3.md) cover native test bundles. Commercial plugin compatibility requires a separate trial for each product.
Audio recording, external MIDI and in-app downloads remain [outside V1](product.md#scope-from-the-brief).
