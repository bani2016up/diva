# Delay

Delay keeps the original clean feedback loop. Tape Delay, Diffuse Delay, Rhythm Delay, and Lo-Fi Delay are separate Library effects and Splitter choices. Each choice keeps its own controls and automation. Existing Delay and Splitter projects retain their saved Time, Feedback, and timing mode. They reopen with 100% Mix and Jump.

## Set up the repeats

| Page | Controls | Behavior |
| --- | --- | --- |
| Main | Time · Feedback | Set the left or linked delay. Feedback feeds up to 95% of the return into the delay line. |
| Routing | Mix · Stereo | Use Mix to blend an insert or leave it at 100% on a send. Linked uses one time for both channels. Dual uses both times with independent feedback. Ping-Pong starts on the left and crosses each repeat into the other channel. |
| Timing | Right time · Time move | Set the right tap in Dual and Ping-Pong. Choose Jump, Fade, or Repitch. |
| Tone | Low cut · High cut | Filter subsequent repeats in the feedback loop. Set either cut to 0 Hz for Off. |
| Motion | Mod depth · Mod rate | Modulate both reads with phase-offset LFOs. Depth scales the bipolar tap offset from 0 to 100%. Rate can be Sync or Free. |
| Style | Drive, Diffusion, Pattern, or Wear | Each colored delay exposes the control for its own algorithm. |

New nodes use Sync for Time, Right time, and Mod rate. Mod rate defaults to one cycle per half note. At 100% depth, each LFO can move its tap up to 12 ms in either direction. The timing control offers dotted and triplet divisions. Switch to Free to enter milliseconds or hertz. At 120 BPM, an eighth note is 250 ms and a dotted eighth is 375 ms. Ping-Pong folds the incoming stereo signal to mono for its left echo, then applies the right time before its first right echo. The dry path keeps the original stereo signal.

Jump uses the new integer tap on the change frame and preserves the original response to automation. Fade crossfades two stationary taps over 12 ms and accepts the latest requested time for its next crossfade. Repitch glides a fractional read head, bending the pitch while the read speed changes. Tape Delay defaults to Repitch. Diffuse Delay, Rhythm Delay, and Lo-Fi Delay default to Fade. All modes apply modulation independently from time edits.

The editor shows nominal echo positions and levels. The upper row shows left repeats and the lower row shows right repeats. The diagram follows the time, stereo, feedback, and mix controls. Color and modulation appear in the rendered signal.

| Effect | Project ID | Splitter choice | Sound and example |
| --- | --- | ---: | --- |
| Delay | `delay` | 2 | Clear repeats. Try an eighth on the left and a dotted eighth on the right in Dual. |
| Tape Delay | `tape-delay` | 7 | Soft saturation on the write path and bandwidth loss on each return. Raise Drive and change Time while a note repeats. |
| Diffuse Delay | `diffuse-delay` | 8 | Four short, decorrelated all-pass stages soften the start of each stereo repeat. Raise Diffusion on a short percussion hit. |
| Rhythm Delay | `rhythm-delay` | 9 | Even, Skip, and Swing patterns play weighted taps within each cycle. Set Feedback to zero to hear one pattern on a single hit. |
| Lo-Fi Delay | `lofi-delay` | 10 | Averaging, sample-and-hold, and quantization in the feedback path gradually degrade later repeats. Use Wear to bring out stepped transients and a shorter quiet tail. |

```mermaid
flowchart LR
    x["Stereo input"] --> write["Input plus feedback"]
    write --> read["Left and right taps"]
    read --> wet["Wet color or rhythm"]
    wet --> mix["Dry/Wet"]
    x --> mix
    wet --> f["Feedback, cuts, stereo routing"]
    f --> write
    mix --> a["Effect output or Splitter A"]
    x --> b["Splitter B = input − A"]
    a --> b
```

Rhythm Delay feeds the final tap into the loop and sums the other taps into the wet output. Echo timing adds zero technical latency. The Splitter sends the processed output to A and its signed remainder to B. Bypass returns the aligned input and clears the echo history. A WAV export includes echoes beyond the selection when Tail is greater than zero.

## Reference comparison

The controls and uses below come from published manuals and product descriptions. The five commercial comparison plugins were unavailable for local execution. The baseline uses the Live 12 manual. The measured comparison uses five runnable Airwindows substitutes and original synthetic test signals. Diva uses its own DSP and editor.

