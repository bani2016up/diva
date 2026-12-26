# VST3 Effects on macOS

Scan installed plugins in the **Library**, then choose **Audio FX → VST3**.
Add an Effect to the canvas and wire its audio input and output like a built-in effect.
The Library shows the product, vendor and version. Dual-role classes can appear under both **Instruments** and **Audio FX**.

```text
Audio source A ── Send ──┐
                        ├─▶ Effect ───────────────────┐
Audio source B ── Send ──┘   one instance               ├─▶ Master
Audio source A ── Send ─────▶ automatic latency delay ─┘
```

Connect multiple ordinary sends to the same input for a shared return.
Diva applies each cable's tap and Send, aligns its arrival and sums all inputs before calling the Effect.
A second Effect node creates another native instance with its own state and processing history.

## Main buses

Diva prepares one mono or stereo main input and one mono or stereo main output.
The host checks the declared role, sample format, native layouts and processing mode before creating the node.
An unsupported class stays out of the Effect list. The [scanner report](vst3.md#discovery-and-rendering-contract) includes the reason.
Mono input averages the two channels of Diva's mix. Mono output feeds both channels.
Auxiliary inputs have separate inactive buffers filled with silence, and auxiliary outputs stay inactive.
Sidechain routing to hosted plugins is outside this Effect version.

## Bypass and Disable

**Bypass** carries the Effect's aligned input. Right-click Bypass to automate it on the timeline.
Diva keeps calling the native processor during bypass so its internal history follows the song.
Use the separate header switch to **Disable Effect**. Diva releases the instance and the node outputs silence.
Its cables, saved layout, bypass settings and plugin state remain in the project.

Open and Save As preserve the installation-independent class requirement and each node's opaque native state.
After an installation changes, **Scan VST3** checks the saved class and layout.
If the dependency stays missing, use [VST3 dependency recovery](vst3-recovery.md) to replace that Effect or disable it and play or export the rest of the graph.
**Enable Effect** verifies and restores the instance before applying the edit.
[VST3 state and native editing](vst3.md#state-and-editor-boundary) describe the shared host boundary.

## Latency and tails

Diva compensates the delay reported by the processor.
A dry send and a delayed processed send keep the same attack time at a shared destination.
The host's dry bypass uses the same delay. Musical echoes and reverb time stay in the output.
The plugin receives tempo, meter and the transport position of the input mix.

Seek and Stop discard queued audio and reset the processor's streaming state.
Live completion and audition release drain technical latency and the reported Effect tails.
Live tail draining has a 30-second ceiling, including for plugins that report an infinite tail.
WAV export uses a separate offline instance and the selected tail duration.
Export discards the initial technical delay and drains delayed frames at the end of the range.

When a plugin reports a latency change, Diva drops the affected block and pauses.
Start playback again to restore the saved state into a fresh instance and rebuild alignment.
A failed rebuild leaves playback paused. An offline render stops if its timing changes during export.

## Verification

The [native fixture](../crates/vst3/tests/host/effects.rs) uses Echo and Pulse from Diva Tests 0.1.0.
Echo reports three technical frames and adds a four-frame musical echo.
The harness checks shared summation, parallel alignment, bypass, disable, state isolation, seek, bounded tails, selection trimming and a runtime latency notification.
It also verifies that Echo's inactive auxiliary input receives silence.
The test Mac had no plugins in either standard VST3 installation folder. Third-party Effects remain unverified.

See the [shared VST3 host](vst3.md) and [audio engine latency model](audio-engine.md#keeping-parallel-paths-aligned).
