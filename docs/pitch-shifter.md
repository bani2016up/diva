# Pitch Shifter

Choose **Pitch Shifter** in the Audio FX Library for chords, textures, and stereo recordings.
Choose **Vocal Pitch Shifter** for a single voiced source whose vowel color should stay close to the recording.

| Control | Behavior |
| --- | --- |
| **Semitones** | Sets coarse transposition from −24 to +24 semitones. |
| **Cents** | Adds fine transposition from −100 to +100 cents. |
| **Wet** | Blends the shifted signal with latency-aligned dry audio. |
| **Formants** | In Vocal Pitch Shifter, **Preserve** (default) retains the estimated frequency envelope while moving harmonics. **Shift** moves the envelope with the harmonics. |

Pitch settings leave the Audio Player's playback rate and clip length intact.
The native editor shows the processing latency at the output rate.
Splitter offers each variant’s standalone controls and saves their values independently.
Drag or type a value, right-click a control to automate it, or use Undo to revert a committed edit.

```mermaid
flowchart LR
    In["Stereo input"] --> Frame["Windowed stereo spectra"]
    In --> Dry["Aligned dry signal"]
    Frame --> Shift["Shift peaks and their neighboring bins"]
    Shift --> Formants["Vocal option<br/>Apply the estimated envelope"]
    Formants --> Sum["Overlap and sum windows"]
    Sum --> Wet["Wet mix"]
    Dry --> Wet
    Wet --> A["Standalone output or Splitter A"]
    Dry --> B["Splitter B = aligned dry − A"]
    A --> B
```

The two channels share peak estimates, analysis timing, and phase rotations.
This preserves interchannel polarity and phase relationships within each shifted region.
Analysis uses a window twice the reported delay to separate nearby chord partials.
Overlap-add uses the later half of the window to keep that delay fixed.
The vocal option estimates a smoothed spectral envelope from linked stereo power.
It compares the envelope at the original and transposed frequencies and adjusts the shifted spectrum.
Sparse spectra fall back to ordinary shifting because they offer too little evidence of a vowel envelope.

| Rate | Latency per processor | Hop between analysis windows |
| --- | --- | --- |
| 44.1 kHz | 2,048 frames (46.4 ms) | 512 frames (11.6 ms) |
| 48 kHz | 2,048 frames (42.7 ms) | 512 frames (10.7 ms) |

At steady unity pitch, 0% Wet, or bypass, the processor passes aligned dry audio.
Diva delays parallel paths by the difference in their technical latency.
WAV export removes that delay from the start and keeps the selected duration.
A unity Blender recombines Splitter A and B to the aligned input within floating-point precision.
Pitch automation averages semitone and cent values over each hop.
Overlapping windows blend those changes without moving the audio timeline.
Rapid gestures can blur across a window.

## Listening comparisons

The clips use original synthetic sources and a +7 semitone transposition.
They are stereo PCM16 at 48 kHz and matched to −26 dBFS RMS.

| Source | Dry | Pitch Shifter | Vocal Pitch Shifter |
| --- | --- | --- | --- |
| A voiced vowel sweep with two resonances | [Dry WAV](examples/pitch-shifter/vowel-dry.wav) | [Shifted WAV](examples/pitch-shifter/vowel-general.wav) | [Preserved WAV](examples/pitch-shifter/vowel-vocal.wav) |
| A sustained, stereo-weighted three-note chord | [Dry WAV](examples/pitch-shifter/chord-dry.wav) | [Shifted WAV](examples/pitch-shifter/chord-general.wav) | [Preserved WAV](examples/pitch-shifter/chord-vocal.wav) |
| Five synthetic percussion bursts | [Dry WAV](examples/pitch-shifter/transients-dry.wav) | [Shifted WAV](examples/pitch-shifter/transients-general.wav) | [Preserved WAV](examples/pitch-shifter/transients-vocal.wav) |

In an octave-up diagnostic, the processor moves 200 Hz and 400 Hz tones to 400 Hz and 800 Hz.
At a peak threshold of −26 dBFS, the dry onset is at frame 6,065 and the compensated shifted onset is at frame 6,066.
The offset is one sample at 48 kHz.

| Matched example measurement | Dry | Pitch Shifter | Vocal Pitch Shifter |
| --- | ---: | ---: | ---: |
| Chord left/right correlation | 0.864 | 0.865 | 0.899 |
| First percussion onset frame at −26 dBFS | 4,301 | 4,301 | 4,301 |
| First 10 ms share of the first hit’s 60 ms energy | 81.4% | 62.2% | 56.8% |

Pitch Shifter kept all three chord fundamentals at their transposed frequencies and retained their left/right balance.
Both percussion variants kept the onset and spread more of the transient energy into the following 50 ms.

A separate diagnostic uses a 120 Hz vowel source and measures the size of two resonances.
The amplitude ratio near the original 720 Hz resonance recovers toward its dry value when Preserve is active.

| Harmonic amplitude ratio | Dry | Shift | Preserve |
| --- | ---: | ---: | ---: |
| 720 Hz / 1,440 Hz | 17.850 | 0.142 | 3.294 |
| 2,160 Hz / 1,920 Hz | — | 0.331 | 0.798 |

Formant preservation is an estimate on harmonic, predominantly monophonic voices.
A stacked vocal, heavily breathy source, or chord can produce an ambiguous envelope.
Use Pitch Shifter for those sources when you want the complete spectrum to follow the pitch shift.
Closely spaced partials can interact within an analysis band.
Large upward intervals discard peaks that exceed Nyquist.

After a quiet gap, both variants blend the exposed attack from aligned dry audio into the shifted signal over about 6 ms.
This reduces audible pre-echo from silence.
In dense material, sustained spectral energy can smear an attack across neighboring windows.
Drum attacks may sound smoother even when the underlying beat stays in time.

To regenerate the listening clips, set `DIVA_PITCH_EXAMPLES` to an empty absolute output directory.
Run the storage export test `pitch_shifter_wav_reopens_with_automation_and_compensates_octave_onset`.
