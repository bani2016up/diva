# Diva

Diva is a concept for a native digital audio workstation. Compose a whole song by connecting nodes on a free canvas. Use the timeline to decide when each pattern plays. Follow a connection to see what happened to the signal.

![Diva desktop mockup showing three color-coded instrument branches feeding Master above a 32-bar timeline](mockup/workspace.png)

## Try the desktop mockup

Download [the standalone HTML file](mockup/index.html) and open it locally in a desktop browser. It works offline without a build or server. The mockup is silent. Playback, meters and spectra are simulated. Reloading resets both projects.

- Press **Space** to start the visual transport. Drag a node, then drag a timeline block to compare layout and timing.
- Click **Chords** to edit notes. Click the dashed connection to **Glass Keys** and choose **Insert Arpeggiator** to compare the input and output.
- Click **Air & Space** to explore the nested Audio Pack or split the output at 90 Hz. Click a solid connection to inspect its level and spectrum.
- Open **Night Drive → Blank canvas** to build a path from scratch. Click an output, then an input. Use **?** for shortcuts.

The [mockup review guide](docs/workspace.md#desktop-mockup) covers the design choices and limits of this example.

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
