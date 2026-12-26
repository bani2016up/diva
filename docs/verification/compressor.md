# Compressor

Compressor applies one gain to both stereo channels. Connect audio to **Program**. Connect a kick or other trigger to **Sidechain** to control gain from that source. The key stays out of the output. Behavior returns to internal detection when the Sidechain is disconnected. A connected, muted key is still the detector source and supplies silence.

```mermaid
flowchart LR
    Bass[Program] --> Dry[Aligned dry]
    Kick[Optional Sidechain] --> Detector[Detector and high pass]
    Bass -. When Sidechain is unplugged .-> Detector
    Detector --> Gain[Linked gain]
    Gain --> GR[Gain reduction meter]
    Dry --> Wet[Compression and makeup]
    Gain --> Wet
    Dry --> Mix[Dry/wet mix]
    Wet --> Mix
    Mix --> A[Effect output or Splitter A]
    Dry --> B[Splitter B: aligned Program minus A]
    A --> B
```

## Controls

| Page | Controls | Behavior |
| --- | --- | --- |
| Main | Threshold, Ratio | Set the level at which compression starts and its slope above threshold. |
| Timing | Attack, Release | Shape how the detector follows rising and falling levels. New nodes start synced at 1/128 and 1/24 of a whole note. Free values use milliseconds. |
| Response | Knee, Response | A wider knee applies gain changes gradually around threshold. The response sets the detector and transfer behavior. |
| Mix | Makeup, Mix | Makeup changes the wet signal level before the linear dry/wet blend. At 0% Mix, the output is the aligned dry signal. |
| Sidechain | Detector HP, Lookahead | High-pass only the detector, with 0 Hz bypassing the filter. Lookahead is Off, 1, 3 or 10 ms. |

| Response | Behavior | Example |
| --- | --- | --- |
| Peak | The louder channel drives the same amplitude envelope used by legacy projects. Short attack and release catch and recover between hits. | On drums, shorten Attack and Release, then blend in the dry signal for punch. |
| RMS | The channel-averaged power envelope reacts to sustained energy. | Use a wider knee and a low ratio to even out a sustained vocal. |
| Level | A slow second envelope sustains reduction after longer passages. | Compare the release from a short syllable with the recovery after a sustained vocal phrase. |
| Bus | A peak and RMS blend with a shorter secondary recovery preserves stereo balance across a mix. | Use a low ratio, moderate attack and short release on a drum group. |
| Progressive | A rising effective ratio with delayed attack lets the initial transient through and acts increasingly on the body. | Use a low threshold on drums to preserve the leading edge and reduce sustain. |

The plot shows the static detector transfer. **GR** reports recent peak reduction in dB before makeup and Mix. Bypass clears the reading and preserves technical alignment. The Splitter preview uses an internal synthetic program signal. The live meter uses the selected detector and actual routing.

The Program and Sidechain cables use the existing Send gain, Pre/Post tap and source mute/solo rules. Each role sums separately in a Compressor. An audio Splitter accepts one cable per role. Sidechain controls the Compressor selection in a Splitter. Its other selections use Program. Analysis on a Sidechain cable can still display that key signal.

Lookahead reserves the largest selected or automated delay for that node. The same delay applies to wet, dry and bypass. The renderer aligns downstream paths to compensate. In a Splitter, B subtracts A from the aligned Program, so A + B reconstructs the Program sample at unity sends. Moving between automated lookahead values changes the detector tap while output latency stays fixed. Changing the reservation prepares a new plan. WAV export trims the leading technical delay.

Older projects load with Free 2 ms attack and 80 ms release, Peak response, hard knee, unity makeup, full wet Mix, filter off and zero delay. Threshold, Ratio, Bypass and the saved Splitter Compressor selector retain their identities.

## Reference comparison

