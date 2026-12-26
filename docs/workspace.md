# Workspace and interaction design

The canvas answers **how the sound is built**. The timeline answers **when it plays and what changes**. Each node is its own editor. Zoom changes the scale of that editor while its controls, ports and connections keep their positions.

```text
 Project · Undo · Redo · Select · Pan · Find                  Signals · Zoom · Fit

 Chords   ┄┄ MIDI ┄┄▶ Glass Keys ───▶ EQ ───▶ Reverb ───╮
                                               ▲        ├──▶ Master
 Bassline ┄┄ MIDI ┄┄▶ Sub Pulse ───────────────┴────────╯

 ──────────────────────────────────────────────────────────────────────────────────
 Tap · BPM · Meter · Scale        Playback · Position · Follow          Loop range
 Timeline · + Parameter                                                     Snap
                    1               5               9               13
 Chords             [=] [=] [=] [=] [=] [=] [=]     [=] [=] [=] [=] [=] [=] [=]
 Bassline                            [=] [=] [=] [=] [=] [=] [=] [=] [=] [=] [=]
 Glass Keys · Volume                 ●───────────────●───────────────●
```

## From an empty canvas to a song

| Intent | Interaction | What should stay true |
| --- | --- | --- |
| Create or recover a song | Use Project → New project, Open project or Save | The [project folder](project.md#manual-projects) contains the song and collected assets |
| Start writing | Add an Oscillator and enter notes against a piano keyboard | An empty project starts with Master and no Oscillator rows |
| Make a sound | Connect the MIDI output to an Instrument, then route audio to Master | Both conversions and destinations are visible |
| Trace a change | Connect an effect and inspect the signals on either side | The signal type stays visible while inspecting levels |
| Arrange a section | Copy, move or trim a placement on the Oscillator's row | The layout and existing notes stay intact |
| Raise volume in a section | Add the Instrument's Volume parameter and draw a rise | The graph control follows the same curve as the timeline slider |
| Edit a detail | Pinch over a control or use **Fit** in the node header | The same controls stay attached to the node |
| Organize effects | Select a set of nodes and create a named group | Connections can cross the frame in either direction |
| Recover from a mistake | Cancel a pending connection or try a compatible port | An invalid connection never replaces a working route |

The time ruler belongs to the timeline and note editor. Musical snap in either editor is independent of the canvas grid.

## Adding and moving nodes

Right-click an empty spot on the canvas or press **Shift+A** to open the library.
Control-click works as a secondary click on macOS. The shortcut also works on the physical A key with a Cyrillic layout.
Diva remembers the target while you browse. The shortcut uses the canvas center if the pointer has no free target.
Right-clicking a node still opens its own menu.

![The node library over Night Drive with Guitar, Nylon Guitar and EQ pinned](screenshots/library.png)

Start typing immediately. Try **arp**, **eq** or **nyl**. Use **↑** and **↓** to select a result.
Click a result or press **Return** to add it. Press **Esc** or click outside to cancel.
Opening the library from the canvas always starts in **All** with **Oscillator** selected.

| Library shortcut | Section | Examples |
| --- | --- | --- |
| ⌘0 | All | Every node and bundled sound |
| ⌘1 | Sources | Oscillator, Audio Player and [LFO](lfo.md) |
| ⌘2 | MIDI FX | Arpeggiator |
| ⌘3 | Instruments | [Bundled sounds](playing-sounds.md), Empty Instrument, Sampler and scanned VST3 Instruments |
| ⌘4 | Audio FX | [Built-in effects](verification/effects.md#availability-and-identity) and scanned [VST3 Effects](vst3-effects.md) |
| ⌘5 | Routing | MIDI Combiner, Splitter, Blender, [Envelope Follower](envelope-follower.md) |

Switching sections keeps your query. Select a family to narrow the results.
If another section has a match, **Search all sections** widens the search without losing the text.
Use **Default** for catalog order and search relevance, **A–Z** for names or **Recent** for recent choices first.

Star an entry to use it directly from **Pinned**. Star a family beside its heading to open that filter in one click.
Pinned items and recent choices stay on this Mac across projects. They leave the project and its Undo history unchanged.

Choosing a [bundled sound](playing-sounds.md) creates an Instrument with its collected patch in one edit.
Choose **Empty Instrument** to select a sound later or import an SFZ file.
Click the sound on an SFZ Instrument to change its patch while keeping the node and its connections.
Choose **Sampler** to [author a new mapping](#map-recordings-in-sampler) from project recordings.
Use **Scan VST3** for [installed Instruments](vst3-instruments.md) and [Effects](vst3-effects.md). Each numbered Instrument bus has its own output socket.
Use [Open editor or Parameters](vst3-editors.md) on the node to edit an instance.
On a Mac with a missing plugin, use [Replace or Disable](vst3-recovery.md) for each affected node.

In the Select tool, drag a node by the title, an edge or a corner.
A single click on the frame selects the node at the current zoom. The controls in the title retain their own actions.
Drag a port to make a connection. Drag a note to edit it.
Press **Esc** to cancel a move. A completed move is one **⌘Z** step.

Click a node header or edge, then press **⌘Delete** to remove the node. **⌘Forward Delete** also works.
Shift-click headers to include several nodes in the same edit. Master stays in place even in a mixed selection.
The shortcut also works directly after adding a node from the library or dragging a selected frame.
With macOS Keyboard navigation enabled, use Tab to focus a frame and Enter to select it. Escape clears the selection.
A new node is selected immediately. Search moves focus to its result. Returning from a dialog never selects the old frame by itself.
The focused frame must remain visible. Holding Return cannot select it again.
Select the frame again after moving focus to another editor. Holding the key never repeats the edit.

Deletion removes [owned placements, automation and connections](project.md) together. The project keeps the patterns.
Press **⌘Z** to restore the complete edit. Plain **Delete** still removes selected timeline placements.

## Canvas grid and node alignment

The native editor snaps to dots and the halfway positions between them. You can turn alignment with other nodes on or off.
See the [implementation and checks](delivery.md#native-canvas-grid) for the snapping rules.

### Fixed grid

One cell measures **24 × 24 canvas units** at every zoom level. The grid starts at the canvas origin `(0, 0)`.
Positions advance by **12 units** on each axis, including during a drag. Coordinates can be negative.
Frame widths and heights remain positive multiples of 24.
Ports, borders and invisible hit areas do not extend the frame used for snapping.

| Action | Result |
| --- | --- |
| Place a node at the pointer | Put the frame center as close to the pointer as visibility and clearance allow. |
| Add a node automatically | Check the final grid position and size against existing nodes and groups. |
| Drag a node | Keep the original grab offset. Move in half-cell steps and commit the preview on release. |
| Move a group | Apply the same half-cell steps to all members. Resizing the group still changes only its padding. |
| Connect or disconnect an input | Keep the top-left corner fixed. Master and Blender grow or shrink in whole rows as needed. |
| Pan, zoom or use Fit | Move only the camera. Dot centers are 24 screen points apart at 100% and 48 at 200%. |

Zooming in never inserts intermediate dots. In a distant overview, hide rows and columns of dots to keep the canvas legible.
Every hidden point remains a valid position. Node sizes follow their contents. Dragging a node does not resize it.
See [opening existing projects](project.md#canvas-positions) for older layouts.

### Snap to nodes

**View → Snap to nodes** is on by default and applies across projects.
Hold **Control** during a drag to suspend alignment. Release it to resume. The fixed grid stays active throughout.
Near the midpoint between two possible positions, the editor favors one that aligns with another node.

![Delay snaps between EQ and Reverb. The red line joins their centers. Each gap is three cells, or 72 canvas units.](canvas-grid.svg)

- Align the left edge, center or right edge horizontally. Align the top, center or bottom independently on the vertical axis.
- Place a node midway between two neighbors or extend a row or column with the same gap.
- Red guides show matching points. Numbers show equal distances between facing edges in canvas units.
  The guides disappear when the match breaks, you hold Control or the drag ends.
- A moving group aligns by the combined bounds of its members. Only stationary nodes serve as targets.

**Straight MIDI connections.** An Oscillator is 13 cells tall. An SFZ Instrument spans eight cells and a Sampler spans 18.
Place the SFZ Instrument 60 units below the Oscillator or the Sampler 60 units above it, measured from their top edges.
Their centered ports share the same height, so the cable runs horizontally when the path is clear.

## Editing by zooming

| Node | Controls on the canvas |
| --- | --- |
| Oscillator | Project pattern menu, mute, solo, piano roll, bar navigation, velocity scale and a collapsible [performance lane](midi-expression.md) |
| Audio Player | Recording menu, Import, waveform, source offset, window duration, Loop, Warp, Volume, Pan, mute, solo and branch color |
| MIDI Combiner | Two MIDI inputs, Overlap and merged preview |
| Arpeggiator | [Clocked patterns, Hold, transposition, Groove and velocity](arpeggiator.md). Input and output plots and Bypass. |
| SFZ Instrument | Sound selector, waveform, Attack, Release, Pan, Volume, mute, solo and branch color |
| Sampler | Layers, key and velocity ranges, region and loop, layer sound, audition, activity and the shared Instrument envelope and mix |
| Effect | Response or waveform, parameter dials and bypass |
| Splitter | [MIDI note groups and Remainder](midi-splitter.md), or an audio effect selector, bypass, controls and previews of A and B |
| Blender | Gain for each incoming cable, the sum and a comparison with the original input for a direct pair |
| Master | Stereo levels, volume, spectrum, [Master meters](#master-meters) and incoming connections |

Each Oscillator or Audio Player header and its timeline row share **M** (Mute) and **S** (Solo).
Both switches work at overview zoom. Right-click either copy to automate the same parameter.

| Action | Result |
| --- | --- |
| Click **S** on an Oscillator, Audio Player or Instrument | Keep only this source soloed. Click its **S** again to leave Solo. |
| **⌘-click S** | Add or remove this source without changing the other solos. |
| Click **M** with or without **⌘** | Toggle only this source's mute. Solo never clears a mute. |
| Click **Unmute All** above the timeline rows | Clear all active source mutes. Keep the current solos. |

Each click is one undo step. Only switches that change receive a manual override when automated.
The [mixing rules](signal-model.md#stereo-mixing) still apply when combining MIDI and audio solos.

Manual zoom stays anchored to the pointer. At a distance, click the body of a small node to center it.
At working scale, edit any visible control directly. Double-click the title or use **Fit** to frame a node.
**Esc** restores the previous camera position.
An explicit **Fit** on a Sampler temporarily folds an open timeline if the resulting scale would fall below 90%.
This leaves the saved project and the chosen dock height unchanged.
**Esc**, **Back to graph** or reopening **Timeline** restores the previous view. An already folded timeline stays folded on return.
Clicking the divider or moving it sideways leaves Fit and the original height intact. A vertical resize exits Fit and sets a new height.

Each node has a fixed layout in canvas coordinates. At 200% zoom, every label, control, gap and chart is twice its size at 100%. The overview shows the same layout. Small ports have extra invisible space around them for easier connections.

![Glass Keys at 100% and 200% zoom. The node grows from 260 × 180 to 520 × 360 with the same waveform and fader positions.](../mockup/node-zoom.png)

At distant zoom, expose the node name on hover and focus. The native canvas must offer a name search that centers the chosen node. The mock supports centering via timeline labels, group Fit and direct node selection. Its small overview labels remain a limitation.

The mockup keeps editors mounted and batches wheel input into one camera update per animation frame. Canvas zoom leaves the toolbar, transport, timeline and menus at their current size. Use the browser's page zoom preference to change the overall UI scale. Native performance remains unmeasured.

The timeline keeps the height the musician chose. Drag its top edge or click **Timeline** to fold it into a compact overview. The transport and seeking remain available at every zoom level.

### Autosave settings

Press **⌘,** and choose **Autosave…**. Select the interval and the number of copies per project, then click **Apply**.
**Audio Settings** returns to the device controls without applying the autosave draft.
If preferences could not be read, **Apply** stays disabled. Choose and apply an output in **Audio Settings** before editing autosave preferences.
See [project snapshots](project.md#autosaves) for storage and reopening.

### After an unexpected exit

On launch, check the recovery notice for the song name, UTC save time and any fallback.
**Save As** keeps the original song intact. **Save** commits the restored edits to the project folder.
**Discard** prevents automatic reopening. To reconnect a renamed project, choose its folder with **⌘O**.
See [recovery rules](project.md#recovering-an-interrupted-session) for examples, damaged saves and multiple sessions.

## Timeline

![The transport loops Bridge on the Chords row from bar 28 to the start of bar 32](../mockup/timeline.png)

### Transport

Playback and musical settings sit on the top edge of the timeline. Folding the timeline keeps this strip and a seekable song overview. **Signals** and camera tools stay on the canvas. The toolbar exposes Project, Undo, Redo and **Re-enable automation** when needed. Mirror project commands in native macOS menus.

| Control | Behavior |
| --- | --- |
| Tap and BPM | Tap quarter notes or type 40–240 BPM. Tap averages up to eight taps. A two-second pause starts a new estimate. |
| Time signature | Changes bar duration, the position counter, piano roll beat labels and the automatic metronome rhythm. |
| Metronome | Shows the pulse during playback. The first pulse of each bar lights orange. Choose Auto, eighths or sixteenths from the adjacent menu. |
| Root and scale | Choose a root and mode to highlight matching rows in all piano rolls. The music note button toggles the guide. All pitches remain editable. |
| Playback | **Play** or **Space** starts at the start marker. Press again to pause. **Shift+Space** resumes at the paused playhead. |
| Position | Enter a bar or `bar.beat.sixteenth` to move the start marker and playhead. In 4/4, `9.3.1` lands halfway through bar 9. **Esc** cancels an edit. |
| Follow | On by default. Each Oscillator follows its own active placement during playback. Turn it off to keep editing a page as playback advances. |
| Loop | **L** toggles the range. Set Start and Length in bars. Drag the orange strip to move the range or either end to resize it. |
| Selection or Full song | **⌘L** spans the earliest selected start to the latest selected end, including gaps. With no selection it spans the song. Use the button if the browser reserves the shortcut. |

**⌘L** uses the exact placement edges, including a [restored recording](project.md#reversible-left-trims) between snap lines.
The Start and Length fields show up to six decimal places. Confirming unchanged text preserves the exact range.
Drag the strip to either song boundary without changing its duration. Dragging a grip inward stops at one snap step or the current length, whichever is shorter.
If the new range exceeds the project’s time precision, the editor keeps the previous range and reports the error on release.

Try **Bridge** at bar 28. Select its placement and click **Selection**. Start reads 28 and Length reads 4. With **Follow** enabled, the piano roll advances through pages 1–4 and returns to page 1 at the start of bar 32. The Volume curve follows the same clock.

Start is inclusive. End is Start + Length and exclusive. Enabling a loop from outside moves to Start. A seek is immediate. See [transport boundaries](audio-engine.md#transport-boundaries). At 120 BPM a 4/4 bar lasts two seconds and a 3/4 bar lasts 1.5 seconds. Changing meter preserves musical positions as bar fractions. The scale guide is project-wide and leaves shared MIDI data unchanged.

The reference is the Live 12 manual on [Tap Tempo](https://www.ableton.com/en/manual/audio-clips-tempo-and-warping/), [metronome rhythm](https://www.ableton.com/en/manual/recording-new-clips/), [scale awareness](https://www.ableton.com/en/manual/live-concepts/) and [arrangement loops](https://www.ableton.com/en/manual/arrangement-view/). Diva keeps parameter assignment in **+ Parameter**. Recording, external sync and computer MIDI keyboard controls are outside this study.

### Start marker

Choose **1 bar**, **1/2**, **1/4** or **1/8** in the timeline snap menu.
Click or drag on the numbered ruler to place the white marker at the nearest grid line.
The folded overview uses the same grid. Each division is a fraction of a bar, independent of the piano roll grid.
For example, **1/4** gives four positions per bar. In 4/4 these fall on the four beats.

With the ruler focused, Left and Right move to the previous or next grid line.
Press Esc during a drag to restore both positions. Changing the grid alone leaves playback and the marker in place.
Enter an exact position in the counter to start between grid lines.
Seeking during playback takes effect immediately. Click an empty row to place its current pattern or recording.

The white flag marks the start. The orange playhead shows the current position.
For example, set the marker at `9.3.1` and pause at `12.2.1`.

![Night Drive paused at 12.2.1 with the start marker still at 9.3.1](screenshots/start-marker-paused.png)

| Next action | Where playback starts | Start marker |
| --- | --- | --- |
| Click Play or press Space | `9.3.1` | `9.3.1` |
| Press Shift+Space | `12.2.1` | `9.3.1` |
| Click the tick at bar 13, then press Space | Bar 13 | Bar 13 |

**Stop** cuts the sound and resets both positions to bar 1. **Home** seeks to bar 1.
An active loop uses its first beat when the chosen start lies outside the loop.
Turning Loop off brings back the chosen start. The marker belongs to the current session and stays out of project history.
Pausing clears held notes and effect tails. Playback triggers [note starts at or after the chosen position](audio-engine.md#transport-boundaries). An Audio Player resumes inside its recording.

The start and resume gestures follow [Live 12 transport and playback](https://www.ableton.com/en/live-manual/12/arrangement-view/#transport-and-playback).
Diva places the marker on its existing ruler to keep pattern editing on the tracks.

### Playback focus

Keep timeline selection separate from the source visible in an Oscillator. Follow uses the [source position](signal-model.md#placement-examples) including offset and rate. Never interrupt playback for a selection.

| Situation | Piano roll | Timeline and graph |
| --- | --- | --- |
| Playing with Follow on | Switch at placement and source bar boundaries. Replace notes, velocities, page and pattern name together. | Mark the current placement separately from the selected one. Update MIDI previews on every source change. |
| Select another placement during playback | Keep showing the playing source. **Edit** pauses to open a different placement. | Repeat, Make independent, Delete and Loop still target selection. |
| Rest, gap or mute | Show Rest, No placement or Muted. During a gap keep the last editable page. Clear sounding keys and held highlights. | No false active notes. Show muted routes separately from empty ones. |
| Follow off | Keep the editable source and page. Re-enabling catches up immediately during playback. | The transport, activity and incoming data keep moving. |
| Paused or stopped | Selection opens its source. Explicit seeking reveals placements under the playhead. | Stop rewinds and clears active notes. |

Highlight sounding pitches and their note bars for the full gate. Keep simultaneous pitches visible. A muted source shows no active keys. Distinguish the MIDI gate from a downstream audio tail. V1 has no input capture state. A lit MIDI row indicates note activity. Distinguish connected, scheduled, sounding and decaying in native inspectors. Report the scheduled slice after trim, rate and velocity scaling. Count active voices separately from scheduled attacks.

### Piano roll

The roll shows one bar and octave at a time. Page through a pattern and choose any octave from C−1 through C9. Disable rows above G9. Absolute MIDI pitch never depends on the view.

Start in **Draw** for the gestures below. Press **B** or click the pointer in the Oscillator header to [select and edit chords or phrases](phrase-editing.md).

| Gesture | Result |
| --- | --- |
| Choose note grid | Snap to 1/8, 1/16 (default) or 1/32 notes. A 1/16 grid has 16 cells in 4/4, 12 in 3/4 and 14 in 7/8. Changing grids preserves existing notes. |
| Click or drag empty space | Insert velocity 100 and one grid step by default. Drag right for a longer gate. |
| Drag body or right edge | Move in time and pitch or resize duration. Minimum one grid step for a new note. Keep the end within the pattern. Reject same-pitch intersections in one pattern. |
| Click an existing note | Remove it. Escape cancels a drag. Undo restores one gesture. |
| Use keyboard focus | Arrow keys move the cell cursor. Enter toggles an onset. In the last partial cell, the note stops at the pattern end. Shift + Left or Right resizes an onset by one step. |
| Drag a velocity stem | Set the paired note to 1–127. Left and Right navigate stems. Up and Down adjust velocity. Collapse the lane without changing values. |
| Use speaker or piano keys | Audition on entry defaults on. A key previews the pitch without inserting. Native preview uses the connected Instrument paths, respects the mix and stops on release or after 380 ms. |

The preview never creates a placement or writes an automation point. Changes to a shared note refresh every referencing placement. Keep an in-progress gesture bound to its original pattern even when Follow changes pages.

### Project patterns

![The Oscillator menu shows a shared MIDI pattern, its usage count and actions for new and independent patterns](../mockup/patterns.png)

Open the pattern menu in an Oscillator header or on a selected placement. Both show the same project catalog. The menu identifies the target bar and the current pattern's use count. Selecting a placement highlights the top edge of its other uses.

| Action | Scope |
| --- | --- |
| Choose an existing name | Change the source of the targeted placement. The original stays in the catalog. |
| **Rename pattern** | Change the name everywhere. Other placements keep the same reference. |
| **New pattern** | Create an empty pattern with an automatic name such as **MIDI 1**. Choose its length in bars. |
| **Make independent** | Copy the notes, velocities and length into an independent pattern. Edit it without changing the original. |
| **Repeat** or **⌘D** | Add another placement of the same pattern after the selection. |

Select a placement and click **Edit** to center the Oscillator. Its piano roll shows one bar at a time. Use the arrows beside the bar counter to switch pages. Seeking on the ruler opens the relevant source bar for each active Oscillator.

Use the performance lane below the keys to edit [sustain, pitch bend, modulation and pressure](midi-expression.md).

### Map recordings in Sampler

**Sampler** is an [Instrument](instruments.md). It receives MIDI and sends stereo audio to effects or Master.
An Oscillator supplies the pattern and timeline placements. Sampler also accepts a MIDI Combiner or Arpeggiator output.

1. Press **Shift+A**, type **Sampler** and press **Return**. Connect its output to Master before auditioning.
2. Click **Import…** and select one or several WAV or [supported FLAC](audio-engine.md#preparing-recordings) files. Each becomes a layer. One Undo removes the batch.
3. Use **Add…** to make another layer from an existing project recording. The same file can serve several Samplers and Audio Players.
4. Choose a layer by number or from the searchable menu. New layers cover all keys and velocities, so overlaps initially play together.
5. Enter the **Root** in MIDI notes. Use **Low key**, **High key**, **Low vel** and **High vel** to enter inclusive bounds.
   You can also drag across the left strip for keys or the right strip for velocity. The white mark shows the root.
6. Set **Note** and **Velocity** beside **Audition**. Click **Audition** to send that note through the map and its normal audio connections.
   Selecting a layer suggests its root and velocity 100, clamped to its ranges. Enter other values to check splits and gaps.

![Sampler in the native Rune editor with the second layer selected, a loop and two lit layer indicators](screenshots/sampler.png)

The outlined number is the edited layer. Lit slots report real layer activity, including short hits.
A brief hit can finish before a redraw. Its layer still lights on the next update. Several hits on that layer share one indicator.
Stop, Pause and Seek clear the indicators immediately, even before the next audio status arrives.
For large maps, hover over a slot to see its number and ranges. Editor selection never filters playback.
The audition fields are independent of notes arriving through the MIDI input.
The preview lasts up to 380 ms. Use a sustained pattern note to check long envelopes and Release.

| Edit | Result |
| --- | --- |
| Drag on the waveform | Set the region. Use **Start** and **End** to enter native frame positions. End is exclusive. |
| Click **Full range** | Restore the whole recording, including when a stored region extends beyond the file. |
| Click **Loop** | Enable a forward loop across the region, or remove the current loop. |
| Shift-drag inside the waveform | Set the loop directly. **Loop in** is inclusive and **Loop out** is exclusive. |
| Enter **Fade** | Blend the final frames into the loop head. The maximum is half the loop length. Zero wraps directly. |
| Shorten the region | Keep the intersecting part of the loop. If the regions are disjoint, loop the new region. Shorten Fade as needed. |
| Drag the layer faders | Set Tune, Gain, Decay and Sustain. Instrument Attack and Release apply to every layer. |
| Click a layer’s **Decay** value | Choose a [Sync division or Free milliseconds](#sync-and-free). New layers start at **3/64**, a dotted 1/32. Lower Sustain to hear the decay. |
| Right-click a sound or mix fader | Add a curve for that target. Layer automation follows the layer ID through replacements. |
| Click **Replace…** | Choose a project recording or import another file. Keep the mapping and controls. Start with the entire new file and Loop off. |
| Click the trash icon | Delete the selected layer and its curves. Undo restores both. |

A successful mapping change prepares a new plan and pauses playback. Use **Shift+Space** to continue.
Changes to layer sound and envelope controls apply to future attacks. Press **Esc** to cancel a drag.
A failed import or replacement preserves the previous mapping. Resolve missing project files in **Dependencies**.
See the [four-layer example](sampler.md#editing-and-persistence) and [verification scenarios](verification/sampler.md).

### Place a recording

1. Open **Shift+A → Sources → Audio Player**. Connect its output to Master or an effect.
2. Fit the node and use **Import…** for each [WAV or FLAC recording](project.md#standalone-recordings). Import leaves placements unchanged.
3. Drag across an empty range on its row. Choose one of its loaded recordings. The range sets the entire window, including any silence after file end.
4. Select one placement. Click **Edit** or the row name to center its node. The waveform outlines the audible source region.

| Action | Result |
| --- | --- |
| Choose a recording in the node or timeline with one placement selected | Switch just that placement and reset its offset. **Add** reuses a recording from another node without copying its bytes. |
| Choose a recording with no placement selected on that row | Set the local choice for the next click. By default the player uses the last loaded recording. |
| Click an empty spot | Place the current recording once. Round its length up to the snap grid, stopping at the next placement. Extend the song when necessary. |
| Drag on the waveform or click **Offset** | Set the source start directly or enter seconds. The timeline start and duration stay fixed. |
| Click **Window** | Enter a positive duration in bars. See the corresponding time in seconds. |
| Drag either timeline edge | The left edge moves the source start. Dragging back to source zero restores the full available section, even across a partial snap interval. The right edge changes the window. |
| Shift-click, drag, Option-drag, **⌘D**, Delete or Esc | Use the same selection, move, copy, repeat, deletion and cancellation gestures as for patterns. A mixed selection moves or copies as one edit. |

Confirming **Offset** or **Window** without changing the displayed text preserves the exact value and leaves Undo history untouched.
A new **Offset** must start before the recording ends, both as entered and when rounded to whole nanoseconds.
A left trim can still move a placement into its silent tail.
The recording menu numbers project recordings to distinguish repeated filenames. Placements retain stable asset IDs when those numbers change.
Each verified recording shows its portion of the waveform. With Loop off, the empty remainder of a short file stays silent.
Without Loop, a placement starting at or beyond the file end has a blank timeline waveform.
If a recording is missing or damaged, select its placement to see the stored **Offset** and edit **Window** in bars.
You can import another recording into the same Audio Player. The original issue stays in **Dependencies** until repaired.
Direct offset entry requires the verified file duration. Use **Project → Dependencies → Locate** or restore the original copy and choose **Recheck**.
Repairing the file preserves the placement and its edits.

If export finds a missing file, Diva checks the current project again. Close **Dependencies** to continue arranging.
Other verified recordings keep their waveforms, placement controls and click placement.
Playback, audition and export wait until all resources are available. Retry the export after repair.
Use the [transport loop](#transport) to repeat a range. The node plays each recording at [natural speed](signal-model.md#audio-placements) when Warp is off.

### Loop a recording

Select a placement or choose a loaded recording in its Audio Player. Turn on **Loop** to fill each window using that recording on this node.
Loop starts off. **In** includes the first native frame and **Out** excludes the last boundary. The initial range spans the file.
The highlighted area shows the region. Drag inside it to set the placement's starting phase. The timeline shows the repeats and their boundaries.

Use **Exact** to preserve attacks. Click it for **Smooth**, a short fade to silence on each side of the join.
Shorten the placement to stop a repetition early. A left trim keeps the phase of the remaining sound.
Other recordings on this row and other Audio Players have independent settings. The transport loop can span all of them.

### Warp a recording

Choose a recording in its Audio Player. Enter its original tempo in **Source BPM** and its downbeat's native frame index in **First beat**.
For example, a downbeat 100 ms into a 48 kHz file is frame 4800. The orange waveform marker shows the selected frame when Warp is on.
Enable **Warp** to follow the song tempo at the original pitch. A new recording starts with Warp off. Source BPM initially shows 120 and First beat shows 0.

A click on the row places the warped phrase from the first beat to file end. With Loop enabled, a click places one cycle.
Both round up to the snap grid, subject to the space available. Existing placement starts and windows stay fixed when changing Warp or Loop.

With Warp on, **Offset** measures source seconds forward from the first beat. The waveform drag starts there when Loop is off.
With Loop on, the phase wraps within In and Out. If the region excludes the first beat, zero offset plays from In.
Other recordings and Audio Players keep their own Warp and Loop settings.
See [Warp timing and listening checks](audio-warp.md).

### Place a pattern

Adding an Oscillator creates one row. The mockup gives it an empty, named pattern and a one-bar placement at bar 1. Adding an Instrument or an effect leaves the arrangement unchanged.

| Action | Result |
| --- | --- |
| Drag across an empty range | Choose an existing pattern or create a new one. A shorter pattern leaves a gap. A longer one plays only the slice that fits. |
| Click an empty spot | Place the current pattern once, within the free interval. |
| Drag a placement | Move it along its own row. Timeline snap uses 1, 1/2, 1/4 or 1/8 of a bar independently of note snap. |
| Shift-click placements and drag | Toggle membership across rows. Move the entire selection by one snapped delta. Preserve row, gaps, trim, rate and pattern IDs. Reject the entire move on collision or a negative start. |
| Option-drag or select and press **⌘D** | Copy the placement to an empty spot or repeat it immediately after itself. Both share the pattern. |
| Drag either edge | Trim the placement. Drag back to reveal hidden notes. Extend the right edge beyond the pattern to add empty bars in the Oscillator. |
| Select a placement and change **Rate** | Play that slice at 0.5×, 1× or 2×. A slower reading needs more space. |
| Press **Delete** | Remove all selected placements in one command. Keep rows and shared patterns. |
| Click a row name | Center its node. Piano roll edits update placements that reference the displayed pattern. |

In **Night Drive**, add an Oscillator. Drag from bar 5 to bar 13 in its new row. Choose **Bridge**. It fills bars 5–8. Press **⌘D** to fill bars 9–12. Choose **Make independent** on the second placement. Change a note and compare the two placements.

Move the second placement to bar 13. Extend the first placement by two bars into the gap. The [shared pattern grows](signal-model.md#song-time) once the clip uses all available material. Other placements keep their lengths. Undo restores both lengths together.

Trim the second placement from the left. Only this placement starts later. Press **Esc** during a drag to cancel. A collision preserves the previous arrangement. Automation stays at absolute song time. Trim, source changes, Rate and Repeat operate on a single placement.

### Change a graph parameter over time

1. Click **Glass Keys** in the Volume row. Seek from bar 9 to bar 13. The Instrument slider and the timeline slider follow the same rise.
2. Click **+ Parameter → Reverb → Decay**. Alternatively, right-click the dial on the node. A curve icon identifies a linked control. Choosing it again reveals its existing row.
3. Click the curve area to add a point. Drag it horizontally for time and vertically for value. Right-click a point to remove it. **Esc** cancels a drag.
4. With recording off, move either linked control during playback. The curve becomes **Inactive**. The song keeps playing. Points stay intact.
5. Press **Re-enable automation** in the toolbar to resume every override at the current position. Use the row menu to resume one.
6. In the **…** menu choose **Hide row** to keep the curve or **Remove curve** to restore the displayed base value. Removing the last point opens these choices.

During playback, bent ramps and point transitions follow the audio frame. At rest they use the exact musical cursor.
Hold **Control** and drag the line between two points vertically to bend a rise or fall.
Drag upward to raise the middle of the line or downward to lower it. The endpoints stay fixed.
Preview the shape during playback. Resizing the window keeps the pressed segment. Escape cancels the gesture. A completed drag takes one Undo.
**Control-click** the curved line to straighten it. Near a handle, Control keeps the point fixed and targets the nearest visible line, including ramps narrower than one pixel. Plain clicks still add points. Stepped controls and vertical jumps cannot bend.

To draw a drop, set Mix to 100% at bar 1 and 50% at bar 2.
Click lower on the same grid line at bar 2 or Option-drag the existing handle down to 0%.
The ramp reaches 50% from the left. The output switches to 0% exactly at bar 2.

Dragging an earlier point onto another makes it the incoming value. A later point becomes the outgoing value.
Drag either handle to edit it, or right-click it to remove only that side.
Close values have separate handles on the left and right of the vertical line. The line marks their shared time.
Near a neighboring point, a thin guide connects a displaced handle to its exact position.
In a crowded row, open **Automation options → Jump endpoints…**. Choose the numbered jump and side to edit a precise value or remove that endpoint.
The numbers follow chronological order. Search long lists by side, bar or value.
A horizontal drag preserves the exact stored value, even when the display rounds it.
Returning a drag to its starting point restores the original sound without adding a history entry.
At the start of the song, clicking the first grid line sets the initial value directly.
Only continuous parameters support pairs. Diva rejects a third point at the same time.

Use **+ Parameter** for the [full parameter registry](signal-model.md#parameter-registry), including stepped switches, Blender inputs and Master. The inspector on each audio cable exposes **Send**, its automation shortcut and a **Pre/Post** tap for Instrument and Audio Player outputs. Arrow keys adjust focused faders. The Blender channel and its cable share one gain. Deselecting a Splitter effect marks its rows **Unused**. Their curves keep following time for the next switch.

### Record a control gesture

1. Click the curve with the recording dot beside **+ Parameter**. A red dot means the editor is armed.
2. Start playback. Drag a node dial or a fader in the corresponding automation row. Both address the same parameter.
3. Listen to the temporary value while dragging. Release to keep the gesture as editable points. The existing curve resumes at release.
4. Disarm with the same button. Use **⌘Z** to undo one gesture, including creation of a new row.

A successful take shows its row and re-enables that parameter. Other manual overrides stay in place.
A dial holds its current value on press. A single press and release without moving it creates no take.
If an override switched between Sync and Free, re-enable the original mode before recording into that row.
An armed editor only records drags during playback. Stopped edits and edits while disarmed retain the normal manual behavior.

**Esc**, a transport interruption or a project edit cancels the unfinished take. On a loop, the most recent pass wins for each touched frame.
Hold a value through the loop boundary to hear a continuous change. Release before pausing to keep the take.
For the exact timing rules, see [touch recording](signal-model.md#touch-recording).

### Reuse an automation range

Shift-drag across a lane to select a time range. Start on a point for its precise time.
The highlighted range starts at the left line and ends just before the right line.

| Action | Result |
| --- | --- |
| **⌘C** | Copy the selected automation into the editor clipboard. |
| **Shift-click** | Set the paste cursor. Use Left and Right for one grid step. |
| **⌘V** | Show the proposed curve over a dimmed original. Check the joins before replacing existing points. |
| **Return** or **Escape** | Confirm or cancel the paste. Sound and project files stay unchanged during preview. |
| **⌘D** | Duplicate the range directly after its end. The duplicate becomes the selection. |
| Drag the highlighted background or press Left or Right | Move the range by grid steps. Escape cancels a drag. |
| **Delete** | Clear the range. Leave the automation row in place. |
| **⌘Z** | Undo the last completed edit in one step. |

Use the same target and timing mode. Start inside the song or at its end.
A paste, move or duplicate extending past the last bar grows the song. Undo restores the previous length.
A copied bend keeps its shape. A vertical drop inside the selection keeps both endpoints.
See [boundary behavior](signal-model.md#automation-passages) for adjoining and overlapping ranges.

### Sync and Free

Click the value below Instrument Attack or Release, Sampler layer Decay, Delay Time or Reverb Decay.
Splitter and linked timeline rows offer the same menu. **Sync** lists whole-note fractions beside their physical durations at the current BPM.
Choose **1/2** for 937.5 ms at 128 BPM. Drag the dial or fader to move between divisions. Arrow keys move one choice at a time.
The checkmark follows the playhead while the menu stays open.
During playback, Sync and Free follow the current audio frame, including at a loop start or vertical jump.
When paused or stopped, the cursor selects the exact musical position.
Hover the control to check its current physical value. Double-click to reset in the selected mode.

New Delay nodes and the Splitter’s Delay start at **1/6**, a quarter-note triplet. At 124 BPM this is about 323 ms.
With playback stopped, a keyboard preview ends on release or after 380 ms. A later echo on a fully wet path stays silent.
Use playback to hear longer delays, including **1/6** at slow tempos.

Choose **Free · Keep current value** to hold the duration at the playhead when you click. Later tempo edits keep that physical duration.
Choose **Enter ms…** or **Enter s…** to type an exact value. The field starts with the current value when the prompt opens.
Select a fraction to return to Sync. Both the mode and the value change together in one Undo step.

Set the mode before adding a curve. Sync points hold their division until the next point. Free points interpolate in their physical units.
Free curves support vertical jumps. Option-drag a handle to add its outgoing value.
On a Sync curve, Option-drag moves the same handle. Placing a division at an occupied time replaces the existing division.
Choosing a fraction or **Free · Keep current value** on a linked control creates an override, even in its current mode.
For example, choose Free when a 300–600 ms ramp reaches 450 ms to hold that value. The ramp’s points remain intact.
Editing points keeps the original curve mode.
**Re-enable automation** restores that mode and resumes the curve at the playhead.

### Effect controls

The compact editor shows up to two dials at once. A menu beside the response plot opens the other controls.
Choose **Edit EQ** for the [graphical editor](graphical-eq.md). Double-click to add a bell, pick a measured peak or draw several bands.
Hold **Solo** to hear a band's frequency region. Releasing it restores the monitor mix.
In EQ, **Main** shows Low cut and High shelf. **Page 2** adjusts the frequency of that shelf.
**Add high shelf band** creates a flat band and selects its Frequency and Gain.
The same menu appears in Splitter when EQ is selected.

Select **Band 1** or **Band 2** to edit that band. **Move band earlier** and **Move band later** update the displayed order.
**Delete band and its curves** removes the selected band in one undoable edit.
These [band edits](audio-engine.md#changes-during-playback) take effect at the next block boundary during playback.
Existing bands keep their filter history. Undo restores a removed band and its automation.
Switching control pages leaves the song running and stays outside Undo.

Right-click Gain or choose **+ Parameter → EQ → Band 1 · Gain**.
Moving a band updates its row label while keeping its curve. Hover a dial or menu item for its range, default, step and interpolation.
A manual edit overrides the curve until **Re-enable automation**.
During playback, band Gain moves to the edited level or back to its curve over 5 ms.
Adding a curve at the current value keeps the manual transition on time.
Edit the first point or add another point to start following the curve immediately.
During a return from an override, editing the curve updates the destination for the remaining transition.
If you resume playback with **Shift+Space** during an audition, Gain follows the moving curve when the transition ends.
If you re-enable automation before the next audio block, the pending Gain override leaves its curve uninterrupted.
The same applies when you re-enable all automation or use Undo and Redo to restore the curve between blocks.
The curve's scheduled points retain their original timing.

## Routing examples

### Input order

Incoming cables run from top to bottom in the order of their source outputs on the canvas.
Dragging a source past another updates the input ports and the channel rows in Master and Blender together.
Outputs at the same height keep their original connection order. Splitter A and B have separate heights.

Sorting only changes the display. Each cable keeps its gain, automation and destination input.
A single cable on MIDI Combiner stays on the chosen input. With both inputs connected, the ports follow the source order.

### Air & Space

This two-source excerpt omits Studio Kit. The dashed frame groups four independent nodes. The green connection crosses its boundary directly from Sub Pulse to Reverb. The same Instrument also feeds Splitter.

```mermaid
flowchart LR
    I[Glass Keys] --> E
    subgraph G["Air & Space"]
        E[EQ] --> D[Delay] --> C[Compressor]
        E --> R[Reverb] --> C
    end
    B[Sub Pulse] --> R
    B --> S[Splitter]
    S -->|A · Effect| X[Blender]
    S -->|B · Remainder| X
    X --> M
    C --> M[Master]
```

Drag the title to move all members. Drag the lower-right corner to adjust the frame. The fit icon centers the group on the same canvas. Its menu controls the name, tint and **Ungroup** action. Shift-click node headers and press **⌘G** to create a group.

### Splitter and Blender

![Effect output A and remainder B feed two independent Blender inputs](../mockup/splitter.png)

Click Splitter on the Sub Pulse path. When both outputs run directly to a nearby Blender, the camera frames both nodes together. Each remains independently editable.

Choose EQ, Reverb, Delay, Compressor or Saturator in the effect selector. The native project saves each choice’s values, bands and curves. The mock keeps dial values for the session. A shows the effect output. B shows the input minus A. The waveforms share a scale. Delay and Reverb use a longer time window to show their tails.

Blender compares its sum with the Splitter input sample by sample when both outputs feed it directly.
The native sum plot uses the same 32-bit samples and Send gains as the renderer.
Hover over the comparison label to see both maximum absolute errors.

| Native preview | Meaning |
| --- | --- |
| **Matches input** | The plotted sum differs from the input by less than 10⁻⁶. The double-precision reference differs by less than 10⁻¹⁰. |
| **Modified sum** | The Send gains change the reference sum. |
| **Precision loss** | The branches fail to recover the input at unity, or the reference matches while the 32-bit samples fail. |

Large EQ boosts can erase quiet samples when the branches cancel. Reduce the boost to improve reconstruction.
The preview measures its synthetic note. Results for other material can differ.

If a trace exceeds the display range, the native editor hides that comparison and shows **Preview unavailable**.
Reduce the gain or bypass the effect to restore the preview.

The preview uses a synthetic mono note sampled at 8 kHz. The usual 1.5-second window grows to show at least 0.5 seconds after the first Delay echo. These settings apply only to the Splitter comparison plot. The native plot limits shelf frequencies to 2 kHz. [Playback and export](audio-engine.md#eq-shelf-frequencies) use the output sample rate. See the [signal model](signal-model.md#splitter) for the calculation.

## Desktop mockup

Open [index.html](../mockup/index.html) locally. This iteration targets desktop use with a mouse and keyboard. It opens on **Night Drive**, a 32-bar arrangement with three Instrument branches. **Blank canvas** starts with only Master. Use **Shift+B** to switch between the two in-memory examples.

| Try this | Look for |
| --- | --- |
| Press Space, click the ruler, then mute Chords | The playhead moves. The muted MIDI branch dims. Other audible paths keep playing. |
| Drag an Instrument and press Escape before releasing | The node returns to its original location. The timeline stays intact. |
| Drag the Chords placement at bar 27 into the empty gap | The entrance changes without moving its Oscillator. Overlapping placements snap back in this study. |
| Zoom into Chords, toggle cells and drag the velocity stems | Placements of MIDI 1 share the changes. Bridge stays independent. The velocity lane can collapse to make room for the grid. |
| Click the dashed Chords connection and insert an Arpeggiator | Compare the input and output side by side. Browse Styles, change Rate, then bypass the processor. |
| Change the Glass Keys color | Chords, Glass Keys, EQ, Delay and their cables follow it. The group tint stays independent. |
| Disconnect Sub Pulse from Reverb and reconnect it | Reverb returns to neutral when shared. The two incoming cables retain their Instrument colors. |
| Frame Air & Space and turn a dial | Drag vertically, hold Shift for fine adjustment or double-click to reset. Both effect paths stay visible. |
| Move, rename and ungroup Air & Space | All four nodes keep their settings and routes, including the cable from Sub Pulse. |
| Change the Splitter effect with both Blender inputs at 0 dB | Both output traces respond. Blender still shows **Matches input**. |
| Lower A in Blender, then return it to 0 dB | The sum changes and recovers. Both cables stay connected. |
| Bypass the effect in Splitter | A carries the entire input. B shows a flat line and a silent peak. |
| Add a second Splitter and connect B to its input | The new stage splits the remainder. The original A remains independent. |
| Drag the timeline edge, zoom into Chords and press Escape | The height of the timeline stays fixed during zoom and return. |
| Zoom from 100% to 200% over the Attack fader in Glass Keys | The fader stays under the pointer. The waveform, labels and faders double in both dimensions and keep their arrangement. |
| Change Signals globally and override one audio connection | The chosen connection keeps its own display when the default changes again. |
| Connect an Oscillator directly to Master | The message identifies the missing Instrument. The original graph remains intact. |

Pinch or use **⌘ + scroll** to zoom. Use **V** to select, **H** to pan, **F** to fit the graph and **Escape** to cancel or return. A selected connection has a floating inspector on the canvas.

### Project menu and mock limits

Use **Project → New project** to select a parent folder in a browser with directory access. The mock creates a named subfolder and writes `project.diva.json`. Save updates a folder created during this session. **Save in new folder** creates another copy. Existing nonempty folders are protected.

**Open project** reads a file. Without a linked folder, Save downloads a self-contained `.diva.json`. This also covers browsers without directory access. A download request cannot prove that the browser wrote the file. The toolbar dot marks edits. Save before reloading. The mock asks before discarding dirty work during New or Open.

**Project → Dependencies** lists external requirements. Browser demo voices need no samples. Every external requirement in this format is unresolved. A missing resource blocks playback, audition and WAV export. The native [manifest and repair workflow](project.md#manual-projects) also collect real SFZ trees.

**Project → Export WAV** opens range, end, tail, rate, format and normalization controls. Selection sets the time span of the entire mix. The mock renders the [stereo WAV](project.md#stereo-wav) using demo voices and approximate effects.

| Study limit | Interpretation |
| --- | --- |
| 32-bar song, 1–32 bar patterns, 512 loaded nodes and 8 MB project file | Browser limits. No native song length cap follows from this example. |
| 100 undo steps using snapshots | Native commands own stable IDs and inverses. The browser uses array indices and endpoint keys. It supports disconnecting cables but omits node deletion. |
| Browser demo tones, 256-frame control updates and short audio buffers | The browser can restart preview on edits, cut held notes and keep the transport moving during rewiring. Audition uses a direct tone. No sfizz, device negotiation or listening evidence. |
| Visual pulse, illustrative meters and spectra | Native measurements use the rules below. The mock draws synthetic signals. |
| Mock v1 file, 16 million export frames | Separate from the native schema. The study has no real plugin loader, asset repair or audio import. |

The reference screenshots use Night Drive in Chromium at 1512 × 982 CSS pixels, Retina scale 2 and browser zoom 100%. The overview uses Fit. The timeline crop selects and loops Bridge. The pattern menu opens on Chords at 9.3.1. The color example shows Studio Kit. The comparison uses Glass Keys at 100% and 200% canvas zoom.

## Signals on connections

Use a visual vocabulary that survives color changes. Direction arrows indicate signal flow. A dashed connection with square ports carries MIDI. A solid connection with round ports carries audio.

| Signal | Default | On inspection |
| --- | --- | --- |
| MIDI | Note activity or short pulses | Pitch, timing and velocity |
| Audio | **Spectrum + peak** at Fit and editing zoom | Frequency and magnitude axes, stereo peak hold and a separate clip indicator |

A spectrum can show which frequencies dominate while a peak readout shows the overall level. Keep the two scales explicit. A tall spectral peak alone cannot identify clipping. For native meters, sample after send gain on a cable and after the Master limiter at the output. Show the greater absolute channel peak in dBFS on cables and separate L/R at Master. Silence reads −∞. Hold peaks for one second. Flag samples above 0 dBFS. Reset the clip latch on click or Stop. Display frequency in Hz on a logarithmic axis and magnitude in dBFS. Refresh up to 30 Hz. Distinguish unavailable analysis from silence.

Set a default for all audio connections. Allow an individual connection to inherit the default or override it. Where the wire is too short for a legible plot, keep its inspector reachable. Switching the display changes observation only. Compare an effect's input and output to locate a change.

## Master meters

Choose **Signals → Master meters** or click the spectrum on Master.
Opening the panel keeps your node selection and the last WAV result visible. On a short canvas the result moves beside the meters.
The panel stays above the canvas while you work. Click the close button or press Escape to hide it.
Creating a connection temporarily hides the panel. The connection inspector takes precedence on a short canvas.

| Readout | What to listen for |
| --- | --- |
| Momentary, short-term, integrated | Loudness in LUFS over 400 ms, three seconds and the gated measurement so far. A dash means there is no complete window or no qualifying block. |
| True peak | Highest reconstructed level in each channel, in dBTP. It can exceed the largest stored sample. |
| Sample peak | Highest actual sample in each channel, in dBFS. The small meters on Master still use a one-second hold. |
| Balance | Relative left and right RMS levels. A centered signal reads Center. |
| Correlation | +1 means the channels move together. Negative readings flag possible cancellation in mono. One silent channel gives no reading. |
| Stereo image | A vertical trace indicates mono. A horizontal trace indicates opposite polarity. Display gain follows the signal. |

**Reset** clears only this measurement. Switching displays leaves playback, levels, project state and history intact.
The panel measures playback after Master Volume and the limiter. The click is excluded. Stopped keyboard previews never enter the measurement.
Audition during playback can feed the same reverb or delay. **Preview** holds the reading through that tail until a clean transport boundary.
Restart or seek to measure again. A loop restart also clears preview state.

- Start from the marker or seek to start a new measurement. Pause and resume preserve the accumulated reading.
- If playback fails and the audio device receives a silent block, the incomplete run clears.
- Stop holds the result for inspection. The next play starts fresh. Reset also starts fresh during playback.
- Repeated loop passes count each time you hear them. For a selection, loop that time span or measure a single exported pass.
- The [WAV result](project.md#stereo-wav) covers the encoded file. Its range, tail and gain can differ from Live Master.

### Master limiter

In **Live Master**, select **Limiter**. **On** applies Drive, the true-peak Ceiling and the stereo-linked gain envelope.
**Bypass** plays the dry signal with the same delay for A/B. **Off** is the default.
Adding or removing the prepared limiter changes technical latency and pauses playback.

Use the Release reading to switch between musical divisions and milliseconds. Right-click a control to link automation.
The graph shows the largest applied gain reduction in each 50 ms window of the last three seconds.
The true-peak readout shows the highest output peak since the current measurement began.
Select **Meters** to return to the loudness and stereo readouts. See the [signal path and verification](verification/master-limiter.md).

## Color and density

![Studio Kit with Vivid Orange selected in the eight-hue, four-tone matrix](../mockup/instrument-color.png)

- Start with one theme. Use true black for the canvas, grayscale for structure and text, and one contrasting UI accent for actions and transport.
- Assign a vivid hue, then cycle through the tone matrix. The header swatch opens a fixed palette. Arrow keys preview, Enter applies and Escape cancels. Carry that identity through its pattern previews, connections, processing and timeline placements.
- Keep project colors independent of theme tokens. A theme change must preserve the musician's assignments.
- Use shape, labels and port position alongside color. Keep shared processing and Master legible when several colors converge.
- Prioritize readable controls and immediate response. Review dense and sparse projects at actual working size before committing to a native layout.

Count Instruments and Audio Players together in creation order. Use the zero-based ordinal modulo 32. Read each row left to right, then advance to the next tone. After Deep Red, return to Vivid Violet. Manual assignments can repeat. The same palette is available for groups. Preserve swatches and fills. Lift foreground brightness on dark backgrounds for readability.

| Tone | Violet | Green | Orange | Blue | Pink | Yellow | Cyan | Red |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Vivid | #AF52FF | #18F58A | #FF7700 | #1A9FFF | #FF389E | #FFDA00 | #00E4FF | #FF5144 |
| Bright | #C781FF | #65FDAA | #FF9947 | #65BBFF | #FF76B6 | #FFE65E | #61EBFF | #FF7B71 |
| Soft | #D8AAFF | #A2F6CC | #FFBF8B | #9DD4FF | #FFA4D2 | #FFF096 | #9FF3FF | #FFAAA2 |
| Deep | #9853D4 | #12BB74 | #E46100 | #3184DB | #E53E8D | #DCB024 | #18BACA | #E34B40 |

## Review checks

1. Trace one sounding note to Master without selecting a track. Identify MIDI and audio by shape.
2. Select Bridge during another placement. Verify the playing roll stays live and **Edit** opens the chosen source.
3. Recolor two Instruments identically. Check that shared effects stay neutral and name both sources.
4. Override a hidden automated send during playback. Restore it globally and verify that no point changed.
5. Move a group of placements, undo once, reopen a saved project and export a bounded WAV.
6. Record legibility at Fit and editing zoom, perceived latency, listening observations and any failed gesture.
