# Writing and mixing in Diva

Start with the path you want to hear. Press **Shift+A** to search the Library.
Connect an Oscillator to **Upright Piano**, then connect its audio output to Master.
Add a placement on the Oscillator row, draw notes in the [piano roll](workspace.md#piano-roll) and press **Space**.

This arrangement uses a piano, a beat and an imported recording.
The snare feeds its own room. The kick also drives the piano level through a separate control cable.

```mermaid
flowchart LR
    Chords[Oscillator · Chords] -->|MIDI| Piano[Upright Piano]
    Piano --> EQ --> M[Master]
    Beat[Oscillator · Beat] -->|MIDI| S[MIDI Splitter]
    S -->|Kick| K[Studio Kit · Kick]
    S -->|Snare| N[Studio Kit · Snare]
    S -->|Remainder| H[Studio Kit · Other]
    K --> M
    H --> M
    N --> R[Room Reverb] --> M
    K --> F[Envelope Follower]
    F -.->|Negative Depth| Vol[Piano Volume]
    Vol -.- Piano
    A[Audio Player] --> M
```

## Shape the phrase

- Drag a placement's right edge from two to four bars. New pattern space starts empty. Shorter placements of the same pattern keep their own lengths.
- Use [Make independent](workspace.md#project-patterns) before editing a fill that should occur only once.
- Select a group of notes to [Quantize](quantize.md) or [Humanize](humanize.md) it. Open **Notes → Grooves…** to [preview a Groove](grooves.md) before committing.
- Edit [sustain, bend, modulation and pressure](midi-expression.md) in the pattern. Try **Pulse Lead** to hear modulation as vibrato.
- For a repeated chord figure, put an [Arpeggiator](arpeggiator.md) before the Instrument. Rate sets the interval between steps. Gate sets each note's length. Hold retains the chord.

## Choose a recording workflow

| Musical intent | Use | Where timing comes from |
| --- | --- | --- |
| Trigger a sample from different notes or velocities | [Sampler](workspace.md#map-recordings-in-sampler) | Oscillator pattern, key and velocity zones, root note and layer envelopes |
| Play a take at an arranged position | [Audio Player](workspace.md#place-a-recording) | A placement selects a loaded recording, offset and time window |
| Follow the project tempo without changing pitch | [Warp](audio-warp.md) in Audio Player | Set Source BPM and the first beat. Enable Loop separately for repetition. |
| Apply a captured room response | [Convolution Reverb](convolution-reverb.md) | Import the response and trim its useful range in the effect |

Audio Player normally keeps the file's original speed. A short placement stops the take early.
After the source ends, a longer placement stays silent unless Loop is on.
Several placements on the same row can select different recordings. The node's connections stay in place.

## Choose where to split

| Goal | Connection |
| --- | --- |
| Route each drum pitch to its own Instrument | [MIDI Splitter](midi-splitter.md) after the Oscillator. Keep groups disjoint. Remainder takes all unassigned notes. |
| Send the same note down two paths | Connect the Oscillator to both destinations or use two independent Splitters. |
| Process separate audio buses from one installed drum kit | Route the numbered [VST3 Instrument outputs](vst3-instruments.md) to separate effect chains. The plugin chooses what each bus plays. |
| Process one signal and its remainder separately | Use an [audio Splitter](signal-model.md#splitter). Route A and B into Blender at unity to reconstruct the aligned input. |

In the diagram, follow the [Studio Kit mapping](playing-sounds.md#drum-maps) to create the Kick and Snare groups.
Wire all three outputs to separate Instruments. Leave any unwanted Remainder output disconnected.

## Shape the mix

1. Open [Edit EQ](graphical-eq.md). Double-click for a bell, use **Peak** to target a measured resonance or **Draw** for a broad shape.
2. Hold **Solo** to hear the selected region. Set a negative dynamic range and lower the threshold to tame loud moments.
3. For ducking, keep the kick connected to Master. Add a second cable to [Envelope Follower](envelope-follower.md). Patch its diamond output to piano Volume with negative Depth.
4. To move a parameter periodically, connect an [LFO](lfo.md). Choose [Sync](workspace.md#sync-and-free) for musical divisions or Free for absolute timing.
5. For a drop, [draw a ramp](workspace.md#change-a-graph-parameter-over-time) to 50% at bar 2. Add a second point at 0% on that same grid line. Control-drag the ramp to bend it.
6. To perform the change, [arm automation](workspace.md#record-a-control-gesture), press Play and drag the control. Release to return to the existing curve.

The [effect catalog](verification/effects.md#availability-and-identity) lists the available processors, Splitter choices and technical latency.
[Vocoder](verification/vocoder.md) uses two audio feeds. Connect a sustained sound to Carrier and speech to Modulator.
A [Modulation cable](modulation.md) instead controls a parameter, such as a filter's cutoff.

## Save, move and check the mix

- Use **⌘S** to save. Keep the [project folder](project.md#manual-projects) together, including collected assets and the manifest. [Autosave](project.md#autosaves) defaults to five minutes and 100 changed snapshots.
- On another Mac, install the required VST3 products and vendor libraries. Scan in the Library. [Replace or Disable](vst3-recovery.md) handles unresolved instances.
- Disabling an Effect silences that branch while preserving its state. Bypass on an installed Effect carries the aligned input. Other branches can keep playing and exporting.
- Open [Master meters](workspace.md#master-meters) to check loudness, true peak and stereo image. Compare the [limiter](workspace.md#master-limiter) with its latency-matched Bypass.
- [Export a stereo WAV](project.md#stereo-wav) with enough tail for the last delay or reverb. Inspect the final file measurement after normalization and encoding.
