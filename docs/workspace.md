# Workspace and interaction design

The canvas answers **how the sound is built**. The timeline answers **when it plays**. Each node is its own editor. Zoom changes the scale of that editor while its controls, ports and connections keep their positions.

```text
 Project                    Transport · position · tempo             Signal display
 ──────────────────────────────────────────────────────────────────────────────────
 + Add node                                                      Pan · Zoom · Fit

 Chords   ┄┄ MIDI ┄┄▶ Glass Keys ───▶ EQ ───▶ Reverb ───╮
                                               ▲        ├──▶ Master
 Bassline ┄┄ MIDI ┄┄▶ Sub Pulse ───────────────┴────────╯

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
| Trace a change | Connect an effect and inspect the signals on either side | The signal type stays visible while inspecting levels |
| Arrange a section | Place or repeat the pattern on the timeline and adjust its rate | The canvas layout stays intact |
| Edit a detail | Pinch over a control or click a node header to center the editor | The same controls stay attached to the node |
| Organize effects | Select a set of nodes and create a named group | Connections can cross the frame in either direction |
| Recover from a mistake | Cancel a pending connection or try a compatible port | An invalid connection never replaces a working route |

The time ruler belongs to the timeline and note editor. Quarter-note, eighth-note and finer subdivisions are useful editing choices. Free positioning on the canvas should remain independent of musical snap.

## Editing by zooming

| Node | Controls on the canvas |
| --- | --- |
| Oscillator | Piano roll with pitch, beat subdivisions, rate, repetition and a collapsible velocity lane |
| Arpeggiator | Input and output patterns, direction and bypass |
| Instrument | Waveform, envelope controls and branch color |
| Effect | Response or waveform, parameter dials and bypass |
| Splitter | One effect selector, bypass, two dials and previews of A and B |
| Blender | Gain for each incoming cable, the sum and a comparison with the original input for a direct pair |
| Master | Stereo levels, volume, spectrum and incoming connections |

Manual zoom stays anchored to the pointer. At a distance, clicking a small node centers it to avoid accidental edits. At working scale, edit any visible control directly. Click a node header to frame it. **Esc** restores the previous camera position.

The mockup batches wheel input into one camera update per animation frame. It keeps editors mounted and varies label opacity, cable weight and port size continuously. Native performance remains unmeasured.

The timeline keeps the height the musician chose. Drag its top edge or click **Timeline** to fold it into a compact overview. The transport and seeking remain available at every zoom level.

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

Open [index.html](../mockup/index.html) locally. This iteration targets desktop use with a mouse and keyboard. It opens on **Night Drive**, a 32-bar arrangement with three Instrument branches. **Blank canvas** starts with only Master. Switch between them from the project name.

| Try this | Look for |
| --- | --- |
| Press Space, click the ruler, then mute Chords | The playhead moves. A muted branch dims during visual playback. |
| Drag an Instrument and press Escape before releasing | The node returns to its original location. The timeline stays intact. |
| Drag the last Chords placement into the empty gap | The entrance changes without moving its Oscillator. Overlapping placements snap back in this study. |
| Zoom into Chords, toggle cells and drag the velocity stems | Notes belong to the same pattern across all placements. The velocity lane can collapse to make room for the grid. |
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
| Change Signals globally and override one audio connection | The chosen connection keeps its own display when the default changes again. |
| Connect an Oscillator directly to Master | The message identifies the missing Instrument. The original graph remains intact. |

Pinch or use **⌘ + scroll** to zoom. Use **V** to select, **H** to pan, **F** to fit the graph and **Escape** to cancel or return. A selected connection has a floating inspector on the canvas.

**Limits** · This study uses a fixed song length, a one-bar note grid and one level of visual grouping. Edits live in memory. There is no audio engine, plugin host, device access or file export. The visual transport follows placements and routes. The displayed spectra and levels are synthetic. Arrangement design, automation and navigation in large projects remain open.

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
