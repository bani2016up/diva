# Native editing and playback trial

Rune rendered the actual desktop at 1512 × 982 logical points, scale 2, using an offscreen Metal surface.
The test stepped at a target of 30 frames per second.
CPAL sent the output to BlackHole 2ch at its existing 48,000 Hz, stereo F32, 512-frame configuration.
No hardware defaults or system volume changed.

## Reproduction

Build before measuring. Otherwise peak memory includes compiler processes.
These opt-in checks require a local BlackHole 2ch device and do not fall back to another output.

```sh
cargo test --release -p diva-desktop --no-run
cargo test --release -p diva-desktop audio::trial::song::play_the_delivery_phrase -- --ignored --nocapture --test-threads=1
/usr/bin/time -l cargo test --release -p diva-desktop audio::trial::song::full_song -- --ignored --nocapture --test-threads=1
/usr/bin/time -l cargo test --release -p diva-desktop audio::trial::rune_playback_matrix -- --ignored --nocapture --test-threads=1
cargo test --release -p diva-desktop audio::trial::capture_workspace -- --ignored --nocapture --test-threads=1
```

[Trial driver](../../crates/desktop/src/audio/trial.rs) · [Phrase and full song](../../crates/desktop/src/audio/trial/song.rs) · [Output timing source](../../crates/engine/src/device/output.rs)

## D7 two-bar phrase

The test assigns Glass Keys and enters a note through the real piano roll.
It waits for a measured Master peak, undoes the entry and stops before the next iteration.
The interval to audio ends on completion of the first callback containing a nonzero output sample.
The meter interval estimates the first observed frame with a peak above −80 dBFS.
The probe subtracts a nominal five-millisecond sleep. Scheduler overshoot remains in that estimate.
Both exclude physical speaker and monitor latency.

| Entry | Pointer dispatch, ms | First output, ms | Approximate meter, ms | Longest offscreen frame, ms |
| --- | ---: | ---: | ---: | ---: |
| 1 | 0.03 | 6.73 | 41.76 | 7.01 |
| 2 | 0.08 | 8.39 | 52.05 | 9.32 |
| 3 | 0.08 | 3.19 | 35.77 | 9.43 |
| 4 | 0.19 | 14.91 | 64.46 | 9.85 |
| 5 | 0.04 | 8.56 | 62.13 | 5.66 |
| 6 | 0.08 | 9.27 | 30.43 | 10.92 |

An earlier cold run needed 287.92 ms before its meter update.
A second run recorded 271 ms for initial graph preparation on the worker, then 1–2 ms per note edit.
The earlier run lacked a nonzero-output timestamp. Its exact audio onset remains unknown.

The two shared placements subsequently played once each at 120 BPM.
C4/E4 attacks occurred at quarter offsets 0, 2, 4 and 6 with velocities 100, 80, 100 and 80.
Playback ended at exactly two bars in 4.015 s wall time.
378 callbacks took 0.204/0.342/0.570 ms at p50/p95/maximum. There were zero xruns.
An end-of-song seek, loop wrap, new first attack and Stop all passed.

## First Light full song

The full 32 bars ran for 79.992 s after setup, averaging 26.27 measured steps per second.
Analysis was enabled on all thirteen audio cables. The count verifies signal entries independently of spectrum contents.
All 7,501 observed callbacks finished before the device deadline. Xruns and skipped analyses were both zero.
Peak holds reached −8.21 dBFS left and −7.91 dBFS right.

| Sample | Median, ms | p95, ms | Maximum, ms |
| --- | ---: | ---: | ---: |
| Audio callback | 1.615 | 2.394 | 3.165 |
| Offscreen frame, 2,101 samples | 14.354 | 22.706 | 106.249 |
| GPU | 3.942 | 7.452 | 9.614 |

The process used 41.8% of one CPU core on average.
Peak resident memory reported by `/usr/bin/time -l` was 357,040,128 bytes, about 340.5 MiB.
Sampled memory showed no sustained growth.

| Elapsed seconds | 5 | 10 | 15 | 20 | 25 | 30 | 35 | 40 | 45 | 50 | 55 | 60 | 65 | 70 | 75 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| RSS, MiB | 220 | 221 | 94 | 86 | 88 | 95 | 105 | 109 | 109 | 106 | 108 | 105 | 107 | 104 | 108 |

## Editing matrix

Each case renders sixty measured frames after setup.
Playback leaves the graph untouched. Notes edits a focused piano roll.
Pan moves the visible canvas. Rewire performs a structural disconnect and Undo, resuming explicitly after a structural pause.
The selected mode analyzes a single cable.
Durations report p50/p95/maximum in milliseconds. Dispatch covers the input call.
Frame includes dispatch, pending layout, paint and synchronous offscreen rendering. GPU is a distinct sample from Rune.
The checks exclude display scanout. CPU is process time divided by wall time.
Memory is the larger of the samples at the start and end of each case.

