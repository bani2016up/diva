# Preview a Groove from the Oscillator

## Choose, compare and apply

1. Open a pattern in an Oscillator. Select the notes to change, or clear the selection to use the whole phrase.
2. Open **Notes → Grooves…**. The Library opens in **Grooves** with search, pins and recent templates.
3. Choose **Swing** or **Push & Pull**. Click its row or press **Return** to open the preview.
4. Play from the marker or compare during playback. Switch templates, set **Amount** from 0% to 100%, and toggle **Original** and **Preview**.
5. Click **Apply** to commit the preview as one undoable edit. Click **Cancel** or press **Esc** to restore the source.

Each preview starts at 100%. The template and Amount always act on the original notes, so changing them never stacks timing or velocity offsets.
At 0%, the timing and velocity match the source. **Original** lets you hear the source while keeping the current Amount.
A preview that overlaps another note at the same pitch or extends past the pattern's end shows an error. Lower Amount or adjust the selection and try again.

```text
Oscillator Notes   →   Library Grooves   →   Groove preview   →   Apply
Selected or all        Search and pin        Original / Preview    One pattern edit
```

## Library route decision

| Library route | How it reads | Decision |
| --- | --- | --- |
| Add node → MIDI FX → Groove filter | Suggests inserting a processor and requires choosing a target after the search. | Reject. A Groove needs a phrase. |
| Oscillator → Notes → Grooves | Carries the pattern and selection into a dedicated Library section. Return starts a preview. | Use this route. Keep pins, recent choices and search within the current action. |

The preview plays through the same graph as the source. Saved notes and editing history reflect applied changes.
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

## Verify the same hits after reopening

The [WAV check](../crates/storage/tests/export/grooves.rs) uses the bundled Studio Kit closed hi-hat.
It compares the straight phrase with Swing and Push & Pull over two placements of the same pattern.
It checks the attack frames, velocities, Undo, and exact WAV samples after save and reopen.

```sh
cargo test --locked --offline -p diva-domain -p diva-desktop -p diva-storage grooves
```
