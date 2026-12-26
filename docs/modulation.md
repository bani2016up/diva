# Modulation cables

A Modulation output sends a normalized control signal. Click or drag its diamond socket to reveal eligible parameter inputs below destination nodes. Connected rows show the destination control, source name, signed depth and current source movement. Click a dotted cable or its destination row to inspect it. The inspector shows the source range, current sample, Depth, base value and final value. A base value can come from the knob, an automation curve or a manual override.

```mermaid
flowchart LR
    A["Audio Player"] --> F["EQ"] --> M["Master"]
    S["Modulation source"] -. "Depth +25%" .-> C["EQ · Low cut"]
    S -. "Depth −15%" .-> H["EQ · High shelf"]
    C --- F
    H --- F
```

Depth starts at +25% and runs from −100% to +100%. Each cable has its own Depth automation target. Multiple sources can feed a single parameter. A source may connect to several parameters independently. A second connection from the same output to the same target, a self-link and a cycle are rejected. Cycle detection follows both audio and control edges, including any audio feeding a detector.

Continuous audio controls are eligible. Each EQ band uses its own ID and each audio Send uses its cable ID. Synced timing controls receive modulation after their divisions resolve to processor units. Event-time MIDI controls, Instrument note envelopes, Sampler layer controls, discrete switches and modulation Depth do not accept modulation. VST3 parameters use [plugin automation](vst3-editors.md) with their own native IDs. Modulation cables can control Diva’s own Instrument Volume and Pan and the Sends feeding an Effect. The audio and MIDI inputs retain their original signal types.

## Sample clock

Each connected source computes one control sample per audio frame and shares its block with all destinations. A unipolar sample is bounded to `[0, 1]`. A bipolar sample is bounded to `[-1, 1]`. Depth multiplies that sample without shifting its zero. The renderer sums all contributions to a target, adds the total in units of the parameter span, then clamps once to the parameter bounds.

```text
final = clamp(base + (max − min) × sum(source × depth), min, max)
```

For example, the Pan span is 200. From Center, a source at +0.5 and a depth of −25% move Pan to 25 L. Panning automation continues supplying the base during this movement. A manual override replaces the curve until Resume Automation. Existing manual gain ramps apply to the base before modulation.

Base values and depths use the same sample-based automation evaluator as audio. Modulation has no block-rate hold or display interpolation. The graph displays the latest aligned sample from the audio thread. Audio rendering and WAV export never consume the display values.

The render plan evaluates detector inputs and modulation dependencies before their destinations. It delays early audio or control samples as needed so both refer to the same transport frame. A modulated Send applies its gain to the aligned input sample where the destination consumes it. Detector audio feeds only its own audio input. The destination receives a control value through the Modulation cable.

Playback, seek, loop and export share the audio clock. Seek and stop clear processor state and alignment buffers. Sources read their aligned song frame and receive the loop boundary on the matching sample, including after a delayed audio input. A source defines its phase and restart behavior against that clock. During a frozen transport interval the song frame stays fixed, and audio-driven sources may continue processing any audio being rendered.

## Saved projects

Projects save each Modulation cable, target identity, Depth and Depth automation. The underlying parameter and its curve stay intact when connecting or disconnecting. Removing a source, EQ band or targeted Send removes the affected connections and their Depth curves in the same undoable edit. Existing MIDI and Audio projects can omit the target field.

The [LFO](lfo.md) generates control signals from the audio clock. The [Envelope Follower](envelope-follower.md) turns an audio tap into a Modulation source. The deterministic control source used for routing tests is available with the `registry-fixtures` feature and has no Library entry.
