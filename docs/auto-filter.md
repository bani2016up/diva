# Auto Filter

Find **Auto Filter** in **Library → Audio FX → EQ & Filters**. Insert it after a sound source, or select it inside a Splitter. Use it for resonant movement and tonal shaping. Use EQ for independent corrective cuts and shelves.

| Control | Range and default |
| --- | --- |
| Response | Low-pass, high-pass, band-pass or notch. Starts at low-pass. |
| Slope | 2 poles or 4 poles. Starts at 2 poles. |
| Cutoff | 20–18,000 Hz. Starts at 1200 Hz. The fader is logarithmic and automation interpolates in Hz. |
| Resonance | 0–100%. Starts at 0%. Increasing resonance narrows band-pass and notch and emphasizes the low-pass or high-pass corner. |
| Drive | 0–24 dB. Starts at 0 dB. The stereo input stages add soft saturation before filtering. |
| Blend | 0–100%. Starts at 100%. Blend at 0% passes the input. |

## Shape and movement

| Response | Use |
| --- | --- |
| Low-pass | Sweep harmonics above a bass fundamental. Use 4 poles for a steeper rolloff. |
| High-pass | Sweep bass out during a transition. Use 2 poles to preserve more low-mid energy near the cutoff. |
| Band-pass | Isolate a moving frequency band. Increase resonance for a narrower accent. |
| Notch | Move a cancellation through the spectrum while retaining bass and treble. Use 4 poles to deepen the cut around its center. |

Make a cutoff automation curve with a right-click on **Cutoff**. To add modulation, select the output diamond of an [LFO](lfo.md) or an [Envelope Follower](envelope-follower.md), then select the filter’s **Cutoff** destination. Adjust **Depth** from the visible cable row or its inspector.

```mermaid
flowchart LR
    LFO[LFO · Sync 1/4] -->|Cutoff| Filter[Auto Filter]
    Drums --> Follower[Envelope Follower]
    Follower -->|Cutoff · signed Depth| Filter
    Synth -->|Audio| Filter
    Filter --> Master
```

For a bass sweep, use the LFO’s default quarter-note **Sync** rate and adjust its bipolar Depth around the base cutoff. Select **Free** on the LFO to set a rate in Hz. For a drum-controlled sweep, feed the drums to an Envelope Follower and connect its unipolar output to Cutoff with positive Depth. To follow the sound’s own envelope, send its upstream output to both the filter and the follower. The Envelope Follower’s Attack and Release start in **Sync** and also support **Free** milliseconds. A drum-to-follower cable carries audio into the detector. The output cable to the filter carries control and keeps the drum signal out of the filter’s audio input.

The response plot follows the cutoff applied by the renderer while playing. Its shaded region shows the possible cutoff range at the current base and cable depths. The range includes all connected cutoff sources and clamps to the available Hz limits. A narrow or zero-width range can result from shallow depths or clamping. The curve displays small-signal gain, including phase cancellation from Blend. Drive creates level-dependent harmonics. Its effect is best compared using the matched examples below.

Disconnect a modulation cable to return to the base cutoff or the active automation curve. The affected filter controls, curves and all remaining cables stay in the project.

## Signal path

The filter processes two independent channel states with one set of controls. It uses a topology-preserving state-variable filter with an optional second stage. The first stage’s resonance maps from Q 0.707 to Q 8. The second uses a fixed Q of 0.707. The two-pole low-pass and high-pass sections roll off at 12 dB/octave, while the two-pole band-pass rolls off at 6 dB/octave on each side.

Cutoff slews with a 0.7 ms time constant. The processor adds zero frames of technical latency. The wet signal has frequency-dependent phase. Blend uses the sample-aligned dry path. In Splitter, A carries the device output and B carries the sample-aligned remainder. Summing both at unity reconstructs the input within floating-point precision. Bypass returns the same aligned input and clears the filter state. Cutoff is limited to 45% of sample rate on lower-rate streams.

## Level-matched examples

Each 48 kHz WAV contains two one-second original synthesized signals separated by 125 ms of silence. Both passages are matched to −20 dBFS RMS.

- [Tempo-locked bass sweep](verification/audio/auto-filter-bass.wav). The first passage is clean and the second uses 20 dB Drive. Both use a four-pole low-pass, a 740 Hz base cutoff, and a quarter-note sine LFO at 120 BPM.
- [Drum-controlled sweep](verification/audio/auto-filter-drum-envelope.wav). The first passage is a static four-pole low-pass at 220 Hz. In the second, synthesized drum pulses open the filter via a separate Envelope Follower and remain inaudible in the mix.

The bass passages peak at −11.08 and −13.62 dBFS. The drum-controlled passages peak at −16.90 and −9.56 dBFS.

The [fixture and export checks](../crates/storage/tests/auto_filter.rs) reproduce both examples. The [processor tests](../crates/engine/src/dsp_tests/auto_filter.rs) compare the response against measured tones and exercise fast cutoff motion, bypass, stereo isolation, timing and Splitter reconstruction.
