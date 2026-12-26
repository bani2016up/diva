# Reverb spaces

Room, Hall, Plate and Modulated Reverb are separate effects in the Library and Splitter. They share control names and keep independent settings and automation. Existing projects still use the original Reverb when they reference `reverb` or Splitter selector 1.

## Using the four spaces

| Space | Starting use | Character | Default Sync decay |
| --- | --- | --- | --- |
| Room Reverb | Close drums and percussion | Strong, closely spaced early reflections and a short four-path tail | 1/4 |
| Hall Reverb | Voice or acoustic ensembles | Wider reflection spacing and a gradual eight-path buildup | 1/2 |
| Plate Reverb | Lead vocals | Rapid buildup through four diffusion stages and a bright tail | 3/4 |
| Modulated Reverb | Held chords and pads | Longer tank paths with deeper, phase-offset movement | 1/1 |

Main holds **Decay** and **Mix**. **Space** sets Pre-delay and Size. **Shape** sets Reflections and Diffusion. **Tone** sets the low and high decay ratios. **Motion** sets modulation depth and rate. **Stereo** sets wet width.

Decay, Pre-delay and Mod rate use Sync on newly added nodes. Choose a division or Free from the value menu. Low decay and High decay scale Decay below and above the midrange. Width at 0% collapses the wet signal to mono. At 100% Mix, the output contains only the reverberated signal.

Use a modest Mix on a channel insert. To share a room, connect the source nodes both to their dry destination and to one Reverb effect. Set the Reverb Mix to 100% and use each incoming Send to set its contribution. The effect processes the stereo sum. In a Splitter, the signed B remainder reconstructs the aligned input when A and B recombine at unity.

## Signal path

```mermaid
flowchart LR
    I["Stereo input"] --> P["Pre-delay"]
    P --> E["Size-scaled early reflections"]
    P --> D["Input diffusion"]
    D --> T["Modulated feedback tank"]
    T --> F["Low and high decay shelves"]
    F --> T
    E --> W["Wet level and width"]
    T --> W
    W --> M["Dry/Wet mix"]
    I --> M
```

Each space uses original stereo taps and diffusion lengths. The feedback matrix preserves energy before the decay filters. Size changes the reflection and feedback timings. The modulation follows phase-offset paths and caps tap velocity at fast rates.

Musical pre-delay adds zero technical latency. The processor allocates its history when prepared and clears it on a wet-state reset. The requested export tail controls the WAV length.

## Reference comparison

