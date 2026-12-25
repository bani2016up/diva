# Bitcrusher

Add **Bitcrusher** from **Audio FX → Distortion** or choose it inside a Splitter. Both editors use the same settings and signal chain.

| Control page | Controls |
| --- | --- |
| Main | **Bit depth** selects Off or 1–24 bits. **Mix** sets the dry/wet blend. |
| Page 2 | **Hold** switches the sample clock on or off. **Hold rate** selects its cadence. |
| Page 3 | **Pre filter** and **Post filter** set the low-pass cutoffs. Set either to Off independently. |
| Page 4 | **Drive** sets input gain. **Trim** sets wet output gain. |
| Page 5 | **Jitter** varies the hold interval by up to the indicated percentage in either direction. |

```text
input ─┬─ Drive → Pre filter → Sample hold → Bit depth → Post filter → Trim ─┬─ output
       └──────────────────────────────────── dry ───────────────────────────┘
```

The hold clock captures both stereo channels on the same frame and keeps each channel's own value between captures. It never changes the playback or export sample rate. Fractional intervals keep their remainder so the clock maintains its average rate. At or above the render rate, the hold stage passes every frame through.

**Hold rate** starts at Sync 1/128 on new nodes. The timing menu accepts exact Free Hz from 0.1 to 384,000. The Free dial is logarithmic and its automation interpolates in Hz. A legacy Splitter fills the new controls when reopened. Its newly available hold rate starts at 8,000 Hz Free.

Jitter is deterministic and uses the same timing change for both channels. Transport resets, bypass changes and Splitter effect changes reset the processing history. A fresh clock captures its first frame immediately. Bitcrusher reports zero frames of technical latency. The low-pass filters and held samples shape the wet signal in place. A unity-gain Blender recovers the input from Splitter A + B.

## Settings to compare

| Setting | Use |
| --- | --- |
| Depth only | Turn Hold off, choose the bit depth and keep both filters off. The quantizer rounds to signed PCM steps and clips at their endpoints. Silence stays at zero. Use it for drum transients at the original cadence. |
| Raw hold | Turn Hold on with both filters off. Set Bit depth to Off to hear the clock by itself. With a fixed 8 kHz clock, a 6 kHz tone folds to 2 kHz. |
| Filtered hold | Add a pre-filter below half the hold rate to reduce frequencies that would fold. The post-filter reduces images created by the hold. These are one-pole filters and leave some aliasing at steep rate reductions. |
| Neutral | Set Mix to 0%. To hear the unity wet path, turn off both reduction stages and filters and set Drive and Trim to 0 dB. |

## Audio examples

Each WAV plays one second each of **dry**, **raw** and **filtered**, with a 125 ms gap between excerpts. The sources are original synthesized signals rendered through Diva at 48 kHz. Each excerpt measures −20 dBFS RMS in the delivered file.

- [Synthesized drum loop](audio/bitcrusher-drums.wav). The raw pass uses 5 bits with Hold off. The filtered pass leaves depth off and holds at 8 kHz with 1.7 kHz pre-filter and 3 kHz post-filter cutoffs.
- [High synth lead](audio/bitcrusher-lead.wav). Both wet passes use a 5.5 kHz hold with depth off. The filtered pass adds a 1.7 kHz pre-filter and 2.4 kHz post-filter so the folded harmonics are quieter.

## Verification

- [Engine tests](../../crates/engine/src/dsp_tests/bitcrusher.rs) count the eight levels of a three-bit ramp, verify integer and fractional holds, and measure the 2 kHz alias and 6 kHz image independently. They check jitter bounds, stereo timing, state reset, bypass, A + B reconstruction and callback heap usage. Live and offline renders agree across different block sizes in Sync and Free.
- [Storage test](../../crates/storage/tests/bitcrusher.rs) compares repeat exports before and after reopening a project with automation. It checks Undo, bypass and exact agreement with offline Float32 renders at 44.1 kHz and 48 kHz.
- [Desktop test](../../crates/desktop/src/tests/processors.rs) checks exact Free rate entry and Undo back to Sync in both editors.
