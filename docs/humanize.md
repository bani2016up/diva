# Humanize selected notes

Keep a kick and snare tight while changing the feel of the hats.

1. Open the pattern in the Oscillator. Switch to **Select** and drag a rectangle across the hats.
2. Choose **Notes → Humanize…**. Press **Space** to play. Alternate between **Original** and **Preview**.
3. Adjust **Timing** and **Velocity** independently. Choose **New variation** for a different take.
4. Choose **Apply** to commit the preview as one edit. **Cancel** or **Escape** restores the original.

Each preview starts from the original selection. Changing one slider keeps the other setting's result.
Playback, loop repeats and comparisons reuse the current take. The preview leaves the document clean.
Applying the edit changes every placement of the shared pattern. Use **Make independent** before editing one placement.

## Timing and dynamics

| Control | Behavior |
| --- | --- |
| Timing | Starts at 25%. At 100%, a note can move up to a 1/32 note early or late. At 120 BPM that is 62.5 ms. |
| Velocity | Starts at 25%. At 100%, each strike can change by up to 32 velocity units. Values remain within 1–127. |
| Together | Selected notes that start together move by one common amount. Each strike has its own velocity. |
| Separate | Simultaneous notes may move independently, allowing a loose chord attack. |

Each note keeps its pitch and duration. A shift stops at the pattern boundary or the next occupied gate on the same pitch.
Two selected neighbors each get half the empty gap between them. Touching gates cannot cross.
An unselected note stays fixed. With **Together**, the tightest bound applies to the whole selected chord.
Both sliders at zero leave the pattern unchanged.

The saved project contains ordinary notes. No random generator runs in playback or export.
[Editor tests](../crates/desktop/src/tests/piano/humanize.rs) check selection, chords, comparison, boundary handling and history.
[File tests](../crates/desktop/src/files/tests/humanize.rs) compare floating-point WAVs across preview, Undo, Redo and reopen.
