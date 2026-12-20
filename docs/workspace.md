# Workspace and interaction design

The canvas answers **how the sound is built**. The timeline answers **when it plays and what changes**. Each node is its own editor. Zoom changes the scale of that editor while its controls, ports and connections keep their positions.

```text
 + Add node · Select · Pan                                      Signals · Zoom · Fit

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

| Intent | Proposed interaction | What should stay true |
| --- | --- | --- |
| Start writing | Add an Oscillator and enter notes against a piano keyboard | An empty project imposes no track rows or beat grid on the canvas |
| Make a sound | Connect the MIDI output to an Instrument, then route audio to Master | Both conversions and destinations are visible |
| Trace a change | Connect an effect and inspect the signals on either side | The signal type stays visible while inspecting levels |
| Arrange a section | Copy, move or trim a placement on the Oscillator's row | The canvas layout and source pattern stay intact |
| Raise volume in a section | Add the Instrument's Volume parameter and draw a rise | The graph control follows the same curve as the timeline slider |
| Edit a detail | Pinch over a control or click a node header to center the editor | The same controls stay attached to the node |
| Organize effects | Select a set of nodes and create a named group | Connections can cross the frame in either direction |
| Recover from a mistake | Cancel a pending connection or try a compatible port | An invalid connection never replaces a working route |

The time ruler belongs to the timeline and note editor. Quarter-note, eighth-note and finer subdivisions are useful editing choices. Free positioning on the canvas should remain independent of musical snap.

## Editing by zooming

| Node | Controls on the canvas |
| --- | --- |
| Oscillator | Project pattern menu, piano roll, bar navigation, velocity scale and a collapsible velocity lane |
| Arpeggiator | Input and output patterns, direction and bypass |
| Instrument | Waveform, envelope controls, volume and branch color |
| Effect | Response or waveform, parameter dials and bypass |
| Splitter | One effect selector, bypass, two dials and previews of A and B |
| Blender | Gain for each incoming cable, the sum and a comparison with the original input for a direct pair |
| Master | Stereo levels, volume, spectrum and incoming connections |

Manual zoom stays anchored to the pointer. At a distance, clicking a small node centers it to avoid accidental edits. At working scale, edit any visible control directly. Click a node header to frame it. **Esc** restores the previous camera position.

Each node has a fixed layout in canvas coordinates. At 200% zoom, every label, control, gap and chart is twice its size at 100%. The overview shows the same layout. Small ports have extra invisible space around them for easier connections.

![Glass Keys at 100% and 200% zoom. The node grows from 260 × 180 to 520 × 360 with the same waveform and fader positions.](../mockup/node-zoom.png)

The mockup keeps editors mounted and batches wheel input into one camera update per animation frame. Canvas zoom leaves the toolbar, transport, timeline and menus at their current size. Use the browser's page zoom preference to change the overall UI scale. Native performance remains unmeasured.

The timeline keeps the height the musician chose. Drag its top edge or click **Timeline** to fold it into a compact overview. The transport and seeking remain available at every zoom level.

## Timeline

![The transport loops Bridge on the Chords row from bar 28 to the start of bar 32](../mockup/timeline.png)

### Transport

Playback and musical settings sit on the top edge of the timeline. Folding the timeline keeps this strip and a seekable song overview. **Signals** and camera tools stay on the canvas. Project commands belong in the native macOS menus.

| Control | Behavior in the desktop study |
| --- | --- |
| Tap and BPM | Tap quarter notes or type 40–240 BPM. Tap averages up to eight taps. A two-second pause starts a new estimate. |
| Time signature | Changes bar duration, the position counter, piano roll beat labels and the automatic metronome rhythm. |
| Metronome | Shows the pulse during playback. The first pulse of each bar lights orange. Choose Auto, eighths or sixteenths from the adjacent menu. |
| Root and scale | Choose a root and mode to highlight matching rows in all piano rolls. The music note button toggles the guide. All pitches remain editable. |
| Playback | **Space** plays or pauses. Stop rewinds. **Home** seeks to the beginning. |
| Position | Enter a bar or `bar.beat.sixteenth`. In 4/4, `9.3.1` lands halfway through bar 9. **Esc** cancels an edit. |
| Follow | During playback, each Oscillator shows the active placement's pattern and source bar. Turn it off to keep editing a page as playback advances. |
| Loop | **L** toggles the range. Set Start and Length in bars. Drag the orange strip to move the range or either end to resize it. |
| Selection or Full song | **⌘L** sets the loop from the selected placement. With no selection it spans all 32 bars. Use the button if the browser reserves the shortcut. |

Try **Bridge** at bar 28. Select its placement and click **Selection**. Start reads 28 and Length reads 4. With **Follow** enabled, the piano roll advances through pages 1–4 and returns to page 1 at the start of bar 32. The Volume curve follows the same clock.

The study keeps 16 equal pattern steps per bar in every meter. At 120 BPM a 4/4 bar lasts two seconds and a 3/4 bar lasts 1.5 seconds. Changing meter preserves each step's fraction of a bar. The scale guide is project-wide and leaves shared MIDI data unchanged.

The reference is the Live 12 manual on [Tap Tempo](https://www.ableton.com/en/manual/audio-clips-tempo-and-warping/), [metronome rhythm](https://www.ableton.com/en/manual/recording-new-clips/), [scale awareness](https://www.ableton.com/en/manual/live-concepts/) and [arrangement loops](https://www.ableton.com/en/manual/arrangement-view/). Diva keeps parameter assignment in **+ Parameter**. Recording, external sync and computer MIDI keyboard controls are outside this study.

### Project patterns

![The Oscillator menu shows a shared MIDI pattern, its usage count and actions for new and independent patterns](../mockup/patterns.png)

Open the pattern menu in an Oscillator header or on a selected placement. Both show the same project catalog. The menu identifies the target bar and the current pattern's use count. Selecting a placement highlights the top edge of its other uses.

| Action | Scope |
| --- | --- |
| Choose an existing name | Change the source of the targeted placement. The original stays in the catalog. |
| **Rename pattern** | Change the name everywhere. Other placements keep the same reference. |
| **New pattern** | Create an empty pattern with an automatic name such as **MIDI 1**. Choose its length in bars. |
| **Duplicate pattern** | Copy the notes, velocities and length into an independent pattern. Edit it without changing the original. |
| **Repeat** or **⌘D** | Add another placement of the same pattern after the selection. |

Select a placement and click **Edit** to center the Oscillator. Its piano roll shows one bar at a time. Use the arrows beside the bar counter to switch pages. Seeking on the ruler opens the relevant source bar for each active Oscillator.

### Place a pattern

Adding an Oscillator creates one row. The mockup gives it an empty, named pattern and a one-bar placement at bar 1. Adding an Instrument or an effect leaves the arrangement unchanged.

| Action | Result |
| --- | --- |
| Drag across an empty range | Choose an existing pattern or create a new one. A shorter pattern leaves a gap. A longer one plays only the slice that fits. |
| Click an empty spot | Place the current pattern once, within the free interval. |
| Drag a placement | Move it along its own row. The snap menu sets the interval. |
| Option-drag or select and press **⌘D** | Copy the placement to an empty spot or repeat it immediately after itself. Both share the pattern. |
| Drag either edge | Trim the start or end. Drag back to restore material within the pattern. |
| Select a placement and change **Rate** | Play that slice at 0.5×, 1× or 2×. A slower reading needs more space. |
| Press **Delete** | Remove the selected placement. The row, Oscillator and shared pattern remain. |
| Click a row name | Center its node. Piano roll edits update placements that reference the displayed pattern. |

In **Night Drive**, add an Oscillator. Drag from bar 5 to bar 13 in its new row. Choose **Bridge**. It fills bars 5–8. Press **⌘D** to fill bars 9–12. Choose **Duplicate pattern** on the second placement. Change a note and compare the two placements.

Trim the second placement from the left. Only this placement starts later. Press **Esc** during a drag to cancel. A collision preserves the previous arrangement.

### Change a graph parameter over time

1. Click **Glass Keys** in the Volume row. Seek from bar 9 to bar 13. The Instrument slider and the timeline slider follow the same rise.
2. Click **+ Parameter → Reverb → Decay**. Alternatively, right-click the dial on the node. A linked control has a colored dot. Choosing it again reveals its existing row.
3. Click the curve area to add a point. Drag it horizontally for time and vertically for value. Right-click a point to remove it. **Esc** cancels a drag.
4. Adjust either linked control to set a point at the playhead. The study pauses playback and rounds this edit to the nearest sixteenth note.
5. Click **×** on the row to remove the curve and restore the original value. The node stays connected.

The study exposes Oscillator velocity scale, Instrument volume and envelope, effect dials, Splitter processor dials and Master volume. Velocity scale leaves individual note velocities intact. Blender's per-connection gains stay manual.

Read the [song time examples](signal-model.md#song-time) for the placement boundaries and parameter behavior. A shared effect has one curve per parameter across all its inputs.

## Routing examples

### Air & Space

The dashed frame groups four independent nodes. The mint connection crosses its boundary directly from Sub Pulse to Reverb. The same Instrument also feeds Splitter.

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

Choose EQ, Reverb, Delay, Compressor or Saturator in the effect selector. Each choice keeps its dial values for this session. A shows the effect output. B shows the input minus A. The waveforms share a scale. Delay and Reverb use a longer time window to show their tails.

Blender compares its sum with the Splitter input sample by sample when both outputs feed it directly. **Matches input** means the largest absolute difference is below 10⁻¹⁰ in the preview. **Modified sum** means it exceeds or meets that threshold.

The preview uses a 1.5-second synthetic mono note sampled at 8 kHz. These settings apply only to this silent study. See the [signal model](signal-model.md#splitter) for the calculation.

## Desktop mockup

Open [index.html](../mockup/index.html) locally. This iteration targets desktop use with a mouse and keyboard. It opens on **Night Drive**, a 32-bar arrangement with three Instrument branches. **Blank canvas** starts with only Master. Use **Shift+B** to switch between the two in-memory examples.

| Try this | Look for |
| --- | --- |
| Press Space, click the ruler, then mute Chords | The playhead moves. A muted branch dims during visual playback. |
| Drag an Instrument and press Escape before releasing | The node returns to its original location. The timeline stays intact. |
| Drag the Chords placement at bar 27 into the empty gap | The entrance changes without moving its Oscillator. Overlapping placements snap back in this study. |
| Zoom into Chords, toggle cells and drag the velocity stems | Placements of MIDI 1 share the changes. Bridge stays independent. The velocity lane can collapse to make room for the grid. |
| Click the dashed Chords connection and insert an Arpeggiator | Compare the input and output side by side. Switch direction, then bypass the processor. |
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

**Limits** · The study has a 32-bar song, patterns of 1–32 bars, one visible octave per pattern and one level of visual grouping. Edits live in memory. There is no audio engine, plugin host, device access or file export. The visual transport follows placements, parameter curves and routes. Spectra and levels are synthetic. Recording live parameter gestures and navigating large projects remain open.

## Signals on connections

Use a visual vocabulary that survives color changes. Direction arrows indicate signal flow. A dashed connection with square ports carries MIDI. A solid connection with round ports carries audio.

| Signal | Proposed default | On inspection |
| --- | --- | --- |
| MIDI | Note activity or short pulses | Pitch, timing and velocity |
| Audio | Small spectrum with a peak level beside it | Frequency and magnitude axes, level history or peak hold, and a separate clip indicator |

A spectrum can show which frequencies dominate while a peak readout shows the overall level. Keep the two scales explicit. A tall spectral peak alone cannot identify clipping. The exact measurement point, peak definition, clip threshold and reset behavior remain open.

Set a default for all audio connections. Allow an individual connection to inherit the default or override it. Switching the display changes observation only. Compare an effect's input and output to locate a change.

## Color and density

- Start with one theme. Use true black for the canvas, grayscale for structure and text, and one contrasting UI accent for actions and transport.
- Give each new Instrument a distinct default color. Let the musician replace it. Carry that identity through its pattern previews, connections, processing and timeline placements.
- Keep project colors independent of theme tokens. A theme change must preserve the musician's assignments.
- Use shape, labels and port position alongside color. Keep shared processing and Master legible when several colors converge.
- Prioritize readable controls and immediate response. Review dense and sparse projects at actual working size before committing to a native layout.

## Questions for a mockup review

1. Can you find the Instrument playing a particular pattern without selecting a track?
2. Can you tell where MIDI ends and audio begins without opening an inspector?
3. Does a signal display help you trace a change, or does it obscure the connection?
4. Is it clear how to change the entrance of a pattern versus the position of its node?
5. When two patterns feed one Instrument, should either own a separate color?
6. At what zoom level do effect controls become useful? Does the condensed timeline provide enough context while editing?

Iterate on the HTML mockup first. Record which interactions to keep before implementing native controls in Rune.
