# Chorus

Classic Chorus and Ensemble Chorus are separate effects under **Audio FX → Modulation**. Each has its own automation targets and can be selected in a Splitter.

| Effect | Voices | Starting use |
| --- | --- | --- |
| Classic Chorus | Left and right taps at 12 and 14 ms, half a cycle apart | A compact stereo image for mono keys and plucks |
| Ensemble Chorus | Left, center, and right taps at 16, 23, and 30 ms, one-third of a cycle apart | A denser, wider bed for held chords and stereo pads |

**Motion** contains Rate and Depth. Rate starts in Sync at one cycle per whole note. Open the Rate value menu for a different division or Free rate in Hz. Depth is the requested percentage of each style’s maximum sweep. The graph shows the effective wet delay range in milliseconds across one cycle. The sweep narrows at high rates to bound detuning. Rate changes preserve oscillator phase and smooth the change in speed.

**Stereo** contains Width and Mix. Width at 0% collapses the wet voices to their mid channel. Mix crossfades between the dry input and the chorus. For a parallel return, set Mix to 100%. **Tone** contains Low cut, which high-passes only the wet voices. At 0 Hz, the filter is off.

```mermaid
flowchart LR
    In[Stereo input] --> Delay[Phase-offset delay voices]
    Delay --> Cut[Wet low cut]
    Cut --> Width[Wet stereo width]
    Width --> Mix[Dry/Wet mix]
    In --> Mix
    Mix --> Out[Stereo output]
```

The dry path has zero samples of technical latency. The voice times are musical delays. Both processors clear wet history and restart oscillator phase at a transport reset, when toggling bypass, or when reselecting the effect in Splitter. Splitter B is the signed remainder against the aligned input, so A + B at unity reconstructs the input.

## Listening comparison

Play the [27-second A/B reel](audio/chorus-ab.mp3). The dry, Classic, and Ensemble excerpts use the same source and are matched by stereo RMS within each set. Chorus uses the default controls at 120 BPM. Gain matching is applied only to the reel. The resulting WAV excerpts differ by at most 0.72 LUFS within each set, measured with FFmpeg’s `loudnorm` filter.

| Source | Dry | Classic | Ensemble |
| --- | ---: | ---: | ---: |
| Mono keys | 0 s | 3 s | 6 s |
| Steady sine | 9 s | 12 s | 15 s |
| Stereo pad | 18 s | 21 s | 24 s |

The [engine fixture](../../crates/engine/src/dsp_tests/chorus.rs) synthesizes all three sources and renders them through Diva’s Chorus processors at 48 kHz. Set `DIVA_CHORUS_AUDIO` to an output directory and run the ignored `chorus_listening_fixture` engine test to regenerate the WAV reel.

## Verification

The impulse probe identifies each wet tap and checks zero residual dry signal at full Mix. At the default settings, the mono chord probe measures 5.33% side energy through Classic and 10.66% through Ensemble. Their unmatched output levels differ by 0.32 dB RMS. Both retain audible mono fold-down. The tone probe steps Rate from 0.4 Hz to 128 Hz and checks continuity and Splitter A + B. Two tempos verify cycle timing, bypass and phase reset. A stereo pad probe verifies wet bass filtering.

The native desktop tests insert both Chorus effects from the Library and exercise Sync, Free, undo, bypass, the range plot, and selection in Splitter. The WAV regression checks save and reopen with Rate and Depth automation. It compares 44.1 kHz and 48 kHz exports to the live renderer and verifies parallel dry alignment at both sample rates.
