# Envelope Follower

Add **Envelope Follower** from the Library's **Routing** section. Connect a second cable from an existing audio output to **Audio input**. Leave the original audio cable in place. The follower has no audio output. Its **Modulation output** can control one or more continuous parameters, each with its own signed Depth.

```mermaid
flowchart LR
    K["Kick"] -->|Original audio route| M["Master"]
    K -->|Parallel audio tap| F["Envelope Follower"]
    T["Sustained tone"] --> M
    F -. "Depth −50%" .-> V["Tone · Volume"]
    V --- T
```

For ducking, connect the follower to the tone's Volume and set Depth below zero. A larger envelope then lowers Volume. To modulate a filter as well, add another cable from the same **Modulation output** and set its Depth independently. Routing rejects any audio or control connection that would make the follower depend on its own output.

The detector sees the audio arriving through its tap cables after their Send gains. For a source with a Pre/Post switch, that choice determines whether the tap includes source Volume. Source Pan, Mute and Solo apply in both cases. If a kick is muted or excluded by soloing the tone, the follower receives silence from that kick and releases toward its resting value. For a detector-only kick, connect it to the follower and keep it out of the Master mix.

A detector used only for the trace keeps its own timing. It does not extend Master latency. When the Master limiter is on or bypassed, Live Master skips its lookahead once and measures the audible frames.

## Controls

| Control | Behavior |
| --- | --- |
| Sensitivity | Applies −24 to +36 dB before smoothing. Unity is 0 dB. The detector clips its target level at 1. |
| Attack | Sets the rise time constant. Use Free milliseconds or a Sync note division. New followers use 1/128. |
| Release | Sets the fall time constant using the same Free and Sync controls. New followers use 1/16. |
| Output range | Unipolar maps the envelope to 0 through +1. Bipolar remaps it to −1 through +1, with half level at 0. |
| Live envelope trace | Shows roughly the last 0.4 seconds of Modulation output while playing. An audio tap is enough to see the trace. |

The audio inputs sum as stereo. The detector takes the greater absolute channel level for each frame, so either channel can drive the same linked envelope. A constant target moves 63.2% of the remaining distance after one Attack or Release time constant. At 0 ms the change is immediate. Silence decays toward 0 in Unipolar or −1 in Bipolar. The detector settles to exact silence when a silent input's envelope drops below `1e-12`.

The detector processes each frame as it arrives, with no lookahead or added technical latency. The render plan aligns a delayed audio tap with the affected audio path. The graph trace samples the output roughly 240 times per second. Signal rendering and export use the full sample rate.

## Transport and projects

Seek, pause, stop, loop restart and the start of an export reset the detector to silence. A loop restart reaches the detector on the aligned input frame. A seek or export range starts a fresh envelope at the chosen position. These starts can sound different from an uninterrupted pass through the same position if the envelope had built up earlier.

The project saves the follower controls, Free or Sync timing, Modulation targets and signed Depth values. Native graph and control edits support Undo and Redo. See [Modulation cables](modulation.md) for target compatibility, automation and alignment.