| Song | Input | Signals | Dispatch | Frame | GPU | Callback | Callbacks | CPU % | RSS MiB |
| --- | --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Night Drive | Playback | off | 0.000/0.000/0.001 | 12.742/19.908/95.843 | 5.166/8.274/9.304 | 0.873/1.164/1.549 | 222 | 25 | 143.3 |
| Night Drive | Notes | off | 0.055/0.103/0.194 | 14.120/17.470/39.826 | 4.662/7.400/8.401 | 0.849/1.630/1.986 | 219 | 35 | 129.8 |
| Night Drive | Pan | off | 0.025/0.058/0.073 | 15.639/20.190/21.957 | 4.800/8.140/8.526 | 0.794/1.419/1.889 | 219 | 34 | 142.8 |
| Night Drive | Rewire | off | 0.000/0.663/0.932 | 11.441/18.694/19.303 | 5.138/7.957/9.026 | 0.472/0.979/1.278 | 225 | 50 | 176.5 |
| Night Drive | Playback | one | 0.000/0.000/0.009 | 16.176/24.479/27.356 | 5.525/8.247/9.057 | 1.082/1.993/2.446 | 211 | 36 | 181.5 |
| Night Drive | Notes | one | 0.063/0.090/0.946 | 18.694/22.542/30.331 | 6.015/8.594/9.825 | 0.927/1.949/2.167 | 213 | 47 | 183.8 |
| Night Drive | Pan | one | 0.023/0.041/0.084 | 19.500/23.800/24.838 | 5.206/8.348/9.036 | 0.899/1.854/2.113 | 206 | 45 | 185.7 |
| Night Drive | Rewire | one | 0.000/0.678/1.046 | 11.726/18.562/19.483 | 4.832/8.083/9.698 | 0.484/1.023/1.227 | 212 | 56 | 185.7 |
| Night Drive | Playback | all | 0.000/0.000/0.001 | 15.628/21.482/25.842 | 5.239/8.430/9.024 | 0.990/1.988/2.244 | 217 | 37 | 191.4 |
| Night Drive | Notes | all | 0.066/0.106/0.145 | 16.997/22.051/24.570 | 4.603/8.242/11.217 | 0.929/1.931/2.188 | 213 | 49 | 191.4 |
| Night Drive | Pan | all | 0.024/0.038/0.100 | 19.677/25.151/27.147 | 5.358/9.263/10.526 | 0.881/1.722/2.145 | 207 | 47 | 192.5 |
| Night Drive | Rewire | all | 0.000/0.769/0.986 | 12.423/18.707/22.347 | 5.173/8.259/10.828 | 0.525/1.132/1.434 | 214 | 57 | 194.9 |
| First Light | Playback | off | 0.000/0.000/0.000 | 14.463/21.732/44.063 | 3.304/5.942/6.360 | 1.528/2.202/2.690 | 218 | 39 | 351.1 |
| First Light | Notes | off | 0.057/0.080/0.105 | 17.255/21.834/24.273 | 4.000/6.968/7.071 | 1.374/2.391/2.689 | 208 | 56 | 350.2 |
| First Light | Pan | off | 0.022/0.034/0.041 | 19.552/24.498/26.259 | 3.482/6.187/6.405 | 1.246/2.014/2.325 | 205 | 53 | 267.3 |
| First Light | Rewire | off | 0.000/1.389/1.917 | 15.314/22.215/25.415 | 3.445/5.467/6.391 | 1.131/1.734/2.080 | 215 | 39 | 267.3 |
| First Light | Playback | one | 0.000/0.001/0.002 | 13.476/22.031/29.378 | 3.410/6.917/7.372 | 1.412/2.231/2.789 | 215 | 38 | 268.9 |
| First Light | Notes | one | 0.062/0.100/0.127 | 18.787/25.431/28.707 | 4.594/7.484/9.090 | 1.465/2.237/2.647 | 210 | 59 | 236.3 |
| First Light | Pan | one | 0.024/0.044/0.119 | 18.489/22.991/28.926 | 3.325/6.527/6.944 | 1.203/2.219/2.349 | 206 | 52 | 237.4 |
| First Light | Rewire | one | 0.000/1.343/1.817 | 15.461/20.399/24.091 | 3.329/6.282/7.294 | 1.201/1.797/2.215 | 215 | 39 | 235.7 |
| First Light | Playback | all | 0.000/0.000/0.002 | 14.626/20.662/26.416 | 3.368/7.174/7.890 | 1.458/2.099/2.433 | 219 | 42 | 236.7 |
| First Light | Notes | all | 0.057/0.087/0.129 | 18.114/24.074/40.303 | 4.194/7.368/8.689 | 1.322/2.223/2.539 | 212 | 57 | 236.8 |
| First Light | Pan | all | 0.022/0.041/0.072 | 20.804/24.039/26.989 | 3.926/6.550/7.440 | 1.198/2.202/2.368 | 207 | 56 | 238.0 |
| First Light | Rewire | all | 0.000/1.205/1.763 | 14.680/23.480/85.179 | 3.314/6.411/7.809 | 1.159/1.811/2.335 | 226 | 40 | 226.6 |

