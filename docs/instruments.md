# Instruments and local sounds

**Decision** · Use one node contract across Diva. An Instrument accepts one MIDI connection and produces one or more routable audio outputs. Combine multiple inputs upstream using [MIDI Combiner](signal-model.md#overlap). Its implementation can be a sampler, a built-in synthesizer or a hosted instrument.

## What the graph sees

```mermaid
flowchart LR
    O[Oscillator] -->|MIDI| I[Instrument]
    I -->|Audio| E[Effect] --> M[Master]
    T[Timeline] -.->|Node ID and parameter ID| I
    S[sfizz with a local SFZ] -.->|Implements| I
    L[Sampler with editable layers] -.->|Implements| I
    B[Built-in synth] -.->|Implements| I
    P[Hosted VST3 Instrument] -.->|Implements| I
```

Solid arrows carry signals. Dashed arrows show a parameter binding and alternative implementations. Each Instrument instance uses one implementation.

| Boundary | Responsibility |
| --- | --- |
| Project and graph | Own the node instance ID, typed ports, connections, parameter identities and values. Use the same routing and timeline rules for every implementation. |
| Implementation | Resolve its own resources and state. Provide a prepared processor and expose supported parameters with stable IDs, units, ranges and defaults. |
| Editor | Show a common node frame with ports and exposed controls. The implementation can supply an inline editor or open a dedicated window. |
| Timeline | Automate every adjustable sound parameter. Address the instance and parameter by ID. Keep the binding when the node moves or the editor closes. |

For example, two nodes can use the same piano recordings with different release times. Each has its own voices and parameters. A change to one leaves the other untouched.

The [VST3 host](vst3.md) can prepare an Instrument or Effect from the same class.
Eligibility depends on the declared roles, buses and requested processing mode. The host rejects classes with control voltage buses.
An Instrument receives one MIDI feed. A hosted Effect receives the mixed audio input.
The graph exposes each [VST3 Instrument output](vst3-instruments.md) separately. Use [Open editor or Parameters](vst3-editors.md) to edit and automate the instance.

## Adding to the node library

**Audio Player** appears in Sources. It plays [arranged recordings](signal-model.md#audio-placements) directly, without an Instrument or MIDI input.
**Sampler** appears in Instruments. Its [inline editor](workspace.md#map-recordings-in-sampler) maps project recordings to key and velocity ranges.
It uses a [dedicated player](sampler.md#why-a-dedicated-voice-processor) with its own voices and the shared Instrument mix.
The Instrument sound selector shows SFZ banks, [built-in synth presets](verification/synths.md) and any scanned VST3 Instruments.
**Empty Instrument** lets the musician choose a sound later.

The [registry](../crates/desktop/src/library/registry.rs) combines built-in node definitions with the [SFZ catalog](../assets/sounds/catalog.json).
Both [canvas insertion](workspace.md#adding-and-moving-nodes) and [sound replacement](playing-sounds.md) use this index.

| What you are adding | Where it belongs |
| --- | --- |
| A bundled SFZ instrument | Put the definition and samples under `assets/sounds/`. Add one object to `catalog.json`. |
| A new instrument family | Use a new `category` value on a bank. The filter appears automatically with a default icon. |
| Another implementation of an existing effect family | Give it a permanent ID in the [effect catalog](verification/effects.md). Reuse the family category. |
| Another built-in node | Register its supported `NodeKind`, section, optional category, aliases, icon and description in `SOURCES` or `ROUTING`. |

For example, the Nylon Guitar entry uses a path relative to the sound catalog.

```json
{
  "id": "nylon-guitar",
  "name": "Nylon Guitar",
  "aliases": ["classical guitar", "acoustic guitar"],
  "category": "Guitar",
  "version": "2019-06-18",
  "sfz": "nylon-guitar/patch.sfz",
  "low": 29,
  "high": 88
}
```

Keep IDs stable for pins and recent choices. Existing projects identify collected patches by bank name and version.
Use MIDI note numbers for the inclusive range. Supply `keys` for sparse mappings and `hits` for named notes.
Search includes the display name, section, category and optional aliases. Family filters follow the first appearance of each category.
The default list preserves registration order. The Instruments section lists playable sounds before Empty Instrument and Sampler.

The registry describes available implementations. Adding a new processor still requires its ports, editor and sound engine.
**Scan VST3** adds eligible classes to the Library for this session. The [standalone VST3 scan](verification/vst3.md#reproduce) reports all classes and diagnostics.

Run `cargo test --locked -p diva-library --test catalog` to check the banks, including real sample attacks.
Run `cargo test --locked -p diva-desktop -- library::tests::` to check search, navigation and filtering.
Rebuild with `scripts/package-macos.sh` before checking the relocated app with `scripts/test-package-macos.sh`.

## First personal library

Use local [SFZ](https://sfzformat.com/) definitions and their referenced WAV or FLAC samples. The definition maps note ranges, velocities and variations to recordings. A different piano can reuse the same sampler implementation.

Start with [sfizz](https://github.com/sfztools/sfizz) behind the Instrument contract. Use its [C API](https://sfztools.github.io/sfizz/api/) from Rust. This is the sampler choice for the first native trial. It leaves [Diva's renderer](audio-engine.md) and device selection independent.

Prepare definitions, sample paths and initial data outside the audio callback. Check each patch against [sfizz's supported opcodes](https://sfztools.github.io/sfizz/). Report missing files before activating an Instrument. Preserve the playing graph if preparation fails. This applies when replacing a patch in an open project. Opening a project with missing dependencies instead blocks playback and export under the [project contract](project.md#manual-projects).

For SFZ samples, validate WAV metadata and whole audio frames. A trailing fragment shorter than a RIFF chunk header is tolerated after complete audio.
For FLAC, decode every block with Claxon and check the declared sample count when present.
Keep these checks separate from the [standalone recording checks](audio-engine.md#preparing-recordings). Existing patches can play FLAC samples whose first frame number is nonzero.

Collect SFZ definitions, nested includes and samples under the project root. Resolve the saved patch from its collected copy. Keep the original bank name and version for diagnosis. Two nodes can share the asset tree while retaining independent voice state. In V1 the Instrument owns Attack and Release. Both envelope controls use the [shared timing menu](workspace.md#sync-and-free).
The SFZ adapter samples them in milliseconds at scheduled note onset. Its two high-resolution controllers cover the longest Sync choice of six seconds.
Release values from zero to 6 ms in Free keep [sfizz’s shortest exponential release](verification/engine.md).
The pattern supplies note duration and velocity. Apply the [mixing rules](signal-model.md#stereo-mixing) to its output.

### Acoustic pianos

**Concert Grand** (`concert-grand`) and **Soft Piano** (`soft-piano`) appear in Keys alongside Upright Piano and FM Piano.
Both cover MIDI 21–108 with local stereo samples. They use the existing Instrument, audition and portable collection paths.
See the [comparison, provenance and playing limits](verification/pianos.md).

### Electric and acoustic basses

**Hollow Bass**, **Growl Bass** and **Upright Bass** appear in Bass alongside the existing banks.
Each maps two dynamics and two alternating plucks per dynamic. The Instrument plays the mono recordings through its normal stereo output.
The [bass comparison](verification/basses.md) covers sample selection, licensing and articulation limits.

### Electric and acoustic guitars

**Direct Electric Guitar** uses bridge-pickup samples and alternating attacks. Insert **Guitar Amp** followed by **Guitar Cabinet** on its audio path.
**Archtop Acoustic** uses mic recordings with two dynamics, alternating attacks and recorded releases.
See the [guitar comparison](verification/guitars.md) for gain staging, provenance and portable projects.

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

V1 loads bundled sounds, local files and installed VST3 plugins. In-app downloads and a store remain outside V1. The [built-in synth presets](verification/synths.md) run offline alongside the sampler.

## Native acceptance examples

1. Run the same MIDI phrase through two local SFZ Instruments. Check pitch coverage, velocity layers, repeated hits and release behavior against each patch.
2. Move an Instrument and close its editor during playback. Its ports, parameter bindings and audible result stay unchanged.
3. Connect a [Sampler](verification/sampler.md) to the same MIDI and stereo paths. Check layer activation, the shared mix and separate voice state.
4. Try replacing a patch with one missing a sample. Identify the file and keep the last valid processor running.
5. Move a saved project, remove access to the original library and render again. Remove one collected sample. Reopen, verify the dependency list and repair the sample before playback.

Listening tests, SFZ compatibility and callback measurements on macOS remain outstanding.
