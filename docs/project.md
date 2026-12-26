# Project lifecycle

V1 lets a musician save a song manually, move its folder and deliver a stereo WAV. The project is the common model for editing, playback and export. The [workspace](workspace.md#desktop-mockup) documents the separate HTML study.

## Identity and commands

Use opaque, immutable, project-local IDs for nodes, connections, patterns, placements, notes, groups, EQ bands, Sampler layers, curves, points, patches and assets. Ports and parameters have stable keys within their owner. A fixed node parameter uses `(node_id, parameter_key)`. An EQ band parameter uses `(node_id, band_id, parameter_key)`. A Sampler layer uses `(node_id, layer_id, parameter_key)`. A send or tap uses `(connection_id, parameter_key)`. Names, list positions and visible row numbers never act as keys.

| Edit | Identity and consequences |
| --- | --- |
| Move, rename, resize or recolor | Preserve every ID and musical reference |
| Repeat or Option-drag | Allocate a placement ID. Keep its pattern or recording ID and source settings. |
| Make independent | Allocate a pattern ID and fresh note IDs. Retarget only the chosen placement. |
| Resize a MIDI placement | Keep its ID and pattern ID. A right-edge extension beyond the source grows the pattern in the same edit. Other placements keep their lengths. |
| Resize an audio placement | Keep both IDs and the recording intact. A left trim changes the source offset. A window beyond file end contains silence. |
| Delete placement | Remove that reference. Keep the pattern or loaded recording even at zero uses. |
| Disconnect | Remove the connection, its controls and attached curves in the same command. Reconnecting creates a fresh connection at defaults. |
| Add or move an EQ band | Assign a new ID on creation. Reordering keeps the same controls and curve targets. |
| Delete an EQ band | Remove that band's controls, curves and overrides in one command. Undo restores the original band, order and all attached data. |
| Delete node | Remove incident connections, owned controls and curves, group membership and any owned row with placements. Keep project patterns. Dissolve groups with fewer than two members. Master cannot be deleted. |
| Change a patch | Prepare first. Retain the Instrument ID, routes and common controls. Reject incompatible bindings and list them before changing the project. |
| Undo / redo | Restore the same IDs and references. Fresh edits never reuse retired IDs. |

Build **Command** into the first mutable project model, before native editors or device integration. All project mutations pass through one dispatcher per open project. Commands retain enough before and after data to invert themselves. The renderer consumes immutable revisions. Undo never mutates a live audio processor directly.

1. Begin a gesture against the current revision. Preview updates are allowed. Validate the entire change against the model.
2. On release or confirmation, commit one command. A multi-placement move, note stroke, routing change with dependent curves or compound import is one step.
3. On Escape, failed validation or a no-op, restore the previous state. Leave both stacks intact.
4. **⌘Z** undoes the last committed edit across the whole project. **⇧⌘Z** redoes it. A new successful edit clears redo. Text fields own shortcuts while editing text.
5. Keep history across manual saves within the session. A successful manual save records a clean revision. Returning to it clears the dirty indicator. A new or reopened project starts with empty stacks.

Include notes, velocity, placements, catalog operations, graph edits, groups, colors, mix, curve edits, overrides, tempo, meter, scale, metronome settings and loop bounds/state. Play, Pause, Stop, seek, audition, selection, Follow, zoom, scroll, editor page, snap, device selection, file operations and export stay outside history. Curve visibility and connection display overrides are saved project preferences with undo. Default display and device preferences belong to the local workspace.

## Manual projects

**New project** asks for a parent directory and project name. Create a fresh child directory or use an empty one. Reject a collision without overwriting existing files. Start with one Master, no sources, 4/4, 124 BPM, 32 bars and an inactive full-range loop. Extend the native song to the next whole-bar boundary when an edit reaches beyond its end. Never shorten the song on deletion. Saving persists that length. The mock stays at 32 bars.

```text
Night Drive/
  project.diva.json
  Assets/
    <bank-id>/
      patch.sfz
      Includes/...
      Samples/...
    <recording-id>/
      take.wav
  Autosave/                created on the first automatic snapshot
    Diva-<id>-<sequence>-<timestamp>.diva.json
  Exports/                 optional destination
```

The native manifest is UTF-8 JSON with `format = Diva` and `schemaVersion = 1`. Musical times are reduced rational numbers in bars from zero. The editor labels the first bar 1. Stable IDs are strings. Persist the following sections.

| Section | Contents |
| --- | --- |
| Project | ID, name, song length, tempo, meter, scale guide, metronome settings, loop state and bounds |
| Catalog and arrangement | Named patterns, lengths, note IDs, pitches, velocities, starts, durations, [expression](midi-expression.md), ordered Oscillator and Audio Player rows, MIDI and audio placements |
| Graph | Typed nodes, implementation and patch IDs, ports, positions, color assignments, groups, connections, controls, [Modulation routes](modulation.md) and parameter bindings |
| Curves | Target, base, ordered points with optional outgoing bends, visibility, active state and manual override value if inactive |
| Assets | ID, type, project-relative path, byte length, SHA-256 checksum and patch IDs for SFZ resources |
| Requirements | External kind, stable product ID, display name, vendor, required version and affected node IDs. Include state references where applicable. |

Use an empty requirements list when all resources are local. Record only dependencies used by the project.
The [VST3 adapter](vst3.md#state-and-editor-boundary) uses one requirement per instance in schema version 1.
Set `kind` to `VST3`, `productId` to the stable nonzero class ID and `nodes` to the single owning node ID.
Record the product name, vendor and version. The `state` string contains a versioned JSON object.
It binds the role, node, class and ordered buses to separate Base64 component and optional controller streams.
A missing `control_voltage` field defaults to false for an older bus record. The host rechecks the installed layout before activation.
Preserve unresolved data unchanged. Each [hosted Instrument](vst3-instruments.md#save-reopen-and-disable) stores persistent output IDs alongside the native layout.
Disabled Instruments keep their requirements and connections without blocking playback.
Never package plugin binaries, activation data, external content libraries or machine-specific paths.

**Import** copies the entire referenced SFZ tree, nested includes and sample files into Assets. Resolve paths from their definition context. Preserve or rewrite references so moving the root works. Validate the copied patch with the original library unavailable. Distinct banks with equal filenames must coexist. Reject missing or uncollectable files before activating a patch. Keep the previous patch and graph on failure.

**Save** or **⌘S** snapshots a committed revision. Stage new assets and a temporary manifest under the same root. Verify them and atomically replace the manifest last. Never replace referenced assets in place. A failed or canceled save leaves the last readable revision and unsaved edits intact. Keep resources needed by undo. Only mark the saved revision clean. Offer Save, Discard or Cancel before abandoning dirty work.

**Open** or **⌘O** validates the format, schema, finite values, ID uniqueness, references, port matrix, graph, slices and curves in isolation. Reject unsupported versions and structural corruption before replacing the current project. Resolve asset paths under the chosen root. Reject absolute paths, traversal and links escaping the root.

For a valid project with missing, corrupt or incompatible dependencies, show **all** detected failures with expected path or product, vendor and version where applicable, affected nodes and reason. Keep the arrangement editable. Block Play, audition and export, including shortcuts, while blocking issues remain. Preserve unresolved data on save. Offer Locate for assets, copy verified replacements into Assets and Recheck. For a hosted VST3 Instrument or Effect, offer [Replace and Disable](vst3-recovery.md) on each affected instance. A disabled instance keeps its saved dependency and outputs silence. It no longer blocks playback, audition or export of healthy branches. Unsupported hosts and other unresolved assets still block these operations. A clean open starts stopped at bar 1.

### Autosaves

**⌘, → Autosave…** sets a local check interval and the number of copies to keep per project.
Defaults are five minutes and 100 copies. The interval menu offers 1, 2, 3, 5, 10, 15, 20, 30 and 60 minutes.
Retention offers 1, 5, 10, 20, 25, 50, 100, 250, 500 or 1,000 copies. Apply leaves the audio device running.

A project with a reserved folder can autosave before its first manual save. Edited examples use a [private recovery folder](#recovering-an-interrupted-session) until **Save As** gives them a permanent home.
At each interval Diva considers the last committed revision. It skips clean or unchanged content, previews, playback and navigation.
A separate worker installs new immutable assets under the project root and verifies the referenced copies.
It checks each SFZ definition against its complete list of samples and includes.
A snapshot with an incomplete bank cannot replace a playable copy during retention.
It writes a temporary manifest under `Autosave/`, flushes and reads it back, then publishes under a unique final name.
Each copy shares the project’s `Assets/` folder. Retention removes older complete manifests for this project only after successful publication.
A copy with a missing or damaged local asset never displaces a complete one. Retention verifies shared files once per cleanup pass.
It preserves assets used by earlier snapshots, Undo and manual saves. A failure shows a notice. Diva retries on the next interval.
A manual Save or Save As takes precedence over pending automatic work.
Cleanup checks for cancellation between versions, individual assets and banks, and before each removal.
Diva rechecks the project, snapshot folder, staged manifest and asset identities before publishing an autosave.
Cleanup includes the new copy in its checks. Before removal it rechecks the retained versions, their dependencies and the deletion candidate.
A detected change interrupts cleanup. Keep the project in one place until the worker finishes.
After cancellation, the next interval can finish cleanup without publishing another snapshot.
Successful Save As starts a new snapshot history in the new folder.

`saveSequence` orders manual and automatic publications together. `savedAtMs` is the Unix time in milliseconds.
New projects start at 1. Later manual saves and the first save of a legacy document advance the high 32 bits and reset the low 32 bits.
Automatic snapshots increment the low bits. A manual save stays newer even when the snapshot folder is offline or the clock changes.
These optional file fields default to zero for legacy documents. They stay outside the editable model and Undo history.
Snapshots from an active session also carry an optional opaque `recoverySession` ID. It contains no local path or user information.
The snapshot filename includes the project ID and both numbers, padded to 20 decimal digits.
Diva verifies the project, asset paths and both numbers in the file before using it to order or remove snapshots.
An autosave never changes `project.diva.json`, marks an edit clean or clears Undo or Redo.

To revisit a version, open its JSON file through **Project → Open Project…**.
Diva resolves assets from the parent project, even when macOS reports a different capitalization of the Autosave folder.
Opening a copy leaves the manual manifest untouched.
Open verifies the timestamp and sequence against the filename. A mismatch rejects that copy.
The opened copy counts as unsaved until a manual save, even after Undo returns to the opened state.
Simply opening a snapshot does not create another snapshot. A later Undo can republish the opened state if rotation removed it.
When the adjacent manual file is malformed or contains an unsafe asset path, the copy can still open and autosave. Choose **Save As** to keep the damaged file intact.
If the manual file is unreadable, belongs to another project or uses an unsupported schema, the copy can still open.
Use **Save As** before resuming autosaves or rotating snapshots to avoid writing into an unrelated project folder.
A rotation error after publication leaves the newest snapshot available. The next interval retries cleanup even after Undo or an in-place Save. A return to the manual version only retries cleanup.
Changing **Keep** schedules cleanup on the next interval, including after a manual Save.
Opening the manual manifest schedules one check against the current limit. Closing before that check cannot discard a changed limit.
An opened historical snapshot stays on disk until a new snapshot is published or Keep changes while it is open.
Editing back to either the opened version or the newest copy skips publication. Such an edit alone cannot evict the opened snapshot.
An access failure on a recording interrupts cleanup and schedules a retry. Missing or corrupt files never count toward the limit.
If a potentially newer snapshot cannot be read, Diva retries later before assigning a sequence or completing cleanup.
Readable malformed documents never establish publication order. Explicit manual Save remains available.
Opening an older copy and changing this limit leaves newer versions first.
Before the first new publication, reversing an edit back to the opened manual file or snapshot also leaves newer versions first.
This comparison uses the initial editor layout, including automatic alignment when opening a project.
WAV export cannot replace a `.diva.json` manifest, including an autosave.
For a Save from an opened copy, Diva rechecks the manual file before installing any new assets and again before publishing the manifest.
If the file disappeared, became unreadable or now belongs to another project, choose **Save As**.
Use **Save As** to keep both versions. With a healthy manual manifest, **Save** explicitly replaces it.

### Musical timing

Schema version 1 keeps the original parameter keys. Each node and Sampler layer stores its physical values in `controls`.
An optional `sync` map selects [musical durations](signal-model.md#musical-durations-and-repetition-rates) by key.
For example, `"sync": {"time": [1, 12]}` selects an eighth-note triplet.
Absent entries select Free. Older projects and the authored Night Drive and First Light arrangements keep their physical settings and curves.

`SetDivision` selects Sync. `SetValue` selects a physical value. Each command is one Undo step.
Adding a curve captures the current mode in `synced`. Its base and points use numeric whole-note fractions in Sync, with full-precision round trips.
Free curves keep their physical values, interpolation and ordered jump endpoints.
An optional point field `bend` stores a finite number from −1 to 1 for the [outgoing shape](signal-model.md#parameter-curves).
Diva omits zero and reads a missing value as zero, preserving existing linear projects.
Stepped curves, vertical jumps and terminal points require zero. Adding an outgoing jump endpoint transfers the following bend to it.
Deleting that endpoint returns the bend to the remaining point. When a point moves, its outgoing shape moves with it unless the span disappears.

An optional point field `source` preserves frame rounding on the untouched side of a [passage edit](signal-model.md#automation-passages).
It records the original segment's song times `start` and `end`, values `from` and `to`, and `bend`.
A valid source covers the remaining continuous span and agrees with both endpoint values and its normalized shape.
Changing the segment discards the old anchors. A copied passage uses its own destination times.
Sync curves require strictly increasing point times. The original mode and base on the node or layer remain intact until the curve is removed.

A linked edit sets `overrideValue` and `overrideSynced` independently of the stored curve.
Re-enabling automation clears both override fields and resumes the original mode at the playhead.
Missing mode flags default to false. Reject unsupported fractions, mismatched bases, stray override flags and timing modes on unrelated controls.

### Effect controls

Schema version 1 keeps the existing node keys and numeric Splitter selector values.
The [effect catalog](verification/effects.md#availability-and-identity) fixes each standalone ID and the meaning of every saved Splitter value.
Older Splitters receive defaults for missing controls of newly registered choices. Existing values and automation stay intact.

An EQ or Splitter node may store an ordered `bands` array. Each entry has a unique `id` and a `controls` map.
Each band curve uses the `band` target with the owning node ID, band ID and parameter key in that order.
A missing or empty array means no additional bands.

Older nodes with `highShelf` and no `shelfFrequency` load with the original 5000 Hz setting.
Their `lowCut`, `highShelf` and existing automation targets remain unchanged.
The next manual save writes the frequency. Opening a project never rewrites its manifest.

### Recovering an interrupted session

After an unexpected exit, Diva opens the newest complete revision of the interrupted song.
The notice gives its name, source, UTC save time and any fallback. Playback stays stopped.
A restored manual save starts clean. A restored automatic copy starts dirty with a fresh history.
**Save** is the explicit step that updates the manual manifest. **Save As** preserves both versions.

```mermaid
flowchart TD
    Start["Native launch"] --> Live{"Session still locked?"}
    Live -->|Yes| Skip["Leave this window alone"]
    Live -->|No| Identity{"Folder and project match?"}
    Identity -->|No| Pending["Keep pending and show how to reconnect"]
    Identity -->|Yes| Order["Inspect committed saves newest first"]
    Order --> Check{"Manifest, references and assets valid?"}
    Check -->|Yes| Open["Open and show revision details"]
    Check -->|No| Next["Try the next complete save"]
    Next -->|Another revision| Check
    Next -->|Only repairable dependencies| Repair["Show dependencies"]
    Next -->|None readable| Pending
```

Diva holds an OS file lock on a session marker in `~/Library/Application Support/Diva/Recovery/`.
It records the project ID, folder identity, manifest name and the latest verified publication order at Open.
Each session gets a new ID. Only snapshots from that session are automatic recovery candidates, even if a discarded folder reappears later.
Opening a specific snapshot records that exact choice as an additional starting revision.
Newer publications from this session take precedence. Unsaved work lost before publication cannot be recovered.
Normal Close, Quit and confirmed Discard retire the marker. Opening a different project retires it only after the load succeeds.
If the marker cannot be retired, the current document stays open. Restore access to the Recovery directory and retry.
If this happens during **Save As**, Diva writes the new copy but keeps editing the original document.
Retained snapshots remain available through **Open Project…**. Starting from the manual save excludes discarded changes from automatic recovery.

If the snapshot folder is unreadable at Open, manual Save remains available.
Diva ignores unknown earlier snapshots during recovery. The autosave worker verifies the history before publishing the next snapshot.
Manual Save, autosave and rotation check the original folder identity and the project ID before changing files.
A different copy with the same project ID cannot silently replace the working folder.
If the local Recovery directory is unavailable, explicit Open can still load a valid song. Use **Save As** until tracking is available.

The startup worker skips active sessions and unpublished temporary files. It validates each candidate in isolation.
The project ID, filename sequence and timestamp must agree for a snapshot.
Diva prefers a revision with intact project assets. When none has intact assets, it opens the newest structurally valid candidate with the dependency report.
Missing plugins follow the normal dependency path. A damaged manual file requires **Save As**.
If several sessions were interrupted, Diva opens one on launch and keeps the others pending.

Reconnect unavailable volumes or choose the renamed folder through **Open Project…**.
Diva checks the original directory identity before reconnecting a moved folder on the same volume.
Explicit Open checks the requested manifest name as well as the folder. Selecting a project directory requests `project.diva.json`.
If a different song now occupies the folder, explicit Open uses that song and leaves the prior recovery pending.
For a copy on another volume, explicitly open the desired manifest or snapshot. A matching song ID alone cannot identify a moved folder.
Opening a document already tracked by another process requires **Save As** for an independent copy.

Edited examples and **Blank canvas** use a private folder under `Recovery/Examples/` for snapshots and their collected assets.
They still require **Save As** for a permanent project folder, including after recovery.

### Standalone recordings

The native import API accepts mono or stereo WAV and [FLAC formats supported by Claxon](audio-engine.md#preparing-recordings).
Use WAV for 32-bit recordings. Each import receives a fresh asset ID.
Two files called `take.wav` occupy different directories. A second consumer of an existing take shares its ID and bytes.

```mermaid
flowchart LR
    A["Instrument A · Attack 40 ms"] --> X["Assets/a/take.wav"]
    A --> Y["Assets/b/take.wav"]
    B["Instrument B · Attack 25 ms"] --> X
```

The example abbreviates UUIDs. The manifest keeps `schemaVersion = 1`.
A standalone asset has `kind: "recording"`, an empty `patches` list, `id`, `path`, `bytes` and `checksum`.
Audio Players and unassigned Instruments list loaded asset IDs once in `recordings`.
Loading an SFZ patch clears that Instrument list. VST3 Instruments reference an installed plugin.
[Sampler layers](#sampler-data) refer to the same asset type directly. Playback settings belong to each consumer.
An empty list is omitted, preserving the [SFZ-only fixture](../crates/storage/tests/fixtures/sfz-v1.json).
Older applications reject the new asset kind. Missing IDs, duplicate bindings and unreferenced recordings are structural errors.

1. On a file worker, use `ProjectFiles::collect_recording` on a candidate copy of the active file state.
   Check the source size and SHA-256 against the staged copy. [Validate the audio](audio-engine.md#preparing-recordings) there.
2. Use `SetRecordings(node_id, recording_ids, new_assets)` to replace the node's list, or a layer command for a Sampler.
   Combine new imports and consumer edits into one command. Discard failed or stale candidates.
   Check the new recording by asset ID. Retain the complete report, including unresolved files on the same node.
3. Resolve recordings through `ProjectFiles::check` and `DependencyReport.recordings[asset_id]` from the first read.
   Save publishes under `Assets/<recording-id>/<filename>`. A missing published file stays missing until repaired.
4. Removing the last consumer drops the manifest entry. Save As keeps hidden copies available to Undo and Redo after moving the previous folder.
5. A missing or corrupt recording lists all affected nodes. Locate verifies the candidate's bytes and format before replacement.
   Recheck withholds both recording and SFZ paths while any dependency remains unresolved.

[Portable recording checks](verification/storage.md#standalone-recordings) cover offline relocation and a separate handoff procedure for a second Mac.

### Sampler data

**Use a Diva build with Sampler support to open and save these projects.**
Older schema 1 builds can silently ignore `sampler` and show an empty Instrument.
This can happen when an Audio Player also uses every recording and the project has no layer automation.
Saving from such a build can erase the mappings. Keep a separate copy before trying an older build.

An Instrument with a `sampler` object stores its recording references in `sampler.layers`. This form excludes an SFZ patch and the separate `recordings` list.
Other Instruments omit `sampler`. An empty Sampler has an empty layer array.
Each [layer](sampler.md#editing-and-persistence) has a project-unique ID and refers to one Recording asset ID.
Several layers may use the same asset. Deleting the last layer leaves an empty Instrument and releases any unshared recording.

| Key | Stored value |
| --- | --- |
| `id`, `recording` | Layer and asset IDs |
| `root`, `keys`, `velocity` | MIDI root, two inclusive key bounds and two inclusive velocity bounds |
| `start`, `end` | Nonnegative native frame positions, end exclusive |
| `loopRange` | Optional forward loop containing `start`, `end` and `crossfade` in frames |
| `controls` | `tune` in cents, `layerGain` in dB, `ampDecay` in milliseconds and `sustain` in percent |
| `sync` | Optional [timing map](#musical-timing). New layers store `{"ampDecay": [3, 64]}`. A missing entry preserves Free milliseconds and existing Free curves. |

`AddSampleLayer`, `EditSampleLayer` and `DeleteSampleLayer` operate on a single Instrument. New imports travel in the same command as their binding.
A layer target includes the Instrument ID, layer ID and parameter. Removing a layer removes its curves. Undo restores those identities.
Use `ProjectFiles::collect_recording_with_info` to initialize a layer from the frame count of the staged copy.
A missing recording lists each affected Instrument once. A region outside a verified file blocks playback and export but keeps the waveform available.
Repair the region in the Sampler. Locate is for missing or damaged files.
Replacing a recording keeps that layer’s mode, physical values, curves and overrides. Only `ampDecay` accepts a layer division.

### Audio Player data

An Audio Player can store `audioLoops`, keyed by loaded recording ID. Omission keeps every binding in one-shot mode.
Each entry records `enabled`, `start`, `end` and `smooth`. Bounds are native source frames with an exclusive end.
An enabled region must fit the decoded file. Removing the binding drops its settings. Undo restores them.
An Audio Player can store `audioWarps` independently, also keyed by loaded recording ID. Omission keeps playback at its original speed.
Entries contain `enabled`, `sourceBpm` and `firstBeat`, a native frame index. Removing the binding drops both its Loop and Warp settings.
`offsetNanos` measures elapsed source time from the [effective source origin](audio-warp.md#timing), including complete turns after a left trim.

An `audioPlayer` node owns its list of loaded recording IDs. Its single row uses the optional top-level `audioPlacements` array.
An empty array is omitted. Existing MIDI `placements` keep their original representation.

| Audio placement field | Meaning |
| --- | --- |
| `id` | Immutable placement ID |
| `player` | ID of the owning Audio Player |
| `recording` | Asset ID present in that player's `recordings` |
| `start`, `duration` | Nonnegative song start and positive musical window in bars |
| `offsetNanos` | Unsigned source offset in nanoseconds, independent of tempo and device rate |
| `trimDelta` | Optional net left trim in bars, a signed reduced `Time` fraction. Absence means zero. |

A recording can have several placements. Each window is independent. A left trim can advance past file end into silence.
Changing one placement's recording resets its offset and trim. Undo restores all three fields.
Waveforms, decoded audio and the idle choice for the next placement stay outside the manifest.
See [recording gestures](workspace.md#place-a-recording) and [round-trip checks](verification/audio-player.md).

#### Reversible left trims

Playback and export read only `offsetNanos`. The editor uses `trimDelta` to preserve the exact musical displacement across saves, moves, copies and repeats.
A right trim leaves both values intact. A new manual offset or meter clears the displacement and preserves the selected source time.
Changing the song tempo also clears the displacement for unwarped placements. A Warp edit clears it when the effective source seconds per bar change.
A placement saved with only `offsetNanos` starts with that value as its base.
A trim of 1.25 bars uses `"trimDelta": {"num": 5, "den": 4}`. Both components are signed 64-bit integers. The denominator must be positive.

```text
nanos(bars)     = round(bars × sourceSecondsPerBar × 1,000,000,000)
baseNanos       = offsetNanos − nanos(trimDelta)
nextDelta       = trimDelta + (newStart − start)
nextOffsetNanos = baseNanos + nanos(nextDelta)
```

Use the [renderer's exact tempo ratio](audio-engine.md#audio-player-scheduling). Round the total displacement once per edit, with half nanoseconds rounded away from zero.
Reject a base or result outside the unsigned 64-bit range. Reject negative displacement from a zero base even at subnanosecond precision.
Omit a zero displacement. A positive displacement below half a nanosecond still counts toward the next trim.
Fully revealing a manually entered offset establishes a new zero base.

The musical reference point is `start − trimDelta`. For a zero base, this is the original source edge.
Stop at song zero if the source begins before the song. Keep any source time that still precedes that point.
For a nonzero base, preserve a neighboring edge if the distance to the reference point converts to exactly the base nanoseconds.
Otherwise subtract the exact duration if its reduced denominator is at most 10¹².
The full binary tempo ratio can exhaust the signed 64-bit time format even for a short manual offset.
For larger denominators, try twelve decimal places in bars, then nine and six if necessary.
At 40 BPM in 255/4, half a 10⁻¹² bar step is under 0.2 ns. Every faster bar gives a smaller error.
Accept only a duration that converts back to the exact base nanoseconds. If no candidate fits, keep the current edge.

For example, revealing a 10 ms offset at 123.45 BPM in 4/4 extends the window by 823/160000 bars.
That fraction preserves the source nanosecond and leaves room for a move, repeat or selection loop.

### Canvas positions

The [canvas grid](workspace.md#canvas-grid-and-node-alignment) keeps schema version 1.
Store the top-left corner in the existing `x` and `y` fields in canvas units. Derive frame dimensions from node kind and input count.
The **Snap to nodes** preference stays on the Mac. Guides belong only to the current gesture.

When opening a validated project, round each coordinate to the nearest multiple of 12 before starting the editor session.
A tie at six units rounds away from zero. The initial layout is clean and has no undo entries.
The next saved revision includes the adjusted positions. Reopening that save preserves every coordinate.
Closely spaced frames may overlap after rounding. Keep the original node order, groups, routing and musical data.

## Stereo WAV

Use the [same renderer](audio-engine.md#one-block-of-audio) as playback in an isolated offline instance. Export a committed snapshot of the stereo Master after its gain and optional [limiter](verification/master-limiter.md). Include current routing, mute, solo, pre/post sends, effects and active or overridden parameter values. Exclude audition, metronome and display processing.

| Option | V1 behavior |
| --- | --- |
| Range | Full song, loop bounds even when disabled, selection span including gaps, or custom start and exclusive end. Selection sets time only. All audible rows participate. |
| Defaults | Prefer selection, then enabled loop, otherwise full song. Use 48 kHz, 24-bit PCM, no normalization and zero tail. |
| Rate and format | 44.1 or 48 kHz. Interleaved stereo RIFF/WAVE, little-endian 16/24-bit PCM or 32-bit float. |
| Start | Start from reset processors. Evaluate controls at the boundary. Include MIDI onsets at start. Omit earlier onsets and preroll. Read active recordings from the matching source frame. Render the export range once regardless of transport loop state. Honor enabled source loops. |
| End | Exclude onsets at end. Release held notes and stop reading recordings there. With zero tail, stop exactly there. Otherwise render releases and effects for 0–30 additional seconds, holding final controls. |
| Peak | Optional normalization uses the maximum absolute sample over both channels to reach −1 dBFS. Leave silence unchanged. This later gain can raise the encoded true peak above the limiter ceiling. |
| WAV measurement | Show the Master peak before normalization and PCM saturation. Report gated integrated LUFS, maximum true peak in dBTP and maximum sample peak in dBFS for the encoded output, including any tail. |
| Clipping | Warn on silence or unnormalized PCM peaks above 0 dBFS. Allow cancel or explicit continuation. Round PCM to nearest representable sample with saturation. Float preserves overs. Limiting follows the project’s Master setting. |
| Destination | Suggest Exports and the project name. Let the musician choose the path. Confirm replacement, show progress and allow cancel. |

Reject empty or reversed bounds, times outside the song, unresolved resources and sizes beyond RIFF capacity before writing. Round total duration including tail to the nearest frame. Align processing latency before trimming. Abort on nonfinite samples or I/O failure. Write a temporary file and publish only a complete result. Existing output and the project stay intact on failure.

**Acceptance** · At 120 BPM in 4/4, bars [1, 3) at 48 kHz produce 192,000 stereo frames. A 0.5 s tail adds 24,000. Confirm the first attack, absence of the bar 3 onset, preserved delay, channel balance, peak and header. Reopen the moved project without its original library and repeat the render.
