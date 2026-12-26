# Arpeggiator

Insert an Arpeggiator on a MIDI cable or add one from **Library → MIDI FX**.
Play a held note or chord in an Oscillator pattern. The Arpeggiator starts immediately and keeps stepping while input is active.

The style display illustrates a four-note pattern. Use its arrows or the Style menu to change the pattern.
The MIDI plots show the actual upstream and generated notes. The Restart light follows pattern starts at the playhead.

![A four-note chord and the resulting eighth-note pattern in the live Arpeggiator](screenshots/arpeggiator.png)

| Control | Behavior |
| --- | --- |
| Style | Up, Down, UpDown, DownUp, Up & Down, Down & Up, Converge, Diverge, Con & Diverge, Pinky Up, Pinky UpDown, Thumb Up, Thumb UpDown, Play Order, Chord Trigger, Random, Random Other, Random Once. Default Up. |
| Rate | Default Sync 1/8. Choose a musical division, including dotted and triplet divisions, or set Free from 1 to 6000 ms. |
| Gate | 1–200% of each step. Default 100%. Different pitches can overlap above 100%. A consecutive attack on the same pitch releases its previous gate first. |
| Hold | Default off. Keep the chord after its keys release. Play a new chord after releasing all keys to replace it. While a key stays down, add another pitch or replay a latched pitch to remove it. |
| Distance, Unit, Steps | After playing the original cycle, repeat it up to eight times at cumulative shifts. Distance is a signed value from −48 to +48. The defaults are +12 semitones and zero steps. Octaves and scale degrees are available. |
| Project scale, Root, Scale | Degree shifts use local C Major by default, or follow the project root and mode. For a shifted pitch between scale degrees, count from the lower degree. Skip results outside MIDI pitch 0–127. |
| Offset | Rotate the pattern by 0–127 steps. Default 0. |
| Groove, Amount | Straight, Swing, or Push & Pull. Amount is 0–100%. Defaults are Straight and 100%. Timing and accents use the same templates as [Oscillator grooves](grooves.md). |
| Retrigger, Interval | Off keeps the current clock through chord changes. Note restarts on a new attack. Beat restarts on the song grid at the selected bar or note interval. Default Off, with a one-bar interval. |
| Repeats | Play 1–64 complete passes through the original and transposed cycles. The default ∞ keeps stepping while active. A restart can begin another finite pass. |
| Velocity, Target, Decay, Reset velocity | Default Velocity off preserves incoming dynamics. When enabled, interpolate from each note's input velocity toward Target 0–127. Target defaults to 64. Decay defaults to Sync 1/2, or one second at 120 BPM. Free Decay accepts 1–60,000 ms. Zero velocity produces a silent step. Enable Reset velocity to restart the envelope with the pattern. |
| Bypass | Default off. When enabled, pass through source attacks and releases. An automated change cuts gates from the previous state. |

Play Order follows note arrival order. Chord Trigger sounds the whole set at each step.
Random draws independently on every step. Random Other completes a shuffled cycle before reusing notes, even when the clock retriggers.
Random Once retains its shuffled order until the input changes.
Reopening the same project, previewing, and exporting reproduce the same random patterns.

At 120 BPM in 4/4, one synced eighth takes 12,000 frames at 48 kHz.
A 50% gate leaves the second half of the step silent. A 150% gate overlaps the next pitch by 6,000 frames.

```text
Frames         0            12000        24000
               |------------|------------|
50%, C4        ======
50%, E4                     ======
150%, C4       ==================
150%, E4                    ==================
```

With a held C3, +12 semitones and two Steps play C3 → C4 → C5.
The sequence then loops at C3 or ends when its Repeats are exhausted.

## Editing and transport

Right-click a control or use **+ Parameter** to add its automation lane.
Changes and overrides go through the project history and support Undo and Redo.
The source pattern remains editable in its Oscillator.

The scheduler reads the saved note arrivals, releases and automation in song time before converting gates to frames.
The resulting events feed MIDI Combiner, named MIDI Splitter streams, Instruments and WAV export. A combined pitch can keep ringing while another contribution survives a route edit.
Stop clears active notes. Seeks and loop wraps admit attacks from the new playback boundary onward.
Muted sources stop feeding the Arpeggiator. Hold and continuous Repeats run at most to project end.
A safety limit of 262,144 generated steps or notes per Arpeggiator guards against extreme lengths and rates.
WAV export renders only its chosen range and tail.

Older Direction-based nodes keep their original one-pass behavior and automation.
**Upgrade Arpeggiator** opts into the clocked editor, maps Direction and its curve to Up or Down Style, and preserves Bypass.
Undo restores the old node.

[Live 12 Arpeggiator reference](https://www.ableton.com/en/live-manual/12/live-midi-effect-reference/#arpeggiator)
