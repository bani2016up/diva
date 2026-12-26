# V1 decisions and evidence

**Decision** · The first release is a personal macOS DAW with MIDI and recording playback. Read the [product brief](product.md) for scope. The native application uses Rust, Rune and Diva's own render plan. The browser prototype demonstrates interactions.

## Source of truth

Each topic has one owner document. Read the corresponding section before changing a contract. Examples, screenshots, issue descriptions and the mock never override a rule here. Report any conflicting rule against its owner before implementing that part.

| Topic | Authoritative contract |
| --- | --- |
| Included and deferred outcomes | [Product scope](product.md#scope-from-the-brief) |
| Musical entities, typed ports, Overlap, placements, mix and parameter laws | [Signal model](signal-model.md) |
| Gestures, Follow, instrument colors, displays and prototype limits | [Workspace](workspace.md) |
| Stable IDs, commands, history, file layout, dependency validation and WAV options | [Project lifecycle](project.md) |
| Patch preparation, SFZ implementation and starter library | [Instruments](instruments.md) |
| Frame scheduling, transport discontinuities, rendering, state and failures | [Audio engine](audio-engine.md) |
| Platform, adapters and device evidence | [Technical stack](technical-stack.md) |
| VST3 discovery, host ownership, capabilities and failure boundary | [macOS VST3 host](vst3.md) |
| Gates, fixtures and integrated evidence | [Delivery](delivery.md) |

Use the same vocabulary everywhere. A **pattern** stores notes. A **placement** reads a slice. An **Oscillator** emits MIDI. An **Instrument** renders MIDI as audio. An **Audio Player** plays project recordings. A **MIDI Combiner** joins note streams. A **Blender** sums audio. A **group** organizes the canvas. A **connection** carries one signal. A **curve** controls one parameter.

## Proposed order of investigation

The ranking below is an engineering hypothesis. Compare it with the [native measurements and remaining limits](native-decisions.md#evidence-boundaries).

| Risk | Why it could dominate the project | Small experiment and evidence | Possible first cut |
| --- | --- | --- | --- |
| Highest · Live graph changes | A change during playback could interrupt audio or leave a hanging note | Reconnect a playing branch under load. Record missed audio deadlines, discontinuities and stuck notes. | Pause at structural commit in V1 |
| Highest · Song time and multiple rates | Loops, seeks and overlapping sources can disagree at boundaries | Compare an event log against the [worked example](signal-model.md#song-time) across repeated runs and buffer sizes | One project tempo with relative rates |
| High · Native editing under load | A large graph can make dragging and note entry lag | Measure input-to-display latency and frame times during playback and continuous edits | Limit detail at distant zoom levels |
| High · Analysis on every connection | Spectrum work scales with the number of visible signals | Compare identical playback with analysis off, selected only and all visible. Record CPU, memory, frame times and audio dropouts. | Analyze the selected connection first |
| High · Shared routing | A shared effect must process its combined inputs once | Feed one Reverb from two Instruments. Remove one connection and verify the other path. Try a cycle and verify recovery. | Start with an acyclic graph |
| High · Splitter timing | A misaligned effect output changes the remainder | Test an impulse, silence, effect bypass and a two-stage split. Sum the leaves at unity and compare samples against the aligned input. | Align the dry signal to the selected processor before subtraction |
| High · VST3 hosting | Third-party processing adds compatibility, state and failure cases | [Native scanner, processor and state checks](verification/vst3.md) | Validate each vendor installation separately from native fixtures |

These cuts protect a first experiment. They do not remove capabilities from the product brief.

## Evidence before unattended implementation

Three review gates still lack evidence. D3a then establishes the shared implementation before D4–D6 split.

- **D1** · Have the musician reproduce a real phrase and review the [workspace checks](workspace.md#review-checks). Record the reference section, chosen local patch and observations.
- **D2** · Select a Rune revision, rendering strategy, toolchain, minimum macOS target and device adapter from trials. Record the reference Mac, interface, supported configurations and measured budgets.
- **D3** · Freeze shared Rust interfaces, schema fixtures, event logs, processor presets and test commands on that toolchain. Verify the [reference event log](delivery.md#reference-event-log) arithmetic and a manifest fixture before parallel feature work. D14 verifies real project I/O.

A dependency can block one work package without blocking unrelated investigation. No HTML screenshot or synthetic tone closes a native evidence gate.

## Performance review proposal

Choose the reference device, operating system, sample rate, buffer size, display and graph fixtures before setting numerical thresholds. Save the settings with every result.

1. Measure idle playback, continuous note editing, panning and rewiring separately.
2. Repeat each case with signal displays off and on. Record audio deadline misses, input-to-display latency, frame times, CPU and peak memory.
3. Report typical, high-percentile and worst observed times with run duration. Keep traces for audible or visible stalls.
4. Compare the same revision and workload across stack candidates. Record tradeoffs and rejected options alongside the decision.

Passing an HTML interaction test says nothing about audio deadlines. A native implementation needs reproducible measurements and a musician's listening review.
