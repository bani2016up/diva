# Gate and Drum Gate

**Gate** uses a linear opening ramp, suitable for cleaning recordings and fading into exposed syllables. **Drum Gate** brings up the first part of the opening ramp faster. This preserves more of the strike at the same Attack setting. Both entries share the same detector, hold and release rules. Their settings remain independent in a Splitter. The saved Splitter selectors are 24 for Gate and 25 for Drum Gate.

```mermaid
flowchart LR
    Program[Program] --> Gain[One gain for both channels]
    Program -. Sidechain unplugged .-> Filter[Detector HP and LP]
    Key[Sidechain] --> Filter
    Filter --> Detector[Linked peak and hysteresis]
    Filter -. Hold Listen .-> Monitor[Device monitor]
    Detector --> Timing[Attack, hold and release]
    Timing --> Gain
    Timing --> Meter[State and attenuation]
    Gain --> Out[Effect output or Splitter A]
    Program --> Remainder[Splitter B]
    Out -->|Subtract from Program| Remainder
```

| Page | Controls | Behavior |
| --- | --- | --- |
| Trigger | Threshold and Hysteresis | The louder filtered channel opens the gate at Threshold. The close level is Threshold minus Hysteresis. The gap helps keep a fading note open. |
| Opening | Range and Attack | Range sets the closed gain from −90 to 0 dB. Attack sets the time for the opening ramp to finish at unity. |
| Closing | Hold and Release | Hold starts when the detector drops below the close level. A return above it restarts the hold countdown. Release moves from the current gain to Range. |
| Detector | Detector HP and Detector LP | Filter the detector before peak tracking. A filter at 0 Hz is off. |

New nodes use Sync for Attack, Hold and Release. Their divisions are 1/128, 1/64 and 1/24 of a whole note. At 120 BPM these are 15.625, 31.25 and 83.333 ms. Free accepts milliseconds. Detector frequencies stay in Hz. Existing projects keep their stored values and Splitter selections.

The meter displays Closed, Opening, Open, Holding or Releasing, alongside applied attenuation in dB. It shows the last processed sample. Bypass clears the reading and passes Program. The detector has a fixed 1.5 ms peak decay to bridge nearby waveform peaks. Hold begins at the close crossing of that envelope.

Connect the material you want to hear to **Program**. An optional **Sidechain** connection replaces the internal detector source. A muted connected Sidechain supplies silence. Hold **Listen** to hear the filtered detector through the device. Release the pointer or focused Space to return to the mix. The listening selection stays out of project files, undo history, mix analysis and WAV export.

Both effects add **0 samples** of latency. A delayed upstream key causes the graph to align Program to that key. The graph also aligns parallel paths at their next sum. On a Splitter, B subtracts A from the aligned Program. Unity sends therefore reconstruct Program within floating-point precision, including during opening and closing.

## Audio examples

These are synthetic 48 kHz stereo WAV exports, each matched to −26.02 dBFS RMS. The three drum files use the same test hits, one ghost hit and continuous spill. The keyed pair uses one sustained stereo signal with three isolated detector kicks.

| File | Listen for |
| --- | --- |
| [Dry drums](../examples/gate/dry-drums.wav) | Continuous spill between the strongest hits and the quieter middle hit. |
| [Gate](../examples/gate/gate.wav) | Less spill between hits and a softened leading edge. |
| [Drum Gate](../examples/gate/drum-gate.wav) | A clearer leading edge at the same threshold and timing settings. |
| [Dry sustained program](../examples/gate/dry-program.wav) | The continuous reference tone. |
| [Keyed Gate](../examples/gate/keyed-gate.wav) | Three openings in the tone. The kick stays in the detector path. |

These measurements use the level-matched drum files. The first strike starts at 80 ms and the ghost hit starts at 380 ms.

| Output | Spill before the first hit, 0–60 ms | First strike, 80–82 ms | Ghost hit, 380–420 ms |
| --- | ---: | ---: | ---: |
| Dry drums | −36.1 dBFS RMS | −11.6 dBFS RMS | −24.4 dBFS RMS |
| Gate | −82.1 dBFS RMS | −30.7 dBFS RMS | −23.4 dBFS RMS |
| Drum Gate | −83.8 dBFS RMS | −12.4 dBFS RMS | −24.3 dBFS RMS |

The examples use a −24 dB threshold, 6 dB hysteresis and −48 dB closed range. The drum versions filter the detector at 80 Hz and use the default synced durations. The keyed version leaves the detector filters off. The source formulae and export checks are in [the Gate WAV test](../../crates/storage/tests/export/gate.rs).

```sh
DIVA_GATE_EXAMPLES="$PWD/docs/examples/gate" cargo test --locked -p diva-storage \
  --test export gate_exports_isolated_keys_and_reopens_with_undoable_bypass
```
