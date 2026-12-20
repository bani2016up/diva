# Delivery and acceptance proposal

The goal is to let an orchestrator coordinate independent GitHub issues from a shared product definition. This is a draft workflow. It grants no permissions and creates no issues, branches, worktrees, CI jobs or automations.

## Candidate work packages

The IDs below are local planning references. The first milestone is one playable phrase with a beginning and an end. The next is a short arrangement with independent sections.

| ID | Outcome | Depends on | Acceptance evidence |
| --- | --- | --- | --- |
| D1 | Review the canvas and timeline mockup | Product brief | A musician traces a path, changes a pattern and identifies when it plays |
| D2 | Validate Rune on macOS and choose audio libraries and performance budgets | Owner discussion and [comparable trials](technical-stack.md#evidence-for-the-stack-decision) | Decision record with evidence, constraints, rejected options and remaining risks |
| D3 | Specify time, event, port and routing contracts | D1, D2 | Worked examples including overlap, invalid connections, note release and seeking |
| D4 | Schedule a finite pattern | D3 | Event log matches expected starts, durations and velocities across buffer boundaries |
| D5 | Render one local [SFZ Instrument](instruments.md) through Master | D3 | A known pattern produces sound. A missing sample preserves the working graph. Removing the route leaves silence after tails end. |
| D6 | Edit one connected phrase in a native workspace | D3 | A musician enters notes, connects compatible ports and moves a node without changing event times |
| D7 | Play the integrated phrase | D4, D5, D6 | Each placement plays once. Copy it for another entrance. Capture audio and interaction measurements. |
| D8 | Arrange multiple Oscillators and Instruments | D7 | Reuse a [project pattern](signal-model.md#project-midi-patterns) on two rows. Verify shared edits, independent duplication, trimming and [expected starts and gaps](signal-model.md#placement-examples). |
| D9 | Connect standalone effects on the canvas | D7 | Compare dry and processed output. Verify effect order and shared inputs. Grouping and ungrouping preserve every route. |
| D10 | Inspect a signal and color a branch | D7 | Compare two connections. An override survives a default change. Recoloring leaves audio unchanged. |
| D11 | Split one input into effect and remainder, then recombine in Blender | D9 | Compare the unity sum with the input. Verify bypass, a two-stage chain, independent gains and rejection of a second input. |
| D12 | Insert an Arpeggiator | D8, core review | A held chord becomes ordered notes. Bypass restores the chord without hanging notes. |
| D13 | Edit a graph parameter over time | D8, D9 | Seek to bar 11 in the [Volume example](signal-model.md#parameter-curves). Verify −8 dB. Edit from both views and check that routing and note timing stay fixed. |

```mermaid
flowchart LR
    D1 --> D3
    D2 --> D3
    D3 --> D4 --> D7
    D3 --> D5 --> D7
    D3 --> D6 --> D7
    D7 --> D8 --> D12
    D7 --> D9 --> D11
    D7 --> D10
    D8 --> D13
    D9 --> D13
```

D4, D5 and D6 can proceed in parallel once the shared contracts and test fixtures are stable. D7 integrates all three. No release date or overnight completion is assumed.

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

**Given** · A two-bar Oscillator starts at bar five and feeds an Instrument connected to Master.

**When** · I drag the Instrument to a new canvas position.

**Then** · Both connections follow the Instrument. The Oscillator keeps its placement. The routing and parameter curves stay unchanged.

**Recovery** · Cancel a drag. The Instrument returns to its initial position and retains both connections.

**Evidence** · Compare event logs, graph connections and a before/after recording of the interaction. Retest while playing if live edits are in scope.

**Excluded** · Changing pattern start, duration, timing rules or port types.

## Future orchestration

1. Read the brief, approved decisions, acceptance criteria and current GitHub issue state. Flag contradictions before scheduling dependent work.
2. Select ready issues with disjoint ownership. Serialize shared contract changes and integration work.
3. With explicit authorization, give each worker a Git worktree and a branch named `<type>/<short-kebab-case-description>`. Worktrees share one repository. Each has its own files and checkout.
4. Give each worker its issue, base revision, allowed changes, fixtures, verification commands and handoff requirements. Require small local commits.
5. Review the diff and evidence. Integrate in dependency order, rerun checks on the combined revision and update GitHub only within granted permissions.
6. Summarize accepted, failed and blocked work with commit IDs, issue links and next decisions. Stop at unresolved product decisions or permission boundaries.

Before enabling an unattended run, agree on allowed GitHub actions, branch and merge policy, automated checks, time and resource limits, and which reviews need a person. Keep VST hosting outside this queue.
