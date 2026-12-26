# Project contract and test evidence

The [decision index](../decisions.md) assigns behavior to the [project](../project.md), [signal](../signal-model.md) and [workspace](../workspace.md) contracts.
The `diva-domain` crate owns the editable model. The adapter passes each confirmed edit to a `Session` as one `Command`.
The renderer receives immutable `Arc<Project>` snapshots. Files and audio processors live outside this crate.

## Adapter contract

Use `diva_domain::*`. An `Id` is a copyable, opaque UUID string. A `Time` counts zero-based bars as a reduced signed rational.
Use `Time::new(numerator, denominator)` for known valid constants, `Time::checked(numerator, denominator)` for untrusted input and `Time::bars(count)` for whole bars.
All model relationships use IDs. Ordered vectors preserve creation and input order.

Create a draft with `Project::new(name)`. Use `Session::new(project)?` to validate it and begin editing.
Use `session.execute(command)?` for direct edits or `session.prepare(command)?` for a gesture or asynchronous patch preflight.
Preview with `prepared.project()` and commit with `session.commit(prepared)?`. Drop a preview to cancel it.
Successful edits return `true`. A no-op returns `false`. A failed edit leaves both history stacks intact.
The session exposes `project()`, `snapshot()`, `revision()`, `mark_saved(revision)`, `is_dirty()`, `undo()`, `redo()`, `can_undo()` and `can_redo()`.

The command variants below are grouped by their editing context.

```rust,ignore
Compound(Vec<Command>)
RenameProject(String)
SetTempo(f64)
SetMeter(Meter)
SetLoop(LoopRange)
SetScale(Scale)
SetMetronome(Metronome)

AddNode(Node)
DeleteNode(Id)
RenameNode(Id, String)
MoveNode(Id, f64, f64)                        // Absolute canvas coordinates.
SetColor(Id, u8)
SetPatch(Id, Patch, Vec<Asset>)             // Instrument, prepared patch and collected files.
SetRecordings(Id, Vec<Id>, Vec<Asset>)      // Consumer, ordered recording IDs and new files.
Connect(Connection)
Disconnect(Id)
SetDisplay(Id, Option<SignalDisplay>)
AddGroup(Group)
RenameGroup(Id, String)
SetGroupColor(Id, u8)
ResizeGroup(Id, f64, f64)                    // Right and bottom padding.
MoveGroup(Id, f64, f64)                      // X and Y deltas.
Ungroup(Id)

AddPattern(Pattern)
RenamePattern(Id, String)
AddNote(Id, Note)                            // Pattern and note.
EditNote(Id, Note)                           // Pattern and replacement with the same note ID.
DeleteNote(Id, Id)                           // Pattern and note ID.
EditNotes(Id, Vec<Note>)                     // Replace by ID in project order, then validate the whole phrase.
DeleteNotes(Id, Vec<Id>)                     // Remove existing note IDs in one revision.
AddPlacement(Placement)
PlaceRange(Id, Id, Time, Time)                // Oscillator, pattern, start, exclusive end.
MovePlacements(Vec<Id>, Time)                // Signed song-time delta.
CopyPlacements(Vec<Id>, Time)
DeletePlacements(Vec<Id>)
Repeat(Id)
MakeIndependent(Id)
ReplacePattern(Id, Id)                       // Keep any slice that fits the replacement, including an extended shared pattern.
Trim(Id, Time, Time)                         // New start and exclusive end in song time. Grow the pattern if required.
SetRate(Id, Time)                            // 1/2, 1 or 2.

SetValue(Target, f64)                       // Physical value. Selects Free on a timing control.
SetDivision(Target, Division)               // Musical duration. Selects Sync on a timing control.
AddCurve(Target)
SetPoint(Target, Time, f64)                  // Update the outgoing value at that time or insert.
InsertPoint(Target, Time, f64)               // Add an outgoing endpoint. Stepped targets use SetPoint.
MovePoint(Target, Id, Time, f64)
DeletePoint(Target, Id)
SetCurveVisible(Target, bool)
RemoveCurve(Target)
ResumeAutomation(Option<Target>)             // None restores all, including hidden rows.
```

`AddNode` adds a bare node. Compose it with `AddPattern` and `AddPlacement` for a ready-to-edit Oscillator.
An Instrument receives its next palette color on addition. Combine `SetColor` with `AddNode` for an explicit choice.
`Group::new(name, color, members)` creates a frame with zero extra padding. Group fields are `id, name, color, members, right, bottom`.
`SignalDisplay` has `SpectrumPeak, Spectrum, Peak, Wire`. A connection's `display: Option<SignalDisplay>` uses `None` to inherit the local default.

`Project.scale` is `Scale { enabled: bool, root: u8, mode: Mode }`. Root zero means C.
`Mode` has `Major, Minor, Dorian, Phrygian, Lydian, Mixolydian, Locrian`.
`Project.metronome` is `Metronome { enabled: bool, rhythm: Rhythm }`. `Rhythm` has `Auto, Eighths, Sixteenths`.

