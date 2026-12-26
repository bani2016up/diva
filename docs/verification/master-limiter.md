# Master true-peak limiter

Open **Signals → Master meters → Limiter**. Set **On** for stereo-linked peak control or **Bypass** for an aligned dry comparison.
**Off** is the default for new and existing projects. The Master node retains its existing volume control.

```mermaid
flowchart LR
    A["Latency-aligned audio feeds"] --> B["Stereo sum and Master Volume"]
    B --> C["Optional Master limiter"]
    C --> D["Live analysis"]
    C --> E["Click mixed in"]
    E --> K["Device output"]
    H["Temporary effect Listen tap"] --> I["Graph alignment and Master Volume"]
    I --> J["Limiter delay"]
    J -->|Replaces mix while held| K
    C --> F["WAV normalization, if enabled"]
    F --> G["WAV encoding and file measurement"]
```

| Control | Behavior |
| --- | --- |
| Drive | Adds 0–24 dB before peak detection and gain reduction. Default 0 dB. |
| Ceiling | Sets the target between −12 and 0 dBTP. Default −1 dBTP. |
| Release | Sets the time to recover 90% of attenuation in dB after the peak hold. Free accepts 5–6000 ms and defaults to 125 ms. New projects start in Sync at 1/16. |
| Gain reduction | Shows the peak attenuation applied to either channel in 50 ms windows over three seconds. Reset clears the measurement. |

The limiter uses the largest detected peak in either channel to set a common gain. It estimates intersample peaks with eight-phase windowed-sinc reconstruction and the four-phase ITU-R BS.1770-5 filter.
Five milliseconds of lookahead cover the detector window and allow a smoothed attack. Latency rounds to 221 frames at 44.1 kHz and 240 at 48 kHz.
A 0.18 dB detector margin covers phase spacing and reconstruction differences in the verification signals.

Off and Bypass both pass dry audio without Drive or gain reduction. Bypass retains lookahead latency.
A project whose Master mode automation can select On or Bypass keeps that latency across all mode changes.
Adding or removing the prepared limiter pauses playback. On and Bypass can switch during playback.
Seek, Pause and Stop clear pending audio and the gain envelope. Loop wraps preserve pending audio and the gain envelope.
After a preview hold, the meter waits for the clean loop pass to reach the output.
The metronome follows the device delay and mixes in after measurement.
The temporary Utility Listen tap applies the same automated or modulated Master Volume once at the same time as the mix.
It then waits through the limiter delay and replaces the device mix while held.
The tap bypasses Drive, gain reduction and the ceiling. Live Master and WAV export continue to receive the limited mix.
Drive, Ceiling and Release take effect at the aligned limiter input, including their modulation.
[Utility listening](../utility.md)

WAV export discards technical preroll and drains the full delay. The detector sees zero padding after the requested selection and tail.
The Master sample peak in the export report is measured before normalization. The final WAV true peak includes normalization and PCM encoding.
Bypassed passages, the live metronome, a held Listen tap and later WAV gain can raise the final peak above the configured ceiling.

## Verification

The engine tests exercise isolated impulses at the first and last samples, a 52 Hz bass tone, a dense multitone and an intersample peak signal.
The independent check uses 32-phase, 96-tap Hann-windowed reconstruction, including both zero-padded boundaries.
At the −1 dBTP setting, the accepted fixture range is −1.80 to −0.95 dBTP at both sample rates. The upper tolerance allows 0.05 dB of measurement error.
| Signal | 44.1 kHz, independent dBTP | 48 kHz, independent dBTP |
| --- | ---: | ---: |
| Intersample | −1.183 | −1.183 |
| First, middle and last impulses | −1.180 | −1.180 |
| Bass | −1.194 | −1.168 |
| Dense multitone | −1.176 | −1.173 |

The engine also checks stereo ratios, block size invariance, release Sync, live bypass, seek, Stop, meter reset and aligned graph delay.
An isolated Listen fixture waits for 11 graph frames and 240 limiter frames at 48 kHz.
A scheduled Master Volume jump and a modulation offset verify that the tap applies the same gain once. The limited mix follows the modulated ceiling.
Storage tests reopen a project, export float and two PCM precisions at 44.1 and 48 kHz, and check the first and last transient, requested echo tail and optional normalization.
The headless native test exercises the controls, Undo, the timing menu and the automation shortcut in a 960 × 520 window.

### Loudness-matched A/B

The ignored `loudness_matched_master_examples` test renders synthetic stereo bursts, a bass tone and a multitone signal through both Bypass and On.
The On pass uses +10 dB Drive and a −6 dBTP Ceiling.
The test matches integrated loudness by attenuating the louder take and verifies agreement within 0.05 LUFS.
It writes local 32-bit stereo float PCM examples for both rates.

```sh
DIVA_LIMITER_EXAMPLES=/tmp/diva-limiter cargo test --locked -p diva-engine --lib \
  loudness_matched_master_examples -- --ignored --nocapture
ffmpeg -f f32le -ar 48000 -ac 2 -i /tmp/diva-limiter/master-bypass-48000.f32le -c:a pcm_s24le /tmp/limiter-bypass.wav
ffmpeg -f f32le -ar 48000 -ac 2 -i /tmp/diva-limiter/master-limited-48000.f32le -c:a pcm_s24le /tmp/limiter-on.wav
```

| Sample rate | Matched integrated LUFS | Bypass dBTP | On dBTP |
| --- | ---: | ---: | ---: |
| 44.1 kHz | −15.15 | −1.00 | −9.11 |
| 48 kHz | −15.21 | −1.00 | −9.16 |

FFmpeg 9.1 independently measured −15.2 LUFS for both takes at both sample rates.
At matched loudness the limiter reduced the measured maximum by about 8 dB in this fixture.
The files allow listening comparisons of transient shape and release at a fixed playback gain.
