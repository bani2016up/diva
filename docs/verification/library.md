# Starter songs and instrument checks

The [sound guide](../playing-sounds.md) covers the local banks. See the [piano](pianos.md) and [bass](basses.md) comparisons for the later additions. The [archive list](../../assets/sounds/README.md) records their sources.
The catalog resolves relative to the macOS bundle's Resources directory, or the workspace assets during development.

## Reproduction

The final editable projects and WAVs are in `dist/Examples`. Each song folder contains `project.diva.json` and its own Assets.
Prepare sfizz with `crates/engine/prepare-sfizz.sh`. Pick a fresh output directory for each new run.

```sh
cargo test -p diva-library
cargo clippy -p diva-library --all-targets --no-deps -- -D warnings
cargo run --locked -p diva-library --example render_songs -- target/ExampleCheck
```

The example saves two editable projects, drops its staging directories, reopens the portable copies and exports stereo 48 kHz, 24-bit PCM.
Normalization targets the maximum sample value at −1 dBFS. The reconstructed waveform may peak higher.
Moving the project was tested between local directories on one Apple Silicon Mac.

| Song | Length with tail | Stereo frames | Raw sample peak | Final loudness | True peak | Files in Assets |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| First Light | 81.500 s | 3,912,000 | −7.91 dBFS | −18.0 LUFS | −1.0 dBTP | 454 |
| Night Drive | 63.935 s | 3,068,903 | −13.15 dBFS | −15.0 LUFS | −0.7 dBTP | 187 |

FFmpeg's EBU R128 meter measured the final WAV files. Each table entry below is unnormalized stereo RMS in dBFS for four bars.

| Song | 1–4 | 5–8 | 9–12 | 13–16 | 17–20 | 21–24 | 25–28 | 29–32 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| First Light | −29.5 | −26.2 | −26.6 | −26.0 | −33.2 | −26.6 | −25.8 | −28.4 |
| Night Drive | −38.7 | −29.7 | −28.9 | −27.6 | −27.9 | −29.3 | −31.2 | −28.9 |

## Listening and choices

First Light uses 715 notes across 30 patterns and 45 placements. The 96 BPM arrangement begins with rolled piano and a nylon guitar answer.
A hang leads the hook above finger bass, two percussion parts and moving strings. A fully wet common reverb preserves a dry center.
Short excerpts of the intro, groove, breaks, return and coda retained distinct transients and audible room decay.
Notes leave beat four empty in bars 16 and 28. The final chord releases halfway through bar 32, followed by 1.5 seconds of tail.

Night Drive keeps the reference graph, velocities, timing and controls. The original Lately Bass dominated the chord entrance.
Solo measurements at bars 13–15 showed Glass Keys 8.80 dB and Studio Kit 10.04 dB below Sub Pulse.
The local SFZ trims are +6 dB for Glass Keys and −5 dB for Lately Bass. No sample recording changed.
After processing, the same stems measured −29.41, −36.19 and −31.15 dBFS RMS respectively.
A second listening pass distinguished the chord rise, kick and bridge over the bass.
With one second of tail, the final 100 ms peaked at −46.31 dBFS, above the −62 dBFS delivery check.
Two seconds brought that peak to −71.89 dBFS. First Light reached −93.27 dBFS.

Listening used short 24 kHz mono downmixes of the rendered stereo WAVs, without changing device volume.
These excerpts test arrangement and balance. They cannot verify stereo imaging or physical device routing.

## Test evidence

The first checks failed on a missing catalog, absent key metadata and unmapped Glass Keys and Studio Kit notes.
Native sfizz then played 1,445 mapped notes across 3,456 key and bank pairs. Every remaining pair stayed silent.
The Night Drive and First Light tests first failed on missing constructors. The export example was initially absent.
A separate balance regression failed on the original solo levels before either SFZ trim.
All ten library tests passed together after the changes, including actual import, render, history, transfer and WAV checks.

## Final delivery check

The initial First Light render in `target/Examples` measured −7.57 dBFS before normalization and −18.4 LUFS afterwards.
The final render uses [isolated sfizz take selection](engine.md#native-random-take-isolation). It preserves the score and chooses different recorded takes.

| Song | Instruments | Patterns | Notes in catalog | Placements | Onsets in slices before mute |
| --- | ---: | ---: | ---: | ---: | ---: |
| First Light | 7 | 30 | 715 | 45 | 1,031 |
| Night Drive | 3 | 4 | 116 | 76 | 1,315 |

All 641 files matched the byte counts and SHA-256 digests in their manifests.
A separate Rune run reopened both delivery projects through the [native dialogs](files.md) and rendered to temporary files.
An independent byte comparison matched both WAVs in full with the command-line exports on this Mac.
The last listening pass covered the Night Drive chord entrance and the First Light hook and final decay.
