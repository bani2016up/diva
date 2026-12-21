# Repeating a passage from a start marker

Click the ruler at the beginning of a passage. Alternate **Play** and **Pause** or tap **Space**.
Every new start returns to the chosen point. **Shift+Space** continues from the paused playhead.
The [verified macOS build](#integrated-build) is available locally at `dist/Transport/Diva.app`.

## One passage, two positions

These are native Rune and Metal captures of Night Drive at 2× scale.
The test advances the playback clock to the same point on each run.
All 14 full, folded, loop and edge captures at 1× and 2× matched on the final source revision.
The marker line measured 15.14∶1 against its dark outline at `9.3.1` on both scales.

**Pause at 12.2.1.** The white flag stays at 9.3.1. The orange line stops at the pause point.

![The two positions after Pause](../screenshots/start-marker-paused.png)

**Press Play again.** The counter returns to 9.3.1 and playback starts at the flag.

![The playhead and the marker coincide on restart](../screenshots/start-marker-restarted.png)

**Fold the timeline.** The song overview retains both positions and accepts the same gestures.

![A folded timeline showing the same pause point and start marker](../screenshots/start-marker-folded.png)

## What changed

| Before | After | Why |
| --- | --- | --- |
| Playback advanced the only stored position. | The start marker stays fixed while the playhead moves. | Each take starts on the same beat. |
| Pause left the playhead as the next start. | Play uses the start marker. Shift+Space uses the playhead. | The musician can repeat a phrase or continue listening. |
| One timeline line represented both positions. | The marker and playhead remain visible when they separate. | The musician can see where playback will restart. |

The [Live 12 transport reference](https://www.ableton.com/en/live-manual/12/arrangement-view/#transport-and-playback) informed the playback and resume shortcuts.
Diva uses the [timeline ruler and folded overview](../workspace.md#start-marker) for placement.
The tracks retain their pattern selection, insertion and editing gestures.

## Playback boundaries

The marker belongs to the editor session. Moving it leaves project data, the saved state and both history stacks intact.
New and reopened projects start at bar 1. The Night Drive demo opens at `9.3.1`.

| Action | Expected result |
| --- | --- |
| Set a position while music plays | The playhead jumps immediately. The next Play uses the new point. |
| Leave the untouched position field while playing | Playback continues. The time shown when the field opened cannot overwrite the marker. |
| Press Esc while dragging the ruler | The prior playhead and start marker return independently. |
| Pause, then use Shift+Space | The audio engine continues from its paused frame. The marker stays in place. |
| Let the song finish, then press Play | Playback returns to the marker. |
| Enable a loop that excludes the marker | Play starts at the loop start. Disabling the loop restores the chosen marker. |
| Stop or press Home | The marker and playhead return to bar 1. Stop also silences playback. |

An independent Rune session repeated the button sequence 24 times with Follow off.
In 7/8, Esc restored both positions after a drag on each ruler at 960 × 520 and 1512 × 982.
For songs whose total sixteenth count exceeds the signed 64-bit time range, the ruler falls back to representable whole bars.
This keeps the right edge reachable. Normal projects retain sixteenth-note steps.

## Checks

The [editor tests](../../crates/desktop/src/tests/playback/marker.rs) use transport controls and keys.
The [timeline tests](../../crates/desktop/src/tests/timeline/marker.rs) check placement and rendering.
The [audio bridge tests](../../crates/desktop/src/audio/tests/replay.rs) verify the commands that leave the editor.

The [engine tests](../../crates/engine/src/device/tests.rs) render a real sfizz voice through a test output device.
The original restart missed the first attack after a pause.
The new request carries a musical start position in a single audio command.
That keeps a seek and the following Play together even with one queue slot left.

At 48 kHz, the test sets the marker at frame 47,870. An E4 note starts at frame 48,000.
Each run checks the first nonzero audio frame in the next 256-frame buffer.

| Action | Expected offset | Measured offset |
| --- | ---: | ---: |
| First Play | 130 | 130 |
| Pause, process a buffer, then Play | 130 | 130 |
| Pause and Play before the next audio callback | 130 | 130 |

These are zero-based frame offsets within the music. They measure repeatability, excluding input and speaker latency.

An independent test started during a sustained C4. The earlier C4 stayed silent, following the [seek rules](../audio-engine.md#transport-boundaries).
The following E4 landed at the expected offset on all ten repetitions of each setting.

| Tempo | Meter | E4 offset in frames |
| ---: | --- | ---: |
| 120 BPM | 4/4 | 750 |
| 100 BPM | 4/4 | 900 |
| 100 BPM | 3/4 | 675 |

## Integrated build

The macOS build used the clean source archive at `c60e7c395c1e2682f3d6c2031514d2447bf65c9b`.
All 448 standard workspace tests passed. The sampler lifecycle test invoked its child process separately.
Formatting and Clippy with warnings denied passed. Both portable example projects opened successfully.
All four additional Metal and BlackHole trials passed. The relocated bundle rendered all 27 sound banks.
The delivered copy matched every staged file and passed a strict signature check.
Its executable SHA-256 is `dc5731c5d130e273ac6e5f607e458dcd40cc7402b04fa8debe56958f66931688`.

The independent editor checks included 12 cycles of scrubbing and selecting clips.
Editing an automation point under the marker preserved its Undo and Redo actions.
Replacing the project four times left the next song with its own start position.

### Six launches through the audio device

A separate test ran offscreen Rune input through the desktop audio worker and sfizz to BlackHole 2ch.
The virtual device used its existing stereo 48 kHz, 512-frame configuration.

| Action | Observed result |
| --- | --- |
| Start at `1.3.1` with Play, pause and start again with Space | Both starts played E4. |
| Pause during E4 and press Shift+Space | Playback continued from the pause point. The next C4 sounded at the beginning of bar 2. |
| Pause with Shift+Space. Repeat the two ordinary starts. | Both returned to `1.3.1` and played E4. |
| Move the marker to `2.3.1` in the folded overview. Press Play, let the song end and press Space. | Both starts played E4 at the new marker. |

The run produced no new audio overruns or underruns. The project revision and device settings stayed unchanged.

### Playback while editing

The [real-time editing trials](desktop-performance.md#reproduction) covered 24 cases across Night Drive and First Light.
All 4,876 measured callbacks met their deadlines with zero xruns. The longest callback in those 24 cases took 2.818 ms.
First Light played all 32 bars in 80.043 seconds. Its 7,506 callbacks had no missed deadlines, xruns or skipped analyses.
The longest callback during the full song took 2.996 ms.
The two-bar phrase completed 378 callbacks with zero xruns.

The longest offscreen rendering step took 305.190 ms. One frame during panning took 121.409 ms.
In the separate note-entry check, the first edit took 232.17 ms to reach a non-silent audio callback.
The next five took 4.38–13.58 ms. These timings describe editing and rendering. They exclude physical speaker latency and do not measure Play.

## Local changes

| Commit | Scope |
| --- | --- |
| `aa84b30` | One audio command starts playback from a musical position. |
| `0def924` | The transport distinguishes a fresh start from a resume, including keyboard and position-field input. |
| `6c19824` | Both timeline views display the marker and playhead and handle scrubbing. |
| `c60e7c3` | Very long arrangements stay seekable through the last representable position. |
| `85070d2` | The workspace guide and engine specification describe the new behavior. |
