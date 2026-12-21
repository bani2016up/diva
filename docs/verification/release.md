# Native release verification

Tested a clean checkout of `eaac7697e8e0a4bd6cd9b07eb7833eb05200c836` on arm64 macOS 27.2.
All commands ran from the repository root with its existing Cargo target directory.

## Automated checks

| Workspace suite | Passed |
| --- | ---: |
| Desktop | 182 |
| Domain | 41 |
| Engine | 87 |
| Library | 10 |
| SFZ | 4 |
| Storage | 30 |
| Total | 354 |

```sh
cargo fmt --all -- --check
DIVA_TEST_PORTABLE_EXAMPLES="$PWD/dist/Examples" cargo test --locked --workspace
cargo clippy --locked --workspace --all-targets -- -D warnings
```

All three commands passed. The sampler lifecycle test invoked its ignored child in five fresh processes.
The four remaining opt-in tests ran separately below.
`git diff --check bbe2e94 -- . ':!assets'` passed.
The separate assets check flagged one trailing blank line in [Glass Keys](../../assets/sounds/glass-keys/patch.sfz#L569), inherited at import in `d535aa1`.

## Live output

```sh
cargo test --locked --release -p diva-desktop audio::trial -- --ignored --test-threads=1 --nocapture
```

All four [Rune and Metal trials](desktop-performance.md) passed on BlackHole 2ch at 48 kHz, stereo F32 and 512 frames.
The 24 editing cases covered playback, notes, panning and rewiring with analysis off, selected or global.

| Workload | Callbacks | Maximum, ms | Misses | Xruns |
| --- | ---: | ---: | ---: | ---: |
| Night Drive editing matrix | 2,534 | 2.274 | 0 | 0 |
| First Light editing matrix | 2,539 | 2.832 | 0 | 0 |
| First Light, 32 bars | 7,503 | 3.236 | 0 | 0 |
| Two-bar delivery phrase | 377 | 0.423 | 0 | 0 |

First Light ran for 80.008 s with all thirteen cables analyzed and zero skipped updates.
The first note entered during graph preparation reached a nonzero output block in 232.38 ms. Five warm entries took 4.05–11.14 ms.
Before the ruler focus fix, `d18568e` took 234.37 ms on first entry and 7.53–11.96 ms for five warm entries.
These timings exclude physical monitor latency. The [short-loop stress test](engine.md#preflight-for-repeated-sampler-resets) covers the much smaller unpaced cases separately.

A separate queue probe replayed 48 early Play, key-up, Stop and timeout sequences on six native samplers. No voice remained active.
Key-up arriving before the first block produced silence. Paused previews stopped by 380 ms.
While playing, note-off at 380 ms let the dry sfizz release fall below −100 dBFS within a further 6.42 ms.

## Portable projects and application

Both example folders reopened and rendered to fresh paths with 48 kHz, stereo PCM24 and normalization.
The comparison used complete WAV bytes, including headers. All 641 collected assets matched the recorded sizes and SHA-256 digests.

| Song | Tail | Stereo frames | WAV SHA-256 |
| --- | ---: | ---: | --- |
| First Light | 1.5 s | 3,912,000 | `c436ea1f4027662c21215515139495bc5e0277dc93ec2211903a261a714d7195` |
| Night Drive | 2 s | 3,068,903 | `7111c0cae6db23218dce9c3ed14f56be4a9c8a960d75f58abf8c31da2ea42b55` |

```sh
scripts/package-macos.sh
scripts/test-package-macos.sh
codesign --verify --strict --deep --verbose=2 dist/Diva.app
```

The signed local app passed [relocation, dependency, icon and sound checks](engine.md#local-application).
The relocated copy launched from an empty directory. A temporary probe next to its executable rendered all 27 banks using the bundled sampler.
A fresh check matched all 645 hashes from `dist/Examples` before and after packaging.

Launch Services opened and closed the staged `dist/Diva.app` with no arguments.
A second real window processed the [scripted Rune actions](engine.md#native-window-check), then exited cleanly.
The Project menu opened Export WAV. The Settings panel displayed complete device guidance.
Blank canvas accepted Add Oscillator, then ⌘Z returned to the starting layout with Redo available.
This exercised in-app events. The test did not require Accessibility permission or physical mouse input.
Signing was local and ad hoc. This run covered Apple Silicon on macOS 27.2 only.
