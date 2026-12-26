# Sampler design

**Decision for [#5](https://github.com/bani2016up/diva/issues/5)** · Sampler lets musicians map project recordings to the existing [Instrument](instruments.md) contract.
Insert it from **Library → Instruments**. Its layers use the same project-owned recordings as an Audio Player.
The Audio Player still owns arrangement windows and direct recording playback.

```mermaid
flowchart LR
    O[Oscillator] -->|MIDI| M[Match key and velocity]
    A[Project recordings] --> Z[Sampler layers]
    Z --> M
    M --> V[Independent voices]
    V --> G[Instrument mix]
    G -->|Stereo| F[Effects or Master]
    M -.-> H[Layer indicators]
```

## Reference and scope

The [Live 12 Sampler manual, sections 32.10.5–9](https://www.ableton.com/en/live-manual/12/live-instrument-reference/#sampler) describes several independent ways to choose and shape samples.
The mapping below follows Diva's graph and existing controls.

| Concern | Live Sampler | Diva Sampler |
| --- | --- | --- |
| Mapping | Key, velocity and selector ranges, with optional round robin | Inclusive key and velocity ranges. Every match sounds. Editor selection never filters playback. |
| Overlap | Zone fades can blend adjacent layers | Sum the matching layers at their authored gains. Make a hard split with adjacent ranges. No implicit zone fade or normalization. |
| Loop | Separate sustain and release modes with optional crossfades | Optional forward loop through release. Use a linear crossfade at the seam. |
| Modulation | Envelopes, LFOs and assignable modulation | Key tracks pitch. Velocity controls gain. An amplitude envelope shapes each voice. Diva curves control layer sound and the common mix. |
| Polyphony | Selectable voice count and retrigger behavior | Use the existing logical note stream and a bounded pool of independent voices per instance. |

### Why a dedicated voice processor

The [sfizz adapter](../crates/engine/src/sampler/mod.rs) already provides SFZ mapping, looping and voice management.
Generating SFZ would add another mapping representation and file resolution step.
The current adapter supplies a voice count and two envelope controllers. It cannot identify which layers are sounding.
The native implementation instead shares verified PCM with the [recording renderer](../crates/engine/src/render/recordings.rs) and reports actual activations.
Keep sfizz for existing patches. Both implementations receive the same MIDI events, automation clock, balance, sends, mute and solo.

## Editing and persistence

A Sampler is an Instrument with a `sampler` object containing an ordered `layers` array.
An empty Sampler is silent. Its layer IDs and recording IDs are distinct.
Layers own the recording references. The node has no separate recording list or SFZ patch.
A recording can supply several zones in one Sampler and other nodes without duplicating files.
Import, reuse, replace and delete through the project command history. A failed replacement keeps the previous mapping.
Replacing a recording keeps the layer identity, mapping and sound controls. Reset the frame range and loop to suit the new file.
Save, move, Locate and Recheck follow the [recording contract](project.md#standalone-recordings).

| Layer field | Meaning |
| --- | --- |
| Root, keys | Root is the recorded MIDI pitch. Key limits are inclusive, from 0 to 127. C4 is 60. The root can lie outside the mapped range. |
| Velocity | Both endpoints are included, from 1 to 127. Note-off never triggers a new layer. |
| Region | Native frames from Start inclusive to End exclusive. Initial region covers the entire file. |
| Loop | A positive subrange of the region. Fade length is in frames, at most half the loop. Zero gives a direct wrap. |
| Tune and Gain | Pitch offset in cents and gain in dB. Both belong to the layer. |
| Envelope | Attack and Release are shared. Each layer has Decay and Sustain. Time controls accept Sync or Free. Sustain uses percent. |

The [native editor](workspace.md#map-recordings-in-sampler) can build the following four-way split.

| Layer | Recording | Root | Keys | Velocity |
| --- | --- | --- | --- | --- |
| 1 | Lower soft | 48 | 0–59 | 1–63 |
| 2 | Lower hard | 48 | 0–59 | 64–127 |
| 3 | Upper soft | 72 | 60–127 | 1–63 |
| 4 | Upper hard | 72 | 60–127 | 64–127 |

Key 60 at velocity 63 plays only the upper soft layer. The same key at 64 plays only the upper hard layer.
Leave a hole for silence. Overlap ranges for intentional layering and lower their gains to preserve headroom.
Selecting a layer changes the editor. Audition sends the chosen pitch and velocity through the real mapping and audio path.

## Voice and automation rules

At onset, each matching layer starts at its first frame. Sample layer controls and the Instrument envelope using the same clock as the note.
Layer automation targets use stable Instrument and layer IDs. Shared envelope and mix controls keep their Instrument identities.
New layers start with [Sync](workspace.md#sync-and-free) Decay at 3/64. This is the closest supported duration to 100 ms at the initial 124 BPM.
Choose Free to hold the current duration or type exact milliseconds. Changing tempo or a division leaves existing voices unchanged.
Frame markers and zone boundaries edit the mapping. They do not create automation lanes.

```text
source step = native rate / output rate × 2 ^ ((pitch − root + cents / 100) / 12)
level       = (velocity / 127) × 10 ^ (gain dB / 20) × envelope
```

Interpolate between neighboring native frames. Duplicate mono channels into stereo. Respect the exclusive region end.
When fading a loop, blend its final frames with its first frames, then skip the already blended head on wrap.
Note-off releases from the current amplitude. Stop, seek and transport wrap clear voices under the [transport rules](audio-engine.md#transport-boundaries).
The graph merges intersecting gates of equal pitch before the Instrument. Adjacent gates retrigger, allowing the preceding release to finish independently.

Each instance accepts up to 64 layers and has 64 voice slots. On exhaustion reuse the oldest releasing voice first, then the oldest held voice.
The worker validates and prepares one shared buffer per referenced recording in each renderer.
The callback never opens files or grows the pool. Publish layer activity through bounded masks, including brief hits.
Each instance owns its own playback positions, envelopes and activity. An isolated export gets a separate renderer.
