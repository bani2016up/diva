# Audio engine architecture

Diva will compile the editable graph into a **render plan**. The plan lists the operations that produce the next block of audio at Master. Playback can keep running while the compiler prepares a change or a worker computes a spectrum.

**Design direction** · Diva owns the graph compiler, scheduling and rendering in Rust. Live playback, WAV export and offline tests use the same renderer. No native engine or performance measurements exist yet.

## Who does what

```mermaid
flowchart TB
    Edit["Editor"] --> Command["Command dispatcher · Undo / Redo"]
    Command --> Project["Committed project revision"]
    Project -->|Routing edit| Compiler["Graph compiler"]
    Compiler -->|Prepared plan| Render["Audio renderer"]
    Project -->|Parameter changes| Render
    Events["Oscillators"] -->|MIDI with frame offsets| Render
    Render -->|Master| Device["Device output"]
    Render -->|Master| Test["Offline test buffer or stereo WAV"]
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

The timeline determines which Oscillators are active and when. Each [Oscillator](signal-model.md#two-kinds-of-signal) emits MIDI events. An Instrument turns those events into audio. The scheduler supplies events with offsets inside the current block. The render plan stays independent of how the editor represents the arrangement.

```text
Frame       5760             5806                       5888
              |---------------|---------------------------|
Block offset  0              46                         128
                              ↑                           ↑
                          Note On C4                Next block
