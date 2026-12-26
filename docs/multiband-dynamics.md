# Multiband Dynamics

Add **Multiband Dynamics** from **Library → Audio FX → Dynamics**, or choose it inside an audio Splitter. Its Low, Mid and High bands start neutral. Use Downward to contain loud peaks and Upward to bring up quieter material in a chosen band.

## Controls

Drag the two lines in the crossover display to set the boundaries. Focus either slider and use the arrow keys to move it in 1 Hz steps. The lower boundary runs from 60–600 Hz and starts at 180 Hz. The upper boundary runs from 700 Hz–12 kHz and starts at 2.4 kHz. At low sample rates the filters cap the upper boundary at 45% of the sample rate.

Choose **Low**, **Mid** or **High** to edit that band. Its automation stays with the same band as the crossovers move.

| Page | Controls |
| --- | --- |
| Downward | Level above the threshold is compressed by the selected ratio. |
| Upward | Level below the threshold is lifted toward the threshold by the selected ratio. |
| Timing | Attack follows increasing peak level. Release follows decreasing peak level. |
| Output | Band gain from −12 to +12 dB after dynamics. |

The two independently adjustable thresholds range from −72 to 0 dB. Both ratios range from 1:1 to 12:1, starting at 1:1. The detector follows the larger absolute channel sample in each band and applies the same gain to both channels. The same timing pair governs both directions. Each direction is limited to 18 dB of gain change. Upward gain fades out from −78 to −96 dB on the detector.

Attack and Release start in **Sync**, at **1/128** and **1/16**. Use their value buttons to choose a different division or **Free** in milliseconds. Right-click a parameter to automate it. In Free, timing, ratio, threshold, band gain and crossover targets support continuous curves. Synced divisions and bypass are stepped.

Meters show signed dynamics gain change under each band button. Left is reduction and right is lift. The meter excludes the Output control. Its accessible label reads the current gain change in dB. The band power button blends that band's processing back to unity over a short transition. The node power button sends aligned dry audio through the entire node.

**S** solos the selected band in the playback monitor. Click it again or solo another band to change the monitor. Pause, stop, seek and node bypass clear the selection. Downstream nodes and WAV export receive the full three-band output.

## Phase and alignment

The crossover builds two symmetric low-pass filters from four cascaded moving averages. Each cutoff is the corresponding low-pass filter's −6 dB point. Low is the lower low-pass, Mid is the difference of the two, and High is the aligned input minus the upper low-pass. Their transition regions overlap. A static crossover has linear phase. Changing crossover frequency uses a 5 ms smoothing time constant. Linear-phase filtering can spread transients around their original position when band gains differ.

```mermaid
flowchart LR
   In[Stereo input] --> Low[Lower low-pass]
   In --> Upper[Upper low-pass]
   In --> Dry[Aligned input]
   Low --> LC[Low dynamics]
   Low --> Mid[Upper minus lower]
   Upper --> Mid
   Mid --> MC[Mid dynamics]
   Upper --> High[Aligned input minus upper]
   Dry --> High
   High --> HC[High dynamics]
   LC --> Out[Stereo output]
   MC --> Out
   HC --> Out
```

All three bands have the same fixed group delay. It is 516 frames at 48 kHz, 476 at 44.1 kHz and 1028 at 96 kHz, about 10.8 ms. The render plan aligns parallel paths and compensates this delay in WAV export. A Splitter's A is the processed output. B subtracts A from the aligned input, so A + B at unity recovers the input.

Neutral output equals the aligned input sample for sample, including when crossover values change. The processor sums changes around the aligned input so exact unity requires no summation of filtered bands. The engine check requires Splitter reconstruction within `3e-7` absolute sample error. In the 48 kHz two-tone check, a 6 kHz tone changes by less than 0.03 dB while a 60 Hz tone is compressed or lifted.

## Listening examples

Each pair uses a different original synthetic passage. Both files in a pair are matched to −20 dBFS stereo RMS with Master Volume. The files are 44.1 kHz stereo WAVs.

| Exercise | Listen | Settings |
| --- | --- | --- |
| Bass control | [Dry](examples/multiband-dynamics/bass-control-dry.wav) · [Processed](examples/multiband-dynamics/bass-control-processed.wav) | Low Downward at −23 dB and 3:1 levels alternating bass notes. Short high transients retain their timing. |
| Detail lift | [Dry](examples/multiband-dynamics/detail-lift-dry.wav) · [Processed](examples/multiband-dynamics/detail-lift-processed.wav) | Low Downward at −26 dB and 6:1 contains bass. High Upward at −29 dB and 5:1 brings up the quiet upper tones. |

Reproduce the four WAV files with the [export verification fixture](../crates/storage/tests/export/multiband.rs).

```sh
DIVA_MULTIBAND_EXAMPLES="$PWD/docs/examples/multiband-dynamics" \
  cargo test --locked -p diva-storage --test export multiband_examples
```
