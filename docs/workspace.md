# Workspace and interaction design

The canvas answers **where the signal goes**. The timeline answers **when the music happens**. The node itself is the editor. Zooming changes the controls inside its boundary while preserving its position, connections and place in the song.

```text
 Project                    Transport · position · tempo             Signal display
 ──────────────────────────────────────────────────────────────────────────────────
 + Add node                                                      Pan · Zoom · Fit

 Oscillator ┄┄ MIDI ┄┄▶ Instrument ── audio ──▶ Audio Pack ──╮
                                                            ├──▶ Master
 Oscillator ┄┄ MIDI ┄┄▶ Instrument ── audio ──▶ Audio Pack ──╯

 ──────────────────────────────────────────────────────────────────────────────────
 Timeline           1               5               9               13
 Chords             [===============][==============]                [===========]
 Bassline                            [==============================]
```

## From an empty canvas to a song

| Intent | Proposed interaction | What should stay true |
| --- | --- | --- |
| Start writing | Add an Oscillator and enter notes against a piano keyboard | An empty project imposes no track rows or beat grid on the canvas |
| Make a sound | Connect the MIDI output to an Instrument, then route audio to Master | Both conversions and destinations are visible |
| Hear a change | Connect an Audio Pack and inspect the signals on either side | The signal type stays visible while inspecting levels |
| Arrange a section | Place or repeat the pattern on the timeline and adjust its rate | The canvas layout stays intact |
| Edit a detail | Zoom in until the preview becomes editable, or click the preview to center the node | Controls stay attached to their node |
| Explore a large graph | Pan, zoom, fit the graph and open a nested Audio Pack | Returning to the parent restores context |
| Recover from a mistake | Cancel a pending connection or try a compatible port | An invalid connection never replaces a working route |

The time ruler belongs to the timeline and note editor. Quarter-note, eighth-note and finer subdivisions are useful editing choices. Free positioning on the canvas should remain independent of musical snap.

## Editing by zooming

| Node | Overview | At editing scale |
| --- | --- | --- |
| Oscillator | Note pattern | Piano roll with pitch, beat subdivisions, rate, repetition and a collapsible velocity lane |
| MIDI processor | Output pattern | Input and output together, direction and bypass |
| Instrument | Waveform | Envelope controls and branch color |
| Audio Pack | Internal signal paths | Individual effect nodes, their parameter controls, nested processing and output routing |
| Master | Stereo levels | Volume, spectrum and incoming connections |

The proposed shortcut centers a node on click. Manual zoom stays anchored to the pointer. Two visible nodes can both be edited at the same scale. The project transport remains available throughout. The bottom area belongs to the song timeline alone. At editing scale it becomes a compact overview with a playhead and seeking.

The prototype uses different thresholds for entering and leaving the detailed view. This prevents rapid switching near the boundary. It batches wheel input into one camera update per animation frame and mounts detailed controls only for visible nodes. Native performance remains unmeasured.

### Inside Air & Space

The overview shows the same routing as the enlarged node. Here is the parallel configuration.

```mermaid
flowchart LR
    I[Glass Keys] --> B[Blender] --> E[EQ]
    E --> R[Reverb]
    E --> D[Delay]
    R --> C[Compressor]
    D --> C
    C --> S[Splitter] --> M[Master]
```

In the serial configuration, Reverb feeds Delay and Delay feeds Compressor. The external connections stay intact. **Room** reveals a nested Audio Pack with its own EQ and the same Reverb controls. **Esc** returns one level at a time.

## Desktop mockup

Open [index.html](../mockup/index.html) locally. This iteration targets desktop use with a mouse and keyboard. It opens on **Night Drive**, a 32-bar arrangement with three Instrument branches. **Blank canvas** starts with only Master. Switch between them from the project name.

| Try this | Look for |
| --- | --- |
| Press Space, click the ruler, then mute Chords | The playhead moves. A muted branch dims during visual playback. |
| Drag an Instrument and press Escape before releasing | The node returns to its original location. The timeline stays intact. |
| Drag the last Chords placement into the empty gap | The entrance changes without moving its Oscillator. Overlapping placements snap back in this study. |
| Zoom into Chords, toggle cells and drag the velocity stems | Notes belong to the same pattern across all placements. The velocity lane can collapse to make room for the grid. |
| Click the dashed Chords connection and insert an Arpeggiator | Compare the input and output side by side. Switch direction, then bypass the processor. |
| Change the Glass Keys color | The Oscillator, Instrument, Audio Pack, connections and timeline reflect the same choice. |
| Connect Sub Pulse to Air & Space as a second input | The Audio Pack becomes neutral and its inputs retain their Instrument colors. |
| Zoom into Air & Space, turn a dial, then open Room | The graph stays inside the node. Drag vertically, hold Shift for fine adjustment or double-click to reset a dial. |
| Choose 90 Hz split and connect the second output | Two ports appear. Switching back to one requires disconnecting the second output first. |
| Change Signals globally and override one audio connection | The chosen connection keeps its own display when the default changes again. |
| Connect an Oscillator directly to Master | The message identifies the missing Instrument. The original graph remains intact. |

Pinch or use **⌘ + scroll** to zoom. Use **V** to select, **H** to pan, **F** to fit the graph and **Escape** to cancel or return. A selected connection has a floating inspector on the canvas.

**Limits** · This study uses a fixed song length, a one-bar note grid, preset internal effect layouts and one level of nesting. Arbitrary internal rewiring and adding effects are outside this iteration. Edits live in memory. There is no audio engine, plugin host, device access or file export. The visual transport follows placements and routes. The displayed spectra and levels are synthetic.

## Signals on connections

Use a visual vocabulary that survives color changes. Direction arrows indicate signal flow. A dashed connection with square ports carries MIDI. A solid connection with round ports carries audio.

| Signal | Proposed default | On inspection |
| --- | --- | --- |
| MIDI | Note activity or short pulses | Pitch, timing and velocity |
| Audio | Small spectrum with a peak level beside it | Frequency and magnitude axes, level history or peak hold, and a separate clip indicator |

A spectrum can show which frequencies dominate while a peak readout shows the overall level. Keep the two scales explicit. A tall spectral peak alone cannot identify clipping. The exact measurement point, peak definition, clip threshold and reset behavior remain open.

Set a default for all audio connections. Allow an individual connection to inherit the default or override it. Switching the display changes observation only. Compare the input and output of the same Audio Pack to locate a change.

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
