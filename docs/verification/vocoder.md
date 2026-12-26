# Vocoder

Add **Vocoder** from the Library's Spectral category. Wire a sustained chord to **Carrier** and a voice or rhythm to **Modulator**. The C and M sockets have separate source rows. Each row lists the connected source names. Send gain, Pre/Post and source mute and solo use the regular cable rules. Use a [Modulation cable](../modulation.md) to drive a parameter with a control signal.

```mermaid
flowchart LR
    C[Carrier audio] --> CBank[Stereo filter bank]
    M[Modulator audio] --> MBank[Analysis filter bank]
    MBank --> Env[Linked attack and release envelopes]
    Env --> Plot[Live band display]
    Env --> Shift[Spectral shift]
    Shift --> Wet[Apply band gains]
    CBank --> Wet
    Env --> Noise[Gated consonant noise]
    C --> Noise
    Noise --> Wet
    Wet --> Mix[Wet Level and Mix]
    C --> Mix
    Mix --> Out[Stereo output]
```

The filter banks use logarithmically spaced center frequencies. Two cascaded sections in each band help preserve the contrast between vowel formants. Alternating synthesis polarity reduces cancellations where adjacent bandpass responses overlap. The detector averages the magnitudes of each band's left and right channels. The synthesis gain favors the higher formants and gently attenuates leakage between bands. Both carrier channels follow the same gains and retain the carrier's stereo placement. The display shows the raw live modulator envelopes on a −60 to 0 dBFS scale, from low to high frequency, before compensation and Shift.

| Page | Control | Behavior |
| --- | --- | --- |
| Bands | Bands | Choose 8, 12, 16 or 24 bands. Fewer bands emphasize the broad spectral motion. More bands distinguish closely spaced components. |
| Bands | Shift | Move the envelope shape by up to one octave in either direction. The carrier keeps its pitch. |
| Range | Low, High | Set the first and last band centers in Hz. The high center stays below 44% of the sample rate. |
| Timing | Attack, Release | Shape the rise and fall of the envelopes. New nodes start in Sync at 1/128 and 1/32 of a whole note. Free uses milliseconds. |
| Mix | Level, Mix | Adjust the wet level in dB. Blend between the aligned dry carrier and wet output. |
| Detail | Unvoiced | Bring back consonant and percussion detail with generated noise. The upper synthesis bands shape the noise with the modulator envelopes. Each carrier channel gates its level. |

**Listen dry** monitors only the aligned Carrier through the Master volume. Press again to return to the mix. It leaves the project and WAV export settings intact. Bypass sends the aligned Carrier through the graph and clears the band display. Mix at 0% also sends the aligned Carrier through the graph.

With Modulator disconnected, the wet component is silent and Mix controls the remaining dry level. A plugged-in silent modulator lets the current band envelopes release. With Carrier disconnected, output is silent, including with Unvoiced enabled. Rewiring either input pauses playback and clears both filter banks and the dry monitor. Modulator audio reaches the output through band gains and generated detail. Route it separately if the arrangement calls for dry voice alongside the Vocoder.

Vocoder is a standalone effect. Diva aligns its incoming audio roles to the longest incoming path before processing. The processor adds zero frames of technical latency. Its causal filters and envelope timing shape musical attacks. Routing compensation aligns the wet, dry-monitor and bypass paths with parallel routes.

## Reproduce the audio examples

The four-second project uses a bright additive A-minor chord with harmonics through 8.8 kHz, an original synthesized spoken phrase and procedural percussion. The first bar contains the spoken words. The second contains drum hits on every quarter-note beat. The project collects both inputs and an alternate recording of three vowels.

The same fixture exports the following stereo WAVs with linear gain matched to −27 dBFS RMS. The WAV comparison gain sits outside the project. The audible project uses the settings of `01-vocoder`.

| File | Settings and comparison |
| --- | --- |
| `01-vocoder.wav` | 24 bands from 100 Hz to 8.8 kHz, 2.5 ms Attack, 17 ms Release, 55% Unvoiced and 100% Mix. Hear the word shapes and consonants over the chord. |
| `02-without-unvoiced.wav` | Unvoiced at 0%. Compare the sibilants and drum transients at equal RMS. |
| `03-shifted.wav` | Shift at +7 semitones. Hear the envelope emphasis move up while the carrier chord stays fixed. |
| `04-dry-carrier.wav` | Bypass. Hear the sustained chord that feeds the same node. |
| `05-vowel-contrast.wav` | The same Vocoder settings on “ah, ee, ooh.” Compare the three vowel shapes over the unchanged chord. |

On macOS, use the installed Samantha voice and a local WAV converter to prepare the original speech. `DIVA_VOCODER_SPEECH` and `DIVA_VOCODER_VOWELS` also accept original recordings shorter than two seconds.

```sh
output="$PWD/target/vocoder-examples"
mkdir -p "$output"
say -v Samantha -r 132 -o "$output/phrase.aiff" 'Six soft taps.'
say -v Samantha -r 141 -o "$output/vowels.aiff" 'Ah, ee, ooh.'
ffmpeg -i "$output/phrase.aiff" -ar 48000 -ac 1 "$output/phrase.wav"
ffmpeg -i "$output/vowels.aiff" -ar 48000 -ac 1 "$output/vowels.wav"
DIVA_VOCODER_EXAMPLES="$output" DIVA_VOCODER_SPEECH="$output/phrase.wav" \
  DIVA_VOCODER_VOWELS="$output/vowels.wav" \
  cargo test --locked -p diva-storage --test export vocoder_collects_both_sources
```

Open the `Speech and drums` project folder from the output directory. Use **Listen dry**, Bypass, or the Mix page during playback to compare the Carrier and processed parts. The export test verifies identical audio after collecting both inputs, removing the original fixture recordings, saving and reopening. It also checks Bypass/Undo, drum gating and silence with only the Modulator connected.

The DSP regression uses synthetic open and close vowels with the same pitch and envelope. It checks the contrast between their first two formants. A separate test uses stereo differences to measure where the Vocoder places the generated fricative noise.

In the speech render, the 10 ms RMS envelopes correlate at 0.946 with a 10 ms lag. The generated detail adds 2.08 dB of high-frequency energy over the strongest 34 speech windows at matched RMS. In a listening check, “six” and “soft” were clear. The first consonant in “taps” remained ambiguous. The three vowel sounds were distinguishable. In the vowel spectrogram, the source is above the processed result. The higher second formant in “ee” appears at 0.57–0.94 seconds, between “ah” and “ooh.”
