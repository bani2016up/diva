# Diva

Diva is a concept for a native digital audio workstation. Compose a whole song by connecting nodes on a free canvas. Use the timeline to decide when each pattern plays. Follow a connection to see what happened to the signal.

![Diva desktop mockup showing three color-coded instrument branches feeding Master above a 32-bar timeline](mockup/workspace.png)

## Try the desktop mockup

Download [the standalone HTML file](mockup/index.html) and open it locally in a desktop browser. It works offline without a build or server. The mockup is silent. Playback, meters and spectra are simulated. Reloading resets both projects.

- Pinch over a node or use **⌘ + scroll** to reveal its controls on the canvas. Click a preview to center it. **Esc** returns to the previous view.
- Zoom into **Chords** to edit notes and velocity. Press **Space** to follow the pattern and the song together. Click the condensed timeline to seek.
- Zoom into **Air & Space** and change **Routing** from **Parallel** to **Serial**. Follow the cables between EQ, Reverb, Delay and Compressor. Drag a dial vertically to adjust it.
- Click the dashed connection to **Glass Keys** and choose **Insert Arpeggiator**. Click a solid connection to inspect its level and spectrum.
- Open **Night Drive → Blank canvas** to build a path from scratch. Click an output, then an input. Use **?** for shortcuts.

The [mockup review guide](docs/workspace.md#desktop-mockup) covers the design choices and limits of this example.

| [Oscillator at editing scale](mockup/piano-roll.png) | [Audio Pack at editing scale](mockup/audio-pack.png) |
| --- | --- |
| ![Chords with notes and velocity inside its node](mockup/piano-roll.png) | ![Air and Space with parallel Reverb and Delay branches](mockup/audio-pack.png) |

## Signal flow

```mermaid
flowchart LR
    A["Oscillator · Chords"] -->|MIDI| K["Instrument · Glass Keys"]
    B["Oscillator · Fill"] -->|MIDI| K
    K -->|Audio| P["Audio Pack · Air & Space"]
    P -->|Audio| M["Master"]
    C["Oscillator · Bassline"] -->|MIDI| S["Instrument · Sub Pulse"]
    S -->|Audio| M
    M --> D["Headphones"]
```

**Status** · Product definition and design exploration. The first native version will target macOS and use Rust with [Rune](https://github.com/anomalyco/rune) for the GUI. The audio backend is still open.

## Start here

| Question | Read |
| --- | --- |
| What would make Diva worth switching to? | [Product brief](docs/product.md) |
| What flows between nodes? | [Signal model and worked examples](docs/signal-model.md) |
| How can a musician edit a song and see the result? | [Workspace and interaction design](docs/workspace.md) |
| Which decisions and experiments come first? | [Scope, risks and open decisions](docs/decisions.md) |
| How could work be split, verified and integrated? | [Delivery and acceptance proposal](docs/delivery.md) |

The brief records the product direction. Proposals and examples are starting points for review. Decisions still marked open need an owner decision or evidence before implementation.

English is the project language for code, documentation, tests, design copy, commits, issues and pull requests.
