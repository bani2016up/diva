# Quantize a phrase

[Select notes](phrase-editing.md#select-and-edit) in an Oscillator. Open **Notes** beside the pattern name and choose **Quantize…**.
With notes selected, the menu button shows the selection count.
The dialog names the pattern and shows how many placements use it.
Choose **Make independent** before selecting notes if only one placement should change.

## Compare the timing

1. Choose **1/8**, **1/16** or **1/32**. Pick the matching **T** button for triplets.
2. Choose the boundaries to move. **Starts** keeps the original duration of each note.
3. Drag **Strength** or focus the slider and use the arrow keys to adjust it by one percentage point.
4. Press **Space** to play or pause. Switch between **Original** and **Preview** to compare in the song.
5. In **Preview**, choose **Apply** to commit one edit. **Cancel**, **Esc** or a click outside the dialog discards the preview.

Each adjustment starts with the original notes and switches back to **Preview**.
While paused, the roll reveals the selection if its notes move off the current bar.
**Apply** updates all placements of the pattern, including ones used by another Oscillator.
**⌘Z** undoes the entire edit. **⇧⌘Z** restores the approved result.
A zero-strength or already aligned edit leaves history unchanged.

| Move | Start | End |
| --- | --- | --- |
| Starts | Move toward the nearest grid line | Move by the same amount |
| Ends | Keep the original | Move toward the nearest grid line |
| Both | Move toward the nearest grid line | Move independently toward its nearest grid line |

## How strength works

In 4/4 at 120 BPM, a sixteenth note lasts 125 ms.
A note starting 25 ms before a grid line keeps half its early timing at 50% strength.

```text
                       0%          50%         100%
                       │            │            │
Time from the beat    100 ms       112.5 ms     125 ms
                       └────────────┴────────────┘
                          12.5 ms      12.5 ms
```

An exact tie goes to the later grid line. A chord with simultaneous starts stays together.
The grid restarts on every downbeat. In 7/8 the final eighth-note triplet spans half a step before the next downbeat.
The dialog starts with the piano roll’s current division. Changing it leaves the drawing grid and timeline snap unchanged.

Pitch, velocity, note identity and unselected notes stay intact.
Notes at the same pitch can touch, including a moved note and an unselected neighbor.
If notes overlap at the same pitch, a gate collapses or a note reaches beyond the pattern, Diva restores the whole original phrase.
The same applies when a time cannot be represented exactly or playback cannot schedule the edit.
Try a lower strength or finer grid before applying.

## Verification

```sh
cargo test --locked --offline -p diva-domain -p diva-desktop quantize
```

[Timing tests](../crates/domain/tests/quantize.rs) check exact ties, partial strength, fractional bars and invalid input.
[Editor tests](../crates/desktop/src/tests/piano/quantize.rs) exercise selections across bars, boundary modes, playback, collision handling and history.
[Audio tests](../crates/desktop/src/audio/tests.rs) check which snapshots reach the playback worker.
[File tests](../crates/desktop/src/files/tests/quantize.rs) compare stereo renders of shared and independent placements before and after reopening.