```

The block covers frames `[5760, 5888)`. The Instrument renders the first 46 frames with its existing voices, starts C4, then renders the remaining 82 frames. An event at frame 5888 belongs to the next block at offset zero.

Changing the block size must preserve each scheduled event's absolute frame. During playback the editor follows the audio clock. A slow redraw cannot postpone a note. Compute each absolute boundary from rational project time. At constant tempo, frames per bar equal `sample_rate × 60 × beats × 4 / (BPM × denominator)`. Round absolute frames to nearest, ties upward. Never accumulate rounded durations. Use at least one frame per positive gate. Process releases before attacks on the same frame. At a shared frame apply parameter changes before triggering new notes.

### Transport boundaries

| Transition | Native rule |
| --- | --- |
| Play or Space | Start at the [start marker](workspace.md#start-marker) on every launch, including after the song ends. Apply the start position and start playback together at the audio boundary. |
| Shift+Space while paused | Resume from the paused audio position. Leave the start marker in place. |
| Pause | Cut voices and effect history. Keep both the playhead position and the start marker. |
| Stop | Cut immediately, including releases, echoes, audition and metronome. Reset both positions to bar 1 and retain loop settings. |
| Explicit seek | Set the start marker and jump immediately. Flush pending events, voices and tails. Evaluate controls at the destination. Trigger onsets there and later. No beat quantization or recreation of earlier held notes. |
| Loop [start, end) | Split blocks at the boundary. Release all held contributions, clear old voices and tails, reset event cursors, then play loop start exactly once. Never schedule an onset at the excluded end. |
| Placement end | Release remaining notes from the slice. Keep downstream processing active through gaps. |
| Song end | Stop at the exclusive end and silence remaining output. Tail extension belongs to [WAV export](project.md#stereo-wav). |
| Tempo or meter edit | Apply at the next block boundary, retaining fractional bar position. Recompute future boundaries and pending releases. One global tempo and meter per song. |

The editor holds the start marker in musical time. Both timeline rulers snap pointer input to the selected fraction of a bar before seeking.
The position field accepts exact entries between grid lines. The running playhead and a Shift+Space resume keep their audio positions.
The engine applies the requested position without waiting for a beat. Audio position reports advance only the playhead.
With Loop enabled, a start outside the range uses the loop start. Loop wraps leave the chosen marker intact.
New and reopened projects start at bar 1. The Night Drive demo opens at `9.3.1`.

Sample active continuous curves at full precision in parameter units. Preserve the same interpolation across block sizes. Apply a 5 ms linear amplitude ramp for direct gain changes and returning from an override. Do not smooth scheduled points a second time. Discrete controls switch at their exact event frame. Prepare selectable Splitter processors outside the callback. Reset newly selected state on switch and retain its stored controls.

A note edit affects future onsets at the next block. Match held notes by placement and note ID. Release deleted, retuned or newly out-of-range notes immediately. Recalculate a changed remaining duration. A backward start edit never creates a late attack. Apply the same rules on undo and redo.

### Effect parameter preparation

The score compiler resolves fixed parameter keys and each band ID to indexed automation lanes.
The renderer reads only the selected processor's controls at each frame.
Each EQ band has its own prepared stereo filter history. The effect node and Splitter use the same processor.
No parameter discovery, band allocation or disposal occurs inside the callback.

The synthetic Splitter comparison uses the selected effect, bypass, its fixed controls, ordered band IDs and values, and both direct send gains.
A change to any of these inputs invalidates the cached plot. Editing an inactive effect keeps the plot.

The plot uses the renderer's float32 operations on both branches. Each Send multiplies its branch once before addition.
The double-precision reference computes B from the input and A before applying the Send gains.
A match requires maximum absolute errors below 10⁻⁶ for the plotted samples and 10⁻¹⁰ for the reference.
A nonfinite sample returns `EngineError::NonFinitePreview`. The editor caches that result until the settings change.

### EQ shelf frequencies

Manual controls and automation share the same tuning. On a 32 kHz output both the main shelf and added bands cover 20 Hz to 10 kHz.
The renderer prepares the following limits separately for playback, export and the synthetic Splitter preview.

| Output | Main shelf | Additional bands |
| --- | --- | --- |
| Device at 20 kHz or higher, or WAV export | Requested frequency | Requested frequency |
| Device below 20 kHz | Linear scale preserving 20 Hz and the original default tuning | Requested frequency |
| Synthetic preview at 8 kHz | Up to 2 kHz | Up to 2 kHz |

Device and export shelves stay at least 0.5 Hz below Nyquist to keep the bilinear frequency transform finite.
At rates below 20 kHz, the main shelf maps its 5 kHz default to one quarter of the sample rate.
For example, the default sounds at 4 kHz on a 16 kHz device.
The same linear scale extends above the default, so crossing 5 kHz introduces no jump.
The stored controls and curve points keep their original values.

## From connections to a render plan

The compiler runs outside the audio callback. It checks port types and connection counts, finds the paths feeding Master, then orders each operation after its inputs. Reject cycles and keep the last valid plan.

Consider the [shared paths in Night Drive](signal-model.md#shared-audio-paths). The table shows one valid order after the Instruments receive their MIDI events. Each result names a block of audio. The example uses Post taps and 0 dB connection gains. Apply [Instrument pan, Volume and mute](signal-model.md#stereo-mixing) before these taps.

| Step | Operation | Result |
| --- | --- | --- |
| 1 | Render Glass Keys and Sub Pulse | K and S |
| 2 | Apply EQ to K | E |
| 3 | Apply Delay to E | D |
| 4 | Sum E and S, then run the shared Reverb once | R |
| 5 | Sum D and R, then run Compressor | C |
| 6 | Run Splitter on S, evaluating its effect once | A and B |
| 7 | Apply Blender's input gains and sum A and B | Mix |
| 8 | Render Studio Kit and process it through EQ 2 | Drums |
| 9 | Sum C, Mix and Drums, then apply −3 dB Master Volume | Stereo output |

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

At unity gain, A + B recovers the aligned input within floating-point precision.
With extreme EQ boosts, rounding B can discard part of the input before the two branches meet.
The [Splitter preview](workspace.md#splitter-and-blender) reports the loss on its test signal. It does not change the audio or limit the controls.
Compare before clipping. With zero technical latency, the usual rule is `B = x − A`. An intentional echo still appears in A and cancels in the sum.

## Changes during playback

| Edit | Work required |
| --- | --- |
| Move a node or change a visual group | Update the editor only |
| Edit notes in a pattern | Update scheduled events while keeping the routing plan |
| Turn a gain dial | Send a parameter change and smooth the gain in the renderer |
| Inspect a connection | Enable a bounded copy of its signal for analysis |
| Edit an effect value or curve | Replace the prepared score at a block boundary while preserving processor history. |
| Add, reorder or delete an EQ band | Prepare the ordered bands and filter state. Pause at commit, then resume on request. |
| Rewire ports or change processing latency | Validate and prepare before switching. Pause for a structural commit in V1. |

The [audio callback has a deadline](https://files.portaudio.com/docs/v19-doxydocs/writing_a_callback.html) on every block. Allocate buffers, load data and prepare processors ahead of time. Keep locks, file access, logging, allocation and deallocation outside the callback.

Use bounded, nonblocking communication in both directions. The editor can replace a pending gain value with the latest one. The renderer can skip a spectrum update if the worker's queue is full. Dropping a Note Off could leave a voice playing. Size bounded event queues from preflight density. Reject a plan that exceeds capacity. Coalesce obsolete manual control changes. Apply late releases at the first available frame. Drop stale attacks. On unexpected overflow, silence the affected block, flush notes and pending events, pause and report a recoverable error. Wait for an explicit playback request before restarting.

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

In V1 keep the current plan playing during preparation. On success, pause and clear held notes and effect state before a structural edit, including disconnect and patch replacement. Preserve the playhead and start marker. Wait for Play or Shift+Space. Failed validation or preparation leaves the original plan running. Continuous live rewiring requires separate evidence on clicks, tails and hung notes.

## Checks without a device

- Feed identical MIDI events to the renderer using different block sizes. Compare event frames, including both sides of a block boundary.
- Feed two Instruments into one Reverb. Verify one evaluation per block. Disconnect one input and verify the other path still works.
- Pass an impulse through Splitter and Blender. Compare the sum with the aligned input for bypass, lookahead and an intentional echo. Repeat with two Splitters.
- Stall the analysis worker. With the same input and initial state, Master must produce the same samples with analysis enabled or disabled.

These checks cover rendering correctness. [Native performance measurements](decisions.md#performance-review-proposal) must separately establish whether the renderer meets device deadlines during editing.