Live 12 Compressor is the control baseline. It has threshold, ratio, knee, peak/RMS detection, timing, gain reduction displays, dry/wet, lookahead and an external sidechain with EQ. [Ableton Live 12 Compressor](https://www.ableton.com/en/live-manual/12/live-audio-effect-reference/#compressor)

The five commercial references were absent from the installed Audio Units and VST3 locations. The following entries describe vendor-documented workflows and proposed comparison settings.

| Reference | Controls and expected behavior | Repeatable comparison |
| --- | --- | --- |
| [FabFilter Pro-C 3](https://www.fabfilter.com/help/pro-c/using/styleandcharacter) | Threshold, Ratio, Knee, timing, sidechain EQ, lookahead and wet/dry levels. Clean offers feedforward leveling. The different styles have program-dependent timing. | Use Clean on the sustained phrase. Set 3:1, soft knee, no lookahead, and level-match. Check phrase leveling and peak retention with Dry blended in. |
| [Waves CLA-76](https://www.waves.com/plugins/cla-76-compressor-limiter) | Input drive, output trim, fast Attack and Release, and stepped Ratio with ALL mode. Fast transients and recovery shape drum hits. | Use a 4:1 setting on drums, then compare the fastest attack with a slower attack while matching output level. |
| [Waves CLA-2A](https://www.waves.com/plugins/cla-2a-compressor-limiter) | Peak Reduction, Gain, Compressor/Limiter, and frequency-dependent optical response. Recovery depends on the signal history. | Match two vocal phrases with different sustain durations and compare recovery after the louder section. |
| [Waves SSL G-Master Buss](https://assets.wavescdn.com/pdf/plugins/ssl-g-master-buss-compressor.pdf) | Threshold, Ratio, switched Attack and Release, automatic release and makeup. A few decibels of reduction can tie a bus together while keeping its attack. | Use 2:1, 10 ms attack and automatic release on the drum mix. Compare peaks and recovery against fixed release at equal RMS. |
| [Pulsar VM-Comp](https://pulsar.audio/vm-comp/) | Variable-mu gain response, timing, sidechain EQ, stereo linking, parallel Mix and lookahead. Stronger input excursions change effective compression. | Compare gain reduction over stepped input levels at a fixed threshold. Repeat with detector high-pass on the drum mix. |

Five open plugins were run locally using their unmodified `processReplacing` implementations from [Airwindows at `2b01569`](https://github.com/airwindows/airwindows/tree/2b01569fde968f0ff7cd6c8caa0cbb5bea7eff89/plugins/WinVST). A minimal VST host shim supplied sample rate and defaults. Each fresh stereo instance received identical channels. Set `srand(1)` before creating each processor. Results below are measurements. Sound descriptions in the vendor table are documentation-based expectations.

Each reference received the same two-second signals. Let `s(f,t) = sin(2πft)` and `u = t mod 0.25`.

- Drums `exp(−18u) s(60,u) + 0.35 exp(−70u) [s(2600,u) + s(7200,u)]`.
- Sustained vocal proxy `a(t) [1 + 0.18 s(4,t)] [s(130,t) + 0.35 s(260,t) + 0.24 s(650,t) + 0.14 s(1170,t)]`, with `a` changing from 0.35 to 1 after the first second.
- Gain step `a(t) s(1000,t)`, with `a = 0.65` from 0.5 to 1 second and 0.025 elsewhere.

Normalize the drum and vocal inputs to −20 dBFS RMS. Scale every rendered signal separately to −20 dBFS RMS for the peak comparison. Gain-step readings are relative to the quiet gain, measured over 0.25–0.5 s. The three windows are 0.50–0.52, 0.85–0.95 and 1.09–1.11 s.

| Reference at 48 kHz | VST settings in parameter order | Matched peaks drums / vocal, dBFS | Step early / steady / recovery, dB | Supported workflow |
| --- | --- | --- | --- | --- |
| Dry | — | −4.62 / −11.02 | 0 / 0 / 0 | Reference |
| [ButterComp2](https://www.airwindows.com/buttercomp2/) | .85, .5, 1 | −3.90 / −10.55 | −0.01 / −1.25 / −2.23 | Gentle leveling with slow recovery. |
| [Pressure5](https://www.airwindows.com/pressure5/) | .8, .45, .65, .5, .5, 1 | −3.01 / −10.43 | −13.19 / −15.71 / −15.70 | Strong attenuation that persists after a sustained peak. |
| [Pop2](https://www.airwindows.com/pop2/) | .8, .7, .5, .5, 1 | −3.64 / −6.94 | −14.59 / −30.13 / −0.06 | Fast, deep compression with quick recovery. |
| [Logical4](https://www.airwindows.com/logical4/) | .7, .45, .35, .5, 1 | −4.75 / −11.11 | −0.68 / −1.98 / −0.15 | Subtle bus compression and release between hits. |
| [Pyewacket](https://www.airwindows.com/pyewacket/) | .85, .5, .5 | +1.02 / −11.20 | −8.74 / −16.80 / −0.38 | Strong transient accent relative to RMS. |

The Pyewacket drum result is a floating-point peak before playback trim. Use −24 dBFS RMS for a common audition level with headroom. The 44.1 kHz run showed the same ordering for step onset and recovery. Each row represents one setting per reference. The VST settings use each plugin’s native normalized scale. Diva implements its own detector and transfer for the five workflows above.

## Regression evidence

- Legacy Threshold and Ratio automation match the original Peak output bit for bit at 44.1, 48, and 96 kHz, including bypass transitions. The step test checks attack, recovery, stereo linking, and measured gain against calculated values. [DSP checks](../../crates/engine/src/dsp/compressor/tests.rs)
- The keyed graph checks unconnected and silent keys, stopped audition, parallel latency compensation, Splitter reconstruction, and callback gain reduction. At 48 kHz, playback with 31-, 128-, and 509-frame buffers matches the WAV renderer after its 480-frame alignment delay. [Graph checks](../../crates/engine/src/render_tests/compressor.rs)
- A reopened project with a synthesized kick and bass exports the same automated duck as the offline renderer at 44.1 and 48 kHz. The resulting Float32 WAV matches every sample at 1-, 37-, 128-, and 509-frame reads. [Export checks](../../crates/storage/tests/audio_player.rs)
