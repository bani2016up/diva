# Edit chords and phrases in an Oscillator

Click the pointer beside the pattern name or press **B** in the piano roll to switch between **Draw** and **Select**.
The **Notes** menu shows the selected count across all bars and octaves.
White outlines mark selected notes. Their velocity stems turn orange.
During playback, an orange line under a note marks its sounding gate.

![The rectangle selects C4, E4 and G4 together. The later C4 remains outside the selection.](screenshots/phrase-selection.png)

## Copy a chord into the next bar

1. Open a pattern with room in the next bar. In **Select**, drag from empty space across the chord.
2. Switch octaves and Shift-click the higher notes. The count includes the notes on the previous page.
3. Press **⇧⌘D**. The copy starts exactly one bar later, including any off-grid timing. Only the copy is selected.
4. Press **↑** to transpose the copy one semitone. Press **Shift+←** to shorten every gate by one grid step.
5. Drag any selected velocity stem. The entire group gets the same change until one note reaches 1 or 127.

Each completed change takes one **⌘Z** to undo. The original chord and the unselected notes stay in place.
[Shared placements](workspace.md#project-patterns) play the edited pattern wherever their source range includes the changes.
Choose **Make independent** before editing a single placement.

Use [Humanize](humanize.md) for a repeatable variation of the selected timing and velocity.
Use [Grooves](grooves.md) to compare rhythmic templates and apply exact timing and velocity changes to a selection or the whole pattern.

## Select and edit

| Gesture with the Oscillator focused | Result |
| --- | --- |
| Click a note in Select | Select that note alone. Drag its body to move the selection in time and pitch. |
| Drag from empty space in Select | Select the visible notes the rectangle touches, including sustained notes. |
| Shift-click or Shift-drag | Toggle a note or add a rectangle. Both gestures also enter Select from Draw. |
| ⌘A | Select the entire pattern. Page, octave and grid changes keep the selection. |
| [Notes → Quantize…](quantize.md) | Preview selected starts, ends or both on a straight or triplet grid. |
| Click an empty cell in Select | Clear the selection and place the paste cursor at that column. |
| ← or → | Move by a grid step. Drag a right edge or use Shift+← or Shift+→ to resize instead. |
| ⌥ with a horizontal arrow, or ⌘ held when starting a drag | Move or resize by sixteenths of the current grid step. |
| ↑ or ↓ | Transpose one semitone. Hold Shift to transpose an octave. |
| Focus a velocity stem | ↑ and ↓ change velocity by one. ← and → move between stems. Unselected stems edit one note. |
| ⌘C, ⌘X, ⌘V | Copy or cut, then paste at the cursor. Without a cursor, paste at the start of the displayed bar. |
| ⌘D or ⌥-drag a note body | Duplicate after the latest selected end, or drag a copy to a new position. |
| Delete or Backspace | Remove all selected notes in one edit. |
| Esc | Cancel the current drag. With no drag in progress, clear the selection. |

A move shifts all starts by one common amount. Resizing changes each duration by the same amount.
Paste aligns the earliest start to the cursor and keeps the spacing, pitches and velocities.
Every note must stay within the pattern and MIDI pitches 0–127. All durations must remain positive.
Touching endpoints are valid. Overlap at the same pitch or a time that cannot be represented exactly rejects the entire edit.

Selection and the note clipboard are temporary. They stay out of project files and history.
Notes use their own clipboard inside the workspace. Text fields keep text shortcuts.
Return focus to the timeline to duplicate or delete a placement.
Changing tools clears the selection. With no notes selected, the [cell cursor and Enter](workspace.md#piano-roll) work as in Draw.

## Grid and navigation

The [Live 12 MIDI Note Editor](https://www.ableton.com/en/live-manual/12/editing-midi/) combines drawing, selection, grid control and keyboard edits.
Diva follows its **B** toggle, additive selection and familiar editing shortcuts.
Live offers ruler zoom and free movement with the grid bypassed.
Diva uses the existing **Fit** button and canvas zoom for detail. Page arrows and the octave menu move through the pattern.
The 1/8, 1/16 and 1/32 grids follow the meter. Fine movements keep exact fractions of the chosen step.

When stopped, the roll reveals an edited note if the entire selection moves offscreen.
During playback, [Follow](workspace.md#playback-focus) controls navigation. A drag remains bound to the pattern where it started.
Selecting or editing leaves the transport position and start marker alone.

## Verify during playback

Run the [editor](../crates/desktop/src/tests/piano/selection.rs), [engine](../crates/engine/src/live_tests/phrase.rs) and [save/reopen](../crates/storage/tests/export.rs) checks together.

```sh
cargo test --locked --offline -p diva-desktop -p diva-engine -p diva-storage phrase_editing -- --nocapture --test-threads=1
```

The editor test checks every key event on a 1,024-note pattern.
The engine tests exercise held notes, audition release, silence after Stop and 16 concurrent chord edits.
They compare 98,048 stereo frames with a render of the final score.
The file test checks identical floating-point WAV samples and attack positions across repeated placements after reopening.

On macOS with Metal and BlackHole 2ch, run the [virtual output trial](../crates/desktop/src/audio/trial/song/editing.rs) separately.

```sh
cargo test --locked --offline -p diva-desktop phrase_editing_virtual_output_tracks_every_chord_drag -- --ignored --nocapture --test-threads=1
```

It measures input dispatch, preview and release through an offscreen frame, and audio callback times for 16 drags.
It checks each edit, playback progress, device underruns, callback deadlines and voices after Stop.
The trial uses a virtual output. It does not measure speaker latency or physical display presentation.
