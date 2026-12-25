# Sampler verification

The [native editor](../workspace.md#map-recordings-in-sampler) and [mapping rules](../sampler.md) use the same project recordings as Audio Player.
Sampler receives notes from the MIDI graph. An Audio Player uses its own placement windows.

## Boundary fixture

Use four recordings with distinguishable attacks. Set Attack and Release to zero in Free mode to check exact note boundaries.
Set Velocity scale to 100%. Map the layers as in the [four-way split](../sampler.md#editing-and-persistence).

| MIDI note | Velocity 63 | Velocity 64 |
| --- | --- | --- |
| 59 | Lower soft | Lower hard |
| 60 | Upper soft | Upper hard |

Audition each cell. Check the lit layer and leave a different layer selected.
Extend the first layer through 60. Note 60 at velocity 63 now starts two voices.
Move the lower hard layer’s high key to 58. Note 59 at velocity 64 should now be silent.

## Automated coverage

| Suite | Checks |
| --- | --- |
| [Project commands](../../crates/domain/tests/sampler.rs) | Stable IDs, exclusive bindings, range validation, Undo, Redo, independent layers, Sync and Free decay, overrides and old project files. |
| [Renderer](../../crates/engine/src/multisample_tests.rs) | Chords, retriggers, pitch, MIDI Splitter routing, fractional rates, loop seams, release, voice stealing, shared PCM, Pre and Post sends. |
| [Live callback](../../crates/engine/src/multisample_tests.rs) | Audition through the Oscillator and Sampler, meter continuity in gaps, short hits across polls, transport resets, short-loop preflight and callback heap checks. |
| [Storage](../../crates/storage/tests/sampler.rs) | Move the saved folder, remove a shared recording, verify both affected nodes, reject the wrong repair, Locate and export at both rates. |
| [Native file and mapping controls](../../crates/desktop/src/files/tests/sampler.rs) | Batch import, failed replacement, missing files, exact numeric bounds, cancelled gestures, shared recording reuse, and layer automation. |
| [Editor and status](../../crates/desktop/src/audio/tests.rs) | Select and audition independently. Check immediate range pixels after changing the selected layer and retain unread hits across UI polls. |
| [Compact windows](../../crates/desktop/src/tests/graph/sampler.rs) | Fit at 960 × 520 and 1512 × 982, Esc, Back, divider clicks, horizontal drags, resizing and an already folded timeline. |

```sh
cargo test --locked --offline -p diva-domain --test sampler
cargo test --locked --offline -p diva-engine --lib -- multisample_ sampler_tests loop_tests
cargo test --locked --offline -p diva-storage --test sampler
cargo test --locked --offline -p diva-desktop -- sampler_ reopening_the_timeline library::tests
```

The callback tests run without an output device. The native tests run in Rune’s headless runtime.
To check a physical device, route Sampler through an effect to Master. Compare a sustained pattern note with a 380 ms audition.
Verify that changing a layer affects the next attack and leaves the other Instrument’s settings intact.

## Short transport loops

A Sampler starts all matches before a later note can steal a voice. The score therefore charges each matching start when a short transport loop repeats.
The estimate adds 1,000 ns for rendering and resetting a Sampler per wrap, 300 ns for each attack, and 125 ns for each matching layer.
It checks the busiest phase of a 128-frame window at the current output rate. An overloaded loop leaves the active plan intact.
Offline export ignores the transport loop and uses its selected song range.

The release-mode fixture runs an eight-note chord in each cycle at 48 kHz. A 128-frame window has a nominal deadline of 2,667 µs.
Before preflight was enabled, the 64-layer one-frame case measured a median of 7,423 µs with a shifting voice array.
Replacing the oldest held voice at the front of a deque reduced that median to 1,282 µs. One of the 31 measured blocks still exceeded the deadline.
The 64-layer 16-frame cycle measured 97 µs at the median. These are elapsed times on the development Mac without an output device.
The budget allows for variation in the callback and system load. It does not certify playback deadlines on every device.

```sh
cargo test --locked --offline --release -p diva-engine --lib measure_sampler_short_loop -- --ignored --nocapture
```