Ableton Live Reverb was the control baseline. It provides independent shaping of pre-delay, early reflections, diffusion, decay and width. A return uses a fully wet output. [Ableton Live 12 manual](https://www.ableton.com/en/live-manual/12/live-audio-effect-reference/#reverb)

Five runnable Airwindows references were built from the unmodified processing sources at [revision 2b01569](https://github.com/airwindows/airwindows/tree/2b01569fde968f0ff7cd6c8caa0cbb5bea7eff89/plugins/LinuxVST/src). A minimal host called `processDoubleReplacing` at 48 kHz in 512-frame blocks. Each render began with freshly initialized state and a C RNG seed of 42.

Reproduce the probes with Clang and Python 3 from the Diva checkout. Point the script at the pinned Airwindows checkout above. It writes the reference WAVs and measurements.

```sh
python3 scripts/verify-reverb-references.py /path/to/airwindows /tmp/diva-reverb-references
```

Each processor received the same 13-second stereo probe. The channels carry a centered original drum burst, a synthetic formant voice, and a held additive chord. The matched returns were set to 0.021 RMS across the full probe. Insert comparisons used the original dry probe plus 48% of the matched wet output.

| Rendered reference | Normalized controls in source order | Wet gain applied | First arrival | Energy in first 40 ms | Side energy | Workflow |
| --- | --- | ---: | ---: | ---: | ---: | --- |
| [NonlinearSpace](https://www.airwindows.com/nonlinearspace/) | SmpRate .50, Livenes .26, Treble .62, Bass .52, Nonlin .50, Dry/Wet 1 | +0.9 dB | 47.7 ms | 48.3% | 50.2% | Prominent reflections for drums |
| [Verbity](https://www.airwindows.com/verbity/) | Bigness .62, Longness .25, Darkness .38, Wetness 1 | −5.4 dB | 59.6 ms | 8.2% | 0.0% | Gradual hall buildup behind the voice probe |
| [kPlate140](https://www.airwindows.com/kplate140/) | Input 1, Regen .56, DeRez 1, Predlay 0, Wetness 1 | −3.6 dB | 10.7 ms | 2.4% | 42.8% | Fast onset and a diffuse vocal tail |
| [MatrixVerb](https://www.airwindows.com/matrixverb/) | Filter .86, Damping .24, Speed .17, Vibrato .24, RmSize .42, Flavor .50, Dry/Wet 1 | −12.7 dB | 40.9 ms | 4.6% | 35.3% | Modulated tank on a chord |
| [Galactic](https://www.airwindows.com/galactic/) | Replace .58, Brightness .67, Detune .73, Bigness .76, Dry/Wet 1 | +2.3 dB | 71.9 ms | 3.9% | 49.9% | Wide ambient movement on the same chord |

A second render used an eight-second, half-scale impulse in both channels. First arrival is the first frame above −60 dB relative to the response peak. Early energy is the fraction in the 40 ms after that arrival. Side energy is the squared difference divided by twice the total channel energy. The centered Verbity probe produced matching left and right channels. MatrixVerb and Galactic informed one Modulated Reverb with adjustable depth and rate.

### Documentation-only references

- VintageVerb groups colored algorithms into room, hall, plate and other families. [Valhalla VintageVerb](https://valhalladsp.com/shop/reverb/valhalla-vintage-verb/)
- Pro-R 2 separates frequency-dependent decay from output EQ and gives the user control over stereo width. [FabFilter Pro-R 2 manual](https://www.fabfilter.com/help/pro-r/using/decayrateEQ)
- SuperPlate combines plate selection, pre-delay, modulation, decay and tone shaping for dense vocal tails. [Soundtoys SuperPlate](https://www.soundtoys.com/product/superplate/)
- Altiverb uses recordings of real spaces. Seventh Heaven Professional independently controls sampled early and late components. Portable impulse responses belong to the separate Convolution Reverb workflow. [Audio Ease Altiverb](https://www.audioease.com/altiverb/) · [LiquidSonics Seventh Heaven Professional](https://www.liquidsonics.com/software/seventh-heaven-professional/)

The comparison table reports measured renders. The commercial observations come from vendor documentation.

## Diva verification

The 48 kHz impulse probe uses 100% Mix and zero pre-delay. It drives the left channel at 0.75 and the right channel at −0.5. It confirms silent dry samples at the source frame and different wet onsets.

| Space | First nonzero wet frame | Side energy | Residual dry at the impulse |
| --- | ---: | ---: | ---: |
| Room | 3.48 ms | 48.9% | 0 |
| Hall | 16.31 ms | 52.3% | 0 |
| Plate | 3.40 ms | 51.3% | 0 |
| Modulated | 24.88 ms | 63.4% | 0 |

Hall at 1.9 s Decay attenuated the measured low band by 36.7 dB with Low decay at 25%.
High decay at 10% attenuated the measured high band by 35.0 dB. Both comparisons use mean power from 0.5 to 1 s against a flat 100% control setting.

The impulse probes measure onset, left/right spread, bass and treble tail power, and residual dry signal. Tests vary Size, Reflections, Diffusion and Modulation independently. They verify exact wet timing shifts, 0% Mix, bypass, reset, Stop and the sum of two sends into one return.

The WAV regression saves and reopens the project with synced Pre-delay and free Decay automation. It compares 44.1 kHz and 48 kHz exports to offline playback with different block sizes and checks the requested 700 ms tail. A Splitter and the same dry source verify A + B together.

Play the [17.6-second A/B reel](audio/reverb-spaces-ab.mp3) or regenerate its original WAV with the ignored engine test below. Each pair plays the dry source followed by an RMS-matched insert using the Free defaults. The reel contains Room drums at 0.0 s, Hall voice at 4.4 s, Plate voice at 8.8 s and Modulated chords at 13.2 s. Each wet excerpt starts 2.2 s into its pair.

```sh
DIVA_REVERB_AUDIO=/tmp/diva-reverb cargo test --locked --offline -p diva-engine --lib reverb_spaces_listening_fixture -- --ignored --nocapture
```

The [engine fixtures](../../crates/engine/src/dsp_tests/reverb_spaces.rs) generate the original probe signals. The [WAV regression](../../crates/storage/tests/reverb_spaces.rs) generates and collects its own PCM input.
