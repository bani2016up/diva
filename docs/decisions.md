# Scope, risks and open decisions

**Product direction** · Native interaction, uninterrupted audio, a free canvas and full-song composition are central. The graph and timeline must describe the same project. VST hosting stays outside the initial scope.

**Decided** · Build the desktop application in Rust with [Rune](https://github.com/anomalyco/rune) for the UI. Target macOS only for the first version. HTML is the format for disposable interaction studies.

**Audio architecture** · Build Diva's [audio engine](audio-engine.md) around a compiled render plan. Keep editing, graph compilation and spectrum analysis outside the audio callback. Use the same renderer for playback and offline tests.

**First trial** · Evaluate CPAL over Core Audio on macOS. The [technical stack](technical-stack.md) describes the device adapter, alternatives and evidence needed to select libraries.

**Instruments** · Use a [shared node contract](instruments.md) for all implementations. Start with local SFZ banks and sfizz. Defer plugin hosting and in-app downloads.

**Arrangement** · Give every Oscillator one row. Each placement references a [project MIDI pattern](signal-model.md#project-midi-patterns). Repeat a placement to reuse notes. Duplicate the pattern for independent edits.

**Parameter curves** · Edit time-varying graph parameters on the [timeline](workspace.md#timeline). Keep downstream processing connected across placement boundaries.

**Still open** · Rune revision, remaining audio libraries, canvas rendering strategy, minimum macOS version, reference hardware, file format, build tools and distribution.

## Proposed order of investigation

The ranking below is an engineering hypothesis. No native performance measurements exist yet.

| Risk | Why it could dominate the project | Small experiment and evidence | Possible first cut |
| --- | --- | --- | --- |
| Highest · Live graph changes | A change during playback could interrupt audio or leave a hanging note | Reconnect a playing branch under load. Record missed audio deadlines, discontinuities and stuck notes. | Apply graph edits while stopped |
| Highest · Song time and multiple rates | Loops, seeks and overlapping sources can disagree at boundaries | Compare an event log against the [worked example](signal-model.md#song-time) across repeated runs and buffer sizes | One project tempo with relative rates |
| High · Native editing under load | A large graph can make dragging and note entry lag | Measure input-to-display latency and frame times during playback and continuous edits | Limit detail at distant zoom levels |
| High · Analysis on every connection | Spectrum work scales with the number of visible signals | Compare identical playback with analysis off, selected only and all visible. Record CPU, memory, frame times and audio dropouts. | Analyze the selected connection first |
| High · Shared routing | A shared effect must process its combined inputs once | Feed one Reverb from two Instruments. Remove one connection and verify the other path. Try a cycle and verify recovery. | Start with an acyclic graph |
| High · Splitter timing | A misaligned effect output changes the remainder | Test an impulse, silence, effect bypass and a two-stage split. Sum the leaves at unity and compare samples against the aligned input. | One input, two outputs and a built-in effect with zero processing latency |
| Deferred · VST hosting | Third-party processing adds compatibility, state and failure cases | Revisit with a separate proposal and a list of required plugins | Exclude from the first release |

These cuts protect a first experiment. They do not remove capabilities from the product brief.

## Decisions before implementation

| Decision | Evidence or owner input needed |
| --- | --- |
| What does native mean for Diva? | Reference Mac, device support, expected keyboard and trackpad behavior, and acceptable deployment constraints |
| What makes the first build usable? | A real song section to recreate, required Instruments and effects, and whether save, reopen, export or recording are essential |
| Which timing rules should the native build adopt? | Review per-placement rate, overlap and trimming. Define transport loop boundaries, release behavior, seek, tempo changes and parameter interpolation. |
| Who controls articulation? | Compare envelope controls on an Instrument with per-note information on an Oscillator |
| What is the Instrument output? | Decide if it needs its own node. Resolve shared paths, splitting, recombination and coloring. |
| Which graphs are valid? | Feedback, maximum practical depth, channel layouts, fan-in, fan-out and behavior during edits |
| Which information belongs on a connection? | Spectrum, level, clipping, note activity, refresh behavior and per-connection overrides |
| How should Rune render the graph? | Measure pan and pinch zoom with fixed node geometry on the target Mac. Repeat with playback and visible analyzers. |
| How will the project be distributed? | Economics, licensing, availability and whether the working name will remain |

## Performance review proposal

Choose the reference device, operating system, sample rate, buffer size, display and graph fixtures before setting numerical thresholds. Save the settings with every result.

1. Measure idle playback, continuous note editing, panning and rewiring separately.
2. Repeat each case with signal displays off and on. Record audio deadline misses, input-to-display latency, frame times, CPU and peak memory.
3. Report typical, high-percentile and worst observed times with run duration. Keep traces for audible or visible stalls.
4. Compare the same revision and workload across stack candidates. Record tradeoffs and rejected options alongside the decision.

Passing an HTML interaction test says nothing about audio deadlines. A native implementation needs reproducible measurements and a musician's listening review.
