# Canvas and input checks

Use **Shift+A** or right-click an empty spot to add a node. Move it by the title, any edge or a corner.
A single click on the frame selects the node at the current zoom. Double-click the title or press **Fit** to frame the node.
See the [workspace guide](../workspace.md#adding-and-moving-nodes) for the controls.

The verified local build is `dist/Canvas/Diva.app`. A separate build at `dist/Diva.app` was already running.
Save your project and quit the running copy before opening the verified build.
The [integrated editor checks](#integrated-editor) cover the final revision, including audio playback.

These checks use the native Rune editor. The original interaction baseline is `5f372b6`.
The first five sections show the interaction fixes through `1dfb1a6`.
The [integration checks](#integration-checks) also cover the 24-unit grid introduced in `1d22de9`.

## Text entry

| Before | After | Why |
| --- | --- | --- |
| ![New Project text against the top of the field](../screenshots/new-project-before.png) | ![New Project text and caret centered in the field](../screenshots/new-project-after.png) | The single-line editor centers the text, caret and selection. Long names scroll horizontally. |

The test opens the New Project dialog through Rune and simulates a folder selection at `/Music/Diva`.
The images use the same synthetic name and 2× scale. The table counts empty pixels above and below each painted region.

| Surface | Before, top / bottom | After, top / bottom |
| --- | ---: | ---: |
| Project name and caret | 3 / 36 | 20 / 20 |
| Selected text | 0 / 33 | 17 / 16 |
| Find node placeholder and caret | 3 / 33 | 19 / 17 |

Before `20790f2`, the caret sat 5.75–8.25 points above center across five types of field.
A long Unicode name wrapped across three lines. The regression checks cover 1× and 2× layout, selection, text and placeholders.
The 2× check also covers horizontal scrolling and click placement.
Return confirms a field. Escape dismisses it. Text edits keep their own Undo and Redo.

## Moving a node

| Before | After | Why |
| --- | --- | --- |
| A small movement on a title could zoom the editor. | A single click selects. Dragging the title or any edge moves the node. | The camera stays in place while arranging a graph. |
| Only part of the header accepted a move. | Edges and corners capture the pointer at the start of the drag. | The pointer can leave the frame without losing the node. |
| At a distance, a socket or adjacent frame could cover Fit. | Compact hit areas preserve the Fit button and port targets. | A precisely targeted click should reach its visible control. |

Pointer tests exercised 36 drag starts across 35%, 100% and 180% zoom.
Motion uses a threshold of three screen points. The resulting edit uses canvas coordinates.
A single Undo restores the previous location. Redo repeats the same move.
Escape cancels the gesture without committing an edit.
Double-clicking a bare title frames the node on release. The second press can still become a drag.
The final note in the piano roll remains resizable at the right edge.
The [implementation](../../crates/desktop/src/canvas/graph.rs) and [movement tests](../../crates/desktop/src/tests/graph/movement.rs) cover revisions `734a36c`, `f76f4d8` and `dc01264`.
The double-click check is in `16b9c6e`. A Shift-click followed by a plain click leaves zoom unchanged (`436ebf9`).

## Creating a node at the pointer

| Before | After | Why |
| --- | --- | --- |
| The full node list opened only from the toolbar. | Right-click an empty spot on the canvas or press **Shift+A**. | The menu can open where the next node belongs. |
| The first Arrow Down event could create a node. | The arrow keys move the highlight. Return creates one node. Escape dismisses the menu. | Exploring the list leaves the project and Undo history intact. |
| Resizing an open chooser could place a node behind the timeline. | The menu remembers the canvas point and checks the current visible area when placing the node. | The frame stays reachable after a resize. |

The [canvas insertion tests](../../crates/desktop/src/canvas/insert/tests.rs) include cursor placement after zoom and pan, cancellation, occupied positions and compact windows.
In `1dfb1a6`, the node is centered under the original pointer when space permits.
With the grid, the nearest available cell determines the frame origin. The camera stays in place.
One command creates the Oscillator and its initial musical content. Undo and Redo operate on the whole change.

The shortcut accepts Shift with a logical A or the physical A key. A simulated Cyrillic Ф event exercises the latter path.
Text entry, open dialogs and active drags retain control of the keyboard.
The chooser opened at the pointer in `ae0ddbd`. In `1dfb1a6`, the focus ring stays visible and focus moves to the inserted node.
Pressing Return again leaves the camera and project unchanged.

| Shift+A on the canvas | Return with Oscillator highlighted |
| --- | --- |
| ![Add node menu beside the pointer with the first choice focused](../screenshots/add-node-menu.png) | ![Oscillator and its timeline row at unchanged camera scale](../screenshots/add-node-oscillator.png) |

## Finding the frame

| Before | After | Why |
| --- | --- | --- |
| ![The top edge is hidden on hover](../screenshots/oscillator-hover-before.png) | ![The full hover outline at the same zoom](../screenshots/oscillator-hover-after.png) | The light outline shows the frame even where the header and piano keys meet it. |
| ![The keyboard covers the selected outline](../screenshots/oscillator-selected-before.png) | ![The orange selection remains visible around the editor](../screenshots/oscillator-selected-after.png) | The selected state remains recognizable when the pointer leaves the node. |

In the original image the top edge matched the header, giving 1.00∶1 contrast.
With `9f135e7`, the hover line measures 8.05∶1 against the header. The orange selection line measures 5.39∶1.
The selected state takes precedence over hover. The line follows the frame but leaves the ports accessible.
Checks include 1× and 2× Metal captures at 68.59% and 221.29% zoom.

## Notes and scale markers

With the scale guide enabled, a dot identifies a scale member and a longer mark identifies the root.
The [piano roll](../../crates/desktop/src/piano/view.rs) keeps the 32 Instrument swatches intact.
The [render checks](../../crates/desktop/src/ui/contrast.rs) distinguish the assigned note fill, sounding state, guide and label.

| Before | After | Why |
| --- | --- | --- |
| ![Purple notes blend into the scale highlight](../screenshots/oscillator-scale-before.png) | ![Two distinct notes, scale dots and a root marker](../screenshots/oscillator-scale-after.png) | Scale markers distinguish the pitches without covering note labels. |
| A Deep Violet note had 1.62∶1 contrast against the highlighted root row. | The minimum across all 32 fills is 3.09∶1 against the root and 3.43∶1 against other scale rows. | The row tint leaves room to identify the note. |
| A dark note could carry a hard-to-read pitch name. | The lowest measured pitch-label contrast across the palette is 4.64∶1. | The foreground adapts to the note fill. |
| Held A♯4 and C4 labels measured 2.71∶1 and 2.32∶1. | They measured 4.94∶1 and 7.24∶1. | The held-key highlight sits behind the text. |

The palette measurements used a settled 1× Metal render at 221.29% editor zoom. See `1e86c6e`.
At 68.59% zoom, antialiasing lowered the Deep Violet C4 label to 4.41∶1 at 1×. It measured 4.64∶1 at 2×.

## Integration checks

The full workspace at `1dfb1a6` passed 405 tests with five opt-in tests skipped.
One export worker exceeded its 30-second limit during parallel compilation. The complete rerun passed with two test threads.
Formatting, Clippy with warnings denied, signature checks and a relocated bundle render covering all 27 banks passed.

A separate signed app instance ran a scripted session with synthetic input in its own macOS window.
The first Oscillator came from a secondary click. Shift+A and Return created a second timeline row.
Undo removed each addition separately. The camera stayed at 90% during both moves.

| Gesture | Motion in screen points | Result at 2× |
| --- | --- | --- |
| Drag the title | +64 horizontal, +40 vertical | The selection moved 128 × 80 pixels. Undo restored the canvas pixel for pixel. |
| Drag the left frame | +72 horizontal, +82 vertical | The selection moved 144 × 164 pixels. Undo restored the canvas pixel for pixel. |

Headless Rune tests covered double-click framing and Escape. The window captures missed the interval between these actions.
The headless workflow used temporary folders and a simulated folder chooser at 1512 × 982 and 960 × 520 points.
At both 1× and 2×, it exercised text entry, node creation, edge dragging, note editing, five Undo and Redo steps, saving and reopening.

After `1d22de9`, the same four sessions passed with snapped placement.
A 3.2-point drag within a cell left the project unchanged. A one-cell move advanced the node by 24 canvas units.
The [test setup](../../crates/desktop/src/tests.rs) now uses the same pointer observer as the app (`4c814f4`).
The regression checks that Shift+A leaves an active Shift-click intact, including after opening another project.

## Placement in a compact window

The signed window session exposed an overlap when creating a second Oscillator.
The same case reproduced before and after the grid change.

1. Start a blank project in a 960 × 1077 window and zoom out twice to 90%.
2. Right-click at (95, 77) and choose Oscillator.
3. Move the pointer to (370, 399). Press Shift+A and Return.

At `1d22de9`, the new frame covered 22% of the first Oscillator and 37.5% of Master.
The placement search missed 15 valid positions. They combined horizontal clearance from Master with vertical clearance from the first Oscillator.

| Before | After | Why |
| --- | --- | --- |
| ![The second Oscillator obscures two existing nodes](../screenshots/add-node-compact-before.png) | ![Both Oscillators fit to the left of Master](../screenshots/add-node-compact-after.png) | The closest free position can depend on two different neighbors. |

With `94fb0b6`, the new frame sits one cell below the first Oscillator and one cell left of Master.
Both overlap measurements dropped to zero. Undo and Redo preserved the camera and the exact positions.
The 1× and 2× checks also covered the mirrored layout, corners, partial obstructions and a full viewport.
When no unobstructed space exists, the new node stays in view and can overlap existing nodes.

An independent check enumerated legal grid positions for 400 project layouts.
Of those layouts, 348 had at least one clear position. The editor found a closest legal position in all 348.

## Large nodes in a short canvas

The test starts in a 960 × 520 window. Press Zoom In 15 times, then use Shift+A and Return at (100, 100).
At 855.95%, one grid cell is taller than the 200-point canvas.

| Before | After | Why |
| --- | --- | --- |
| At `94fb0b6`, the title started below the visible canvas. | At `3e1942c`, 197.58 points of its height are visible. | When a whole cell cannot fit, the closest grid line keeps the title within reach. |

Both 1× and 2× checks exercised the grab cursor, selection, movement, Undo, Redo, double-click framing and Escape.
The review covered 28 zoom, scale and timeline combinations. Another 76 checks exercised maximum zoom at 1× and 2×.

## Integrated editor

The release build used `2a6567bdbb1aa6a63e9454309e48930ad6373bba` in a clean source archive.
The locked workspace suite passed 419 tests with no failures. Five tests use separate entry points.
The sampler lifecycle test ran the worker test in child processes. All four Rune and Metal playback trials passed separately.
Formatting, Clippy with warnings denied and the Git whitespace check passed.
The relocated macOS bundle rendered all 27 sound banks. Both the staged and delivered copies passed strict signature verification.
The executable SHA-256 was `ccf2a080908152d2ddba25b0fa18966f75554bf9754c8ae3ccdc8ae927f0a368` in both copies.

The independent editor run at `2a6567b` passed 52 checks.
They covered 22 insertion cases, 10 text and contrast cases, 14 movement cases and six additional scenarios.
The four complete project sessions passed again with alignment enabled.

The drag review covered 30 title and edge positions at 35%, 100% and 180% with **Snap to nodes** on and off.
To use only the grid, start dragging a node, then hold Control. The move remains one Undo step.
Control-clicking empty canvas opens Add on macOS. The review checked Rune’s host mapping and replayed the corresponding secondary events.

The [playback trials](desktop-performance.md#reproduction) used offscreen Metal and an idle BlackHole 2ch virtual output at 48 kHz and 512 frames.
The editing matrix exercised playback, note entry, panning and rewiring in both example songs with three analysis settings.
Across its 24 cases, all 4,883 measured callbacks met their deadlines. The device reported zero xruns.
First Light played all 32 bars in 80.020 seconds. Its 7,502 callbacks had no missed deadlines, xruns or skipped analyses.
The two-bar phrase completed 377 callbacks with zero xruns. The virtual output returned to idle with its original settings.

The slowest offscreen First Light frame took 172.192 ms. The 95th percentile was 22.083 ms.
The first note in the phrase took 225.67 ms from input to completion of the first non-silent audio callback.
The next five took 4.08–10.50 ms. These measurements exclude physical output latency.

## Local changes

| Area | Commits |
| --- | --- |
| Single-line editing and its render test | `20790f2`, `98eade2` |
| Selection, drag capture and reachable controls | `734a36c`, `f76f4d8`, `dc01264` |
| Intentional framing and Shift selection | `16b9c6e`, `436ebf9` |
| Note contrast and full-frame hover and selection | `1e86c6e`, `9f135e7` |
| Pointer and keyboard creation, focus and test setup | `ae0ddbd`, `1dfb1a6`, `4c814f4` |
| Compact placement and extreme zoom | `94fb0b6`, `3e1942c` |
| Field evidence and interaction guide | `2604f5e`, `3b707f9` |

The branch also includes the separate grid plan (`1a9e549`), grid placement (`1d22de9`) and alignment guides (`2a6567b`).
