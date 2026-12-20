# Instruments and local sounds

**Decision** · Use one node contract across Diva. An Instrument accepts one MIDI connection and produces stereo audio. Combine multiple inputs upstream using [MIDI Combiner](signal-model.md#overlap). Its implementation can be a sampler, a built-in synthesizer or a hosted instrument.

## What the graph sees

```mermaid
flowchart LR
    O[Oscillator] -->|MIDI| I[Instrument]
    I -->|Audio| E[Effect] --> M[Master]
    T[Timeline] -.->|Node ID and parameter ID| I
    S[Sampler with local SFZ] -.->|Implements| I
    B[Built-in synth] -.->|Implements| I
    P[Hosted plugin · later] -.->|Implements| I
```

Solid arrows carry signals. Dashed arrows show a parameter binding and alternative implementations. Each Instrument instance uses one implementation.

| Boundary | Responsibility |
| --- | --- |
| Project and graph | Own the node instance ID, typed ports, connections, parameter identities and values. Use the same routing and timeline rules for every implementation. |
| Implementation | Resolve its own resources and state. Provide a prepared processor and expose supported parameters with stable IDs, units, ranges and defaults. |
| Editor | Show a common node frame with ports and exposed controls. The implementation can supply an inline editor or open a dedicated window. |
| Timeline | Automate every adjustable sound parameter. Address the instance and parameter by ID. Keep the binding when the node moves or the editor closes. |

For example, two nodes can use the same piano recordings with different release times. Each has its own voices and parameters. A change to one leaves the other untouched.

An eventual VST instrument can open its own window. Its node stays on the canvas. A plugin that processes audio follows the Effect port contract. The graph never needs a VST-specific route.

## First personal library

Use local [SFZ](https://sfzformat.com/) definitions and their referenced WAV or FLAC samples. The definition maps note ranges, velocities and variations to recordings. A different piano can reuse the same sampler implementation.

Start with [sfizz](https://github.com/sfztools/sfizz) behind the Instrument contract. Use its [C API](https://sfztools.github.io/sfizz/api/) from Rust. This is the sampler choice for the first native trial. It leaves [Diva's renderer](audio-engine.md) and device selection independent.

Prepare definitions, sample paths and initial data outside the audio callback. Check each patch against [sfizz's supported opcodes](https://sfztools.github.io/sfizz/). Report missing files before activating an Instrument. Preserve the playing graph if preparation fails. This applies when replacing a patch in an open project. Opening a project with missing dependencies instead blocks playback and export under the [project contract](project.md#manual-projects).

Collect SFZ definitions, nested includes and samples under the project root. Resolve the saved patch from its collected copy. Keep the original bank name and version for diagnosis. Two nodes can share the asset tree while retaining independent voice state. In V1 the Instrument owns Attack and Release. The pattern supplies note duration and velocity. Apply the [mixing rules](signal-model.md#stereo-mixing) to its output.

### Starter selection

These six FreePats banks are published under [CC0](https://creativecommons.org/publicdomain/zero/1.0/). The sizes refer to the listed archives. The sound names in Night Drive are design examples. The HTML mockup contains no samples.

| Sound | Source | Archive |
| --- | --- | --- |
| Upright piano | [Upright Piano KW, stereo, two velocity layers](https://freepats.zenvoid.org/Piano/acoustic-grand-piano.html) | SFZ + FLAC, 32 MiB |
| Glass keys | [Glasses of water, round robin](https://freepats.zenvoid.org/ChromaticPercussion/glass.html) | SFZ + FLAC, 11 MiB |
| Electric bass | [Bass Guitar YR, finger](https://freepats.zenvoid.org/ElectricGuitar/clean-electric-bass.html) | SFZ + FLAC, 3.1 MiB |
| Acoustic guitar | [Spanish classical guitar](https://freepats.zenvoid.org/Guitar/acoustic-guitar.html) | SFZ + FLAC, 4.5 MiB |
| Synth bass | [Lately Bass](https://freepats.zenvoid.org/Synthesizer/synth-bass.html) | SFZ + FLAC, 1.1 MiB |
| Electronic drums | [FreePats synthesizer percussion](https://freepats.zenvoid.org/Percussion/electric-percussion.html) | SFZ + WAV, 1.8 MiB |

The selection totals about 53.5 MiB. Additional candidates include [VCSL](https://versilian-studios.com/vcsl/) and [VSCO 2 Community Edition](https://versilian-studios.com/vsco-community/). Review each bank's source, license and version before any redistribution.

The first version uses files already available on the creator's Mac. In-app downloads, a store, library distribution and plugin hosting are deferred. A built-in synth can follow the sampler.

## Native acceptance examples

1. Run the same MIDI phrase through two local SFZ Instruments. Check pitch coverage, velocity layers, repeated hits and release behavior against each patch.
2. Move an Instrument and close its editor during playback. Its ports, parameter bindings and audible result stay unchanged.
3. Use a second test implementation with the same ports. Check that the graph, parameter editor and scheduler need no implementation-specific branches.
4. Try replacing a patch with one missing a sample. Identify the file and keep the last valid processor running.
5. Move a saved project, remove access to the original library and render again. Remove one collected sample. Reopen, verify the dependency list and repair the sample before playback.

Listening tests, SFZ compatibility and callback measurements on macOS remain outstanding.