Across the final 24 cases, 1,440 frames took 54.73 s of measured wall time.
This yielded 26.31 measured frames per second, including pacing sleeps.
Peak process RSS was 370,737,152 bytes. All 5,134 callbacks met their deadlines with zero xruns.
The largest per-case p95 frame time was 25.431 ms. Maximum input dispatch was 1.917 ms.
The first Night Drive playback case contained a 95.843 ms frame.

Previous runs included isolated 205.659 and 211.429 ms frames.
The final matrix did not reproduce those extremes. The full-song run still included one frame reaching 106.249 ms.
The 211.429 ms case spent 205.78 ms in Rune's update phase.
The surrounding process RSS samples also fell sharply. That observation does not establish a cause.

The app retains the canvas dots and timeline note miniatures by geometry and content.
A [rebuild counter](../../crates/desktop/src/tests/retained.rs) confirms that transport ticks and panning reuse them.
The [keyboard measurement](../../crates/desktop/src/tests/sounds.rs) counts one instrument traversal per populated octave instead of twelve.

## Native Metal presentation trace

A release build replayed Night Drive on a real macOS window at 1512 × 982 points, scale 2, 120 Hz.
The profile was isolated from the user's settings. Its only output was the verified CoreAudio ID `coreaudio:BlackHole2ch_UID`.
Play was pressed at 2.5 seconds and released 80 ms later.
The replay targeted Pause at 2.75 and 4.5 seconds to check playback.

Rune recorded a CPU submission time for each frame and Metal's `presentedTime` for each displayed drawable.
The table starts at the first Play event at 2591.837 ms. It covers 679 presented frames in about 5.78 seconds.
The shorter trace produced 188 playback frames, ending before the later Pause check.

| Native measurement | Median, ms | p95, ms | Maximum, ms |
| --- | ---: | ---: | ---: |
| CPU work on 162 scene commits | 5.761 | 6.332 | 6.778 |
| CPU submission interval | 8.285 | 13.099 | 21.389 |
| Submission to Metal presentation | 31.003 | 31.302 | 39.425 |
| Consecutive Metal presentations | 8.333 | 8.334 | 25.000 |
| Presentations with changed geometry | 33.334 | 41.667 | 50.000 |

The frame limit forces continuous redraws, including unchanged scenes.
The 162 scene commits produced about 28 visible updates per second.
The largest changed-scene interval was 41.667 ms on the shorter run.
Neither playback sample reproduced the isolated 100–211 ms offscreen stalls.
These brief traces cannot exclude rare stalls or establish hardware input latency.

Startup is separate. Before Play, maximum submission intervals reached 76.885 ms on the longer trace and 280.670 ms on the shorter trace.
Seven and five startup frames respectively lacked presentation timestamps.
Offscreen tests settle pending work and render synchronously. These separate measurements cannot establish a common cause for outliers.

The following reproduction uses a fresh temporary profile. Confirm the local BlackHole device ID before replaying.
The measurement harness imposed an additional 16-second process timeout.

```sh
set -eu
cargo build --release -p diva-desktop
profile="$(mktemp -d "${TMPDIR:-/tmp}/diva-trace.XXXXXX")"
mkdir -p "$profile/Library/Application Support/Diva"
cat > "$profile/Library/Application Support/Diva/settings.json" <<'JSON'
{"device":{"id":"coreaudio:BlackHole2ch_UID","firstChannel":0,"rate":0,"buffer":0},"display":"spectrumPeak"}
JSON
cat > "$profile/replay.json" <<'JSON'
[
  {"t":2.5,"type":"tap","key":"play"},
  {"t":2.75,"type":"move","key":"pause"},
  {"t":2.82,"type":"move","x":18,"y":54},
  {"t":3,"type":"mark","name":"Playing"},
  {"t":4.5,"type":"move","key":"pause"},
  {"t":4.56,"type":"move","x":18,"y":54},
  {"t":4.65,"type":"mark","name":"PlayingVerified"}
]
JSON
HOME="$profile" CFFIXED_USER_HOME="$profile" target/release/diva \
  --native --trace "$profile/native.jsonl" --frames 960 --window-script "$profile/replay.json"
```

For the shorter trace, use 440 frames. Filter from the Play event in `ev` and take differences between successive `t` or `present_ms` values.
For changes only, filter rows containing `e` before taking presentation differences.
CPU work uses `quality.cpu_ms` on rows containing `commit`. The table uses the nearest-rank p95.

## Capture index

The opt-in capture writes the app surface directly to PNG in `target/screenshots`.
The first four frames use measured output from Night Drive near bar 13.
The last frame opens the instrument selector after Stop.

| File | Scene | Logical points |
| --- | --- | --- |
| `night-drive.png` | All three branches, thirteen analyzed cables and active placements | 1512 × 982 |
| `piano.png` | Oscillator focus with three held chord tones | 1512 × 982 |
| `effects.png` | Air & Space group Fit with shared return labels | 1512 × 982 |
| `compact.png` | Minimum workspace with transport and placement activity | 960 × 520 |
| `sounds.png` | Glass Keys instrument with category selector | 1512 × 982 |
