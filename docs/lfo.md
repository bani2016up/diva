# LFO

Add an **LFO** from Sources in the Library. The preview shows one cycle of the selected waveform, and the marker shows the phase produced by the audio renderer. An unpatched LFO also displays its phase during playback. Drag the diamond output to a parameter input. Each destination appears in the LFO card and opens its own cable inspector with signed Depth.

```mermaid
flowchart LR
    LFO -. "+25%" .-> Cutoff["EQ · Low cut"]
    LFO -. "−25%" .-> Pan["Audio Player · Pan"]
```

- **Waveform** selects sine, triangle, rising saw, falling saw or square. At phase zero, the bipolar outputs start at 0, −1, −1, +1 and +1 respectively. The square changes sign at half a cycle.
- **Rate** defaults to a synced quarter note. One cycle at 128 BPM lasts 468.75 ms. Use the Rate menu to select another division or enter a Free value from 0.01 to 128 Hz. A Free rate of 2 Hz completes a cycle every 500 ms at any tempo.
- **Phase offset** shifts the waveform by 0°–360°. The phase marker includes this offset.
- **Polarity** toggles the output range. The default Bipolar range spans −1 to +1. Unipolar rescales the same waveform to 0 to +1.

Playback starts from the phase offset. Seeking and each loop pass restart there as well, including when a loop begins between beats. A range export starts at the same phase as seeking to its start. The offset is evaluated at the current song position on each sample. Rate changes affect subsequent phase advance. When the transport holds the song position, the LFO holds its phase.

Right-click a control to add automation. Waveform and polarity use stepped curves. A synced Rate curve steps between divisions, and a Free Rate curve interpolates in Hz. Phase offset interpolates in degrees. Project files retain these settings and the signed Depth on each connection. Changes use the regular undo history. Disconnecting an LFO cable removes its Depth curve and preserves the destination control and its automation.

See [Modulation cables](modulation.md) for target eligibility, signal combination and latency alignment.
