# Diva

Diva is a concept for a native digital audio workstation. Connect nodes on a free canvas to build a sound. Use the timeline to place patterns and change node parameters over the song. Follow a connection to see what happened to the signal.

![Diva desktop mockup showing three color-coded instrument branches feeding Master above a 32-bar timeline](mockup/workspace.png)

## Try the desktop mockup

Download [the standalone HTML file](mockup/index.html) and open it locally in a desktop browser. It works offline without a build or server. Playback and WAV export use a browser demo synth. Meters and spectra are illustrative. Save before reloading. The native engine has yet to be built.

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
- Click the dashed connection to **Glass Keys** and choose **Insert Arpeggiator**. Click a solid connection to inspect Spectrum + peak and change Send. Combine two MIDI rows with **MIDI Combiner** before one Instrument.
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

**Status** · Product definition and design exploration. The first native version will target macOS and use Rust with [Rune](https://github.com/anomalyco/rune) for the GUI. Diva will compile the graph into a render plan for its own audio engine.

## Start here

Read the [V1 decision index](docs/decisions.md#source-of-truth) first. It assigns one document to each contract. The mock illustrates the design and has [specific limits](docs/workspace.md#project-menu-and-mock-limits).

| Question | Read |
| --- | --- |
| What would make Diva worth switching to? | [Product brief](docs/product.md) |
| What flows between nodes? | [Signal model and worked examples](docs/signal-model.md) |
| How do I arrange patterns and change a control over time? | [Timeline interactions](docs/workspace.md#timeline) |
| How do undo, portable folders and WAV export work? | [Project lifecycle](docs/project.md) |
| Where do Instruments get their sounds? | [Shared node contract and local SFZ library](docs/instruments.md) |
| How will the graph produce sound during editing? | [Audio engine architecture](docs/audio-engine.md) |
| Which libraries and audio devices will Diva use? | [Technical stack and device trials](docs/technical-stack.md) |
| How can a musician edit a song and see the result? | [Workspace and interaction design](docs/workspace.md) |
| Which decisions and experiments come first? | [Decisions and evidence](docs/decisions.md) |
| How could work be split, verified and integrated? | [Delivery and acceptance](docs/delivery.md) |

The [delivery gates](docs/delivery.md#candidate-work-packages) separate the first integrated phrase from a finished V1 song. Native platform trials, musician review and contract verification still require evidence.

English is the project language for code, documentation, tests, design copy, commits, issues and pull requests.
