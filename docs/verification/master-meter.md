# Master measurement checks

[Listening workflow](../workspace.md#master-meters) · [Engine](../audio-engine.md#master-measurement) · [Export](../project.md#stereo-wav)

## Reference and scope

The [stereo meter](../../crates/engine/src/analysis/master.rs) follows the energy gates and four-phase true-peak filter in [ITU-R BS.1770-5](https://www.itu.int/rec/R-REC-BS.1770-5-202311-I/en).
The time windows follow [EBU Tech 3341](https://tech.ebu.ch/docs/tech/tech3341.pdf).
The [K-weighting design](../../crates/engine/src/analysis/master/filter.rs) uses the rate-dependent shelf and high-pass parameters also documented in [libebur128](https://github.com/jiixyj/libebur128/blob/master/ebur128/ebur128.c).
All channels below are stereo. These comparisons cover the listed signals only. No formal certification was performed.

1. Filter each channel with two biquads and sum channel energies. Form 400 ms windows at 100 ms hops.
2. Exclude incomplete windows. Reject blocks at or below −70 LUFS. Compute a second threshold 10 LU below the surviving programme level.
3. The [bounded gate](../../crates/engine/src/analysis/master/gate.rs) stores actual energy and count. Relative membership uses 0.01 LU bins between −70 and +93.83. The last bin collects larger values.
4. Only the relative threshold bin is approximate. Programme material concentrated exactly at that boundary can give a different gated result.
5. The peak detector checks raw samples and the four interpolated phases. It drains its finite impulse response at completion, pause or preview hold without extending the loudness measurement.
   Resume starts with an empty interpolation history and preserves the previous maximum.
6. Stereo statistics cover the latest four 100 ms slices plus the current partial slice. Balance uses the RMS difference divided by the RMS sum. Correlation uses the normalized L/R dot product. It stays empty if one channel is within eight double-precision epsilons of zero relative to the louder channel.
   This ignores hard-pan roundoff without changing audio or hiding genuinely quiet stereo.
7. The vectorscope shows 96 recent stereo pairs with display-only gain. Vertical measures sum, horizontal measures difference.
   Each of 24 short windows retains four actual sample pairs at the minimum and maximum of each axis.
   A repeating eight-frame signal checks that louder mono peaks leave the side component visible.
   A quarter-rate antiphase test at 44.1 and 48 kHz checks both polarities and identical results across block sizes.

## Independent comparison

Generate the five-second floating-point fixtures from [master_meter.rs](../../crates/engine/tests/master_meter.rs). Feed stereo little-endian samples into the [FFmpeg ebur128 filter](https://ffmpeg.org/ffmpeg-filters.html#ebur128-1).
Use the last complete M, S and I readings and the maximum true peak. Run both rates.

```sh
ffmpeg -hide_banner -f f32le -ar 48000 -ac 2 -i signal.f32 -af ebur128=peak=true -f null -
ffmpeg -hide_banner -f f32le -ar 44100 -ac 2 -i signal.f32 -af ebur128=peak=true -f null -
```

| Signal | FFmpeg 9.1 reference | Diva tolerance |
| --- | --- | --- |
| 997 Hz, 0.1 peak, both channels | −20.0 integrated LUFS | 0.1 LU |
| Same signal, left only | −23.0 integrated LUFS | 0.1 LU |
| Three tones and two gain changes | −18.0 momentary, −22.7 short-term, −13.6 integrated LUFS | 0.1 LU |
| Three tones, maximum L/R | −8.0 and −19.3 at 44.1 kHz, −8.0 and −19.4 at 48 kHz, dBTP | 0.3 dB left, 0.45 dB around −19.35 right |
| Quarter-rate sine with π/4 offset, 0.9 peak and 50 ms fades | −0.9 dBTP | 0.3 dB, sample peak −3.93 ±0.02 dBFS |

For the mixed programme, left uses 30 and 1,250 Hz with amplitudes 0.1 and 0.3. Right uses 7,254 Hz at 0.1.
Apply unity for two seconds, 0.01 for two seconds and 0.5 for the final second.
Repeat the reference signals at both rates. Silence, identical channels, opposite polarity, single-channel input, filter drain and reset have separate assertions.

## Integration checks

```sh
cargo test --locked -p diva-engine --test master_meter
cargo test --locked -p diva-engine --lib master_meter
cargo test --locked -p diva-storage --test export master_meter
cargo test --locked -p diva-desktop -- master_meter the_toolbar_matches
```

- [Live tests](../../crates/engine/src/live_tests.rs) compare the actual post-gain samples with a separate meter and count heap events during callback processing.
  They cover manual reset, pause, Stop, seek, loop, disabled cable analysis, preview during playback and metronome exclusion.
  Polls between Reset and the next callback must return empty readings. The callback acknowledges all accepted resets after publishing the block.
  A preview refused because the note already sounds must not hold measurement. An existing delayed preview holds it even when Play and Release arrive together.
- [Callback tests](../../crates/engine/src/live/callback.rs) compare a preview crossing a loop restart within a block and across two blocks.
  A same-project replacement followed immediately by Play measures two separate peaks, matching the result with a paused callback.
  They also inject a late render failure after a valid prefix. The silent output clears the partial run.
- [WAV tests](../../crates/storage/tests/export.rs) read the final file independently after writing a selected range and a half-second tail.
  All three normalized encodings and an unnormalized PCM render match measured sample peak, true peak and integrated loudness exactly.
- [Rune input](../../crates/desktop/src/audio/tests.rs) opens the panel by both routes, checks the values and sends Reset.
  Hiding the monitor sends no audio request. The session revision stays unchanged.
- A [canvas test](../../crates/desktop/src/canvas/routing.rs) keeps the WAV result and selected nodes unchanged when opening the panel.
- The [export notice](../../crates/desktop/src/files/tests/export.rs) distinguishes the final WAV from Live Master and identifies normalized output.

### Live callback timing

Run `cargo test --locked -p diva-engine --lib master_meter_callback_budget -- --nocapture`.
The native monitor sends no audio command when opened or hidden. Cable analysis switches between **Off** and **All**.
The check compares 65,536 samples per channel and the complete Master reading for identical input.
It also counts Rust heap operations inside each callback and reports the 128-frame wall times.

In a local run at 48 kHz, the 512 blocks per mode had no Rust heap operations and no missed 2.67 ms deadlines.
Off measured 34 µs median and 57 µs at p99. All measured 34 µs median and 50 µs at p99.
These are in-process measurements on one instrument without a hardware output. Machine load affects wall times.

### Export results

The [Rune layout tests](../../crates/desktop/src/tests/routing.rs) display the Master peak and the normalized WAV results for 22,050,000 frames.
At 1200 × 800 the entire message fits one line. At 960 × 520 the meter and individual readings remain visible side by side.
Both checks inspect text clipping, including the final normalization indicator.
