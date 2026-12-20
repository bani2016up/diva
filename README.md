# Diva

Diva is a concept for a native digital audio workstation. Compose a whole song by connecting nodes on a free canvas. Use the timeline to decide when each pattern plays. Follow a connection to see what happened to the signal.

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

**Status** · Product definition and design exploration. The native application, audio engine and implementation stack are still open.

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
