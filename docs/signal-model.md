# Signal model

A project has a directed graph and a timeline. A **node** performs a musical operation. A **port** accepts or emits a signal. A **connection** runs from one output port to a compatible input port.

## Signal types

| Node | Input | Output | Musical responsibility |
| --- | --- | --- | --- |
| Oscillator | Placements referencing project MIDI patterns | MIDI | Emit notes and [pattern expression](midi-expression.md) for each scheduled slice |
| Audio Player | Placements referencing loaded recordings, no input port | Stereo audio | Play at original speed or follow song tempo with [Warp](audio-warp.md) |
| MIDI Combiner | Up to two MIDI connections | MIDI | Join notes using Overlap |
| Arpeggiator | One MIDI connection | MIDI | Generate [clocked note patterns](arpeggiator.md) while input is held |
| Instrument | One MIDI connection | Stereo audio per connected bus | Render notes with a local SFZ patch, [Sampler layers](sampler.md) or [VST3 Instrument](vst3-instruments.md) |
| Built-in effect | Audio sends summed per input | Stereo audio | Run the [registered processor](verification/effects.md#availability-and-identity) once. A separate detector can key Compressor or Gate. |
| [Vocoder](verification/vocoder.md) | Carrier and Modulator audio | Stereo audio | Transfer the Modulator's envelopes to the Carrier |
| [VST3 Effect](vst3-effects.md) | Audio sends to one main input | Stereo audio | Process the summed input in one installed instance |
| [LFO](lfo.md) | No input cable required | Modulation | Move one or more continuous parameters with a periodic waveform |
| [Envelope Follower](envelope-follower.md) | Audio | Modulation | Drive parameter changes from the input level |
| Blender | Any number of audio connections | Stereo audio | Expose incoming gains and sum |
| Splitter in MIDI mode | One MIDI connection | MIDI per group and Remainder | [Route by pitch](midi-splitter.md) |
| Splitter in audio mode | One Program and one optional Sidechain connection | Two stereo audio outputs | Send the selected effect to A and the signed remainder to B |
| Master | Any number of audio connections | Device or WAV | Collect the stereo mix, apply Master Volume and optionally limit true peaks |

Input counts are maxima. Empty ports are legal. Every project has exactly one Master. Master has no graph output. Each output can fan out to any number of compatible inputs. Reject type mismatches, occupied single inputs, duplicate source-port/destination pairs, self-links and cycles. Identify the ports, offer a valid alternative and preserve the previous graph. Disconnected branches contribute nothing to Master.

[Modulation](modulation.md) is a third signal type. Its cables connect source outputs to individual continuous parameters. They can fan out, or sum at one parameter, with signed Depth on each cable.

**Oscillator** emits MIDI only. Notes own pitch (0–127, C4 = 60), onset, positive duration and velocity (1–127). Velocity scale multiplies velocity at onset, rounds to the nearest integer and clamps to 1–127. The readout and note attack both sample Velocity scale in musical time on flat and straight segments. A bend between distinct values uses the rounded attack frame. MIDI switches use musical time, including Oscillator Mute and Solo and Arpeggiator Hold, Retrigger and Bypass. A later switch that rounds to the same frame leaves the earlier note unchanged. The Instrument owns Attack and Release. Per-note envelope overrides are deferred.

```mermaid
flowchart LR
    A["Oscillator · Chords"] --> R["Arpeggiator"]
    R -->|MIDI 1| J["MIDI Combiner · Overlap"]
    B["Oscillator · Fill"] -->|MIDI 2| J
    J -->|MIDI| I["Instrument · Keys"]
    I -->|Stereo| M["Master"]
```

A single Oscillator can connect straight to an Instrument. To layer sources, insert a MIDI Combiner. To combine more than two, chain Combiners. Fan-out supplies identical MIDI copies. Use [Splitter](midi-splitter.md) to partition notes by pitch.

### Overlap

Use one logical note stream per port. First convert placements, rates, trims, mute and velocity to song events. For each pitch independently, merge intersecting half-open intervals transitively. Emit the earliest attack with its velocity and one release at the last end. Break equal-start ties by stable input order, then source note ID. Preserve that order on save and undo. Different pitches remain polyphonic.

| Input 1 | Input 2 | Output |
| --- | --- | --- |
| C4 [1, 3), velocity 100 | C4 [2, 4), velocity 80 | C4 [1, 4), velocity 100 |
| C4 [1, 3) | C4 [3, 4) | Off then On at 3 |
| C4 [1, 3) | E4 [2, 4) | Both original notes |
| C4 [1, 3) | Disconnected | Unchanged C4 |

Track each live contribution. Muting or removing one input ends its contribution immediately. Keep sounding while another contribution is held. Unmuting never invents an attack for an earlier start. Overlap is the only V1 mode.

The [Arpeggiator](arpeggiator.md) sweeps arrivals and releases to track the active pitch set over time.
Its independent Rate clock generates note attacks, and Gate sets their duration.
Each new attack has a stable identity derived from the Arpeggiator, step and original contribution.
Preview, downstream nodes, playback and WAV export use this schedule.

Existing Direction-based Arpeggiators retain the original one-pass behavior.
They order simultaneous starts by pitch and divide the shortest gate among those notes.
A single note passes through. Direction and Bypass are sampled at the group's onset.

## Shared audio paths

The diagram shows two branches from Night Drive. Each receives the signal. Audio arriving from multiple sources at an ordinary effect input sums before processing. The mockup draws a separate contact for each incoming cable so its source remains visible.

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
- **Sub Pulse** also feeds the same Reverb. A change to decay applies to both sources. Adjust each send on its cable. Use separate Reverb nodes for distinct decays.
- **Splitter** receives a second copy of Sub Pulse. Its initial EQ uses a 90 Hz low cut and a flat high shelf.
- **Blender** receives both outputs directly. Each input starts at 0 dB. The sum goes to Master alongside the Compressor output.

[Gate and Drum Gate](verification/gate.md) use the aligned Program and Sidechain roles shared with Compressor. An audio Splitter accepts one cable per role.

### Stereo mixing

[Live Master](workspace.md#master-meters) observes the stereo mix after Master Volume and the optional limiter, before the metronome.
The loudness and true-peak meters are passive.

Sum left and right independently at unity with floating-point headroom. Convert gain in dB to amplitude with `10^(dB/20)`.
Master starts at −3 dB in Night Drive and 0 dB in new native projects. The [Master limiter](verification/master-limiter.md) is off by default.

- Instrument and Audio Player pan precede Volume. Audio Player duplicates a mono recording into stereo before applying balance. For mono, use equal-power coefficients `cos(θ), sin(θ)` with `θ = (pan + 100) × π / 400`. For stereo balance, leave the favored side unchanged. Multiply the other side by `cos(|pan| × π / 200)`.
- Every audio connection has one send gain, initially 0 dB. Instrument and Audio Player connections can tap **Pre** after pan before Volume, or **Post** after Volume (default). Both respect the source mute and solo. Other connections use their source output. A Blender fader edits that same connection gain exactly once.
- Oscillator mute/solo filters MIDI contributions. Instruments and Audio Players share the audio solo set and gate audio before both taps. Evaluate solo independently within each class. Multiple solos form a set. Mute wins. Shared returns can finish existing tails. Stop clears all tails immediately.
- For an insert, route Instrument → Reverb → Master. For a shared return, keep the direct route and send each Instrument to a 100% wet Reverb in parallel. Change the send for one source or duplicate Reverb for independent processing.

Use [Utility](utility.md) for branch-local level changes, channel routing, and
mono compatibility checks.
Use [Pitch Shifter](pitch-shifter.md) to transpose a shared audio branch at its original duration.

## Splitter

A disconnected Splitter takes its mode from the first incoming cable.
In [MIDI mode](midi-splitter.md), each note reaches one named group or Remainder.
In audio mode it accepts one Program connection and an optional Sidechain. The selected processor runs once.
The Sidechain drives compatible detectors and stays out of the Program sum. The top output is A. The bottom output is B. Both ports keep their connections when the effect changes.

For each channel, [align the dry input](verification/effects.md#switching-and-latency) to the processor's technical latency.
Subtract the signed A samples from this aligned input before any downstream gain or processing.
The diagram uses zero latency. At a latency of L frames, substitute x[n − L] for x on the lower path.

```text
Input x ──┬──▶ Effect F ──┬────────▶ A = F(x)
          │               │
          │               ▼ (−)
          └──────────▶ Subtract ───▶ B = x − A
```

- **Recombination.** Adding A and B at unity gain recovers the aligned Program input within floating-point precision. Compare the samples before clipping or other downstream processing.
  When A is much larger than x, rounding B to float32 can erase x. The [native comparison](workspace.md#splitter-and-blender) checks the rounded sum.
- **Bypass.** A carries the aligned Program input. B carries silence. No cables move.
- **Delay.** With a single impulse and a fully wet delay without feedback, A carries the delayed impulse. B carries the original impulse and a negative delayed impulse. The latter cancels when summed with A.
- **EQ.** B contains whatever the EQ changed, including any phase or gain differences. A fixed high or low label would be misleading.
- **Multiple sources.** Use Blender upstream to combine them. An occupied Splitter input rejects another cable. To copy audio unchanged, connect one output to multiple destinations.

To build three paths, feed B from the first Splitter to the second. The three leaves are A1, A2 and B2. At unity gain their sum is A1 + (A2 + B2) = A1 + B1 = x. Further stages follow the same rule. A single node with more outputs is deferred.

The native preview runs a short test signal through the selected processor at 8 kHz.
The engine aligns the dry signal before subtraction. An intentional echo stays part of the effect.
See [latency compensation](audio-engine.md#keeping-parallel-paths-aligned) and [WAV tails](project.md#stereo-wav).

## Visual groups

The project has one graph. A visual group records a name, tint, member IDs and frame padding. Its bounds follow the members. A node can belong to one group in this study. Groups have no ports, processing or playback state.

In Night Drive, **Air & Space** groups EQ, Delay, Reverb and Compressor. The cable from Sub Pulse goes straight to Reverb. Moving or removing the group preserves every node, parameter and connection.

## Song time

**Decision** · Each Oscillator and Audio Player has one timeline row. Each placement schedules a slice of a pattern or recording.
Placements on the same row cannot overlap. Copy a placement to repeat it. The Oscillator has no repeat switch. The transport loop spans all rows.

The Oscillator emits MIDI into the connected graph. Instruments, effects, Blender, Splitter and Master follow their connections. They need no placements. A gap stops new note starts from that source. Shared paths can still receive input from other sources.

### Audio placements

An Audio Player loads [project recordings](project.md#standalone-recordings) once per asset ID.
Each placement names a loaded ID, a start and duration in bars, and an independent source offset in seconds.

```text
4/4 at 120 BPM       bar 1           bar 2           bar 3           bar 4
Audio Player         [ A from 0 s   ][ B     · rest ][ A from 0.5 s ]
Stereo output             └───────────────────┴────────────┘ → EQ → Master
```

Here A lasts at least 2.5 seconds and B lasts one second.
B plays for one second, then its row contributes silence until bar 3. Downstream effects can keep ringing.
Changing the middle placement to A leaves both neighbors and the routing intact.
Changing a recording resets that placement's offset to zero and preserves its musical window.

A left trim advances the offset by the removed time in source seconds. Dragging back restores material up to source time zero.
The right edge changes only the window. Both edges leave the original file intact.
The conversion uses the current meter and the song tempo with Warp off. With [Warp](audio-warp.md) on, it uses Source BPM instead.
Tempo edits move the musical boundaries. Warp also changes the time taken to play the same source span.
With Loop off, stop at the earlier of the exclusive placement end and the file end. Any remaining window is silent.
With [Loop](workspace.md#loop-a-recording) on, the source cycles within its selected frames until the window ends. A seek or transport loop reads the matching [source frame](audio-engine.md#audio-player-scheduling).

For example, take a two-bar recording window at 124 BPM in 4/4. These positions count bars from zero.

```text
operation             window           net left trim
place                 [0.50, 2.50)     0
trim left to 1        [1.00, 2.50)     0.50
move by 0.50          [1.50, 3.00)     0.50
trim left to 2.25     [2.25, 3.00)     1.25
move by 0.25          [2.50, 3.25)     1.25
restore left edge     [1.25, 3.25)     0
```

The [net trim](project.md#reversible-left-trims) of 1.25 bars corresponds to 2,419,354,839 ns.
Moving the clip leaves that value unchanged. The restored edge meets a neighbor ending at 1.25 exactly.

### Project MIDI patterns

| Entity | Owns |
| --- | --- |
| Project | A catalog of patterns, each with a stable project-local ID |
| MIDI pattern | Name, musical length, notes and [pattern expression](midi-expression.md) |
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

**Repeat** creates a placement with the same pattern ID. **Make independent** creates a new ID with a deep copy of the notes and length. Only the targeted placement switches to that ID. It keeps its trim, rate and routing. **New pattern** starts empty.

Changing the pattern on one placement leaves its Oscillator's routing and parameter curves intact. Keep start, rate and length on replacement when they fit. Clamp the source offset to the nearest valid offset first. Shorten only if the new pattern cannot cover the duration. Never expand a trimmed interval on replacement. Deleting the last placement leaves the pattern available in the project.

### Placement examples

This independent example uses one-bar patterns. It is separate from Night Drive and the [D4 reference phrase](delivery.md#reference-event-log). Bars start at 1 in the editor. Each interval includes its start and excludes its end.

| Oscillator | Placements in song bars | Source slice | Rate | Result |
| --- | --- | --- | --- | --- |
| Chords | [5, 6), [6, 7), [7, 8) | Whole pattern | 1× | Three starts, followed by a gap at bar 8 |
| Fill | [7.5, 8) | Second half | 1× | The source midpoint plays at bar 7.5 |
| Bassline | [5, 5.5), [6, 6.5) | Whole pattern | 2× | Two short entries with silence between them |

Chords and Fill can feed the same Instrument through a MIDI Combiner. At bar 7.5 both contribute notes. At bar 8 neither schedules a new note. Moving the Instrument changes neither interval.

A new placement starts at the beginning of a drawn range. Its duration at 1× is the shorter of the range and the pattern. Any unused time stays empty. A shorter range preserves the full source for later use.

The playhead maps to the source pattern in bars. Copies on different Oscillators follow their respective routes.
When the exact sum of an imported offset and a live cursor position cannot fit in a Time fraction, only the piano roll readout rounds it.
The project, source boundaries and scheduled notes keep their original values.

```text
source position = offset + (song position − start) × rate
```

Read only attacks within the source slice. Clip each note end to the slice boundary. A left trim through a sustained note omits its onset. A right trim releases it at the boundary. Natural releases can ring past a placement.

Trimming from the left advances the offset. Moving the right edge inward hides notes and keeps the full pattern.
Moving it outward first reveals existing material, then appends empty time to that same pattern.
The new pattern length is `max(old length, offset + duration × rate)`. All other placements keep their original slices, even on other Oscillators.

For example, extend one full two-bar placement to four bars at 1×. Both added bars are empty.
A note written in bar three plays only in uses whose slice includes its attack.

Changing rate preserves the source slice. Overlapping placements on one row are rejected. The [transport loop](workspace.md#transport) repeats a time range across all rows, including parameter curves. Changing the loop leaves patterns and placements intact.

### Parameter curves

A node or connection owns each musical parameter and at most one curve in song time. Use [stable target keys](project.md#identity-and-commands). A linked timeline slider and graph control always share a value.

```text
Chords placements ──▶ Oscillator ── MIDI ──▶ Glass Keys ── Audio ──▶ EQ
                                                ▲
Glass Keys · Volume                             │
Bar       9             11            13        │
Value   −16 dB ────── −8 dB ─────── 0 dB ──────┘
```

In Night Drive, the Volume curve rises between bars 9 and 13. Seeking to bar 11 gives −8 dB. Changing that value leaves the chord pattern, placements and cables intact.

Changing the shared Reverb's Decay affects both Glass Keys and Sub Pulse. To change only Glass Keys, bind its own control or a control upstream of the merge. A curve follows project time across every placement and gap.

#### Automation passages

A passage covers a **half-open** interval of one target in song time. Placing or trimming clips does not move automation.
The first value leaves the start boundary. The last anchor approaches the end boundary.
Every jump strictly inside the passage keeps both sides. A paste keeps the destination’s incoming value at the start and its outgoing value at the end.
The end therefore belongs to the next range, including for two consecutive duplicates.

Cutting a ramp uses its value and normalized shape at the cut. The exterior retains the original frame anchors, including when a cut falls between samples.
Pasting translates the selected shape to its new musical position. Playback rounds the new anchors at the current rate.
A continuous deletion connects the two exterior anchors with a straight segment. A stepped deletion holds the previous step.
Clearing a complete lane returns it to its original base without removing the automation row.
Moving clears the original range before replacing the destination, even when they overlap. Moved points keep their IDs. Copies receive new IDs.
An active manual override stays in place. Editing the underlying points never changes an override.

#### Touch recording

Each take addresses one stable target. A successful release adds or reveals its lane, clears its override and splices the recorded passages as one command.
The press frame belongs to the new passage. The release frame belongs to the previous curve.
A gesture inside a single audio block writes at least one frame. Later input stamped on the same frame replaces earlier input.
The untouched portions of bends and both sides of boundary jumps follow the passage rules above.

Continuous values interpolate linearly. A gap longer than 100 ms holds the last value until the next event.
Stepped values and synchronized note divisions always hold. Redundant steps and interior points on a straight line are omitted.
Before a loop the introductory section runs once. Each frame inside a loop keeps only its latest recorded value, including partial final passes.
Arming and unfinished previews are transient. Only the resulting curve and points enter the project.

### Parameter registry

Every adjustable musical control must register its ID, units, range or choices, default, display precision and interpolation. Expose all registered controls through **+ Parameter**, including the following V1 set.

| Owner | Continuous controls and defaults | Stepped controls and defaults |
| --- | --- | --- |
| Oscillator | Velocity scale 1–150% (100) | Mute and Solo off |
| Arpeggiator | Free Rate, Gate, Distance, Steps, Offset, Groove Amount, Repeats, Velocity Target and Free Decay | [Style, Sync Rate and Decay, Hold, Unit, scale, Groove, Retrigger, Velocity and Bypass](arpeggiator.md#arpeggiator). Legacy nodes retain Direction. |
| Instrument | Volume −30…+6 dB (0), Pan −100…100 (center), sampler Free Attack and Release 0–6000 ms (40 and 640) | Sampler Sync Attack 1/48 and Release 1/3 by default, Mute and Solo off |
| Sampler layer | Tune −2400…+2400 ct (0), Gain −48…+12 dB (0), Free Decay 0–6000 ms (100), Sustain 0–100% (100) | Sync Decay 3/64 by default |
| Audio Player | Volume −30…+6 dB (0), Pan −100…100 (center) | Mute and Solo off |
| Audio connection | Send −48…+12 dB (0) | Instrument or Audio Player tap Post / Pre (Post) |
| EQ | Low cut 20–500 Hz (86), High shelf −9…+9 dB (+3), Shelf freq 20–10000 Hz (5000) | Bypass off, original filters enabled |
| [Auto Filter](auto-filter.md) | Cutoff 20–18,000 Hz (1200), Resonance 0–100% (0), Drive 0–24 dB (0), Blend 0–100% (100) | Response (Low-pass), Slope (2 poles), Bypass off |
| Each additional EQ band | Frequency 20–20000 Hz (1000), Gain −9…+9 dB (0), Q 0.1–40 (0.707), Threshold −72…0 dB (−24), Range −18…+18 dB (0) | Shape (High shelf), cut slope (12 dB/oct), Bypass off |
| Reverb | Free Decay 0.001–8 s (2.4), Mix 0–100% (38) | Sync Decay 3/4 by default, Bypass off |
| [Room, Hall, Plate and Modulated Reverb](verification/reverb-spaces.md) | Free Decay 0.001–12 s, Pre-delay 0–6000 ms and Mod rate 0.1–128 Hz. Size, Reflections, Diffusion, Low decay, High decay, Modulation, Width and Mix are percentages. | Decay, Pre-delay and Mod rate start in Sync. Bypass off. |
| Delay, Tape Delay, Diffuse Delay, Rhythm Delay, Lo-Fi Delay | Free Time and Right time 1–6000 ms (324), Feedback 0–95% (42), Mix 0–100% (100), Stereo, Time move, feedback cuts, modulation | Sync Time and Right time 1/6, Sync Mod rate 1/2, Linked, Bypass off. See [Delay controls](verification/delay.md). |
| [Classic and Ensemble Chorus](verification/chorus.md) | Free Rate 0.1–128 Hz, Depth 0–100%, Width 0–150%, Mix 0–100%, wet Low cut 0–1000 Hz | Rate starts in Sync at 1/1. Bypass off. |
| [Compressor](verification/compressor.md) | Threshold −48…0 dB (−18), Ratio 1–10 (3), Attack, Release, Knee, Response, Makeup, Mix, Detector HP, Lookahead | Bypass off, Peak, lookahead Off |
| [Saturator](verification/saturator.md) | Drive 0–24 dB (6), Mix 0–100% (67), Output −36…+12 dB (0), Bass and Treble ±9 dB (0), Crossover 60–4,000 Hz (300), Low drive ±24 dB (0) | Curve (Tanh), Band (Full), Quality (Direct), Bypass off |
| [Bitcrusher](verification/bitcrusher.md) | Free Hold rate 0.1–384000 Hz (8000), Pre and Post filter 0–24000 Hz (off), Drive 0–24 dB (0), Trim −24…+12 dB (0), Mix 0–100% (100), Jitter 0–25% (0) | Bit depth Off or 1–24 bits (8), Hold off, Sync Hold rate 1/128 by default, Bypass off |
| [Frequency Shifter](verification/frequency-shifter.md) | Shift ±2,000 Hz (+50), Fine ±10 Hz (0), Stereo ±100 Hz (0), Feedback 0–85% (0), Dry/Wet 0–100% (100) | Bypass off |
| Splitter | Corresponding effect controls. EQ starts at 90 Hz and 0 dB. | Effect (EQ), Bypass off |
| Master | Volume −30…+6 dB (0) | Limiter Off / On / Bypass (Off), Drive 0…24 dB (0), Ceiling −12…0 dBTP (−1), Release 5…6000 ms in Free or Sync (1/16) |

The [effect registry](../crates/domain/src/effects.rs) lists fixed keys in `Effect::params`.
[EQ bands](../crates/domain/src/eq.rs) declare repeated keys in `EqBand::PARAMS`. See [Graphical EQ](graphical-eq.md) for band editing, solo, and dynamic gain.
`Node::targets` exposes both sets to **+ Parameter**. Each uses the same [parameter specifications](../crates/domain/src/parameter.rs).
EQ frequencies display whole hertz. Gain displays in tenths of a decibel. Curves interpolate in parameter units before display rounding.
The [renderer](audio-engine.md#eq-shelf-frequencies) applies the device or preview frequency limits to both dials and automation.

```text
EQ or Splitter
├─ Node ID          → Original filters and their bypass switches
├─ Node ID + band A → Frequency, Gain, Q, … ← curves for band A
└─ Node ID + band B → Frequency, Gain, Q, … ← independent curves for band B
```

Each [Sampler layer](project.md#sampler-data) has independent targets. Curves address the Instrument ID, layer ID and parameter.
The voice reads them at note onset. Instrument Attack and Release follow the same rule.
Each layer has its own Decay. In Sync it follows a whole-note fraction, while Free uses milliseconds. Sustain is a percentage in both modes.
Root, range and frame markers edit the mapping. The editor's layer selection and audition values are local to the current view.

Mixer controls, switches, algorithm selectors and any future exposed sound controls follow the same rule. Note content, placement settings, patch loading, graph structure, transport, project settings and display choices are separate edits. Splitter retains each effect's controls and curves while another effect is selected. Evaluate the selected processor only.

Store the original base and ordered time/value points. A new curve starts flat at the base. Hold the nearest value outside the points. Interpolate continuous values in their own units at full precision. The default shape is linear. Switch discrete values at the point itself. At 9.1.2 in 4/4 the Volume example yields −15.75 dB even when the editor displays −16 dB.

Each point owns the shape leading to the next time. Use a normalized position `u` between 0 and 1.
For a bend in [−1, 1], set `k = 0.8 × bend` and interpolate with `u × (1 + k) / (1 + k × (2 × u − 1))`.
This keeps endpoints fixed, preserves monotonicity and gives a 10% or 90% midpoint at the extremes.
A positive bend advances a transition. A negative bend delays it. On a falling segment, dragging upward therefore makes the bend negative.

A continuous curve can have two points at one time. Their order in the project is significant.
The preceding segment ends at the incoming value. At the shared time, the outgoing value takes effect and starts the next segment.
For example, a 100% → 50% ramp with a drop to 0% at bar 2 reads 75% halfway through bar 1.
At bar 2 it reads 0%. Each endpoint keeps its own ID. Stepped parameters have one point per time.

| Interaction | Effective value | Points |
| --- | --- | --- |
| Play or seek with active curve | Evaluate at song time | Unchanged |
| Turn linked control or row fader with recording off | Manual override, curve inactive until re-enabled | Preserved |
| Drag an armed control during playback | Monitor the gesture and resume automation on release | Replace only the touched interval |
| Edit points directly | Follow the edited curve if active. Keep an existing override otherwise. | Explicit edit only |
| Re-enable automation | Resume all inactive curves at current time, including hidden rows. Row menu resumes one. | Preserved |
| Hide row | Preserve active or inactive state | Preserved |
| Remove curve | Restore pre-automation base | Removed, recoverable by Undo |

### Musical durations and repetition rates

New built-in duration and repetition-rate controls start in **Sync**. Each fraction measures a whole note, independent of the meter.
At 128 BPM, **1/2** lasts two quarter notes in both 4/4 and 7/8.
**Free** holds the physical value when tempo changes. Its figures in parentheses above are the reset values in that mode.
Pitch, filter cutoff and EQ frequencies keep their Hz controls. Transport positions, buffering and hosted plugin controls retain their own contracts.

```text
                               ┌─ seconds × 1000 → milliseconds
Sync fraction × 240 ÷ BPM ─────┼─ seconds        → seconds
                               └─ 1 ÷ seconds    → cycles per second
Free value ──────────────────────────────────────→ original units
```

[Division::ALL](../crates/domain/src/timing.rs) orders the choices from 1/128 to 1/1.
A dotted eighth lasts 3/16 of a whole note. An eighth-note triplet lasts 1/12.
All choices fit the physical ranges throughout 40–240 BPM. SFZ uses its existing [minimum Release](instruments.md#first-personal-library) for Free values below 6 ms.

A Free curve can pair incoming and outgoing values at one position. A Sync curve holds one division per position.
`Curve::stepped` follows the curve’s stored mode while a manual override is active.

Register a duration or repetition rate in `Param::timing` with its processor unit and initial division.
Use `TimingUnit::Milliseconds` for pre-delay, `Seconds` for decay in seconds and `Hertz` for an LFO completing one cycle per period.
The registry describes the timing contract. Room, Hall, Plate and Modulated Reverb also expose Pre-delay and Mod rate. Each space owns its timing and automation keys.

## Instrument identity

SFZ Instruments and Audio Players each have one audio output. A [VST3 Instrument](vst3-instruments.md) has one numbered output per native audio bus.
The outgoing cable shows the signal at the chosen tap after send gain. No extra output node is required. Shared processors remain neutral. Source identity follows actual connectivity even when two sources have the same tint. Group colors are independent.