| Documented reference | Relevant workflow | Repeatable example |
| --- | --- | --- |
| [Ableton Live Delay](https://www.ableton.com/en/live-manual/12/live-audio-effect-reference/#delay) | Independent left and right times, Sync and Time modes, Ping Pong, filtering, modulation, and three time-change modes. | Use different left and right values on the drum signal. Change one time during the tail in Jump, Fade, and Repitch. |
| [Soundtoys EchoBoy](https://store.soundtoys.com/wp-content/uploads/EchoBoy-Manual.pdf) | Single, Dual, Ping-Pong and multi-tap Rhythm modes, feedback tone, and groove adjustments. | Put three uneven taps on one hit in Rhythm Echo. Compare their timing with a regular subdivision. |
| [FabFilter Timeless 3](https://www.fabfilter.com/help/timeless/using/delaycontrols) | Stereo offsets, cross feedback, tape-style time changes, and [additional taps](https://www.fabfilter.com/help/timeless/using/delaydisplay). | Set a 250 ms base and offset one side. Toggle Ping Pong to compare crossed and independent feedback. |
| [Valhalla Delay](https://www.kvraudio.com/product/valhalladelay-by-valhalla-dsp) | Tape, BBD and digital tones, plus diffusion and additional creative modes. | Use low feedback, match the repeat level, then increase diffusion on a single hit and compare the onset. |
| [Native Instruments REPLIKA XT](https://docs.native-instruments.com/online-guides/replika-xt-manual/en/style-section) | Modern, Tape, Analogue, Vintage Digital and Diffusion styles. | Check Modern and Diffusion at the same time and feedback. Listen for changes to repeat density. |
| [Waves H-Delay](https://assets.wavescdn.com/pdf/plugins/h-delay-hybrid-delay.pdf) | Host note sync, LoFi bandwidth, Ping Pong and LFO modulation. | Match the first echo level with LoFi on and off. Compare the sound of later repeats. |

### Measured substitutes

The original Airwindows C++ processors at revision `2b01569fde968f0ff7cd6c8caa0cbb5bea7eff89` ran in a minimal host at 48 kHz. The host called `processDoubleReplacing` in 128-frame blocks, seeded `srand(1)`, and ran one second of silence before the stimulus. Use a left-only 0.5 impulse and a stereo synthetic drum phrase. The phrase has hits at 0, 0.125, 0.3125, and 0.4375 seconds with gains 1, 0.55, 0.82, and 0.45.

For the first 60 ms after every hit, use `s(f,t) = sin(2πft)`, `body = exp(-66t) s(82,t)`, and `edge = exp(-220t) (s(3100,t) + s(6700,t))`. The channels are `0.28 (body + 0.45 edge)` and `0.22 (body − 0.35 edge)`. Multiply by the hit gain. Measure two seconds after stimulus onset. Isolate PurestEcho's wet component by subtracting its documented normalized direct contribution before matching. Match wet drum RMS across both channels to −32 dBFS. The first-difference column normalizes the RMS of adjacent sample differences by the signal RMS. It is a proxy for high-frequency energy. The tail column is the energy after 750 ms relative to total energy. An impulse cluster groups events within 24 frames at −60 dB from that response's peak.

| Reference | Normalized parameters in order | First echo, clusters | Matched peak (dBFS) | First difference (dB) | Tail (dB) |
| --- | --- | --- | ---: | ---: | ---: |
| [SampleDelay](https://www.airwindows.com/sampledelay-vst/) | .9, 0, 0, 1 | 89.98 ms, 1 | −5.43 | −13.76 | −117.23 |
| [TapeDelay](https://www.airwindows.com/tapedelay/) | 0, 1, .0982, .4231, .9, .55 | 89.75 ms, 12 | −9.19 | −26.71 | −22.10 |
| [TapeDelay2](https://www.airwindows.com/tapedelay2/) | .94196, .74162, .60, .12, .32, 1 | 88.83 ms, 15 | −2.68 | −5.98 | −26.10 |
| [PurestEcho](https://www.airwindows.com/purestecho/) | .72659, 1, .6, .3, .15 | 89.81 ms, 4 | −7.29 | −15.00 | −28.31 |
| [Chamber2](https://www.airwindows.com/chamber2/) | .24, .45, .35, 1 | 80.67 ms, 255 | −10.57 | −12.38 | −13.34 |

SampleDelay produces one clean copy. The two tape references both regenerate, with different filtering and crest changes. Diva consolidates that role as one Tape Delay with adjustable tone. PurestEcho produces four discrete tap clusters with no regeneration. Chamber2 produces the densest, longest wet tail. Lo-Fi Delay addresses progressive digital degradation from the H-Delay and REPLIKA XT workflows.

## Verification

Run the Delay fixtures from the workspace.

```sh
cargo test --locked --offline -p diva-domain --test delay
cargo test --locked --offline -p diva-engine --lib delay
cargo test --locked --offline -p diva-storage --test delay
cargo test --locked --offline -p diva-desktop --bin diva delay
```
