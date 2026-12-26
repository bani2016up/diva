# Tremolo and Auto Pan

Find both processors under **Audio Effects → Modulation** in the Library. Tremolo pulses the entire stereo signal. Auto Pan moves centered material across the stereo field and changes the balance of a stereo recording.

Both show the left and right gain envelopes for one complete cycle. Each horizontal guide marks unity gain. The plots follow the settings at the playhead.

| Page | Controls |
| --- | --- |
| Rhythm | Rate starts in **Sync 1/4**. Click its readout to choose a straight, dotted or triplet division or switch to **Free** from 1/6 to 128 Hz. Depth is 0–100%. |
| Shape | Choose Sine, Triangle, Square or Saw. Smoothness rounds Triangle corners and softens Square and Saw transitions. The Sine shape is already smooth. |
| Phase | Phase shifts the starting point by 0–360°. **Transport** begins at that phase on playback start and each loop wrap. **Continuous** carries phase across loop wraps and ongoing audition. Stop, pause and seek clear the clock. |

A division sets the duration of a complete cycle. For example, 1/4 is 500 ms at 120 BPM. Rate automation and tempo edits change the speed from the current phase. Depth, Rate, Phase and Smoothness accept continuous modulation. Waveform and Restart accept stepped automation.

## Gain and stereo behavior

At zero depth each processor returns both channels at unity. Tremolo applies the same gain to both channels and reaches silence at each trough at full depth. Stereo balance and the input's channel relationships stay intact.

Auto Pan applies two gains to the existing channels. Its center is at unity. For a mono signal carried equally in both channels, the squared gains sum to 2 throughout the cycle. This keeps stereo power constant. At a full pan extreme the favored channel gains 3.01 dB and the opposite channel is silent. The arithmetic mono fold-down is up to 3.01 dB quieter at the extremes. Stereo input keeps independent channels throughout the motion, with the same gains applied as balance.

| Full-depth sine position | Tremolo left / right | Auto Pan left / right |
| --- | --- | --- |
| 0° | 0.50 / 0.50 | 1.00 / 1.00 |
| 90° | 1.00 / 1.00 | 0.00 / 1.41 |
| 180° | 0.50 / 0.50 | 1.00 / 1.00 |
| 270° | 0.00 / 0.00 | 1.41 / 0.00 |

## Splitter

Select either processor in the audio Splitter. Each retains independent saved settings and automation. The modulation clock continues when the selector moves directly between them.

**Send rhythm to Auto Pan** or **Send rhythm to Tremolo** in the selector menu copies the current processor's controls, rate mode and automation into the other processor, then selects it. Undo restores the previous settings and selector together. Modulation cables stay on their original targets.

Both add zero frames of latency. Bypass returns the aligned input while the clock continues. Splitter A returns the processed signal, and B returns the signed difference from the aligned input. Summing A and B at unity reconstructs the input.

## Listening comparison

Each file uses the same three original synthetic passages. A sustained mono tone plays first, then an independent stereo phrase, then a short pulse train. The processed files use full-depth sine modulation at 120 BPM in Sync 1/4. The three versions are stereo RMS matched per passage for listening.

- [Dry](audio/rhythm/dry.wav)
- [Tremolo](audio/rhythm/tremolo.wav)
- [Auto Pan](audio/rhythm/auto-pan.wav)

The automated checks cover the mono pan law, stereo isolation, timing, zero depth, full depth, phase reset, live buffer sizes, parallel alignment, Splitter reconstruction, bypass, Undo, save and reopen, and WAV export.
