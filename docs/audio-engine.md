# Audio engine architecture

Diva compiles the editable graph into a **render plan**. The plan lists the operations that produce the next block of audio at Master. Playback can keep running while the compiler prepares a change or a worker computes a spectrum.

**Design direction** · Diva owns the graph compiler, scheduling and rendering in Rust. Live playback, WAV export and offline tests use the same renderer. The [engine checks](verification/engine.md) distinguish callback measurements from device trials.

## Who does what

```mermaid
flowchart TB
    Edit["Editor"] --> Command["Command dispatcher · Undo / Redo"]
    Command --> Project["Committed project revision"]
    Project -->|Routing edit| Compiler["Graph compiler"]
    Compiler -->|Prepared plan| Render["Audio renderer"]
    Project -->|Parameter changes| Render
    Events["Oscillators"] -->|MIDI with frame offsets| Render
    Players["Audio Players"] -->|Scheduled recording windows| Render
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

### Preparing recordings

Run `inspect_recording` and `decode_recording` on a worker against a [project-owned copy](project.md#standalone-recordings).
These checks apply to standalone recordings. [SFZ patches](instruments.md#first-personal-library) retain their existing sample checks before sfizz loads them.
The [shared reader](../crates/engine/src/sampler/audio_file.rs) returns the native sample rate, frame count and mono or stereo layout.
It accepts RIFF/WAVE PCM at 8, 16, 24 or 32 bits and IEEE float at 32 or 64 bits.
It checks frame alignment and rejects nonfinite output, including values that overflow during conversion to `f32`.

FLAC support follows Claxon 0.4.3. It decodes frames that specify 8, 12, 16, 20 or 24 bits per sample.
It rejects 32-bit FLAC and frames that rely on `STREAMINFO` alone for their bit depth.
Claxon verifies frame checksums. Diva [checks each frame](../crates/engine/src/sampler/audio_file/flac.rs) against `STREAMINFO` before passing its audio to a consumer.
The rate, bit depth, channel count, size bounds and declared total sample count must agree.
Check the [signed range](https://www.rfc-editor.org/rfc/rfc9639.html#section-5) of every reconstructed sample before hashing or scaling it.
For example, an 8-bit channel must stay between −128 and 127 even after stereo reconstruction.
Check consecutive frame numbers for fixed blocks and consecutive sample offsets for variable blocks.
Only the final block may fall below the declared minimum. See [FLAC frame headers](https://www.rfc-editor.org/rfc/rfc9639.html#section-9.1).

At end of stream, verify any nonzero `STREAMINFO` MD5 against the decoded PCM as specified by [RFC 9639 §8.2](https://www.rfc-editor.org/rfc/rfc9639.html#section-8.2).
Use the original signed samples, interleaved by channel and sign-extended to whole little-endian bytes.
An all-zero digest means the encoder omitted this check. Project asset verification still uses SHA-256 over the entire file.

The reader passes up to 4,096 native-rate stereo frames per call, duplicating mono into both channels.
Discard all provisional output if decoding fails. A consumer owns resampling, playback state and any buffering needed before rendering.
A changed recording binding invalidates that node's processor even when another node keeps the same asset alive.

### Sampler scheduling

The [Sampler](sampler.md) uses the Instrument MIDI schedule, audio routes, audition clock and transport resets.
The [processor](../crates/engine/src/render/multisample.rs) reads the same verified immutable stereo frames as an Audio Player.
A placement or a mapped layer makes a recording resident. Preparation rejects a region beyond the native frame count.
On each attack, read the layer controls at the event frame and start a voice for each matching layer.
Release from the current amplitude. Repeat the loop through release. Stop immediately at the exclusive region end when Loop is off.
Sampler reads one frame pair at a time and interpolates inside the region or across the wrap.
At onset, split the pitch-adjusted rate into whole native frames per output frame and a residual frequency with 31 binary fractional bits.
An integer accumulator carries that remainder through loop wraps and across render blocks. Root pitch and octaves preserve exact native rate ratios.
A one-second 44.1 kHz recording at root pitch ends after exactly 48,000 frames at 48 kHz.
For a seam of N frames, the incoming frame weight at index i is `(i + 1) / (N + 1)`. The first unblended frame follows the wrap.
A mapping edit prepares a replacement plan. Layer control edits update the score and take effect on future attacks.
The 64-slot voice pool belongs to the processor. Its only references to shared samples are held in the prepared layer array.
Two atomic 64-bit masks per Sampler separate current activity from unread starts.
The first shows sounding layers and a 125 ms highlight. The second accumulates new starts until the control worker polls.
A one-shot can finish before the first poll, even inside one hardware buffer. Its layer still appears once.
The worker converts set bits to stable layer IDs. The editor mailbox combines unread IDs until Rune draws them.
Pause, Stop, Seek and Play from the start marker discard unread starts from the old position.
The control worker hides old activity while these requests await the callback. A new onset in the same callback remains visible.
A direct Sampler audition uses that instance alone. Oscillator audition still follows all downstream Instruments.
A Sampler starts a preview only if at least one layer accepts the pitch and the resulting velocity.
A gap leaves the Master measurement running unless another destination starts a preview.
Both use the 380 ms preview limit, the current Attack and a quick release. Scheduled notes use the authored Release.
Layer Gain sets the level of a new voice at onset. The shared mix retains its continuous gain ramps.
The [short-loop preflight](verification/sampler.md#short-transport-loops) budgets every matching layer attack at each repeat.

### Audio Player scheduling

The file worker builds a waveform with up to 1,024 min/max bins per verified recording.
The source view and timeline combine bins when drawing compressed waveforms.
Each visible column uses one rectangle spanning both extrema of all bins that overlap that column.
At higher zoom, each bin keeps its projected position and width. Without Loop, a window beyond the file ends in silence.
`DependencyReport.render_paths()` maps recording asset IDs and SFZ Instrument node IDs to verified copies.
The [renderer](../crates/engine/src/render/recordings.rs) prepares native-rate stereo frames for each distinct placed or mapped recording.
All placements of one asset share the same immutable buffer. Live updates reuse it only when the file identity and manifest entry still match.
On a cache miss, verify byte length and SHA-256 against the manifest. Decode from the same open file and check for changes before publishing.
Each live update requires a nonempty path keyed by asset ID for every recording in the manifest, including loaded recordings without placements.
[AudioEngine::update](../crates/engine/src/device/mod.rs) checks those bindings even when the selected output is unavailable.
A missing binding leaves the last accepted project and playhead intact.
Without an output, the engine defers file access until it prepares the live plan on reconnection.
For recordings with no placements or layers, the live worker checks length and SHA-256 on first preparation or when the path, file identity or manifest entry changes.
It stores only the verified file identity for those recordings. They need no decoded buffer until placed or mapped.
An invalid replacement rejects the entire update, including an unrelated gain edit.
Waveform generation uses the same verification. A byte-identical replacement is valid. A different recording at the same path fails preparation and leaves the previous plan intact.
The complete decoded buffer uses eight bytes per frame, about 22 MiB per minute at 48 kHz.
A long recording needs proportionally more preparation time and memory.
[Project export](../crates/storage/src/export.rs) first checks the complete dependency report.
The offline renderer itself only needs paths and separate PCM buffers for placed or mapped recordings.
Failed allocation or decoding rejects the candidate before it reaches the callback.

A failed update can leave the previous plan playing. The workspace and control worker block new starts, resumes and auditions until an update succeeds.
The worker checks even starts queued behind the failed update. Pause, Stop, seek and note release remain available.
After restoring a damaged recording, use **Project → Dependencies → Recheck**. Preparing the verified project enables playback again without starting it automatically.

The editor and renderer share the exact ratio of seconds per bar derived from the stored tempo and meter.
The renderer reads only `offsetNanos` for the source offset. The [net left trim](project.md#reversible-left-trims) belongs to the editor.
For click placement, convert the native frame count directly to grid steps using the same ratio.
Round up once. With quarter-bar snap at 100 BPM in 4/4, 201,600 frames at 48 kHz occupy seven beats. One additional frame requires eight.

Sort each row's windows by rounded absolute output frame. Find the first intersecting window by binary search.
The source position comes from the current absolute frame, including after seek, resume, transport wrap and a mid-recording export start.

```text
elapsed frames = output frame − placement start frame
source frames  = source rate × (offset seconds + elapsed frames / output rate)
```

Compute phase with integers and linearly interpolate adjacent native frames. With Loop off, hold the final sample through its last source-frame interval.
Stop reading at the first exclusive end, either the file or the placement.
With [Loop](workspace.md#loop-a-recording) on, reduce the rational source position modulo the frame count of the region and add its start.
Interpolate the last frame toward the first. Exact leaves native frames intact.
Smooth applies a linear fade at each edge, limited to 2 ms or half the available intervals.
Both modes preserve the period and stop at the exclusive placement end. Silent gaps and frozen transport windows feed no recording audio.
[Warp](audio-warp.md) prepares stretched buffers at the native rate on the worker. The scheduler scales the offset and period by Source BPM divided by song BPM.
Fractional final frames retain their exact phase on repeated wraps. Playback uses the prepared frame at the scheduled song position with zero added processing latency.
Mix pan, pre/post taps, mute, solo and volume through the same path as an Instrument.
Effects can continue ringing after a window or during export tails. See [marked-waveform tests](verification/audio-player.md).

## One block of audio

During playback, the audio system periodically calls a function to fill its next output buffer. This function is the **audio callback**. The device adapter asks the renderer for a block at a given start frame and frame count.

One frame contains one sample per channel. The first experiment uses a preallocated `f32` buffer per channel and stereo output at Master. The adapter handles any conversion to the device's sample format and channel layout.

The timeline schedules both Audio Player windows and Oscillator activity. Each [Oscillator](signal-model.md#signal-types) emits MIDI events. An Instrument turns those events into audio. The scheduler supplies events with offsets inside the current block. The render plan stays independent of how the editor represents the arrangement.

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
| Song end | Stop scheduling at the exclusive end. Drain frames queued by technical latency, then silence the output. Tail extension belongs to [WAV export](project.md#stereo-wav). |
| Tempo or meter edit | Apply at the next block boundary, retaining fractional bar position. Recompute future boundaries and pending releases. One global tempo and meter per song. |

The editor holds the start marker in musical time. Both timeline rulers snap pointer input to the selected fraction of a bar before seeking.
The position field accepts exact entries between grid lines. The running playhead and a Shift+Space resume keep their audio positions.
The engine applies the requested position without waiting for a beat. Audio position reports advance only the playhead.
With Loop enabled, a start outside the range uses the loop start. Loop wraps leave the chosen marker intact.
New and reopened projects start at bar 1. The Night Drive demo opens at `9.3.1`.

Sample active continuous curves at full precision in parameter units. Preserve the same interpolation across block sizes.
The editor and renderer share the [segment function](signal-model.md#parameter-curves). Playback and WAV use the fraction between the two scheduled frames.
Inside a curved Velocity Scale segment, scheduled MIDI samples the bend at the attack frame shared with audition and WAV export.
Adding a bend later in the lane never changes earlier attacks near a step.
A rate-independent MIDI preview and legacy straight Velocity Scale passages retain musical timing.
A curved approach to a jump ends on the incoming side. A new outgoing bend starts on the shared frame.
 Apply a 5 ms linear amplitude ramp for direct gain changes and returning from an override. Do not smooth scheduled points a second time. At a [vertical jump](signal-model.md#parameter-curves), apply the outgoing value on the shared frame. If a return ramp would reach or cross that frame, shorten it to approach the incoming value. Returning exactly on the jump takes the outgoing value immediately, including with a stationary audition cursor. When several positions round to one frame, approach the first level in stored order and switch to the last. Only identical musical positions form a jump. Resuming playback during audition checks for jumps inside the remaining return ramp. Discrete controls switch at their exact event frame. Prepare selectable Splitter processors outside the callback. Reset newly selected state on switch and retain its stored controls.

A note edit affects future onsets at the next block. Match held notes by placement and note ID. Release deleted, retuned or newly out-of-range notes immediately. Recalculate a changed remaining duration. A backward start edit never creates a late attack. Apply the same rules on undo and redo.

### Tempo-synced controls

The [score compiler](../crates/engine/src/render/parameters.rs) resolves [Sync](signal-model.md#musical-durations-and-repetition-rates) bases, points and overrides to processor units before playback or export.
It holds each Sync point until the next point's exact frame. Free curves interpolate in physical units.

During playback, [the clock](../crates/engine/src/clock.rs) maps the playhead and timing points to frames at the output rate.
Converting a frame to bars can put the cursor just before a point that already took effect.
The editor and renderer share the same search and interpolation in `value_at_frame`.
Sync selects the active division. Free interpolates using the number of frames between points.
For several points on one frame, a ramp approaches the first value and takes the last value on that frame.

The editor calls `control_value_at` for the node control, automation row, Free prompt and manual override.
The Splitter and Blender comparisons use this same value before rendering their synthetic note at 8 kHz.
Paused or stopped edits read `Project::control_value` at the exact musical cursor. A manual override stays fixed until automation resumes.

A tempo change or division edit swaps the prepared score at the next block boundary.
Sync Delay uses the transport clock to round the duration to the nearest frame, with ties upward.
Choosing Free keeps that tap even when the change lands on the first echo.
At a half-frame boundary the [millisecond conversion](../crates/domain/src/timing.rs) preserves the clock’s rounding direction across supported output rates.
Existing Free values still use their original millisecond calculation.
Delay reads the new tap from the existing ring. Moving the tap can skip or repeat part of the stored signal.
Each prepared Delay reserves six seconds per stereo line, enough for a whole note at 40 BPM.
A Splitter prepares Delay only when needed by its stored choice or automation.
At 48 kHz this is 288,000 stereo frames. The echo still contributes zero technical latency.

Reverb updates its feedback coefficients from Decay in seconds. Each Instrument samples Attack and Release at scheduled note onset.
Sampler reads each matching layer’s Decay at the same frame, including a Sync division, Free milliseconds or a manual override.
Keep all three Sampler envelope times at double precision through conversion to frames. Round ties upward.
At 144 BPM and 44.1 kHz, a 1/8 duration takes 9,188 frames. The SFZ adapter retains its existing single-precision input.
Changing only a layer division replaces the score at a block boundary. A tempo edit affects subsequent attacks. Held voices keep their original envelope settings.
The short keyboard audition uses the current Attack and its own quick release.
While stopped or paused, releasing the key or reaching 380 ms clears the processor state, including the delay ring.
The default 1/6 echo arrives inside that window at 124 and 128 BPM. At slower tempos or longer settings it can arrive too late.
The [playback and WAV checks](verification/engine.md#tempo-sync) compare echo positions across six musical durations.

### Recording automation against the transport

The [capture clock](../crates/engine/src/live/capture.rs) publishes the next source frame, elapsed output frames and a run identifier after a rendered block.
A bounded atomic read gives the editor a consistent position even after several unobserved loops.
Input is timed at the latest completed render block. The output adapter splits hardware buffers into blocks of at most 128 frames.
The first relative movement starts at the dial value under the audio cursor, even when the displayed position is stale.
A seek, restart or output replacement invalidates earlier timestamps. The editor discards the preview if it cannot establish a consistent clock.

The [take builder](../crates/engine/src/automation_take.rs) stores up to 4,096 distinct timestamps per gesture off the audio callback.
Overflow cancels the take with a notice. On release it keeps the introduction and at most one loop of recorded coverage.
It preserves exact loop and song boundaries. A frame grid with up to a billion ticks per bar retains its exact musical fractions.
For finer grids, the editor rounds to billionths of a bar and checks that every retained time still maps to the recorded frame.
Playback and WAV export consume ordinary [automation passages](signal-model.md#automation-passages).

### Effect parameter preparation

The score compiler resolves fixed parameter keys and each band ID to indexed automation lanes.
The renderer reads only the selected processor's controls at each frame.
Each EQ band has its own prepared stereo filter history. The effect node and Splitter use the same processor.
No parameter discovery, band allocation or disposal occurs inside the callback.

The compiler also prepares band slots in ID order for live Gain changes. The filter chain keeps its signal order.
At a fixed sample rate the desktop can reuse its schedule preflight result for edits limited to Volume, Send, band Gain, Utility Gain and limiter Drive.
The controller still prepares a complete score, including routed MIDI, for every such edit.

At a block boundary the renderer skips a pending gain edit if another score follows immediately.
That score contains all controls, including simultaneous releases of Gain and other overrides.
The renderer preserves other score changes and keeps transport commands and graph replacements in order.

Volume, Send, band Gain, Utility Gain and limiter Drive each retain their starting state across score changes at the same rendered frame.
The first change records the previous source, base value, current amplitude and remaining ramp duration.
Subsequent changes use that same starting state until audio advances or the plan resets.
Undo followed by Redo between blocks can therefore restore an uninterrupted curve or the remaining part of an active ramp.

When a band Gain edit or override release takes effect, a 5 ms linear amplitude ramp starts from the current level.
The ramp uses rendered frames, so it advances during audition and keeps its remaining duration across tempo changes.
Adding a curve creates one point at time zero with the manual value.
The compiler recognizes this initial point in musical time before rounding to device frames.
Linking or unlinking that initial curve preserves a manual ramp's original end frame.

A manual ramp stays manual while the initial point stands alone.
Editing that point or adding another point makes the renderer follow the scheduled curve immediately.
A return from an override already targets automation. Editing a continuous curve during that return updates its destination and preserves the remaining duration.

During paused audition a return to automation targets the curve value at the stationary playhead.
Resuming playback without seeking retargets the remaining ramp to the curve value at its end frame in the moving song.
At the endpoint the shelf reads the exact scheduled dB value. Frequency and the original High shelf control keep their existing timing.

The synthetic Splitter comparison uses the selected effect, bypass, its fixed controls, ordered band IDs and values, and both direct send gains.
A change to any of these inputs invalidates the cached plot. Editing an inactive effect keeps the plot.

The plot uses the renderer's float32 operations on both branches. Each Send multiplies its branch once before addition.
The double-precision reference computes B from the input and A before applying the Send gains.
A match requires maximum absolute errors below 10⁻⁶ for the plotted samples and 10⁻¹⁰ for the reference.
A nonfinite sample returns `EngineError::NonFinitePreview`. The editor caches that result until the settings change.

### EQ shelf frequencies

Manual controls, automation, and the graphical response share the same tuning. At 48 kHz, the original shelf covers 20 Hz to 10 kHz and additional bands extend to 20 kHz.
The renderer prepares the following limits separately for playback, export and the synthetic Splitter preview.

| Output | Main shelf | Additional bands |
| --- | --- | --- |
| Device at 20 kHz or higher, or WAV export | Requested frequency | Requested frequency |
| Device below 20 kHz | Linear scale preserving 20 Hz and the original default tuning | Requested frequency |
| Synthetic preview at 8 kHz | Up to 2 kHz | Up to 2 kHz |

The original shelf and additional bands stay at least 0.5 Hz below Nyquist in device and export renders to keep the bilinear frequency transform finite.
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

Each Splitter uses the [longest delay among its prepared choices](verification/effects.md#switching-and-latency).
Frame history keeps downstream controls aligned through switches and loops. WAV export compensates the complete path to Master, including the final limiter when prepared.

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

### External processors

The [VST3 adapter](vst3.md#discovery-and-rendering-contract) accepts prepared live and offline instances.
The caller supplies transport, block-relative notes, [parameter changes](vst3-editors.md) and the mixed input for an Effect.
Read each audio output of one processing call before advancing the instance.
Report technical latency and tail length separately. A failed block exposes no output.
The [native fixture checks](verification/vst3.md) exercise the adapter. The [Instrument checks](vst3-instruments.md#verification) also cover the live render plan and WAV export.

## Changes during playback

| Edit | Work required |
| --- | --- |
| Move a node or change a visual group | Update the editor only |
| Edit notes in a pattern | Update scheduled events while keeping the routing plan |
| Edit an audio placement or select another loaded recording | Prepare the next score on the worker. Switch at a block boundary while preserving playback position. |
| Turn a gain dial | Send a parameter change and smooth the gain in the renderer |
| Inspect a connection | Enable a bounded copy of its signal for analysis |
| Edit an effect value or curve | Replace the prepared score at a block boundary while preserving processor history. |
| Add, reorder or delete an EQ band | Update the [running score](graphical-eq.md#project-compatibility) at a block boundary. Preserve filter memory and gain ramps by band ID. |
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

## Master measurement

The [same passive meter](../crates/engine/src/analysis/master.rs) reads the live programme after the [Master limiter](verification/master-limiter.md) and before the click. It measures the final WAV encoder bytes independently.
The [playback observer](../crates/engine/src/render/player.rs) holds the live measurement while preview audio shares processor state.
A pause, structural graph replacement or preview flushes the true-peak interpolator before the next passage, even if playback resumes within one callback.
A render failure silences its whole block and invalidates the run, including any prefix already measured.
A transport reset removes preview tails. [Run boundaries](workspace.md#master-meters) determine which passages accumulate.

The prepared meter owns two stereo K-weighting sections, a four-phase interpolator and a bounded energy histogram.
A 100 ms hop updates 400 ms and three-second windows. Completed 400 ms blocks feed the two integrated loudness gates.
An epoch change resets the histogram without clearing its backing storage in the callback.
A single writer publishes atomic words. If a reader sees an in-progress update it keeps the preceding reading until the next poll.
Closing the panel requires no audio command. A [verification note](verification/master-meter.md) gives test signals, tolerances and limits.

## Checks without a device

- Feed identical MIDI events to the renderer using different block sizes. Compare event frames, including both sides of a block boundary.
- Feed two Instruments into one Reverb. Verify one evaluation per block. Disconnect one input and verify the other path still works.
- Pass an impulse through Splitter and Blender. Compare the sum with the aligned input for bypass, lookahead and an intentional echo. Repeat with two Splitters.
- Stall the analysis worker. With the same input and initial state, Master must produce the same samples with analysis enabled or disabled.

These checks cover rendering correctness. [Native performance measurements](decisions.md#performance-review-proposal) must separately establish whether the renderer meets device deadlines during editing.
