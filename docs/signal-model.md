# Signal model

A project has a directed graph and a timeline. A **node** performs a musical operation. A **port** accepts or emits a signal. A **connection** runs from one output port to a compatible input port.

## Two kinds of signal

| Node | Input | Output | Musical responsibility |
| --- | --- | --- | --- |
| Oscillator | Pattern and timing settings | MIDI | Emit note events at the intended times |
| MIDI processor | MIDI | MIDI | Transform events, for example with an Arpeggiator |
| Instrument | MIDI from one or more sources | Audio | Render the notes as sound |
| Audio Pack | N audio inputs | M audio outputs | Blend, process, nest and split audio |
| Master | Audio | Device output | Collect routed audio for speakers or headphones |

**Oscillator** is Diva's name for a pattern source. It produces no audio. The note events describe pitch, start, duration and velocity. Attack, hold, decay, sustain and release describe how a sound evolves. The brief calls for control over articulation at the source. Its exact representation is open.

An Oscillator and an Instrument are sufficient to generate audio. The Instrument can connect directly to Master for listening. An Audio Pack is optional. Its internal graph becomes visible as the musician zooms in.

**Proposal** · Keep note duration and velocity on the pattern. Let the Instrument shape the sound with its envelope. Decide separately whether an Oscillator can supply per-note articulation overrides and how unsupported overrides behave.

```mermaid
flowchart LR
    A["Oscillator · Chords"] -->|MIDI| R["Arpeggiator"]
    R -->|MIDI| I["Instrument · Keys"]
    B["Oscillator · Fill"] -->|MIDI| I
    I -->|Audio| P["Audio Pack · Space"]
    P -->|Audio| M["Master"]
    M -->|Output| D["Headphones"]
```

Remove the optional Arpeggiator and connect Chords directly to Keys for the core path. With it present, a four-note chord can become four successive notes. Fill still feeds Keys directly.

**Proposed validation** · An Oscillator connected directly to Master has the wrong signal type. Identify both ports, explain that an Instrument converts MIDI to audio and preserve all existing connections. A disconnected branch contributes nothing to Master.

## Audio Pack

An Audio Pack is a node with an internal graph. Its outer ports let the musician connect it without exposing every effect on the main canvas. Its internal stages run from left to right.

```mermaid
flowchart LR
    K["Keys"] -->|Input 1| B
    G["Guitar"] -->|Input 2| B
    subgraph P["Audio Pack"]
        direction LR
        B["Blender"] --> E["EQ"]
        E --> N["Nested Audio Pack"]
        N --> C["Compressor"]
        C --> S["Splitter"]
    end
    S -->|Low| L["Low path"]
    S -->|High| H["High path"]
    L -->|Audio| M["Master"]
    H -->|Audio| M
```

- **Blender** combines the incoming audio. Per-input gain is a candidate first mixing control. Mixing laws and channel layouts are open.
- **Effects** process the resulting audio. An effect chain can contain another Audio Pack with its own inputs, processing and outputs.
- **Splitter** exposes one or more outputs. A simple pass-through, parallel copies and a frequency split are separate routing choices.

**Example** · Set a crossover at 90 Hz. Send the low band to one output and the high band to another. Compress the low band and leave the high band dry. Route both to Master. The frequency is illustrative. The filter design, slope, phase and expected recombination behavior still need a decision.

Nesting describes containment. Feedback describes a signal returning to an earlier node. The brief asks for recursive composition with no arbitrary product depth limit. Resource limits, feedback and self-containment are separate decisions. A first experiment could reject cycles and retain the last valid graph.

## Song time

**Proposal** · A placement references an Oscillator and gives it an active interval in project time. A pattern has its own length. The rate changes how quickly the Oscillator reads it. Looping restarts that pattern inside the interval. Global transport looping repeats a selected span of the song independently.

| Oscillator | Placement, end excluded | Pattern | Rate | Repeat | Expected starts |
| --- | --- | --- | --- | --- | --- |
| Chords | Bars 1–9 | 2 bars | 1× | On | 1, 3, 5, 7 |
| Fill | Bars 8–9 | 1 bar | 1× | Off | 8 |
| Bassline | Bars 5–9 | 2 bars | 2× | On | 5, 6, 7, 8 |

At bar 8, Chords and Fill both feed Keys. Bassline feeds a different Instrument. At bar 9, all three stop scheduling new notes. Moving Keys on the canvas changes none of these times.

Open timing questions include rate relative to tempo versus independent clocks, tempo changes, overlapping notes of the same pitch, and seeking into a sustained note. Note release, effect tails and transport stop also need explicit rules.

## Instrument identity

The brief describes an Instrument's full branch converging at an Instrument-level output before Master. A branch includes upstream pattern sources and downstream processing. The graph can share nodes, so branch membership can overlap.

**Proposal** · Treat the final connection or connections to Master as the Instrument output for now. Decide whether an explicit Instrument output node needs independent gain, mute or other behavior. A shared Audio Pack can keep a neutral body and distinct input colors. Color never defines routing.
