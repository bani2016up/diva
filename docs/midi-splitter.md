# Route MIDI by pitch

Use one Oscillator pattern to play several Instruments. Each pitch goes to one Splitter output.
For a drum mix, give the kick, snare and hats separate Instruments and route their audio to Master.

```text
Oscillator ── MIDI ─▶ Splitter ┬─ Kick       C♯4       ─▶ Instrument 1
                              ├─ Snare      E4        ─▶ Instrument 2
                              ├─ Hats       F♯4, A4   ─▶ Instrument 3
                              └─ Remainder  all other pitches
```

## Set up the routes

1. Press **Shift+A** and search for **MIDI split**. Both Routing categories list the same Splitter.
2. Connect Oscillator's single MIDI output to a disconnected Splitter. Its input selects MIDI mode.
   To set up outputs first, click **Audio ⇄** on the Splitter header.
3. Click **+ Group** for each row above. Enter `Kick = C#4`, `Snare = E4` and `Hats = F#4, A4` for the [Studio Kit mapping](playing-sounds.md#drum-maps).
4. Connect each square output to an Instrument, Arpeggiator, MIDI Combiner or another Splitter.
   Load Studio Kit on each Instrument to hear the example. Connect each Instrument's audio output to Master.
5. Click a dashed cable to inspect the pitches, velocities and timing on that output.
   Leave **Remainder** disconnected to silence unmapped notes.

Click a group name to edit its name or notes. The **…** menu moves a group or removes it together with its cables.
Renaming and reordering keep the same cables. Removing a group returns its pitches to Remainder.
Undo restores the group and its connections together. Edits leave the original pattern intact.

## Notes and inclusive ranges

Use commas between entries. Each entry can be a pitch, a MIDI number or a range. C4 is MIDI 60.

| Group entry | Routed pitches |
| --- | --- |
| `Bass = C-1-B2` | 0–47 |
| `Keys = C3-G9` | 48–127 |
| `Accents = Db4, E4-G#4, 80` | 61, 64–68 and 80 |

Bass and Keys can share a Splitter. Accents is a separate example.
If two groups include the same pitch, Diva reports its number and both names.
A shared endpoint counts as a conflict. The previous routing stays active.

The Splitter keeps each complete note, including its velocity, start, release and [Overlap contributions](signal-model.md#overlap).
Connect the outputs through MIDI Combiners to recover the original sequence.
For deliberate duplication, connect the same Oscillator output to two Splitters.

## Playback and saved projects

Changing group assignments during playback releases notes that lose their route.
A held note cannot start halfway through on a newly connected pitch.
A pending Arpeggiator step can still reach a downstream Splitter at its scheduled time.
Changing the destinations of an auditioned pitch ends the audition.
Playback, cable displays and WAV export use the same pitch assignments.

Disconnect all cables before changing a Splitter between MIDI and [audio](signal-model.md#splitter).
The node remembers both configurations. Audio automation shows **Unused** in MIDI mode.
Existing projects open with their original audio A and B behavior.

The optional `midiSplit` field stores the mode and ordered groups.
Each group has a project-wide ID, a name and inclusive `first` and `last` pitch pairs.
A cable stores `MidiGroup` with that ID or the fixed `Remainder` port.
The scheduler uses the group ID for a named output and the Splitter ID for Remainder.
