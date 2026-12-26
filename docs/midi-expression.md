# Edit MIDI expression in a pattern

Open an Oscillator's piano roll. Click the lane name under the keyboard and choose a performance lane. The lane uses the same source bar and snap grid as the notes.

| Lane | What to write |
| --- | --- |
| Velocity | Select a note and adjust the strength of its attack. |
| Sustain (CC64) | Write **Down** above the midpoint and **Up** below it. A note that ends while the pedal is down rings until pedal-up. |
| Pitch bend | Bend above or below the center line. Return to the center line to restore the original pitch. The signed range is −8192 to +8191, with 0 at center. |
| Modulation (CC1) | Write wheel position from 0 to 127. The patch can map it to vibrato, a filter or another destination. |
| Channel pressure | Write aftertouch from 0 to 127 for the entire MIDI channel. |
| Note pressure | Select a pitch from the current octave. With one note selected, the lane menu also offers its pitch. Pressure addresses that MIDI pitch while it sounds. |

Click in a column to set a point. Drag vertically to change its value. Values hold until the next point. The arrow keys change the focused point. Hold **Shift** for larger steps. **Home** or **Return** sets the neutral value. **Delete** removes the point. Undo and redo use the same history as note edits.

To try it without a controller, draw a short chord and place **Sustain Down** at the attack. Set **Up** one beat after the notes end. Draw a long note on the next bar and set an upward bend halfway through. Return to the center line before the note ends. Try **Pulse Lead** and raise **Modulation** during a held note to add vibrato.

## Playback, routing and export

Repeating a placement shares its expression with its notes. **Make independent** copies both into a new pattern. A trim into a pattern starts with its latest controller positions. A faster or slower placement moves the notes and expression together.

Each placement contributes expression only while it is active and audible. When it ends, an overlapping phrase can supply its current value. Otherwise sustain lifts, bend returns to center and modulation and pressure return to zero. A sustain pedal handoff lifts the previous pedal before engaging the next one. VST3 parameter queues can carry one value at each sample. When a handoff reaches a mapped VST3 pedal, it re-engages one sample after pedal-up.

The MIDI Combiner uses the latest active value in each lane. If two values start together, the lower-numbered input wins. A duplicated route does not send the same controller twice. The Splitter sends channel controls to every output and sends note pressure only to the matching pitch group. The Arpeggiator passes expression on its original clock. Its Hold follows the input key gates, and a generated octave does not inherit note pressure from another pitch.

Seeking and wrapping the loop clear sounding notes and apply the controller state at the new play position. They never attack a note whose onset was skipped. Stop clears the notes and controls. During playback, an expression edit updates the state without retriggering notes. Notes fully released before the edit stay released. WAV export uses the same schedule and controller state.

## Instrument support

| Instrument | Available response |
| --- | --- |
| Bundled and imported SFZ | Receives the pedal, bend, CC1 and both kinds of pressure. The default bend range is ±2 semitones. SFZ regions can override it. Modulation and pressure need matching patch definitions. |
| Factory synths | Circuit Bass, Pulse Lead and Drift Pad respond to sustain and ±2 semitones of bend. Pulse Lead also maps CC1 to vibrato. These presets have no pressure destinations. |
| Sampler | Sustain and ±2 semitones of bend affect sounding layers. The current Sampler has no destinations for CC1 or pressure. |
| VST3 Instrument | Receives pitch-specific pressure events. Channel controls use the plug-in's MIDI mappings on channel 1 when present. Diva holds key releases for sustain even without a pedal mapping. The plug-in chooses its bend range and pressure response. |

For a VST3 mapping that shares a parameter with node automation, the MIDI value wins when both write at the same sample. Subsequent writes use the latest event. A plug-in can ignore pressure events. MIDI 1.0 note pressure applies to the sounding pitch. Repeated and overlapping attacks on that pitch share the lane value until the next point or the end of the placement. MPE, MIDI 2.0 and hardware input are outside these pattern lanes.
