# Audio engine architecture

Diva will compile the editable graph into a **render plan**. The plan lists the operations that produce the next block of audio at Master. Playback can keep running while the compiler prepares a change or a worker computes a spectrum.

**Design direction** · Diva owns the graph compiler, scheduling and rendering in Rust. Live playback and offline tests use the same renderer. The examples below propose a first implementation. No native engine or performance measurements exist yet.

## Who does what

```mermaid
flowchart TB
    Project["Editor · project model"] -->|Routing edit| Compiler["Graph compiler"]
    Compiler -->|Prepared plan| Render["Audio renderer"]
    Project -->|Parameter changes| Render
    Events["Oscillators"] -->|MIDI with frame offsets| Render
    Render -->|Master| Device["Device output"]
    Render -->|Master| Test["Offline test buffer"]
    Render -.->|Selected signal| Worker["Spectrum analysis"]
    Worker -.-> Display["Editor · signal display"]
```

| Role | Owns | What happens if it falls behind |
| --- | --- | --- |
| Editor and graph compiler | Editable project, validation, preparation of the next plan | The current plan keeps playing |
| Audio renderer | Active plan, instrument voices, effect history and working buffers | A missed device deadline can cause an audible dropout |
| Background workers | Spectrum analysis, file access and preparation of sample data | A display can skip an update. A new sound waits for its data before activation. |

The first experiment can run the entire active plan on one audio thread. An offline test uses a separate renderer instance with its own state and requests blocks at its own pace.

## One block of audio

During playback, the audio system periodically calls a function to fill its next output buffer. This function is the **audio callback**. The device adapter asks the renderer for a block at a given start frame and frame count.

One frame contains one sample per channel. The first experiment uses a preallocated `f32` buffer per channel and stereo output at Master. The adapter handles any conversion to the device's sample format and channel layout.

The working assumption is that the timeline determines which Oscillators are active and when. Each [Oscillator](signal-model.md#two-kinds-of-signal) emits MIDI events. An Instrument turns those events into audio. The scheduler supplies events with offsets inside the current block. The render plan stays independent of how the editor represents the arrangement.

```text
Frame       5760             5806                       5888
              |---------------|---------------------------|
Block offset  0              46                         128
                              ↑                           ↑
                          Note On C4                Next block
```

The block covers frames `[5760, 5888)`. The Instrument renders the first 46 frames with its existing voices, starts C4, then renders the remaining 82 frames. An event at frame 5888 belongs to the next block at offset zero.

Changing the block size must preserve each scheduled event's absolute frame. During playback the editor follows the audio clock. A slow redraw cannot postpone a note. Timeline representation, loop rules, seeking and note release remain separate product decisions.

## From connections to a render plan

The compiler runs outside the audio callback. It checks port types and connection counts, finds the paths feeding Master, then orders each operation after its inputs. For the first experiment, reject cycles and keep the last valid plan.

Consider the [shared paths in Night Drive](signal-model.md#shared-audio-paths). The table shows one valid order after the Instruments receive their MIDI events. Each result names a block of audio.

| Step | Operation | Result |
| --- | --- | --- |
| 1 | Render Glass Keys and Sub Pulse | K and S |
| 2 | Apply EQ to K | E |
| 3 | Apply Delay to E | D |
| 4 | Sum E and S, then run the shared Reverb once | R |
| 5 | Sum D and R, then run Compressor | C |
| 6 | Run Splitter on S, evaluating its effect once | A and B |
| 7 | Apply Blender's input gains and sum A and B | Mix |
| 8 | Sum C and Mix at Master | Output |

Step 4 must preserve S for step 6. The compiler can reuse a buffer only after its last reader finishes. This lets several connections share one output without copying it for every destination.

### Keeping parallel paths aligned

Each processor reports its technical latency in frames. At a merge, the compiler adds delay to shorter paths until their accumulated latencies match. Musical echoes remain part of the sound.

For example, a [Splitter](signal-model.md#splitter) effect with 5 ms of lookahead at 48 kHz reports 240 frames. The subtraction needs the input from 240 frames earlier.

```text
Input x ──┬── Effect with 240 frames of latency ──┬──▶ A
          │                                      │
          │                                      ▼ (−)
          └── Delay by 240 frames ─────────────▶ Subtract ──▶ B
```

At unity gain, A + B recovers the aligned input within floating-point precision. Compare before clipping. With zero technical latency, the usual rule is `B = x − A`. An intentional echo still appears in A and cancels in the sum.

## Changes during playback

| Edit | Work required |
| --- | --- |
| Move a node or change a visual group | Update the editor only |
| Edit notes in a pattern | Update scheduled events while keeping the routing plan |
| Turn a gain dial | Send a parameter change and smooth the gain in the renderer |
| Inspect a connection | Enable a bounded copy of its signal for analysis |
| Rewire ports or change processing latency | Prepare and validate a replacement plan |

The [audio callback has a deadline](https://files.portaudio.com/docs/v19-doxydocs/writing_a_callback.html) on every block. Allocate buffers, load data and prepare processors ahead of time. Keep locks, file access, logging, allocation and deallocation outside the callback.

Use bounded, nonblocking communication in both directions. The editor can replace a pending gain value with the latest one. The renderer can skip a spectrum update if the worker's queue is full. Dropping a Note Off could leave a voice playing. Event capacity and recovery from overflow need a dedicated test before live input.

### Replacing a plan

```text
Compiler       validate v2 ── prepare buffers ── ready
                                                  │
Audio       [ v1 ][ v1 ][ v1 ][ v1 ][ v1 ][ v1 ] │ [ v2 ][ v2 ]
                                                  │
Editor                                            └── retire v1 off the audio thread
```

1. Prepare a new operation list and storage for new processors. Only the renderer may mutate active voices, delay lines and effect history.
2. Match compatible processors by stable node ID and configuration. Let the new plan refer to the same live state for unchanged nodes.
3. Switch plans at a block boundary. If the replacement is incomplete or invalid, continue with the current plan.
4. Return unused resources for cleanup outside the callback. Keep any state still referenced by the new plan.

A boundary switch alone cannot prevent clicks or release a held note whose route disappears. First validate edits while stopped. Before enabling live rewiring, test sustained notes, effect tails and sudden gain changes under load.

## Checks without a device

- Feed identical MIDI events to the renderer using different block sizes. Compare event frames, including both sides of a block boundary.
- Feed two Instruments into one Reverb. Verify one evaluation per block. Disconnect one input and verify the other path still works.
- Pass an impulse through Splitter and Blender. Compare the sum with the aligned input for bypass, lookahead and an intentional echo. Repeat with two Splitters.
- Stall the analysis worker. With the same input and initial state, Master must produce the same samples with analysis enabled or disabled.

These checks cover rendering correctness. [Native performance measurements](decisions.md#performance-review-proposal) must separately establish whether the renderer meets device deadlines during editing.
