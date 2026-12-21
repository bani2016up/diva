# Repeating a passage from a start marker

Click the ruler at the beginning of a passage. Alternate **Play** and **Pause** or tap **Space**.
Every new start returns to the chosen point. **Shift+Space** continues from the paused playhead.
The [timeline ruler](../workspace.md#start-marker) uses the same snap setting as timeline placements.
The [verified macOS app](#timeline-grid-build) is available locally at `dist/Transport/Diva.app`.

## Selected timeline grid

The test clicks seven sixteenths into bar 15 with a 4/4 meter.
With **1/4** selected, the closest grid position is beat 3. The same click applies in the folded song overview.

| Before · `015.02.04` | After · `015.03.01` |
| --- | --- |
| ![The marker falls just before beat three in Night Drive](../screenshots/marker-snap-before.png) | ![The same click lands on beat three with one quarter of a bar selected](../screenshots/marker-snap-after.png) |

These are 2× offscreen Metal captures of the same Night Drive passage. The pointer position and viewport are identical.

| Timeline snap | Nearest position in bar 15 | Counter in 4/4 |
| --- | --- | --- |
| 1 bar | Start of the bar | `015.01.01` |
| 1/2 | Halfway | `015.03.01` |
| 1/4 | Halfway | `015.03.01` |
| 1/8 | Halfway, resolving the tie forward | `015.03.01` |

The bar 15 check passed at five combinations of scale and window size across both rulers and all four snap settings.
Another 48 cases covered 4/4, 3/4 and 7/8. In 7/8 a quarter of a bar spans three and a half sixteenths.
The [ruler](../../crates/desktop/src/timeline/ruler.rs) keeps the exact musical position even when the counter has less precision.

Left and Right advance to the adjacent grid line in the requested direction.
The position counter still accepts an exact time between lines.
Changing the menu alone preserves the marker, the running playhead and the paused position.
If there is no grid line in the requested direction, the arrow leaves both positions untouched.
For example, pressing Right at `32.4.4` in a 32-bar 4/4 song keeps the exact position.

### Timeline grid build

The app built from `81471ac` passed 459 standard tests, formatting and Clippy with warnings denied.
The relocated bundle rendered all 27 banks. The installed files matched all 981 files of the signed stage.
The executable SHA-256 is `674185bb202f6fd5d797d32b3f3290edb56db084dba2f8a5fc3f869ce20db09c`.

A separate check sent pointer and playback events through Rune, the audio worker and sfizz to BlackHole 2ch.
The offsets below are fractions of a bar measured from the beginning of the song.

| Ruler | Snap | Pointer offset in bars | Actual start in bars |
| --- | --- | ---: | ---: |
| Full | 1/4 | 0.59 | 0.5 |
| Full | 1/2 | 0.70 | 0.5 |
| Folded | 1/8 | 1.547 | 1.5 |

All six starts played the intended E4, including a restart after the song ended.
Shift+Space continued from the pause point between grid lines. The next C4 sounded at the beginning of bar 2.
The run produced no new xruns and left the project revision unchanged.

All 24 real-time editing scenarios passed on this build. The engine met its deadlines on all 4,913 measured callbacks with zero xruns.
The maximum callback time was 3.495 ms against a 10.667 ms budget. One offscreen rendering step during panning took 225.908 ms.
All four additional Rune and BlackHole trials passed. First Light played 32 bars in 80.024 seconds with 7,503 callbacks and zero xruns.
The two-bar phrase completed 380 callbacks with zero xruns. Its first note edit took 261.38 ms to produce nonzero audio.
The next five note edits took 2.56–10.20 ms. These measurements cover note entry and exclude physical speaker latency.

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
The [timeline ruler](../workspace.md#start-marker) uses the selected fraction of a bar.
If the grid index exceeds the signed 64-bit range, whole bars keep the end of the song reachable.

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

## Original marker build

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
| `81471ac` | Clicks, drags and arrow keys use the selected timeline grid on both rulers. |
