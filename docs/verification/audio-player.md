# Audio Player checks

Run these checks from the workspace root with the local dependencies available.
The [Audio Player](../signal-model.md#audio-placements) uses the same scheduling path for live playback and WAV export.

```sh
cargo test --locked --offline -p diva-domain --test audio_player
cargo test --locked --offline -p diva-engine --lib --test device_api -- audio_player
cargo test --locked --offline -p diva-storage --test audio_player
cargo test --locked --offline -p diva-domain -p diva-engine -p diva-desktop audio_loop
cargo test --locked --offline -p diva-desktop -- audio_player repeated_placements_draw_each_clip_once
```

| Check | Evidence |
| --- | --- |
| Stable IDs, stereo output, invalid routes, mixed selection and Undo | [Domain tests](../../crates/domain/tests/audio_player.rs) cover alternate takes, collisions, copy, repeat, deletion and exact restoration after successive trims, a partial grid step or a grid change. At 110 and 124 BPM, moved and copied clips recover source zero exactly against a neighboring clip. |
| Reversible trims | At 124 BPM, two successive trims and moves restore the original edge beside a neighbor. Exercise both directions of the former rounding error. Repeat 96 edits at each of 110, 123.45 and 124 BPM, including a copy and six saves per run. |
| Source precision | Round-trip placements with and without [trim metadata](../project.md#reversible-left-trims). Check manual offsets down to one nanosecond, half-nanosecond rounding, partial recovery at song zero, clock changes, malformed offsets and Undo. |
| Source loop | Play a one-bar ramp over 2½ bars at 120 BPM. Compare 511-frame live blocks with 73-frame offline requests at 44.1 and 48 kHz. Check nonzero boundaries, seam interpolation, optional fades, both trims, transport wrap, Undo and a moved project. |
| Selection loop | Set 123.45 BPM, 4/4 and Offset to 0.01 s. Restore the left edge, press ⌘L, edit the fields and drag both grips and the strip. Check Cancel, Undo, the folded timeline and ⌘D. |
| Existing loop fractions | [Ruler tests](../../crates/desktop/src/tests/timeline.rs) load the full binary-tempo fraction of 10 ms at 123.45 BPM. Verify one-based display and one-bar moves even when the last possible start cannot fit. An unrepresentable move leaves the preview and history intact. |
| Natural speed | [Engine tests](../../crates/engine/src/audio_player_tests.rs) use a 24 kHz stereo ramp with opposite channel signs. Output runs at 44.1 and 48 kHz in requests of 1, 37, 128 and 1,001 frames. |
| Offset entry | For a one-second recording, accept 0.999999999 s. Reject 0.9999999999 s without changing the placement or Undo history. Repeat with seven frames at 24 kHz to cover a fractional nanosecond boundary. |
| Waveform end | Capture the timeline waveform after trimming a one-second 44.1 kHz WAV by half a bar at 120 BPM. The last frame remains visible when included. The exact end and later offsets show no pixels. Repeat at 9 ms with a 216-frame, 24 kHz WAV. |
| Discontinuities | Compare a continuous render with seek, Pause and resume, a transport loop inside the final A and an export starting inside it. Check exact file-end silence. |
| Synced delay | Reopen a trimmed player routed through a quarter-note delay. Change 120 BPM to 60 BPM and undo. The delay doubles to 1,000 ms while the recording offset stays at 500 ms. |
| Mix and tail | Solo an Instrument, then include the player. Compare pre/post taps and mute. Check the surviving 40 ms Free delay after the source stops. Repeat in Sync mode and check the first echo at frames 24,000 and 48,000 at 48 kHz. |
| Callback work | Prepare two minutes of stereo audio, remove the source directory, then start near the end. The test checks the final markers and counts Rust heap operations during rendering and clear. |
| File changes | [Live controller test](../../crates/engine/src/live/control.rs) replaces a file at its original path. Different bytes fail even at the same length. An identical copy passes while a second recording retains its buffer. |
| Unplaced files | Place A, start playback and replace unplaced B with another WAV of the same size. Two consecutive gain edits must fail. A must continue at its original gain and position. Pause and restore B. Verify no PCM buffer for B. Test a mismatched manifest before and after a successful update. Omit B's path and verify that both a valid manifest and a mismatched one fail without replacing the active plan. |
| Missing output | With an unavailable output, call [AudioEngine::update](../../crates/engine/tests/device_api.rs) for placed and unplaced recordings. Reject missing, empty and node-keyed paths. Accept the path keyed by asset ID. [Simulate USB loss](../../crates/engine/src/device/tests.rs) and verify that a rejected update preserves the project and playhead for reconnection. |
| Failed preparation | [Mailbox tests](../../crates/desktop/src/audio/tests/preparation.rs) replace an unplaced WAV after opening, then select that recording. Check that Play, resume and audition stay blocked until preparation succeeds. Exercise Recheck and preserve playback during a failed live edit. |
| Relocation | [Storage tests](../../crates/storage/tests/audio_player.rs) use two identically named WAV files. Save As, move the folder, reopen and inspect samples in full and partial WAV exports. |
| Import with a missing recording | Open a project without A, then import B on the same node. Check Undo, redo and B’s waveform. Play must wait for A to be repaired. |
| Missing recording | Reopen a project with a missing WAV. Close Dependencies and inspect its stored Offset. Edit Window, undo, redo and save. Use Locate and check that direct offset entry returns with the edited window intact. |
| Failed export | Remove unplaced recording B while A is selected. Export must stop without publishing a WAV. Check A's waveform, both fields and click placement. Restore B, remove A and use Recheck. Only B should have a waveform until A returns. A retry must ask again before replacing an existing WAV. |
| Import progress | Hold the file worker result until the progress panel appears. Verify **Preparing recording…** for audio and **Preparing instrument…** for SFZ. |
| Waveform size | Draw 4,096 one-bar repeats on a 1,200-point timeline at 120 BPM. Use a 65,536-frame WAV at 48 kHz with 1,024 waveform bins. Count one waveform rectangle per one-point clip. Check reserved capacity too. Inspect positive and negative peaks in a shared column, including bins spanning two columns. |
| Repeated clips | [Row drawing](../../crates/desktop/src/timeline/tracks.rs) borrows each placement and resolves the selected source once per row. Draw 4,096 uses of one recording and 4,096 uses of one pattern. Selecting the last clip marks the other 4,095 uses on its row and none on the other row. The desktop test counts placement ID comparisons on its own thread. Each row allows at most 4,096 comparisons, including a selection from the other row. |
| Native interaction | [Rune tests](../../crates/desktop/src/files/tests/audio_player.rs) drive the Library, file dialogs, row, waveform, numeric prompts and history. They also render a selected FLAC window to WAV and repeat takes ending on a grid boundary or one frame later. |
| Fractional boundaries | Click and draw a range in either direction next to a fractional edge. Fit a full recording or stop at the next placement. Drag either edge past the minimum window. An unrepresentable result leaves the previous revision intact. |

The marked engine fixture uses 120 BPM in 4/4. The three windows are 250 ms each.

```text
time       0          250       370     500                720   750 ms
row        [    A     ][   B     · rest ][ A from 100 ms    · rest ]
transport                                      [600 … 700)
```

At 600 ms, the final placement reads A at 200 ms, source frame 4,800.
After a transport wrap, its first frame must match that same frame. Export tails receive silence from the player.

## Manual listening pass

1. Add **Audio Player** from Sources. Connect it through EQ to Master and import two distinct recordings.
2. Place A, B and A on one row. Drag the waveform to offset only the last placement.
3. Switch B to A, listen and undo. Drag both edges, change the tempo and listen for unchanged pitch.
4. Save the project. Copy the whole folder to another Mac without the originals. Reopen, play and export the selection.

The automated relocation check runs locally. Device listening and a physical second Mac require separate verification.
