# Convolution Reverb

Convolution Reverb recreates the reflections and tail of an impulse response (IR). Find it under **Audio FX → Time & Space**. Use it when the timing and color of a particular capture matter. The algorithmic Reverb spaces are useful when you want independent control over geometry, diffusion and frequency-dependent decay.

## Load and shape a response

1. Add **Convolution Reverb**, then select **Load IR**. Diva collects a project-owned copy of a mono or stereo WAV or FLAC.
2. Set **Start** and **End** to trim the source in seconds. The selected start becomes the origin of the response. Leading silence inside that selection remains part of the capture. The retained region can be up to 12 seconds.
3. Set **Decay** to add attenuation towards the end of the selected response. It starts at 0 dB and moves linearly in decibels to the chosen attenuation. At 0 dB the capture keeps its original decay.
4. Connect the node to Master. With playback paused, select **Audition IR** to hear the trimmed and shaped response at the output rate. The response preview keeps the song cursor fixed and limits its peak to −6 dBFS.
5. Use **Replace** to select another response. A rejected file leaves the current response available. Undo recalls the previous file and region. To restore a missing project asset, use **Locate** and select a copy that matches its saved checksum.

The top plot shows linear peaks of the shaped response. The lower trace shows the same peaks on a 0 to −80 dBFS scale. Both use the collected recording data. The response duration excludes technical latency and added pre-delay.

Mono responses use the same filter on both input channels. Stereo responses use the left filter on the left input and the right filter on the right input. Cross-channel and four-channel captures require conversion before import.

![Convolution Reverb showing a trimmed capture, its shaped waveform, and a logarithmic tail trace.](screenshots/convolution-reverb.png)

## Controls and routing

| Control | Effect |
| --- | --- |
| Pre-delay | Shifts the wet response. Defaults to Sync 1/128. Choose Free for a setting from 0 to 6000 ms. |
| Mix | Blends the delay-aligned dry path with the wet path. Use 100% on a dedicated return. |
| Low cut | High-pass filter on the wet output, 0 to 1200 Hz. Set 0 to disable it. |
| High cut | Low-pass filter on the wet output, 0 to 24,000 Hz. Set 0 to disable it. |
| Wet gain | Scales the wet output by −36 to +12 dB. |

The five dials support automation and continuous modulation. Trim and Decay edit the prepared response. They are Undoable file settings. The editor uses Diva's Sync and Free timing controls for Pre-delay.

```mermaid
flowchart LR
    A[Audio source A] -->|Direct| M[Master]
    B[Audio source B] -->|Direct| M
    A -->|Send| R[Convolution Reverb · 100% wet]
    B -->|Send| R
    R --> M
```

As a shared return, one Convolution Reverb processes the stereo sum of all its sends. The renderer aligns the direct and return paths by the technical delay. Capture arrivals and Pre-delay still occur at their chosen musical offsets. Bypass sends the aligned dry signal. The empty node passes aligned dry audio until a response is loaded.

Convolution Reverb has its own Library ID, `convolution-reverb`. It is available as a standalone effect. Preparing an external asset and its bounded convolution state requires a dedicated node, so it has no Splitter selector.

## Processing and portability

The response is resampled at the current output rate with a windowed-sinc filter. Rate conversion preserves its time origin and scales the impulse coefficients to preserve convolution gain. A neutral, fully wet render at the source rate reproduces the prepared response when the input is a stereo unit impulse.

The convolution starts with 128-frame partitions and uses progressively larger partitions for later regions. The longer partitions stagger transforms and spread their spectral accumulation over several callback blocks. Preparation, allocation and retirement occur on the control thread. The live graph reserves up to 128 MiB of prepared convolution state. Active and queued replacements can coexist within a 256 MiB budget for prepared state. Decoding and resampling use temporary memory on the control thread.

Technical latency is 128 frames, or 2.67 ms at 48 kHz and 2.90 ms at 44.1 kHz. Free pre-delay can use fractional frames. Bypass preserves technical delay and clears the wet history. Musical loop wraps preserve the captured tail. Playback drains the captured tail and final Pre-delay at song end. Seek and Stop reset the response. Replacing a loaded response rebuilds the graph and pauses playback at the current transport position.

WAV export compensates the initial 128 frames and flushes the technical delay at the end. Include enough **Tail** for the selected response and any Pre-delay after your requested range. The project keeps the assets needed by every active response in its own folder. Moving the folder preserves playback and export without the import source.

## Listening comparison

The two examples use the same original six-hit test phrase, the same 64% Mix and the same output range. The room uses a short 270 ms response with close reflections. The hall uses a 4.2 s response with separated stereo arrivals and a longer diffuse tail. Each capture and the phrase are generated by the reproducible engine fixture. The exports are matched to −25 dBFS RMS across the first 1.5 seconds.

- [Short room](verification/audio/convolution-room.flac)
- [Long hall](verification/audio/convolution-hall.flac)

The room falls silent in the 2–3 s window. The hall measures −44.56 dBFS RMS in that same window. The tracked FLACs decode to the exact PCM generated by the integrated renderer.

### Callback timing

Five runs on arm64 macOS development builds used a 48 kHz rate and 128-frame callbacks. Each run measured the callback that installed the graph and 2,250 following callbacks. The hall replaced the short room in the same live graph. Its FFT preparation ran on the control thread.

| Response | Prepare | Callback applying the graph | Playback callback p95 | Playback callback maximum |
| --- | ---: | ---: | ---: | ---: |
| 270 ms room | 9.58–16.42 ms | 0.079–0.532 ms | 0.212–0.242 ms | 0.378–28.701 ms |
| 4.2 s hall | 60.87–73.53 ms | 0.080–0.142 ms | 0.216–0.380 ms | 0.781–3.710 ms |

On the final revision, the hall took 61.04 ms to prepare and 0.086 ms to activate. Its largest sustained callback took 0.897 ms.

The 128-frame deadline is 2.67 ms at 48 kHz. All measured graph changes completed within that period. Two runs had playback callback wall-time maxima above the deadline. The harness measured wall time on a host running other builds and did not measure hardware audio xruns. The callback heap guard passed during both processing and replacement.

Run the focused checks from the repository root.

```sh
cargo test --locked --offline -p diva-engine --lib convolution
cargo test --locked --offline -p diva-storage --test convolution
cargo test --locked --offline -p diva-desktop --bin diva convolution
cargo test --locked --offline -p diva-engine --lib convolution_build_listening_examples -- --ignored --nocapture
```

For a timing comparison, run the last command after other builds have finished. The example generator produces 48 kHz stereo WAV files in `target/convolution-evidence`. The repository includes lossless FLAC copies of these listening files. Diva ships no impulse response library with this effect.
