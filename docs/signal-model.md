# Signal model

A project has a directed graph and a timeline. A **node** performs a musical operation. A **port** accepts or emits a signal. A **connection** runs from one output port to a compatible input port.

## Two kinds of signal

| Node | Input | Output | Musical responsibility |
| --- | --- | --- | --- |
| Oscillator | Pattern and timing settings | MIDI | Emit note events at the intended times |
| MIDI processor | MIDI | MIDI | Transform events, for example with an Arpeggiator |
| Instrument | MIDI from one or more sources | Audio | Render the notes as sound |
| Effect | Audio | Audio | Process the combined input with EQ, Reverb, Delay, Compressor or Saturator |
| Blender | Multiple audio sources | Audio | Adjust each source's gain before summing |
| Splitter | Audio | One or more audio outputs | Pass audio through, copy it or separate frequency bands |
| Master | Audio | Device output | Collect routed audio for speakers or headphones |

**Oscillator** is Diva's name for a pattern source. It produces no audio. The note events describe pitch, start, duration and velocity. Attack, hold, decay, sustain and release describe how a sound evolves. The brief calls for control over articulation at the source. Its exact representation is open.

An Oscillator and an Instrument are sufficient to generate audio. The Instrument can connect directly to Master for listening. Every processor is optional.

**Proposal** · Keep note duration and velocity on the pattern. Let the Instrument shape the sound with its envelope. Decide separately whether an Oscillator can supply per-note articulation overrides and how unsupported overrides behave.

```mermaid
flowchart LR
    A["Oscillator · Chords"] -->|MIDI| R["Arpeggiator"]
    R -->|MIDI| I["Instrument · Keys"]
    B["Oscillator · Fill"] -->|MIDI| I
    I -->|Audio| M["Master"]
    M -->|Output| D["Headphones"]
```

Remove the optional Arpeggiator and connect Chords directly to Keys for the core path. With it present, a four-note chord can become four successive notes. Fill still feeds Keys directly.

**Proposed validation** · An Oscillator connected directly to Master has the wrong signal type. Identify both ports, explain that an Instrument converts MIDI to audio and preserve all existing connections. A disconnected branch contributes nothing to Master.

## Shared audio paths

One output can feed several destinations. Each receives the signal. Audio arriving from multiple sources at an ordinary effect input sums before processing. The mockup draws a separate contact for each incoming cable so its source remains visible.

```mermaid
flowchart LR
    K["Glass Keys"] --> E[EQ]
    E --> D[Delay] --> C[Compressor]
    E --> R[Reverb] --> C
    B["Sub Pulse"] --> R
    B --> S[Splitter]
    S -->|High| T[Saturator] --> X[Blender]
    S -->|Low| X
    X --> M[Master]
    C --> M
```

- **Glass Keys** feeds EQ. Its output goes to Delay and Reverb. Both paths meet at Compressor.
- **Sub Pulse** also feeds the same Reverb. A change to decay applies to both sources. Their levels can be adjusted independently by inserting Blender before Reverb.
- **Splitter** separates a second copy of Sub Pulse at 90 Hz. Saturator processes the high band. The low band goes directly to Blender.
- **Blender** gives each incoming connection a gain control. Its output goes to Master alongside the Compressor output.

The crossover is illustrative. Mixing laws, headroom, channel layouts, filter design, slope, phase and expected recombination behavior remain open. The mockup rejects feedback cycles and preserves the last valid graph.

## Visual groups

The project has one graph. A visual group records a name, tint, member IDs and frame padding. Its bounds follow the members. A node can belong to one group in this study. Groups have no ports, processing or playback state.

In Night Drive, **Air & Space** groups EQ, Delay, Reverb and Compressor. The cable from Sub Pulse goes straight to Reverb. Moving or removing the group preserves every node, parameter and connection.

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

**Proposal** · Treat the final connection or connections to Master as the Instrument output for now. Decide whether an explicit Instrument output node needs independent gain, mute or other behavior. Shared effects keep a neutral body and distinct input colors. A group's tint is independent of signal colors.
