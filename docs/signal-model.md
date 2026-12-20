# Signal model

A project has a directed graph and a timeline. A **node** performs a musical operation. A **port** accepts or emits a signal. A **connection** runs from one output port to a compatible input port.

## Two kinds of signal

| Node | Input | Output | Musical responsibility |
| --- | --- | --- | --- |
| Oscillator | Placements referencing project MIDI patterns | MIDI | Emit note events for each scheduled slice |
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

**Decision** · Each Oscillator is a source with one timeline row. Each placement schedules one reading of a chosen project pattern or a slice of it. Repetition means copying a placement. The Oscillator has no repeat switch.

The Oscillator emits MIDI into the connected graph. Instruments, effects, Blender, Splitter and Master follow their connections. They need no placements. A gap stops new note starts from that source. Shared paths can still receive input from other sources.

### Project MIDI patterns

| Entity | Owns |
| --- | --- |
| Project | A catalog of patterns, each with a stable project-local ID |
| MIDI pattern | Name, musical length and notes including pitch, timing and velocity |
| Oscillator | One row, outgoing MIDI connections and its own parameter values and curves |
| Placement | Oscillator association, pattern ID, song start, source offset, duration and playback rate |

```mermaid
flowchart LR
    P["MIDI 1 · ID 1"] --> A["Bars 1–4"]
    P --> B["Bars 5–8"]
    P --> C["Bars 9–12"]
    A --> O[Chords]
    B --> O
    C --> L[Layer]
    O --> K[Glass Keys]
    L --> S[Sub Pulse]
```

In this example, three placements read the same four-bar pattern. Changing a note affects every placement whose slice contains it. Renaming the pattern leaves its ID intact. Pitch stays with the pattern even when another Oscillator uses a different octave in its editor.

**Repeat** creates a placement with the same pattern ID. **Duplicate pattern** creates a new ID with a deep copy of the notes and length. Only the targeted placement switches to that ID. It keeps its trim, rate and routing. **New pattern** starts empty.

Changing the pattern on one placement leaves its Oscillator's routing and parameter curves intact. Deleting the last placement leaves the pattern available in the project.

### Placement examples

The following example uses one-bar patterns. Bars start at 1 in the editor. Each interval includes its start and excludes its end.

| Oscillator | Placements in song bars | Source slice | Rate | Result |
| --- | --- | --- | --- | --- |
| Chords | [5, 6), [6, 7), [7, 8) | Whole pattern | 1× | Three starts, followed by a gap at bar 8 |
| Fill | [7.5, 8) | Second half | 1× | The source midpoint plays at bar 7.5 |
| Bassline | [5, 5.5), [6, 6.5) | Whole pattern | 2× | Two short entries with silence between them |

Chords and Fill can feed the same Instrument. At bar 7.5 both contribute notes. At bar 8 neither schedules a new note. Moving the Instrument changes neither interval.

**Mockup rules** · A new placement starts at the beginning of a drawn range. Its duration at 1× is the shorter of the range and the pattern. Any unused time stays empty. A shorter range preserves the full source for later use.

The playhead maps to the source pattern in bars. Copies on different Oscillators follow their respective routes.

```text
source position = offset + (song position − start) × rate
```

Trimming from the left advances the offset. Trimming from the right shortens the slice. The end cannot pass the pattern boundary. Changing rate preserves the source slice. Overlapping placements on one row are rejected. The [transport loop](workspace.md#transport) repeats a time range across all rows, including parameter curves. Changing the loop leaves patterns and placements intact.

### Parameter curves

**Decision** · A graph node owns its parameter and the optional curve describing that value in song time. The timeline displays the same control. Identify it by node instance ID and parameter ID, including when two effects share a name.

```text
Chords placements ──▶ Oscillator ── MIDI ──▶ Glass Keys ── Audio ──▶ EQ
                                                ▲
Glass Keys · Volume                             │
Bar       9             11            13        │
Value   −16 dB ────── −8 dB ─────── 0 dB ──────┘
```

In Night Drive, the Volume curve rises between bars 9 and 13. Seeking to bar 11 gives −8 dB. Changing that value leaves the chord pattern, placements and cables intact.

Changing the shared Reverb's Decay affects both Glass Keys and Sub Pulse. To change only Glass Keys, bind its own control or a control upstream of the merge. A curve follows project time across every placement and gap.

**Mockup rules** · Store the original value and ordered time/value points. Interpolate linearly in the parameter's unit. Display values at the control's precision. Hold the nearest value outside the points. Removing the curve restores the original value.

The native [scheduler and renderer](audio-engine.md) must agree on note and parameter positions across block sizes. Open questions include sustained notes at cuts and seeks, release tails, tempo changes and parameter smoothing.

## Instrument identity

The brief describes an Instrument's full branch converging at an Instrument-level output before Master. A branch includes upstream pattern sources and downstream processing. The graph can share nodes, so branch membership can overlap.

**Proposal** · Treat the final connection or connections to Master as the Instrument output for now. Decide whether an explicit Instrument output node needs independent gain, mute or other behavior. Shared effects keep a neutral body and distinct input colors. A group's tint is independent of signal colors.
