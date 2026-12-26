# VST3 Instruments on macOS

Play an existing MIDI pattern through one installed Instrument. Route each of its audio outputs to a different chain.
Only the plugin decides which notes sound on each bus.

```text
Oscillator ── MIDI ──▶ Instrument ── Kick ──────▶ Compressor ──┐
                      one instance ├ Snare ─────▶ Reverb ──────┼─▶ Blender ─▶ Master
                                   └ Overheads ─▶ EQ ──────────┘
```

## Set up a kit

1. Open the Library and choose **Scan VST3**. Scanning runs native code from the [installed folders](vst3.md#ownership-and-failures).
   The scan belongs to this app session. Opening a document cannot add a folder or start a scan.
2. Choose **Instruments → VST3**. Search by name, vendor or category. The list shows the version and output count.
   The Library offers live-capable Instruments with unique class IDs. Pins and recent choices use that ID.
3. Connect the Oscillator to the Instrument's MIDI input. Use a MIDI Combiner to add another pattern.
   Piano roll audition follows the same connections.
4. Drag each numbered output to its own effect. Connect the effects to Blender, then Blender to Master.
   An unplugged bus adds nothing to Master. A direct cable to Master adds a separate feed.
5. Inspect a cable to change its Send and Pre/Post tap or check the signal.
   Pan, Volume, Mute and Solo act on the whole Instrument. Each Blender fader edits its incoming cable's Send.

An empty or SFZ Instrument can also select a VST3 sound. The existing MIDI cable stays connected.
A single output inherits the old audio routes. Disconnect them first when choosing a multi-output plugin.
Remove SFZ Attack and Release curves before switching. These controls belong to the sampler.
An Instrument holding project recordings cannot switch directly. Adding or binding the plugin takes one Undo step.

## Save, reopen and disable

See [VST3 dependency recovery](vst3-recovery.md) for per-instance Disable, Enable and Replace.

Each node saves its own class requirement and [initial component and controller state](vst3.md#state-and-editor-boundary).
Its `vstInstrument.outputs` array stores a project ID, native index, name, channel count and speaker mask per output.
The cable references that ID through `Port::VstBus`. The plugin bundle and scan paths stay on the Mac.

After restarting Diva, use **Scan VST3** in the dependency dialog or Library.
During the same app session, both Open and crash recovery reuse the current scan.
The host checks the class, vendor, version, saved state and ordered layout before activation.
A missing class, duplicate installation, changed layout or rejected state keeps the project editable and the original cables intact.
Resolve the dependency or close the dialog and use **Disable Instrument** on the node.
The power button preserves the saved state and every route. A disabled node needs no installation, contributes no latency and emits silence on every bus.
**Enable Instrument** checks the installation and restores the saved state before applying the edit.
An unsuccessful rescan of a working Instrument leaves the previous catalog and playback plan in place.

## Rendering

The [renderer](../crates/engine/src/render/hosted.rs) prepares separate live and offline instances.
It sends one ordered event list per processing block, up to 128 frames, and reads all outputs from that call.
Mono outputs use equal-power pan. Stereo outputs use balance. The cable meter follows the selected tap and Send.
The MIDI display reports held gates. A plugin's internal voice count is unknown.

At each merge, shorter paths wait for the longest technical delay.
The [clock history](../crates/engine/src/render/history.rs) keeps queued samples aligned with automation, the monitoring click and loop boundaries.
After a tempo edit, a branch carrying one Instrument follows that Instrument's original attack positions.
A mix of distinct sources uses the shared transport clock.
Play and audition drain the technical delay on release or completion. Stop and seek discard queued audio.
WAV export trims the initial delay and drains the end, preserving the selected range and requested tail.
Live-only classes can play but cannot export. A failed export leaves the live binding intact.

The host accepts up to 128 mono or stereo output buses and 1,048,576 frames of reported Instrument latency.
A plan allows 128 MiB for route alignment, attack positions and clock history. Excessive latency fails preparation.
A processing error or nonfinite output silences the failed block and pauses playback.
Native processors run in the app process, so a plugin crash can still terminate Diva.

## Verification

The [native harness](../crates/vst3/tests/host/instruments.rs) builds temporary bundles from [Diva Tests](../crates/vst3-fixture/src/processor.rs) version 0.1.0.
Run `cargo test --locked --offline -p diva-vst3 --test host` on macOS with the locked dependencies cached.
The reference mix uses a 48 kHz clock at 120 BPM. Frame ranges below exclude the end.

| Drums bus | MIDI pitch | Velocity | Active frames | Expected level per stereo channel before effects |
| --- | ---: | ---: | --- | ---: |
| 1 · Kick | 60 | 127 | 1–128 | 0.5 |
| 2 · Snare | 61 | 64 | 1–140 | 32/127 |
| 3 · Overheads | 62 | 32 | 93–101 | 16/127 |

The second Oscillator extends the Snare gate through the MIDI Combiner.
With effects bypassed, each isolated route matches its row and Blender matches their sum sample for sample.
With Compressor, Reverb and EQ enabled, the sum of the isolated WAVs matches Blender within 0.000001 over 4,096 frames.
The Snare reverb continues after its MIDI release.
The harness compares live and offline reads of 1, 17, 64, 127, 128 and 160 frames and counts native setup and process calls.
It also checks Save As, reopen, Undo, disabled outputs, independent cable meters and a 44.1 kHz WAV.

A timing variant gives the stereo Pulse Instrument three frames of latency and makes the Drums Overheads bus mono.
Tests cover a two-frame loop, playback near the song end, audition release, tempo edits and selections shorter than the plugin delay.
A failure variant checks for stuck notes after a nonfinite sample or partial event delivery.

A separate headless Rune trial scanned a temporary installation, searched for Drums and loaded it from the Library.
It found three labeled sockets at distinct positions and verified Undo, Redo, Disable and Enable on the same node.

These are native fixture results on Apple Silicon. Neither standard VST3 installation folder existed on the test Mac.
EZdrummer 3 was unavailable. Its version, output names and routing remain unverified.
[Native editor windows and parameter automation](vst3-editors.md) use the saved node and parameter IDs. Changing bus layouts during playback remains unsupported.
