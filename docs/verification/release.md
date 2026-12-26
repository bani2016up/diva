# Native release verification

See [P1 build verification](p1.md) for the expanded instrument, effect and automation catalog.

This historical run covers the workspace, signed app and examples at commit `d3ac3de701a045e372942e065f5d8c74c43140d3` on arm64 macOS 27.2.
All commands ran from the repository root with its existing Cargo target directory.

## Automated checks

| Workspace suite | Passed |
| --- | ---: |
| Desktop | 188 |
| Domain | 41 |
| Engine | 88 |
| Library | 10 |
| SFZ | 4 |
| Storage | 30 |
| Total | 361 |

```sh
cargo fmt --all -- --check
DIVA_TEST_PORTABLE_EXAMPLES="$PWD/dist/Examples" cargo test --locked --workspace
cargo clippy --locked --workspace --all-targets -- -D warnings
```

All three commands passed. The sampler lifecycle test invoked its ignored child in five fresh processes.
The four remaining opt-in tests ran separately below.
`git diff --check bbe2e94 -- . ':!assets'` passed.
The separate assets check flagged one trailing blank line in [Glass Keys](../../assets/sounds/glass-keys/patch.sfz#L569), inherited at import in `d535aa1`.

The [default-device regression](../../crates/engine/src/device/tests.rs) first failed on “1 output channels”.
The corrected diagnostic uses “1 output channel” and preserves the plural for zero and two.
All seven device tests passed. An independent review confirmed that rejected devices still open no stream.

## Live output

```sh
cargo test --locked --release -p diva-desktop audio::trial -- --ignored --test-threads=1 --nocapture
```

The four [Rune and Metal trials](desktop-performance.md) passed at `9666751f7f415c82b4ebdcd6adce3de1311c1651` on BlackHole 2ch at 48 kHz, stereo F32 and 512 frames.
The final code commit changed only the rejected-device diagnostic and added its regression test. The measured playback paths stayed unchanged.
The 24 editing cases covered playback, notes, panning and rewiring with analysis off, selected or global.

| Workload | Callbacks | Maximum, ms | Misses | Xruns |
| --- | ---: | ---: | ---: | ---: |
| Night Drive editing matrix | 2,535 | 2.237 | 0 | 0 |
| First Light editing matrix | 2,540 | 3.158 | 0 | 0 |
| First Light, 32 bars | 7,502 | 3.419 | 0 | 0 |
| Two-bar delivery phrase | 379 | 0.469 | 0 | 0 |

First Light ran for 80.020 s with all thirteen cables analyzed and zero skipped updates.
All 12,956 timed audio callbacks fit within the 10.67 ms buffer interval.
The maximum offscreen UI frame time during the full song reached 100.155 ms.
The [native window trace](desktop-performance.md#native-metal-presentation-trace) measures actual window presentation separately.

The first entry arrived during graph preparation. Each duration runs from the note gesture to completion of the first nonzero audio callback.

| Revision | First entry, ms | Five warm entries, ms |
| --- | ---: | ---: |
| `9666751` | 241.01 | 6.92–14.95 |
| `eaac769` | 232.38 | 4.05–11.14 |
| `d18568e` | 234.37 | 7.53–11.96 |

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
Blank canvas accepted Add Oscillator. The node showed “1 use” and “0 notes”.
⌘Z returned to the starting layout with Redo available. Neither launch left a running Diva instance.
An offscreen run exercised the Export, Audio Settings and Dependencies menu handlers.
These checks used in-app events. Accessibility access was unavailable, so physical macOS menu input remains untested.
Signing was local and ad hoc. This run covered Apple Silicon on macOS 27.2 only.