Use `Project.node(id)`, `.connection(id)`, `.placement(id)`, `.pattern(id)`, `.curve(target)` and `.group(id)` for optional references.
`Project.master()` returns a reference in a validated project. `Project.value(target, time)` resolves the effective value in processor units.
`Project.control_value(target, time)` returns a whole-note fraction in Sync and a physical value in Free.
Use `Project.division(target, time)` for the effective Sync choice. `Division::try_from([1, 12])` constructs an eighth-note triplet.
Point commands take `division.fraction()` on [Sync curves](../project.md#musical-timing). Free points use the original physical units.
`Project.branch_color(node_id)` returns a palette index for a single source. Shared paths and Master return `None`.
`Project.branch_instruments(node_id)` returns each Instrument once in project order. MIDI traversal follows outputs, and audio traversal follows inputs.
`Project.active_placement(oscillator_id, time)` returns the scheduled slice. `Placement.source_time(time)` maps it to the pattern.
`Project.selection_span(&[Id])` returns the earliest start and exclusive end. `Project.uses(pattern_id)` counts placement references.

## Decisions

- The native manifest stores `Time` as `{"num":5,"den":7}`. Validation rejects noncanonical fractions. Arithmetic uses wider intermediates before reducing.
- The opaque ID format is UUID v4. Port keys use `Out` for a single output or `A` and `B` for Splitter.
  Incoming ports are zero-based. MIDI Combiner has inputs 0 and 1. Audio summing nodes retain connection order at input 0.
- A new Instrument can remain unassigned while the musician wires it. The patch selector controls its first sound.
- A curve stores its original base and one initial point at bar 1. A manual override is present only while automation is inactive.
  A continuous curve keeps two points at a shared time in incoming, outgoing order. The dragged point keeps its ID. Stepped targets replace the destination.
  `BendSegment` edits the outgoing span by point ID. Validation rejects malformed bends, terminal bends and nonzero shapes on vertical or stepped segments.
  `Curve::stepped()` includes every Sync curve. An override in the other mode leaves the stored interpolation rule intact.
- A single dispatcher validates compound commands against the final candidate. Its reversible command records retain changed spans and previous settings.
  A placement may precede its pattern within a compound edit. A pending trim extends the source when that pattern arrives.
  The [history tests](../../crates/domain/tests/history.rs) cover both a shortened slice and a longer shared source in nested edits.
  A temporary unrepresentable source end may be corrected inside that compound. The final trim must fit before commit.
  Undo exchanges those spans with the current values to construct Redo. A later edit cannot reuse an ID retired by a previous command.
- A gesture or asynchronous patch operation can commit only against its original immutable revision. Closing the preview cancels it.

## Test evidence

The checks below ran on macOS 27.2 arm64 with Rust 1.100.1. Reproduce with `cargo test -p diva-domain`.
The development run used a separate target directory to avoid waiting on concurrent Rune compilation.

| Test target | First failing check | Result after implementation |
| --- | --- | --- |
| `time` | `Time` import missing | 3 passed. Fractions, signed deltas, wide arithmetic and malformed input. |
| `model` | `Param` import missing | 6 passed. Defaults, JSON round-trip, registration, interpolation, queries, palette and scales. |
| `validation` | `Project::validate` missing | 8 passed. Structural corruption, typed routing, class solo, group and asset references. |
| `validation` review | Duplicate source ID caused an underflow. A feedback cycle blamed an unrelated Master input. | Both failures reproduced. All 10 tests passed after guarding IDs and tracing blocked paths. |
| `history`, `editing`, `routing`, `automation` | `Command` import missing in each target | 18 passed. Atomic edits, stable IDs, preview cancellation, late saves, arrangement, graph cascades and overrides. |
| Independent D3a review | Nested disconnect/reconnect, node-kind swaps, note-to-placement identity reuse and mismatched shared definitions passed validation incorrectly. | 3 regression tests failed first. Each command now checks new identities against the original revision, including nested commands. |

All 40 tests passed together. `cargo clippy -p diva-domain --all-targets -- -D warnings` passed.
This tests the project contract without an audio device. Native delivery checks use the engine and desktop adapters separately.


The shared processor label check initially failed on a missing branch query.
Its test covers a MIDI fan-out, an Arpeggiator, a shared return, Master and a disconnected processor.
All 41 domain tests and strict Clippy passed after the change. Independent review confirmed the traversal shared by labels and colors.


### Automation passages

Run `cargo test -p diva-domain --test passages` and `cargo test -p diva-engine -p diva-desktop automation_passage`.
The [domain checks](../../crates/domain/tests/passages.rs) sample both sides of the edit, including a cut inside a bend.
They cover boundary collisions, timed switches, Undo, persistence, invalid ranges, overlap and incompatible targets.
The [renderer test](../../crates/engine/src/render_tests.rs) compares all 384,000 frames of a repeated four-bar transition after reopening at buffer sizes 63, 256 and 1,024.
Fractional boundary tests check the untouched frames before and after the edit at both 44.1 and 48 kHz.
The [editor tests](../../crates/desktop/src/tests/automation.rs) exercise pointer selection, keyboard edits, preview and cancellation.
