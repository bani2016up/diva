# Audio Player Warp

Warp stretches a recording to follow song tempo while retaining pitch. The [Audio Player controls](workspace.md#warp-a-recording) expose **Warp**, **Source BPM** and **First beat**.
Play unwarped by default. Warp and Loop can be enabled independently on each Audio Player's recording.

[Ableton Live 12](https://www.ableton.com/en/live-manual/12/audio-clips-tempo-and-warping/) uses a similar opt-in playback switch, with beat detection, editable warp markers and a command to set the first downbeat.
Diva's first version uses a single tempo for the recording and a frame-accurate downbeat. Correct an incorrect tempo in **Source BPM** and align bar one with **First beat**.
The waveform marks that frame. Multiple warp markers and automatic tempo estimation are outside this version.

## Timing

| Enabled controls | Source origin at zero Offset | Source seconds per song bar | End of playback |
| --- | --- | --- | --- |
| Neither | File start | Meter and song BPM | File or placement end |
| Loop | Loop In | Meter and song BPM | Placement end |
| Warp | First beat | Meter and Source BPM | File or placement end |
| Warp and Loop | First beat if inside the loop, otherwise Loop In | Meter and Source BPM | Placement end |

A placement stores its window in bars and its offset in source nanoseconds. A left trim adds the removed bars converted to source seconds.
A song tempo edit changes how many output seconds each bar occupies. With Warp on, the same bars still consume the same source span.
A right trim shortens or extends the playback window. The [project records the settings and offset](project.md#audio-player-data) without changing the source.

| A two-bar, 4/4 phrase at 120 source BPM | Source length | Playback at 100 BPM with room after the phrase |
| --- | ---: | ---: |
| Warp off | 4.0 s | 4.0 s at original pitch |
| Warp on | 4.0 s | 4.8 s at original pitch |

## Stretching approaches

| Approach | Transients | Voice | Sustained chords | Preparation, latency and licensing |
| --- | --- | --- | --- | --- |
| Resampling | Moves attacks cleanly | Shifts pitch and formants | Transposes every note | Low work and no lookahead. Existing resampling is sufficient for device-rate conversion. |
| Waveform similarity overlap-add (WSOLA) | Grain joins can double or blur attacks. Split at detected attacks to place them once. | Matching the waveform works best for voiced segments. Fast articulation and sibilants can repeat or smear. | Keeps the original grain pitch. Multiple simultaneous periods can cause beating or softened joins. | Native-rate blocks, overlap correlation and one shared stereo grain choice. Local implementation adds no library dependency. |
| Phase vocoder | Can smear attacks across analysis windows. Transient handling helps. | Phase locking can reduce diffuse or hollow sound. | Spectral bins handle multiple simultaneous pitches. Coherence between bins matters. | FFT analysis and phase reconstruction cost worker time. An external library brings a separate build and license. Rubber Band offers GPL v2 or later and commercial licensing. |

See the [time-scale modification review](https://www.audiolabs-erlangen.de/content/resources/MIR/00_PCD_AudioLabs/2016_DriedgerMueller_TSMOverview_AppliedSciences_ePrint.pdf) and the [Rubber Band license](https://breakfastquay.com/rubberband/license.html).

Diva prepares the active file span or cycle using WSOLA and shared stereo attack detection.
Preparation uses roughly 40 ms grains with up to 20 ms overlap. Attack positions and the downbeat constrain the stretch.
Grains read the source at its native speed. The overlap search compares both channels and applies the same grain position and crossfade to both.
The result is cached by source, active region, beat anchor and tempos. Moving, trimming and seeking reuse the stretched buffer.
Source BPM equal to song BPM uses the original PCM.

Worker cost grows with recording length and the grain search. The stretched buffer adds eight bytes per stereo frame.
At 48 kHz, stretching four seconds from 120 to 100 BPM adds about 1.8 MiB beyond the source PCM.
Live and offline rendering use the same prepared data and timing. Neither needs stretch lookahead on the audio thread, so Warp adds zero frames of processing latency.
See [parallel path alignment](audio-engine.md#keeping-parallel-paths-aligned).

## Verification

The [automated Warp checks](../crates/engine/src/audio_player_tests/warp.rs) use a synthetic stereo 220 Hz tone and isolated impulses.
They verify original pitch, the 4.8-second warped duration, attack placement during expansion and compression, and alignment with a parallel unwarped player.
At 44.1 and 48 kHz, seek and selection export match the continuous live render sample for sample.
They also cover a loop with a fractional frame period, left trim phase, tempo edits and retention of the last valid score after failed preparation.

A local 48 kHz probe stretched four seconds of synthetic stereo impulses, a harmonic vowel model and a three-tone chord.
Preparation took 5–26 ms across 100 and 150 song BPM. All eight impulses landed on the expected output frames.
Measured harmonic peaks stayed within 0.5 Hz of the input. Their levels changed by up to 0.9 dB for the vowel model and 1.3 dB for the chord.
These are measurements from a single development machine and controlled signals.

The [native interaction tests](../crates/desktop/src/files/tests/audio_player.rs) cover the editable controls, loop independence, waveform projection and click placement.
The [domain tests](../crates/domain/tests/audio_player.rs) exercise Undo and Redo. The [storage tests](../crates/storage/tests/audio_player.rs) reopen the project and export its selection with unchanged source bytes.

For a listening check, use a recording you can edit that contains isolated drum attacks, a sung vowel or spoken phrase and a sustained chord.
Compare 120 → 100 BPM and 120 → 150 BPM with Warp on. Listen for extra attacks, repeated consonants, vowel roughness and changes in chord balance.
The automated tests use controlled signals. Listening to real vocals and chords on an audio device remains a separate check.
