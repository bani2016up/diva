# Saturator

Saturator provides six wet transfer curves, frequency-selective drive, and a live input marker. Standalone Saturator and Splitter option 4 share the same processor. Existing projects keep their Drive and Mix settings, automation, and default Tanh sound.

## Controls

| Page | Controls | Behavior |
| --- | --- | --- |
| Main | Drive 0–24 dB · Mix 0–100% | Boost the shaper input and blend the processed signal with dry. |
| 2 | Curve · Output −36 to +12 dB | Select the transfer and trim the wet signal for a level-matched comparison. |
| 3 | Bass and Treble ±9 dB | Apply shelves to the wet signal around 220 Hz and 3 kHz. |
| 4 | Band · Crossover 60–4,000 Hz | Full shapes everything. Low and High shape one band. Split shapes both bands independently. |
| 5 | Low drive ±24 dB · Quality | Offset the low-band drive in Low and Split. Choose Direct or anti-aliased AA. |

| Curve | Sound mechanism | Example |
| --- | --- | --- |
| Tanh | Symmetric, rounded saturation | Add bass harmonics with a small Mix. |
| Soft | A gradual knee that approaches its ceiling more slowly | Soften a drum transient while keeping more of its crest. |
| Hard | Linear up to ±1, then flat | Clip drum peaks and lower Output until the RMS change approaches zero. |
| Tube | Asymmetric, zero-anchored soft clipping followed by a 12 Hz DC blocker | Add even-order harmonics to bass or a sustained chord. |
| Tape | A linked stereo detector drives a soft curve with 3 ms attack and 50 ms recovery | Smooth repeated hits on a stereo drum bus. |
| Fold | A sine transfer reverses slope above its first peak | Use High and AA for moving chord harmonics while keeping the low band. |

The editor plots the static wet transfer. The horizontal axis is the driven input. The markers show the magnitude of the decaying peak on both sides. Split uses the higher peak from its two shapers. Markers at the plot edge indicate a peak outside the displayed range. The live dB readout estimates the short-term RMS change from summed input to mixed output, before routing. Hover over the readout for the peak value. The readout hides on bypass, at idle, and after the meter settles in silence.

```mermaid
flowchart LR
    input["Summed, aligned input"]
    band["Band selection and drive"]
    shaper["Transfer curve"]
    trim["Wet shelves and Output"]
    mix["Dry/Wet"]
    input --> band --> shaper --> trim --> mix --> a["Effect output or Splitter A"]
    input --> mix
    shaper -. "Driven peak" .-> graph["Editor"]
    input -. "Input RMS" .-> graph
    mix -. "Output RMS" .-> graph
    input --> b["Splitter B = input − A"]
    a --> b
```

Low and High pass the other crossover band undistorted into the wet sum. The two bands are complementary before shaping. AA prefilters the driven input with a 75/25 blend of the current and previous sample. It uses the transfer's antiderivative to average the response between successive filtered samples. This reduces folded harmonics and attenuates the top octave. Small signals have about three quarters of a sample of low-frequency phase delay, with zero technical latency. Changes to Curve, Band, and Quality crossfade over 2 ms. New gain and crossover controls settle with a 2 ms smoothing time constant. Bypass returns the aligned input and clears the shaper history. Mix at 0% returns dry exactly.

## Reference workflow

