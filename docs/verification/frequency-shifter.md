# Frequency Shifter

Add **Frequency Shifter** from **Audio FX → Modulation** or choose it inside a Splitter. Both editors use the same processor.

| Page | Control | Range and default |
| --- | --- | --- |
| Main | Shift | −2,000 to +2,000 Hz, +50 Hz by default |
| Main | Fine | −10 to +10 Hz in 0.01 Hz steps, 0 Hz by default |
| Stereo | Stereo | −100 to +100 Hz, 0 Hz by default. Half the value is subtracted from the left offset and added to the right. |
| Stereo | Feedback | 0–85%, 0% by default. Each pass applies the shift again. |
| Mix | Dry/Wet | 0–100%, 100% by default |

The editor shows the resulting offsets for both channels. Click any Hz reading to type an exact offset. A positive offset shifts the passband up and a negative offset shifts it down. For example, +50 Hz moves 200 Hz and 400 Hz to 250 Hz and 450 Hz. The offset is measured in hertz and stays fixed when the project tempo changes. The controls support automation and Modulation cables.

~~~text
                ┌───────── bounded feedback ◀────────┐
                ▼                                     │
input ─┬──▶ Hilbert pair ──▶ signed phase rotation ───┴──▶ wet ─┐
       └──▶ matched dry delay ───────────────────────────▶ dry ─┤
                                                               ▼
                                                            Dry/Wet
~~~

The Hilbert pair has an in-phase path and a quadrature path. Rotating that pair by each channel's accumulated shift phase suppresses the unwanted sideband. The filter gradually loses sideband rejection within roughly 150 Hz of DC and Nyquist. A translated component below DC reappears at its positive mirror frequency. A translated component above Nyquist folds back below Nyquist. This can add audible low tones on downward shifts or bright aliases on upward shifts.

With zero effective offset and no feedback, the output is the aligned input. After an automated sweep holds a channel at zero, that channel returns to the neutral waveform over 5 ms. With stereo set to zero, mono input produces identical left and right channels. Stereo spread creates different offsets. Their sum can beat when folded to mono. When spread returns to zero, the carriers realign over 5 ms to restore the mono image.

The processor reports **726 frames at 44.1 kHz** (16.46 ms) and **768 frames at 48 kHz** (16.00 ms). The fixed group delay and block delay apply to Dry/Wet, bypass and both Splitter outputs. The graph aligns independent parallel paths and removes the leading latency during WAV export. A unity-gain Blender recovers the aligned input from Splitter A + B. The linear-phase filter can soften sharp attacks or introduce short pre-ringing. Feedback clips only the loop signal to keep the repeats bounded.

A transport loop keeps the quadrature filter, feedback and oscillator phase running across the seam. This keeps the wet signal aligned with queued dry samples. Stop and seek reset the processor.

## Audio examples

The WAV files use original synthetic test signals. They play one second per setting, separated by 125 ms of silence. Every excerpt is matched to −20 dBFS RMS.

- Hear the 200 Hz and 400 Hz input, then +50 Hz and −50 Hz. The separation stays at 200 Hz in all three excerpts. [Two partials WAV](audio/frequency-shifter-partials.wav)
- Hear dry hits and a +73 Hz shift with 21 Hz stereo spread and 45% feedback. The repeated shifts add a metallic tail while the hit pattern keeps its timing. [Stereo percussion WAV](audio/frequency-shifter-percussion.wav)

## Verification

With ±50 Hz offsets, the unwanted sideband of the 200 Hz partial was 78.4 dB below the wanted one at 44.1 kHz and 78.5 dB below at 48 kHz. The unwanted sideband of the 400 Hz partial was over 120 dB below in both tests.

- DSP checks measure wanted partials, opposite sidebands, isolated stereo offsets, folding, and phase continuity under slow modulation. They check wet neutrality, bounded feedback, Splitter reconstruction, and callback allocation. Live playback and offline renders agree over a tempo-dependent automation ramp. Repeated 3,000-frame loops match continuous PCM sample for sample, both standalone and through Splitter A. [DSP tests](../../crates/engine/src/dsp_tests/frequency_shifter.rs)
- Export checks cover bypass, Undo, save and reopen, a dry parallel route, and Splitter A + B at 44.1 and 48 kHz. [Export tests](../../crates/storage/tests/frequency_shifter.rs)
- Native editor checks cover direction, precise entry, fine adjustment, control pages and Undo in the standalone and Splitter editors. [Desktop test](../../crates/desktop/src/tests/frequency_shifter.rs)
