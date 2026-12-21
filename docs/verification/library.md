# Starter songs and instrument checks

The [sound guide](../playing-sounds.md) covers the 27 local banks. The [archive list](../../assets/sounds/README.md) records their sources.
The catalog resolves relative to the macOS bundle's Resources directory, or the workspace assets during development.

## Reproduction

Prepare sfizz with `crates/engine/prepare-sfizz.sh`. Pick a fresh output directory for each run.

```sh
cargo test -p diva-library
cargo clippy -p diva-library --all-targets --no-deps -- -D warnings
cargo run -p diva-library --example render_songs -- target/Examples
```

The example saves two editable projects, drops its staging directories, reopens the portable copies and exports stereo 48 kHz, 24-bit PCM.
Normalization targets the maximum sample value at −1 dBFS. The reconstructed waveform may peak higher.
Moving the project was tested between local directories on one Apple Silicon Mac.

| Song | Length with tail | Stereo frames | Raw sample peak | Final loudness | True peak | Files in Assets |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| First Light | 81.500 s | 3,912,000 | −7.57 dBFS | −18.4 LUFS | −1.0 dBTP | 454 |
| Night Drive | 63.935 s | 3,068,903 | −13.15 dBFS | −15.0 LUFS | −0.7 dBTP | 187 |

FFmpeg's EBU R128 meter measured the final WAV files. Each table entry below is unnormalized stereo RMS in dBFS for four bars.

| Song | 1–4 | 5–8 | 9–12 | 13–16 | 17–20 | 21–24 | 25–28 | 29–32 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| First Light | −29.5 | −26.2 | −26.7 | −26.2 | −33.2 | −26.4 | −25.8 | −28.3 |
| Night Drive | −38.5 | −29.7 | −28.9 | −27.6 | −27.9 | −29.3 | −31.1 | −29.0 |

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
Two seconds brought that peak to −71.89 dBFS. First Light reached −93.66 dBFS.

Listening used short 24 kHz mono downmixes of the rendered stereo WAVs, without changing device volume.
These excerpts test arrangement and balance. They cannot verify stereo imaging or physical device routing.

## Test evidence

The first checks failed on a missing catalog, absent key metadata and unmapped Glass Keys and Studio Kit notes.
Native sfizz then played 1,445 mapped notes across 3,456 key and bank pairs. Every remaining pair stayed silent.
The Night Drive and First Light tests first failed on missing constructors. The export example was initially absent.
A separate balance regression failed on the original solo levels before either SFZ trim.
All ten library tests passed together after the changes, including actual import, render, history, transfer and WAV checks.
