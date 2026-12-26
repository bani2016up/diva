# Utility

Add **Utility** from the Audio FX Library to trim an audio branch, correct its
channel orientation, or check stereo compatibility. A new Utility passes its
input through sample-for-sample. Splitter offers the same processor on A and
the signed difference on B. The saved Utility selector is 6. Older Splitter
projects acquire its neutral defaults when reopened.

```mermaid
flowchart LR
    I["Input<br/>Polarity → channel routing"]
    S["Image<br/>Width, Mid/Side or Mono"]
    B["Bass<br/>Crossover → low band centered"]
    O["Output<br/>DC filter → Balance → Gain → Mute"]
    I --> S --> B --> O
    B -. "Hold to listen" .-> H["Live output monitor"]
```

| Control | Use |
| --- | --- |
| **Ø L**, **Ø R** | Flip the polarity of an input channel before routing. This can correct an inverted recording or reveal cancellation when checking in mono. |
| **Stereo**, **Left**, **Right**, **Swap** | Preserve both channels, copy one input to both outputs, or exchange left and right. Left and Right dim the unused polarity switch and stereo image controls. |
| **Width** | Scale the side component from 0% (mono) through 100% (original stereo image) to 400%. |
| **Mid/Side** | Move toward 100 M to reduce the side component, or toward 100 S to reduce the mid component. Both components have unity gain at the center. |
| **Mono** | Average left and right for a mono compatibility check. Turn it off to recover the stored Width or Mid/Side setting. |
| **Bass Mono** | Average the low band while preserving the upper band's stereo image. Adjust Crossover from 50 to 500 Hz. |
| **Hold to listen** | Monitor the centered low band while holding the button or pressing Space with the button focused. Release to hear the full mix. |
| **DC** | Engage a stereo 5 Hz DC blocker before the output trim. |
| **Balance**, **Gain**, **Mute** | Attenuate one side, trim both channels up to +35 dB, or silence Utility's output. Gain's lowest setting is −∞ dB. |

The image-mode button switches between Width and Mid/Side. Each setting is
retained when you switch. The Splitter editor shows the four stages as tabs.
Edits use the same Undo,
save, reopen, and right-click automation commands as the standalone Utility.
Channel, image mode, and switches are stepped. Width, Mid/Side, Crossover,
Balance, and Gain are continuous. Crossover uses Hz at every tempo. Manual
Gain edits use the same 5 ms interpolation as Volume. Scheduled automation
and Mute take effect on their scheduled samples.

Bass Mono uses a fourth-order Linkwitz–Riley crossover. The fixed-frequency
sum of its bands has flat magnitude and frequency-dependent phase. The filter
has zero frames of technical latency. Standalone Utility adds zero frames to
its path, and Splitter pads it when a selected or automated choice needs
lookahead. At unity Blender gains, A + B reconstructs the aligned input within
floating-point precision.

The listening gesture monitors the isolated band through Utility's Balance,
Gain and Mute, followed by Master Volume and latency alignment. Playback keeps
processing the full mix throughout the hold so downstream effects keep their
history. The gesture is temporary and WAV export reads the saved or active
project revision without a playback monitor.
With the [Master limiter](verification/master-limiter.md) prepared, the tap waits through its lookahead.
The ceiling and Live Master meters follow the mix, while the tap replaces only the device output.

## Level-matched examples

These 0.5-second diagnostic clips use a synthetic input with 60 Hz on the
left, 1,330 Hz on the right, and 440 Hz in both channels. Each example uses a
Master trim for −20 dBFS stereo RMS before PCM16 quantization.

- [Neutral](examples/utility/neutral.wav) keeps all three components in place.
- [Swap](examples/utility/swap.wav) moves the original left and right channels to opposite sides.
- [Mono](examples/utility/mono.wav) centers all components.
- [Mid/Side at 100 S](examples/utility/side.wav) removes the shared 440 Hz tone.
- [Bass Mono at 220 Hz](examples/utility/bass-mono.wav) centers the 60 Hz tone and keeps the right-hand 1,330 Hz tone.

To generate a fresh set, set `DIVA_UTILITY_EXAMPLES` to an empty absolute
directory and run the `utility_reopens_and_exports_its_committed_state_to_wav`
test in the storage crate's `export` suite.

See the [Live manual's Utility reference](https://www.ableton.com/en/live-manual/12/live-audio-effect-reference/#utility)
for the workflow that informed these controls.