| Documented reference | Relevant controls and repeatable use |
| --- | --- |
| [Ableton Live Saturator](https://www.ableton.com/en/live-manual/12/live-audio-effect-reference/#saturator) | Drive, Output, Dry/Wet, pre/post color, input overlay, high quality, and DC filter. Try Digital Clip and Sine Fold on the same chord. Match Output to compare tone. |
| [Soundtoys Decapitator](https://www.soundtoys.com/product/decapitator/) | Five models, extra drive, reactive tone, and parallel mix. Use high drive and reduce Mix on the drum signal. |
| [FabFilter Saturn 2](https://www.fabfilter.com/products/saturn-2-multiband-distortion-saturation-plug-in) | Per-band distortion, dynamics and tone, variable crossovers, and optional oversampling. Drive only the higher band of the bass signal. |
| [Softube Tape](https://www.softube.com/products/plug-ins/tape) | Three machines, tape speed, amount, high shelf, and parallel mix. Compare the crest and tail of the drum signal. |
| [iZotope Trash](https://izotope.com/products/trash) | Blended distortion, tilt, multiband, envelope, and optional oversampling. Fold the upper band of the chord with oversampling switched off and on. |
| [Soundtoys Radiator](https://www.soundtoys.com/product/radiator/) | Two tube gain stages, bass and treble controls, mix, and optional noise. Try asymmetric drive on bass and monitor the silent tail. |

The commercial controls above come from manufacturer documentation. The following comparison uses five Airwindows processors as measurable substitutes. Their C++ `processReplacing` functions were built from revision `2b01569fde968f0ff7cd6c8caa0cbb5bea7eff89` and run in a minimal host. These are sample measurements from the processors, with no subjective audition.

### Matched material

Each test signal is one second long. Here, `s(f, t) = sin(2πft)` and `u = t modulo 0.25`, in seconds.

| Signal | Expression |
| --- | --- |
| Bass | `s(55,t) + 0.3 s(110,t)` |
| Drums | `exp(-18u) s(60,u) + 0.35 exp(-70u) (s(2600,u) + s(7200,u))` |
| Chord | `s(220,t) + s(277,t) + s(330,t)` |

Each input starts at −20 dBFS RMS. The references receive +18 dB before processing. Diva uses +18 dB Drive at 100% Mix. For comparison, match each output to −20 dBFS RMS. The reference harness fed the same material to both channels and seeded random state with `srand(1)`. The Diva fixtures drive the left channel. Tape's linked detector takes the stronger channel, so this gives the same left output as dual mono.

| Mode at 48 kHz | Reference VST parameters in order | Bass H3 (dBc) | Matched sample peaks in dBFS, bass / drums / chord | Observed behavior |
| --- | --- | ---: | --- | --- |
| Dry | — | — | −16.25 / −4.62 / −12.50 | Comparison |
| [Drive](https://github.com/airwindows/airwindows/tree/2b01569fde968f0ff7cd6c8caa0cbb5bea7eff89/plugins/WinVST/Drive) | .5, 0, 1, 1 | −17.47 | −18.26 / −15.33 / −17.87 | Broadband overdrive compresses the drum crest. |
| [ClipOnly2](https://github.com/airwindows/airwindows/tree/2b01569fde968f0ff7cd6c8caa0cbb5bea7eff89/plugins/WinVST/ClipOnly2) | — | −28.93 | −17.40 / −14.10 / −16.59 | Threshold clipping preserves more crest than Drive. |
| [ToTape6](https://github.com/airwindows/airwindows/tree/2b01569fde968f0ff7cd6c8caa0cbb5bea7eff89/plugins/WinVST/ToTape6) | .5, .75, .5, 0, .5, 1 | −16.08 | −18.51 / −15.75 / −17.89 | Produces the lowest first-difference RMS on drums, −40.65 dBFS. |
| [Tube2](https://github.com/airwindows/airwindows/tree/2b01569fde968f0ff7cd6c8caa0cbb5bea7eff89/plugins/WinVST/Tube2) | 1, .8 | −14.07 | −18.81 / −16.23 / −18.68 | Produces the strongest bass H3 and lowest drum peak. Chord mean is +0.000421. |
| [MultiBandDistortion](https://github.com/airwindows/airwindows/tree/2b01569fde968f0ff7cd6c8caa0cbb5bea7eff89/plugins/WinVST/MultiBandDistortion) | .5, .25, 0, .3, 0, 1, 1, 1, .75 | −30.41 | −16.42 / −3.31 / −12.99 | Adds the least bass H3 and yields the highest drum peak. |

At 44.1 kHz, the reference order by bass H3 and matched drum peak is unchanged. ToTape6 measures −16.21 dBc on the bass and −15.72 dBFS on the drums. MultiBandDistortion's matched drum peak reaches −1.92 dBFS. Diva uses its own transfer laws and crossover.

### Diva measurements

The matched peaks below are for 48 kHz. At 44.1 kHz, the peak differences across rates are at most 0.02 dB in these fixtures. H2, H3, and peak amplitude use a separate 0.24-amplitude coherent sine. The mean is below 0.0001 for all six curves. The alias test uses eight tones above one quarter of the sample rate. It compares folded harmonic energy to the measured fundamental at each frequency.

| Curve | Matched peaks in dBFS, bass / drums / chord | Sine peak | H2 / H3 in dBc | Aliases in dBc, Direct → AA |
| --- | --- | ---: | --- | --- |
| Tanh | −17.10 / −12.99 / −15.52 | 0.957 | < −100 / −15.89 | −15.68 → −25.78 |
| Soft | −17.22 / −12.65 / −15.64 | 0.886 | < −100 / −15.62 | −15.30 → −23.87 |
| Hard | −17.24 / −13.96 / −16.40 | 1.000 | < −100 / −13.31 | −13.10 → −34.21 |
| Tube | −15.03 / −8.75 / −12.79 | 1.061 | −16.31 / −17.52 | −13.53 → −16.92 |
| Tape | −15.25 / −8.77 / −12.13 | 0.666 | < −100 / −26.64 | −26.63 → −35.05 |
| Fold | −16.93 / −13.01 / −15.80 | 1.000 | < −100 / −14.12 | −14.11 → −29.38 |

### Verification

Run the focused checks from the workspace. The engine fixtures print measured peaks, DC, harmonics, and the eight-tone alias comparison at both rates. They also print the trim and peak for each matched stimulus.

```sh
cargo test --locked --offline -p diva-domain --test saturator
cargo test --locked --offline -p diva-engine --lib dsp::saturator::tests -- --nocapture
cargo test --locked --offline -p diva-storage --test audio_player saturator_
cargo test --locked --offline -p diva-desktop saturator_transfer_shows_
```

The tests cover exact legacy PCM and automation, zero Mix, bypass history, extreme drive, silence, band selection, and A + B recovery. Playback and render comparisons at 44.1 and 48 kHz exercise multiple host block sizes. The storage fixture saves and reopens new controls with automation, then compares float WAV frames against the render. The desktop fixture checks Splitter and standalone displays and Undo.
