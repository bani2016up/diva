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
| Splitter | One audio connection | Two audio outputs | Send the selected effect to A and the signed remainder to B |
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
    S -->|A · Effect| X[Blender]
    S -->|B · Remainder| X
    X --> M[Master]
    C --> M
```

- **Glass Keys** feeds EQ. Its output goes to Delay and Reverb. Both paths meet at Compressor.
- **Sub Pulse** also feeds the same Reverb. A change to decay applies to both sources. Their levels can be adjusted independently by inserting Blender before Reverb.
- **Splitter** receives a second copy of Sub Pulse. Its initial EQ uses a 90 Hz low cut and a flat high shelf.
- **Blender** receives both outputs directly. Each input starts at 0 dB. The sum goes to Master alongside the Compressor output.

## Splitter

A Splitter accepts exactly one audio connection and runs one selected effect. The top output is A. The bottom output is B. Both ports keep their connections when the effect changes.

For each channel, evaluate the effect once. Subtract the same signed output samples from the corresponding input samples before any downstream gain or processing.

```text
Input x ──┬──▶ Effect F ──┬────────▶ A = F(x)
          │               │
          │               ▼ (−)
          └──────────▶ Subtract ───▶ B = x − A
```

- **Recombination.** Adding A and B at unity gain recovers x within floating-point precision. Compare the samples before clipping or other downstream processing.
- **Bypass.** A carries x. B carries silence. No cables move.
- **Delay.** With a single impulse and a fully wet delay without feedback, A carries the delayed impulse. B carries the original impulse and a negative delayed impulse. The latter cancels when summed with A.
- **EQ.** B contains whatever the EQ changed, including any phase or gain differences. A fixed high or low label would be misleading.
- **Multiple sources.** Use Blender upstream to combine them. An occupied Splitter input rejects another cable. To copy audio unchanged, connect one output to multiple destinations.

To build three paths, feed B from the first Splitter to the second. The three leaves are A1, A2 and B2. At unity gain their sum is A1 + (A2 + B2) = A1 + B1 = x. Further stages follow the same rule. A single node with more outputs is deferred.

The preview uses a short mono test signal and simplified effects. The native engine must align channels and account for processing latency before subtraction. An intentional echo stays part of the effect. Channel layouts, latency reporting, headroom and tail handling remain open.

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
