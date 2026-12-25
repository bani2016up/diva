# Preview a Groove from the Oscillator

## Workflow prototype

Start with a straight drum pattern. Select just the hats for a tighter comparison, or leave the selection empty for the whole phrase.

```text
Oscillator → Notes → Grooves…
┌─ Library ──────────────────────────────┐
│ Grooves      Search Grooves            │
│                                        │
│ ★ Swing      Swing           1/8 ★     │
│ Recent       Push & Pull    1/16 ☆     │
└────────────────────────────────────────┘
                  ↓  Return
┌─ Groove preview ───────────────────────┐
│ Template    Swing      Push & Pull     │
│ Amount      ━━━━━━━━━━━○────────── 50% │
│ Original    Preview                    │
│                     Cancel    Apply    │
└────────────────────────────────────────┘
```

| Library route | How it reads | Decision |
| --- | --- | --- |
| Add node → MIDI FX → Groove filter | Suggests inserting a processor and requires choosing a target after the search. | Reject. A Groove needs a phrase. |
| Oscillator → Notes → Grooves | Carries the pattern and selection into a dedicated Library section. Return starts a preview. | Use this route. Keep pins, recent choices and search within the current action. |

The preview plays through the same graph as the source. Compare it with the original without writing notes or project history.
Cancel restores the source. Apply writes the audible timing and velocity into one pattern edit.
A portable project stores the resulting exact notes. Reopening requires no Groove files or extra playback processor.

All placements sharing that pattern use the same edit, including trimmed and rate-adjusted placements.
Choose **Make independent** before editing one placement. Each source bar starts a fresh template, even when playback starts halfway through a bar.

## Straight phrase and two original templates

Here are the first five hits of a 4/4 drum phrase at 120 BPM and 48 kHz. Each cell gives the attack frame and velocity at 100%.

| Template | Downbeat | 1/16 | 1/8 | 3/16 | Quarter |
| --- | --- | --- | --- | --- | --- |
| Straight | 0 · 90 | 6,000 · 90 | 12,000 · 90 | 18,000 · 90 | 24,000 · 90 |
| Swing | 0 · 90 | 8,000 · 90 | 16,000 · 80 | 20,000 · 80 | 24,000 · 90 |
| Push & Pull | 0 · 90 | 5,000 · 98 | 13,000 · 84 | 18,500 · 95 | 24,000 · 90 |

- **Swing** repeats every two eighths. Timing offsets in eighths are 0 and +⅓. Velocity offsets are 0 and −10.
- **Push & Pull** repeats every four sixteenths. Timing offsets in sixteenths are 0, −⅙, +⅙ and +¹⁄₁₂. Velocity offsets are 0, +8, −6 and +5.

Amount scales both offsets from 0% to 100%. At 50% the second eighth of Swing lands at frame 14,000 with velocity 85.
Timing interpolates between adjacent steps. Moving both ends of a gate keeps touching notes together.
Velocity uses the closest step, with ties going to the earlier one. Round the signed change to the nearest integer and clamp velocity to 1–127.

Eighths and sixteenths keep their musical durations across meters. Each downbeat stays fixed, including after a partial cycle in 7/8.
The last unmatched eighth of Swing stays straight. Timing follows the pattern's source clock before placement trimming and playback rate.
