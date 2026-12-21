# Native workspace

The [decision index](../decisions.md) assigns interaction behavior to [Workspace](../workspace.md).
The [HTML study](../../mockup/index.html) and its eight PNGs define the reference layout.

## Platform trial

- On arm64 macOS 27.2 (26B123), Rust 1.100.1, the native target built with the Command Line Tools.
- Rune is pinned to [4c68915](https://github.com/anomalyco/rune/tree/4c689150585389105ce1f3cc3bba7e77470d7fe0).
  Its Rust runtime handles rendering, input, menus and file panels. The desktop has no browser dependency.
- The initial 1512×982 pt shell at 2× drew through Rune's CPU fallback inside the sandbox.
  Outside the sandbox, the same snapshot used Metal. These smoke checks establish rendering only.

## Reproduction

```sh
cargo test -p diva-desktop
cargo run -p diva-desktop -- --snap /tmp/diva.png --size 1512x982 --scale 2
```

## Red and green evidence

| Behavior | Observed before implementation | Check after the change |
| --- | --- | --- |
| Native split layout, dock drag and fold | Missing canvas and resize handle | The first two Rune runtime tests passed, including 255 → 319 → 37 → 319 pt |
| Canceled resize from folded state | Reopening produced 137 pt | Reopening restores the prior 255 pt |
| Camera, pointer and hand tools | Missing hand control and zoom history | Rune clicks, V/H/F, Escape, separate ⌘-wheel gestures and pinch pass. The pointer remains over the same world location. |
| Fit, zoom and groups | No node, group or header targets in the mounted tree | Runtime checks cover Master placement, negative coordinates, padded group bounds, a direct Splitter–Blender pair and Escape. A misplaced group Fit button failed the header position check before correction. |
| Node search | Search and ⌘F had no target. Enter initially left the old layout visible. | Filtered results center immediately. Escape dismisses the search first and leaves the prior camera intact. |
| Position and tempo estimates | Initial bar conversion, seek and tap checks failed | Position validates bar.beat.sixteenth in 4/4 and 7/8. Taps reset after two seconds and average eight quarters. |
| Musical settings and history | Tap, BPM, loop and scale controls were absent | Editing, undo, redo, dirty state, invalid input and both window sizes pass. A compact scale menu keeps modes and roots accessible at 960 pt. |
| Loop review | An unrelated edit reset an explicit seek outside the loop. A long song overflowed when setting Start. | Only a changed active range relocates the cursor. The checked arithmetic test passes even at the largest song length. |
| Node lifecycle | The blank prompt, Add menu and movement preview did not exist. | 28 tests passed. Every node kind fits without overlap. Rename and delete preserve the pattern catalog. Drag uses an immutable candidate, and Escape discards it. |
| Groups and colors | Shift-click centered the camera. The frame handles, swatch and contrast calculation were absent. | 32 tests passed. Group creation, move, resize, rename, tint and ungroup retain routing. Arrow keys preview on the whole branch. Enter commits. Escape restores the original palette. |
| Routing | Ports, click targets and inspector were absent. | 36 tests passed. Click or drag between typed contacts. Wrong signal and cycle attempts preserve routing and history. Escape cancels before camera navigation. Inserting an Arpeggiator preserves the target input. |
| Piano roll | The grid, octave controls, note bars and keyboard were absent. | Seven tests passed for draw, move, resize, overlap rejection, one-edit undo, keyboard controls, all MIDI bounds and 7/8 subdivisions. Overview clicks center without editing. |
| Velocity and speaker controls | No lane, stem or local speaker toggle | 46 tests passed. Chord onsets receive nonoverlapping stem targets. Drag, cancel, keyboard, lane collapse and key presses preserve the expected music. This check covers editing only. |
| Project catalog and page identity | Pattern button missing. Seeking from Verse into a trimmed 2× Bridge kept showing Verse. | 50 tests passed. Rename updates every use. Independence copies note values with new IDs. Seek reveals the source page. A drag begun on Verse stays there while the cursor advances. |
| Timeline display and transport | No ruler, row labels, clips or loop strip. | 54 tests passed. Scrub or cancel in both dock states. Move and resize the loop strip with snap. Select a use, highlight its siblings, jump to its source, mute or solo the Oscillator. |
| Arrangement gestures | Empty and populated lanes ignored drags, and Shift only selected one placement. | 59 tests passed. Range and single-click placement respect neighboring clips. Repeat extends the song. Option-copy creates new IDs. Both trims, rate changes, cross-row movement, collision rejection, cancellation and single-step undo pass. |
| Bundled Night Drive | Desktop lacked the library binding and document replacement. A direct test-state assignment also bypassed Rune invalidation. | 60 tests passed with the real library and MIDI schedule. Rune update transactions replace dirty drafts, reset the camera and focus at 009.03.01. The 1512×982 screenshot showed 14 nodes and 76 placements. |
| Faders, effect dials and MIDI processors | Six checks failed on missing faders, dials, overlap and direction. | 66 tests passed. Scaled drag, cancellation, fine movement, reset and keyboard work on registry-bound controls. The engine's MIDI schedule changes with direction and bypass. |
| Automation | The parameter menu, point editor and override state were absent. | Five Rune checks passed. Menu coverage includes stepped controls and audio sends. Direct point editing, Escape, last-point options, hidden overrides, individual and global resume, duplicate prevention and Unused labels passed. |
| Live signal displays, MIDI and audio cable inspector, synthetic Splitter and direct Blender comparison | Six new assertions failed on missing plots, mode selection and sums. Review caught a missing post-send tail indicator. | 78 editor tests passed, including tail regression and six signal tests. Strict Clippy passed. |
| Native playback controls | Play was absent. Space, seek, loop start and metronome tests failed. | Five tests passed for Play, Pause, Stop, focused fields, subdivision pulses and immediate seek feedback. |
| File controls and native audio bridge | File lifecycle controls lacked application hooks. Six transport, revision, queue and status tests failed to compile. Live fader cancellation left the preview unheard. | All eight bridge tests passed. A bounded mailbox coalesces adjacent snapshots, while a dedicated worker handles device access and plan preparation. Rune receives the newest status. Escape restores previewed values. |
| Instrument sound selector and playable ranges | Missing pitch hints, bank selector and SFZ entry point. | 110 desktop tests passed. All eight categories and search are reachable. A real bass patch puts an empty Oscillator in C2 through an Arpeggiator. Existing notes keep pitch and octave. Studio Kit keys show mapped hits. Strict Clippy passed. |
| Playback focus, held notes and native audition | Selecting Verse replaced a playing Bridge. Follow off still changed pages. Held markers and preview requests were absent. | 100 editor tests passed. Follow catches up with source offset and rate. Explicit Edit pauses for other placements. Chords, live and selected uses, rests, gaps and mutes have separate indicators. Entry preview and captured key release reach the audio worker. |
| Real macOS editing under playback | The release probe lacked a timing stream and analyzer selection. The first run checked a final dirty revision after six alternating disconnect and undo actions. That returned to revision zero. | The probe now counts actual revision changes. All 24 measured cases rendered through Rune and BlackHole 2ch at 48 kHz, stereo F32, 512 frames. No deadline misses or xruns among 5,167 callbacks. One 205.659 ms outlier on the First Light rewire case motivated performance follow-up. |
| Retained graph paper and pattern miniatures | Ten live pan and cursor ticks rebuilt the paper ten times and immutable clip geometry 30 times. Editing Verse rebuilt all three previews. | Ten ticks now build neither. Zoom changes the paper geometry. An edit and Undo each refresh the two Verse uses while retaining Bridge. 123 tests passed. |
| Independent review of captured input, Fit targets, compact inspector and clipping | Five new Rune tests reproduced two revision races, an inert Fit glyph, a 10-point inspector overrun and stale clip latches. | All five regressions passed. The review run passed all 107 editor tests. The hardware matrix remains opt-in. Strict Clippy passed. |
| Live Metal capture and retained-view retest | The initial overview had no measured visual feeds. | The opt-in capture test records live sfizz levels, gates and cable spectra at 2× and emits five PNGs. The 24-case repeat had zero misses and xruns in 5,230 callbacks. Median case frame time fell from 14.55 to 13.08 ms. An isolated 211.43 ms First Light frame remained. |
| Device selection and local signal defaults | No output controls or persistence. Additional tests reproduced stacked modals, a hidden startup settings error and an overflow-locked Apply. | Eight output checks passed, including explicit selection, supported rate choices, output pair, failed configuration preserving the previous selection, preferences restoration and Command-comma. Strict Clippy passed. |
| Live signal readability | Master 10 kHz text extended 11.16 points into the final tick, cable plots covered the midpoint and a ±0.01 waveform had no display scaling. | Both axes reserve space for all five labels. Plots flank the wire. Instrument scopes indicate adaptive magnification up to 32×, with silence and samples untouched. All 118 regular editor tests and strict Clippy passed. |
| Shared returns and Blender | Independent review found a 1.5 s EQ sum paired with two 158 ms traces. A standalone Blender had no Sum signal. Two upstream instruments on the same swatch lacked names on their shared return. | All three traces follow the selected time axis. Other Blenders identify the measured post-send output or show unavailable. Shared processors name their upstream Instruments in project order. 121 editor tests and strict Clippy passed. |
| Keyboard mapping cost under playback | One octave with existing MIDI traversed the graph twelve times per draw. | The keyboard now obtains one ordered instrument list and derives all key labels from it. 122 editor tests and strict Clippy passed. |
| Live screenshot cue | Bar 9.3 had no scheduled Drums placement and the pointer stayed above Play. | The fixture starts at 13.1 with the pointer away. It verifies three held MIDI sources, all current placement markers and real analyzer output. Five 2× captures passed on Metal and BlackHole. |
| Sloped cable review | Four short Air & Space bends crossed their own labels. The lower Splitter cable failed a 54-point clearance check. An adjusted hit target initially fell inside a socket at 960 × 520. | The prototype omits plots on steep short bends. Their full wire still opens the inspector. Both Splitter cables reserve a horizontal reading area. The smallest-window inspector test and 123 other editor checks passed. |
| Linked controls outside dials | Right-clicking Mute or Solo did not add a row. Bypass, effect, tap and Blender gain lacked linked markers. | Secondary presses reveal one existing curve or add one without toggling. These controls now show the curve symbol. All 127 regular editor checks and strict Clippy passed. |
