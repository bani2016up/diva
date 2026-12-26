# Delivery and acceptance

Use the [V1 decision index](decisions.md#source-of-truth) for product rules. This page defines acceptance and a proposed sequence. It grants no permissions and creates no issues, branches, worktrees, CI jobs or automations.

## Candidate work packages

The IDs below are local planning references. The first milestone is one playable phrase with a beginning and an end. The V1 milestone is a complete song that survives transfer and exports to WAV. D1–D3 have no recorded sign-off yet.

| ID | Outcome | Depends on | Acceptance evidence |
| --- | --- | --- | --- |
| D1 | Review the canvas and timeline mockup | Product brief | A musician traces a path, changes a pattern and identifies when it plays |
| D2 | Validate Rune on macOS and choose audio libraries and performance budgets | Owner discussion and [comparable trials](technical-stack.md#evidence-for-the-stack-decision) | Decision record with evidence, constraints, rejected options and remaining risks |
| D3 | Freeze model, command, file, timing, processor and port contracts | D1, D2 | Shared Rust interfaces, schema and fixtures, reproducible checks, reference log below and [failure rules](audio-engine.md#transport-boundaries) |
| D3a | Establish the project model, validation, Command dispatcher and history before the first editor | D3 | Undo and redo compound edits with identical IDs. Reject invalid mutations without changing either stack. |
| D4 | Schedule a finite pattern | D3a | Event log matches expected starts, durations and velocities across buffer boundaries |
| D5 | Render one local [SFZ Instrument](instruments.md) through Master | D3a | A known pattern produces sound. Attempting to replace a patch with a missing sample preserves the working graph. Removing the route pauses and clears voices. |
| D6 | Edit one connected phrase in a native workspace | D3a | Verify [piano roll](workspace.md#piano-roll) duration, audition events, snap, velocity, octave limits and shortcuts. Move the Instrument without changing any event times. |
| D7 | Play the integrated phrase | D4, D5, D6 | Use a two-bar song fixture. Each placement plays once. Verify loop, Stop, seek, audible note entry and playback priority. Capture audio and interaction measurements. |
| D8 | Arrange multiple Oscillators and Instruments | D7 | Reuse a [project pattern](signal-model.md#project-midi-patterns) on two rows. Verify Make independent, trimming, rates, [gaps](signal-model.md#placement-examples) and all-or-nothing moves across rows. Curves stay fixed. |
| D9 | Connect standalone effects on the canvas | D7 | Compare dry and processed output. Verify effect order and shared inputs. Grouping and ungrouping preserve every route. |
| D10 | Inspect a signal and color a branch | D7 | Compare two connections. An override survives a default change. Recoloring leaves audio unchanged. |
| D11 | Split one input into effect and remainder, then recombine in Blender | D9 | Compare the unity sum with the input. Verify bypass, a two-stage chain, independent gains and rejection of a second input. |
| D12 | Route MIDI Combiner and Arpeggiator | D8 | Test [Overlap](signal-model.md#overlap), touching intervals, mute during overlap, bypass, and rejection of a second direct Instrument input. |
| D13 | Automate every registered musical parameter | D8, D9, D11, D12, D15 | Check −8 dB at bar 11 and −15.75 dB at 9.1.2. Verify stepped toggles, manual override, hidden rows, global restore and removal. |
| D14 | Save, move, validate and reopen a project | D3a, D5 | [Manual projects](project.md#manual-projects) round-trip with the original library offline. Missing dependencies block Play and export. Interrupted save preserves the old revision. |
| D15 | Mix and inspect stereo paths | D9, D10 | Test pan extremes, mute and solo, independent Pre/Post sends, wet shared return, Master headroom and clipping. |
| D16 | Export stereo WAV | D13, D14 | Compare [frames, peaks, tails and formats](project.md#stereo-wav) against the offline renderer. Cancel without replacing an existing target. |
| D17 | Complete a personal MIDI song | D16 | Arrange distinct sections. Undo and redo across editors. Move the complete project, reopen on a compatible Mac and deliver a WAV. Record listening and performance results. |

```mermaid
flowchart LR
    D1 --> D3
    D2 --> D3
    D3 --> D3a
    D3a --> D4 --> D7
    D3a --> D5 --> D7
    D3a --> D6 --> D7
    D3a --> D14
    D5 --> D14
    D7 --> D8 --> D12 --> D13
    D7 --> D9 --> D11 --> D13
    D7 --> D10 --> D15 --> D13
    D9 --> D15
    D8 --> D13
    D9 --> D13
    D13 --> D16
    D14 --> D16 --> D17
```

D4, D5 and D6 can proceed in parallel once D3a passes. D7 integrates all three. Every later package must verify history and file round-trip for its data. D17 repeats the checks on the combined revision.

## Native canvas grid

The [workspace](workspace.md#canvas-grid-and-node-alignment) defines the interaction.
The [project contract](project.md#canvas-positions) covers existing positions. The HTML study still allows free placement.

### Implementation

1. **Grid and frames.** [Geometry](../crates/desktop/src/canvas/geometry.rs) rounds each frame up to whole cells after counting inputs.
   Ports, cables, hit testing, group bounds and Fit share these rectangles.
   The [canvas](../crates/desktop/src/canvas.rs) paints dots every 24 units at working zoom and caches the pattern across pans.
   Placement, drags and opening a project use 12-unit steps. Both examples align each Oscillator output with its Instrument input.
   When dots would fall less than 15 screen points apart, the canvas doubles the visible spacing until the dots are legible.
2. **Initial layout.** [Workspace::for_project](../crates/desktop/src/main.rs) rounds coordinates before creating the session for a blank project, an example or an opened file.
   In [Night Drive](../crates/library/src/night_drive.rs), Delay at y = 24 and Reverb at y = 216 leave one cell between their 168-unit frames.
3. **Insertion.** [Pointer placement](../crates/desktop/src/canvas/insert.rs) searches for a free grid position near the captured point.
   [Automatic placement](../crates/desktop/src/canvas/nodes.rs) checks clearance after rounding and again after each obstacle.
   This also covers [Arpeggiator insertion](../crates/desktop/src/canvas/routing/inspector.rs) on a cable.
4. **Drag.** [Node](../crates/desktop/src/canvas/graph.rs) and [group](../crates/desktop/src/canvas/groups.rs) drags use total pointer travel and the initial zoom.
   [Movement](../crates/desktop/src/canvas/alignment.rs) captures the committed frames once and excludes moving nodes.
   [Workspace::gesture](../crates/desktop/src/editor.rs) previews and commits the same resolved command.
5. **Alignment.** The solver considers the nearest half-cell position and at most one neighbor per axis.
   It favors matches on both axes, then the shorter move from the pointer target, then the lower target ID.
   The overlay draws only matches satisfied by the preview. Control changes take effect even with the pointer still.
   [Local preferences](../crates/desktop/src/audio/output.rs) default to enabled when an older settings file omits `snapToNodes`.

### Reference and tolerance

The interaction follows Figma Design's [Snap to objects](https://help.figma.com/hc/en-us/articles/360039956914-Adjust-alignment-rotation-position-and-dimensions)
and [equal spacing guides](https://www.figma.com/blog/figmatip-roundup-5-0/).
[FigCraft's independent measurements](https://github.com/storytold/figcraft/blob/main/docs/ui-parity.md) place Figma's object threshold between 4.4 and 4.6 screen pixels at 100% and 200%.

Diva always keeps the frame on the grid. An aligned position can attract a drag up to **4.5 screen points beyond the midpoint** between positions.
The extension is capped at one quarter of the 12-unit step so each neighboring position remains reachable at Fit.
This is Diva's adaptation of the measured tolerance. Direct side-by-side testing of Figma's tie-breaking and guide appearance remains open.

![Rune preview of Delay aligned with EQ and Reverb. Each gap measures 72 canvas units.](screenshots/node-alignment.png)

### Regression checks

| Check | Coverage |
| --- | --- |
| [Frame geometry and painting](../crates/desktop/src/canvas/geometry.rs) | Master grows from 192 × 288 to 192 × 312 at four inputs. Blender heights for two, three and four inputs are 216, 240 and 288. Both examples fit without overlaps. |
| [Camera](../crates/desktop/src/tests/retained.rs) | Pixel checks cover panned origins at 100%, 200% and 240%. Pan reuses the dot pattern. |
| [Creation](../crates/desktop/src/canvas/insert/tests.rs) and [history](../crates/desktop/src/tests/graph/movement.rs) | Check viewport edges, automatic placement, group offsets, cancellation, no-op movement and redo. |
| [Magnetic alignment](../crates/desktop/src/canvas/alignment/tests.rs) | Check both sides of the midpoint band at two zooms, competing targets, simultaneous axes, equal gaps, odd and even frame sizes and live Control changes. |
| [Project lifecycle](../crates/desktop/src/files/tests/lifecycle.rs) | Opening an off-grid fixture leaves the file and history untouched. Two saves and reopens preserve the rounded layout. |
| [Preferences](../crates/desktop/src/audio/tests/output.rs) | Toggle alignment, replace the project, reload settings and open a settings file without the new field. |

For a packaged check, drag **EQ 2** in Night Drive four screen points to the right at 1512 × 982 and Fit.
The center guide passes through Delay and Reverb. With **View → Snap to nodes** off, EQ 2 lands half a cell farther right.
Re-enabling alignment reproduces the first preview.

## Reference event log

Use 4/4, 120 BPM, 48 kHz, velocity scale 100%, rate 1×, no mute, loop, processors or offsets. Connect one Oscillator to one Instrument and then Master. Place the same one-bar pattern at bars 1 and 2. C4 starts on beat 1 for one beat with velocity 100. E4 starts on beat 3 for two beats with velocity 80.

| Absolute frame | Expected ordered events |
| ---: | --- |
| 0 | On 60, velocity 100 |
| 24,000 | Off 60 |
| 48,000 | On 64, velocity 80 |
| 96,000 | Off 64 then On 60, velocity 100 |
| 120,000 | Off 60 |
| 144,000 | On 64, velocity 80 |
| 192,000 | Off 64 once. No bar 3 onset. |

Compare 64, 127, 128 and 256-frame buffers and a variable sequence. Frame 96,000 falls at offset 115 in a 127-frame block and zero in a 128-frame block. At the final exclusive boundary flush releases even when no further samples are requested. Loop bars [1, 3) and expect a single On 60 after the final release. Seek to beat 4 of bar 1 and expect no E4 attack.

Also test the [MIDI merge cases](signal-model.md#overlap), invalid port matrix, stale events, forced overflow, a failed patch switch and a missing collected sample. Log versioned inputs, expected result and observed result separately. These examples define checks. They do not claim a passing native run.

## Feature acceptance

| Stage | Required evidence to advance |
| --- | --- |
| Proposed | One user outcome, links to the relevant brief and design, and explicit exclusions |
| Ready | Dependencies resolved, example inputs and outputs, failure case, affected contracts, agreed performance criteria where relevant |
| In progress | One owner, scope of files and interfaces, known integration point and a reproducible check |
| Review | Small coherent commit, diff against the agreed base, checks with results, screenshots for UI or audio evidence for DSP |
| Verification | Combined build tested against the scenario, regression case and relevant performance budgets. Record manual listening or design review when needed. |
| Accepted | Reviewer confirms the criteria against the integrated revision. Link evidence and close the issue under the agreed GitHub policy. |

A failed check returns the issue to its owner with the exact failing operation, what still works and how to reproduce it. A blocked decision stays visible. Passing CI alone cannot establish subjective feel or sound quality.

### Example issue for D6

**Outcome** · As a musician, I can tidy the canvas while preserving my arrangement.

**Given** · An Oscillator reads a two-bar placement at bar 5 and feeds an Instrument connected to Master. Load a fixture with one Volume curve.

**When** · I drag the Instrument to a new canvas position.

**Then** · Both connections follow the Instrument. The Oscillator keeps its placement. The routing and parameter curves stay unchanged.

**Recovery** · Cancel a drag. The Instrument returns to its initial position and retains both connections.

**Evidence** · Compare event logs, graph connections and a before/after recording of the interaction. Retest during playback at D7. Moving a node must leave the sound uninterrupted.

**Excluded** · Changing pattern start, duration, timing rules or port types.

## Future orchestration

1. Read the brief, approved decisions, acceptance criteria and current GitHub issue state. Flag contradictions before scheduling dependent work.
2. Select ready issues with disjoint ownership. Serialize shared contract changes and integration work.
3. With explicit authorization, give each worker a Git worktree and a branch named `<type>/<short-kebab-case-description>`. Worktrees share one repository. Each has its own files and checkout.
4. Give each worker its issue, base revision, allowed changes, fixtures, verification commands and handoff requirements. Require small local commits.
5. Review the diff and evidence. Integrate in dependency order, rerun checks on the combined revision and update GitHub only within granted permissions.
6. Summarize accepted, failed and blocked work with commit IDs, issue links and next decisions. Stop at unresolved product decisions or permission boundaries.

Before enabling an unattended run, agree on allowed GitHub actions, branch and merge policy, automated checks, time and resource limits, and which reviews need a person. Include the [native VST3 host checks](verification/vst3.md) in the V1 workspace verification.
