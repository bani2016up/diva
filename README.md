# Diva

Diva is a native macOS digital audio workstation for writing music with MIDI patterns, local and hosted Instruments, editable Samplers and project recordings.
Connect nodes on a dotted canvas, arrange patterns and recordings on a timeline and follow the signal to Master.
Rust and [Rune](https://github.com/anomalyco/rune) power the editor. Playback and stereo WAV export use the same Diva renderer.

![Night Drive playing at bar 13 in the native Rune editor](docs/screenshots/night-drive.png)

## Open Diva

Open `dist/Diva.app` on this Mac. The local bundle includes sfizz and [the starter sounds](docs/playing-sounds.md).
The app runs offline. The deployment target is macOS 13. Testing used Apple Silicon on macOS 27.2.
Press **⌘,** to choose an output device, sample rate, buffer and stereo pair. These settings stay on the Mac.
Choose **Autosave…** in the same window to change the [snapshot interval and retention](docs/project.md#autosaves). Diva checks every five minutes and keeps 100 copies by default.
After an unexpected exit, Diva [recovers the latest complete save](docs/project.md#recovering-an-interrupted-session) before loading Night Drive.

1. Press **Space** to hear Night Drive. Click **Fit** in the **Chords** header to open the piano roll at editing scale. Click a key to audition it.
2. Select the **Bridge** placement at bar 28. Press **⌘L** to loop it. **Follow playback** advances the piano roll through the four source bars.
3. Try **⌘Z** and **⇧⌘Z** after editing notes and moving placements. The same history covers the canvas, patterns, timeline and mix.
4. Choose **Project → Save As…** to keep an example in a folder of your own. For a new composition, use **Project → New Project…**.
5. To move a project, copy its whole folder. To share the music, choose **Project → Export WAV…**.

Extend a MIDI placement into a gap to [add empty bars](docs/signal-model.md#song-time) beyond its pattern. Other placements keep their lengths.

To [play your own recordings from MIDI](docs/workspace.md#map-recordings-in-sampler), press **Shift+A**, type **Sampler** and press **Return**.
Connect an Oscillator to its input and its output to Master. Use **Import…** for one or more files, or **Add…** for a project recording.
Set the root, key range and velocity range per layer. Choose **Note** and **Velocity**, then click **Audition** to hear every matching layer.
Drag on the waveform to select the region. Shift-drag to loop part of it.

To [arrange a recording](docs/workspace.md#place-a-recording), press **Shift+A**, type **Audio Player** and press **Return**.
Connect its stereo output to Master or an effect. Use **Import…** in the node for mono or stereo WAV or [Claxon-compatible FLAC](docs/audio-engine.md#preparing-recordings).
Drag on its timeline row and choose a recording. Select the placement to set its source offset on the waveform or resize its window.
Enable [Loop](docs/workspace.md#loop-a-recording) to repeat a region within those windows.
The project keeps [verified copies](docs/project.md#standalone-recordings), so the originals can stay behind when you move it.

Open **Signals → Master meters** to see [loudness, true peak and phase](docs/workspace.md#master-meters) during playback.
The completion notice measures the actual WAV, including normalization and its tail.

To rehearse a passage, click its first beat on the [timeline ruler](docs/workspace.md#start-marker).
**Play** or **Space** starts there each time. Pause whenever you like. **Shift+Space** continues from the pause point.

[Arm automation](docs/workspace.md#record-a-control-gesture), play the song and drag a dial or fader. Release to resume the old curve. Undo removes one take.

Option-drag a continuous automation point vertically to [create a jump](docs/workspace.md#change-a-graph-parameter-over-time). Both endpoints share the same musical time.
Control-drag a ramp to bend it. Control-click its line to restore linear interpolation.
Shift-drag to [select automation](docs/workspace.md#reuse-an-automation-range). Press ⌘D to duplicate or ⌘C, Shift-click and ⌘V to preview a paste.

Right-click empty canvas space or press **Shift+A** to [open the node library](docs/workspace.md#adding-and-moving-nodes).
Type **nyl** and press **Return** to add an Instrument loaded with Nylon Guitar.
Press **⌘3** in the library to browse Instruments. Use the star to pin a sound or an entire family.

To [route a drum pattern by pitch](docs/midi-splitter.md), connect Oscillator to Splitter.
Add groups for the kick, snare and hats. Connect each group to its own Instrument.

New Instrument Attack and Release, Sampler layer Decay, Delay Time and Reverb Decay start in [**Sync**](docs/workspace.md#sync-and-free).
Delay starts at **1/6**, a quarter-note triplet. During playback choose **1/2** for a half note. At 128 BPM the menu shows 937.5 ms.
Choose **Free · Keep current value** to hold the duration at the playhead, or enter an exact physical value. Existing projects and starter songs keep their original timing.

In an EQ node or a Splitter set to EQ, open **Main** beside the response plot.
Choose **Page 2** for the shelf frequency or **Add high shelf band** for a separate Frequency and Gain.
Right-click a dial or use **+ Parameter** to [automate a band](docs/workspace.md#effect-controls).
Moving a band keeps its curves attached. If you move Gain several times between audio blocks, only the last edit takes effect.
Live Gain changes and returns to automation take 5 ms.
The [EQ tuning rules](docs/audio-engine.md#eq-shelf-frequencies) distinguish device playback from the 8 kHz Splitter preview.
If the [Splitter preview](docs/workspace.md#splitter-and-blender) reports **Precision loss**, reduce the EQ boost and check the sum again.

Drag the title or any edge to move a node. **Esc** cancels a drag.
Click the frame to select a node without changing zoom. Double-click the title or use **Fit** to frame the node.
Shift-click more headers and press **⌘Delete** to remove the selection. Master always stays. **⌘Z** restores the edit.

Nodes move in 12-unit steps, halfway between dots on the [24-unit grid](docs/workspace.md#canvas-grid-and-node-alignment).
**View → Snap to nodes** aligns edges, centers and equal gaps. Hold **Control** during a drag to use only the grid.

For a fuller arrangement, choose **First Light** from the Project menu.
Its [32 bars](docs/verification/library.md) layer piano, nylon guitar, hang, strings, bass and two percussion parts.
The local delivery includes both editable song folders and their 48 kHz stereo WAVs in `dist/Examples`.

| [Edit a chord](docs/screenshots/piano.png) | [Browse the library](docs/screenshots/library.png) | [Trace the shared effects](docs/screenshots/effects.png) |
| --- | --- | --- |
| ![Native piano roll](docs/screenshots/piano.png) | ![Instrument families, pinned nodes and recent choices](docs/screenshots/library.png) | ![Air and Space in Rune](docs/screenshots/effects.png) |

## Build from source

Use the macOS Command Line Tools, CMake, Python 3 and a Rust toolchain supporting edition 2024.
The [tested toolchain](docs/verification/engine.md#native-dependencies) uses Rust 1.100.1.
The first build needs network access to fetch pinned sources. Run these commands from the repository root.

```sh
scripts/package-macos.sh
open dist/Diva.app
```

For a development run, prepare sfizz once with `crates/engine/prepare-sfizz.sh` and use `cargo run -p diva-desktop`.
The [native decision record](docs/native-decisions.md) explains the choices made when the reference behavior differed or left an implementation open.

## Verify the build

The [release report](docs/verification/release.md) identifies the tested code, commands, measurements and WAV checksums.
The [verification map](docs/verification/acceptance.md) follows the delivery gates from the first two-bar phrase to a portable arrangement.

```sh
cargo fmt --all -- --check
cargo test --locked --workspace
cargo clippy --locked --workspace --all-targets -- -D warnings
scripts/test-package-macos.sh
```

To generate both portable examples and their stereo WAVs, choose a fresh destination.

```sh
cargo run --locked -p diva-library --example render_songs -- target/Examples
```

Generated files under `target` are disposable build outputs. Save your changes outside that directory.

| What the check covers | Evidence |
| --- | --- |
| Create a song from scratch, move its folder and export a selection | [Blank project session](docs/verification/session.md) |
| Audio Player gestures, source timing and portable WAV export | [Audio Player checks](docs/verification/audio-player.md) |
| Command history, musical time and graph validation | [Domain](docs/verification/domain.md) |
| Workspace controls, gestures and layout | [Desktop](docs/verification/desktop.md) |
| Repeating a passage, resuming after Pause and sample timing | [Start marker checks](docs/verification/start-marker.md) |
| Text entry, dragging, node creation and contrast | [Canvas and input checks](docs/verification/canvas-interactions.md) |
| Keyboard focus, menu behavior and visual comparison | [Independent editor review](docs/verification/review-desktop.md) |
| Note entry, continuous editing and 32 bars of real-time playback | [Performance](docs/verification/desktop-performance.md) |
| Project menus, sample replacement and rendered output | [Native dialogs](docs/verification/files.md) |
| Fixed controls, EQ band automation, Splitter reconstruction and preview | [Effect parameter checks](docs/verification/engine.md#effect-parameters) |
| Effect IDs, Library variants and Splitter latency | [Effect registry](docs/verification/effects.md) |
| Musical timing, tempo changes and sample positions in playback and WAV export | [Tempo Sync](docs/verification/engine.md#tempo-sync) |
| Scheduling, real-time playback, native sfizz and Core Audio | [Engine](docs/verification/engine.md) |
| Collection, dependency repair, manual saves, autosaves and export | [Storage](docs/verification/storage.md) |
| Playable ranges, mix and arrangement | [Library and example renders](docs/verification/library.md) |

### Check the VST3 host

In the macOS Library, choose **Scan VST3** to find [installed Instruments](docs/vst3-instruments.md).
Connect one MIDI source, then route the plugin's numbered outputs independently for playback and WAV export.
Find [VST3 Effects](docs/vst3-effects.md) under **Audio FX**. Route a source into the Effect and connect the Effect to Master.
Use [Open editor or Parameters](docs/vst3-editors.md) to edit settings and automate the plugin.
If an installation is missing, [Replace or Disable](docs/vst3-recovery.md) keeps the rest of the project playable.

Run `cargo test --locked -p diva-vst3` for the [isolated scanner, rendering and portable state checks](docs/verification/vst3.md).
The [desktop scan example](docs/verification/vst3.md#reproduce) reports each class, its buses and role eligibility for live and offline processing without opening a project.
A scan reports malformed factory entries separately and keeps usable classes from the same bundle.

## Try the desktop mockup

Open [the standalone HTML study](mockup/index.html) in a desktop browser to compare the original interaction design.
It uses a demo synth, illustrative meters and a separate file format. Save before reloading.

![Desktop mockup with three instrument branches and a 32-bar timeline](mockup/workspace.png)

- Use **Project** to create, open or save a song. Use **⌘Z** and **⇧⌘Z** across editors.
- Pinch over a node or use **⌘ + scroll**. Click a small node or its header to center it. **Esc** returns to the previous view.
- Zoom into **Chords**. Draw a note, stretch its right edge, change octave or snap and audition the result. Pick a root and scale in the [timeline transport](docs/workspace.md#transport) to highlight the matching pitches.
- Click **Tap** on each quarter note. Turn on the visual metronome and press **Space**. Drag the top of the timeline to resize it.
- Select **Bridge** at bar 28 and click **Selection**. Leave **Follow** on to watch the piano roll advance through four bars. Press **L** to leave the loop.
- Select the **Chords** placement at bar 7 and press **⌘D** to fill bar 8. Drag either edge to trim only that copy. Click a row name to focus its node.
- Drag across empty time to choose a [project MIDI pattern](docs/workspace.md#project-patterns). **Repeat** shares notes. **Make independent** creates a project pattern for that placement. Shift-click several placements to move them together.
- Click **Glass Keys** in the timeline and seek from bar 9 to 13. Watch Volume rise. Move its slider and press **Re-enable automation** to return to the curve. Use **+ Parameter → Reverb → Decay** to draw another curve.
- Follow **Sub Pulse** into **Reverb** and **Splitter**. Click the fit icon on **Air & Space** to frame the shared effects. Drag a dial vertically to adjust it.
- Click **Splitter** and switch EQ to Delay. Output A carries the effect. Output B carries the input minus A. Watch Blender recover the input at 0 dB on both channels.
- Choose **Ungroup** in the **Air & Space** menu. All cables stay connected. Shift-click node headers, then press **⌘G** to create a visual group.
- Click the dashed connection to **Glass Keys** and choose **Insert Arpeggiator**. Use its [Style and Rate controls](docs/arpeggiator.md) to turn held notes into a pattern. Click a solid connection to inspect Spectrum + peak and change Send. Combine two MIDI rows with **MIDI Combiner** before one Instrument.
- Pick **Project → Export WAV** to render a selected section, loop or full song with optional tail and normalization.
- Press **Shift+B** to try **Blank canvas** or return to **Night Drive**. Click an output, then an input. Use **?** for shortcuts.

The [mockup review guide](docs/workspace.md#desktop-mockup) covers the design choices and limits of this example.

| [Oscillator at editing scale](mockup/piano-roll.png) | [Shared effects at editing scale](mockup/effects.png) |
| --- | --- |
| ![Chords with notes and velocity inside its node](mockup/piano-roll.png) | ![Sub Pulse feeds Reverb across the Air and Space group boundary](mockup/effects.png) |

![Splitter sends the effect and the remainder to Blender at unity gain](mockup/splitter.png)

The [Splitter example](docs/signal-model.md#splitter) uses a synthetic test note. Connect B to a second Splitter to create a third path.

## Signal flow

```mermaid
flowchart LR
    A["Oscillator · Chords"] -->|MIDI| K["Instrument · Glass Keys"]
    C["Oscillator · Bassline"] -->|MIDI| S["Instrument · Sub Pulse"]
    K --> E
    subgraph G["Air & Space · visual group"]
        E[EQ] --> D[Delay] --> P[Compressor]
        E --> R[Reverb] --> P
    end
    S --> R
    S --> X[Splitter]
    X -->|A · Effect| B[Blender]
    X -->|B · Remainder| B
    P --> M[Master]
    B --> M
    T["Oscillator · Drums"] -->|MIDI| U["Instrument · Studio Kit"] --> Q["EQ 2"] --> M
    M --> H["Headphones"]
```

## Product contracts

Read the [V1 decision index](docs/decisions.md#source-of-truth) first. It assigns one document to each contract. The mock illustrates the design and has [specific limits](docs/workspace.md#project-menu-and-mock-limits).

| Question | Read |
| --- | --- |
| What would make Diva worth switching to? | [Product brief](docs/product.md) |
| Where do I start a song and check the exported result? | [Writing and mixing in Diva](docs/writing-and-mixing.md) |
| What built-in effects can I use in a Splitter? | [Audio FX catalog and latency](docs/verification/effects.md) |
| How can I drive a parameter from a signal? | [Modulation cables](docs/modulation.md), [LFO](docs/lfo.md) and [Envelope Follower](docs/envelope-follower.md) |
| What flows between nodes? | [Signal model and worked examples](docs/signal-model.md) |
| How do I arrange patterns, place recordings and change a control over time? | [Timeline interactions](docs/workspace.md#timeline) |
| How do undo, portable folders and WAV export work? | [Project lifecycle](docs/project.md) |
| Where do Instruments get their sounds? | [Instrument contract, local sounds and VST3](docs/instruments.md) |
| How will the graph produce sound during editing? | [Audio engine architecture](docs/audio-engine.md) |
| Which libraries and audio devices will Diva use? | [Technical stack and device trials](docs/technical-stack.md) |
| How can a musician edit a song and see the result? | [Workspace and interaction design](docs/workspace.md) |
| Which decisions and experiments come first? | [Decisions and evidence](docs/decisions.md) |
| How could work be split, verified and integrated? | [Delivery and acceptance](docs/delivery.md) |

The [delivery gates](docs/delivery.md#candidate-work-packages) separate the first integrated phrase from a finished V1 song.
See the [evidence boundaries](docs/native-decisions.md#evidence-boundaries) for the hardware and listening checks still open.

English is the project language for code, documentation, tests, design copy, commits, issues and pull requests.

## License

Diva's original software source code is licensed under the [GNU General Public License, version 3 only](LICENSE) (`GPL-3.0-only`).
Third-party components retain their own licenses. See the [starter sound credits and terms](assets/sounds/README.md) for the bundled sounds.
