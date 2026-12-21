# Independent editor review

Twenty additional Rune scenarios passed at `d18568e`. A follow-up keyboard probe and all twenty original scenarios passed after `eaac769`.
All 23 scenarios passed at `9666751` after adding two rendered-label checks.
The review used a temporary copy of the desktop source and its test helpers, separate from the author's test suite.
The [desktop regressions](desktop.md#red-and-green-evidence) retain the fixes.

## Editing and command history

The blank-project scenario built an Oscillator → Instrument → Master graph by clicking both ends of each connection.
It drew a chord, repeated the placement three times and added an Instrument Volume curve.
Undo returned to a clean one-node project. Redo restored the complete project including IDs and automation.

Selection, Make Independent, deleting a silent placement and Undo preserved the currently playing pattern and its Follow page.
Explicit Edit stopped playback and targeted the other pattern. Drawing a note there and undoing it restored both patterns.
Escape cancelled a multi-node drag. Export and Audio Settings prevented a pending pointer release from committing an old drag.
With Export open, Space, Undo and Save left playback, history and the file chooser unchanged.

A hidden Send curve retained its points after override, seek and Resume All. Per-cable Signals overrides, inheritance and Undo preserved the global setting.
Four short effect connections opened their own inspectors at Fit and group zoom.
Each of twelve Instruments feeding one Reverb opened its own Send from that processor's input at 960 × 520.

An overloaded ninth key preserved the active score, selection and Redo command. Muting the source permitted the edit, while unmuting it required repair.
A loaded ten-key overload accepted two successive repairs. Undo returned to a paused invalid score, and Redo restored explicit Play.
Switching among five output rates changed the preflight result without modifying the project or history.

## Findings and corrections

| Before | After | Why |
| --- | --- | --- |
| Undo during a header drag let pointer-up move the node again. | A revision cancels the gesture. | The late release could erase Redo. |
| A short header's Fit glyph missed the zoom action. | Its center now focuses the node. | The visible target and the clickable area differed. |
| A raised timeline left the inspector below the canvas at 960 × 520. | The inspector stays inside the canvas. | Its controls must remain reachable at minimum size. |
| Stop left clip indicators lit until the next status message. | Master and cable latches clear immediately. | Delayed feedback implied continuing clipping. |
| A leftward Splitter → Blender cable opened a new connection. | Both A and B open their own inspectors at two viewport sizes. | The earlier target sat inside the output socket. |
| macOS traffic lights obscured Project in the first packaged window. | A separate title bar keeps Project visible. | Offscreen renders omitted the native caption area. |
| Resizing or deleting the selected placement could drop keyboard focus. | Right Arrow still advanced the ruler through selection deletion, Undo, Redo and seven width changes. | Stable wrapper IDs keep focus on the intended control. |
| Hover obscured Add Oscillator, and a long audio hint was cut off. | The packaged window showed a dark label and complete Settings guidance. | Both are visible in the compact layout. |
| The roll displayed “1 uses” and “1 notes”. A one-bar timeline showed “1 bars”. | The button and menu agree across Make Independent, Undo and Redo. Singular note and bar counts also passed. | The editor now uses one rule for integer counts. |

## Visual and shortcut checks

Compared the [workspace reference](../../mockup/workspace.png) and [HTML mock](../../mockup/index.html) with the native views.
The [overview](../screenshots/night-drive.png) shows all three branches and thirteen active connections at Fit.
Its Splitter and Blender display the aligned comparison. The Master spectrum separates the high-frequency labels.
The [piano roll](../screenshots/piano.png) shows held notes, velocity stems, cursor and pages.
The [effects view](../screenshots/effects.png) fits the Air & Space group and identifies both Instruments on the shared return.
Short, steep cables retain a clickable wire when a plot would cross its label.
At 960 × 520, Fit serves as an overview. Header focus makes individual controls usable.
The [sound picker](../screenshots/sounds.png) exposes the local banks and their note ranges.

The README walkthrough passed in Rune at 1,512 × 982 and 2× scale.
It opened Audio Settings with `⌘,` then started playback with Space and clicked C4 on Chords.
The Bridge starts at bar 28. ⌘L captured its four bars, Follow visited all four pages, then ⌘Z and ⇧⌘Z restored both states.
The mounted Project menu matched all ten labels from the shared [menu definition](../../crates/desktop/src/files/menu.rs).
See the [native launch trial](engine.md#native-window-check) for the separate window and input checks.
