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

**Planned change.** The [workspace](workspace.md#canvas-grid-and-node-alignment) defines the interaction.
The [project contract](project.md#canvas-positions) defines how existing positions enter the editor.
Keep the HTML study and previously recorded release evidence intact.

### Implementation order

1. **Share the grid between painting and geometry.** In [canvas.rs](../crates/desktop/src/canvas.rs), center dots on transformed grid points.
   Keep the cached dot pattern and hide alternate rows and columns at distant zoom. Remove the loop that halves spacing above 42 screen points.
   In [geometry.rs](../crates/desktop/src/canvas/geometry.rs), round each required extent up to a whole cell after counting inputs.
   Use the same cell size for positions and dimensions. Keep ports, cables, hit testing, group bounds and Fit on the resulting rectangles.
2. **Prepare the initial layout.** Normalize positions once in [Workspace::for_project](../crates/desktop/src/main.rs) before creating the session.
   Cover blank projects, both examples and Open. Check the [Night Drive layout](../crates/library/src/night_drive.rs) explicitly.
   Rounding puts Delay at y = 48 and Reverb at y = 192. Two 168-unit frames then overlap by 24.
   Place them at y = 24 and y = 216 in the example for a one-cell gap. Keep user projects in their original order.
3. **Snap every insertion path.** For right-click and Shift+A, use the canvas point captured by `Insertion` in `canvas/insert.rs`.
   Subtract half the final size. Round viewport limits inward and obstacle offsets outward to whole cells.
   Recheck clearance at each candidate. Keep the title reachable when the frame exceeds the viewport.
   In [automatic placement](../crates/desktop/src/canvas/nodes.rs), snap before checking clearance. Round upward after each obstacle and check again.
   Cover toolbar actions, first-node shortcuts and [Arpeggiator insertion](../crates/desktop/src/canvas/routing/inspector.rs).
4. **Snap movement once per gesture update.** In [node_drag](../crates/desktop/src/canvas/graph.rs) and [drag_group](../crates/desktop/src/canvas/groups.rs), use total pointer travel and the initial zoom.
   Start from the committed geometry on every update. Preserve click selection, the drag threshold and group padding controls.
   Send the resolved `MoveNode` or `MoveGroup` command through [Workspace::gesture](../crates/desktop/src/editor.rs) for preview and release.
5. **Add magnetic alignment and guides.** Compare the moving bounds with stationary node frames independently on each axis.
   Consider matching edges, centers and equal gaps only at legal grid positions.
   Near the midpoint between dots, favor the aligned position within a small screen-space tolerance. Otherwise use the nearest cell.
   Resolve competing matches by distance, then stable node ID. Draw only matches satisfied by the final rectangle in a non-interactive canvas overlay.
   Read live Control state with `Tx::mods`. Expose the toggle in View and preserve it across project changes.
   Reuse [local preferences](../crates/desktop/src/audio/output.rs) and default the new field to enabled for existing settings files.

### Acceptance checks

| Check | Expected evidence |
| --- | --- |
| Frame geometry | Every node kind has four grid corners. Master with up to three inputs measures 192 × 288. With four it measures 192 × 312. Blender heights for two, three and four inputs are 216, 240 and 288. |
| Camera and rendering | Check Fit, 100%, 200% and 240% after panning across the origin. Verify dot centers, port targets and labels. Keep [pan cache tests](../crates/desktop/src/tests/retained.rs) green. |
| Creation and history | Exercise pointer placement near a viewport edge, automatic placement and insertion on a cable. Check negative coordinates and half steps. A move creates one undo step. Cancel and no-op preserve both stacks. Redo restores the preview and relative group positions. |
| Magnetic alignment | Compare equivalent drags in Figma Design and Diva at two zoom levels. Record capture and release distances, competing targets, simultaneous axes, equal gaps and Control changes mid-drag. Test incompatible centers separately. |
| Project lifecycle | Open an off-grid fixture without a write or dirty flag. Save and reopen twice. Check positions, IDs, routes and musical data. Verify both bundled examples have no overlapping nodes. |
| Independence | Toggle alignment and reopen another song. Check that the preference survives, grid movement stays active and timeline snap, piano roll snap and playback remain unchanged. |

Figma's [published behavior](https://help.figma.com/hc/en-us/articles/360039956914-Adjust-alignment-rotation-position-and-dimensions) leaves the magnetic tolerance and tie-breaking unspecified.
Calibrate them against the reference before claiming parity. Run the [workspace checks](../README.md#verify-the-build) and capture native screenshots after implementation.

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

Before enabling an unattended run, agree on allowed GitHub actions, branch and merge policy, automated checks, time and resource limits, and which reviews need a person. Keep VST hosting outside this queue.
