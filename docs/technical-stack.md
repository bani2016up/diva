# Technical stack

The first native target is macOS. Diva will use Rust, Rune and its own [audio engine](audio-engine.md). Start device trials with CPAL over Core Audio. Keep the device adapter replaceable so a change of library leaves the render plan intact.

## Choices and candidates

| Responsibility | Direction | Status |
| --- | --- | --- |
| Desktop UI | [Rune](https://github.com/anomalyco/rune) in Rust | Chosen. Validate a specific revision under playback load. |
| Scheduling, routing and rendering | Rust code owned by Diva | Chosen. The renderer can run without Rune or a device. |
| Device access on macOS | [Core Audio](https://developer.apple.com/library/archive/documentation/MusicAudio/Conceptual/CoreAudioOverview/WhatisCoreAudio/WhatisCoreAudio.html) through [CPAL](https://github.com/RustAudio/cpal) | CPAL is the first adapter to evaluate. |
| Sound synthesis and effects | Evaluate [FunDSP](https://github.com/SamiPerttu/fundsp) components inside individual Instruments and effects | Select algorithms after listening tests and CPU measurements. |
| Sampler | [sfizz and local SFZ](instruments.md) | First native implementation. Verify patch support and loading costs. |
| Post-V1 VST3 | [Rust bindings and Core Foundation](vst3.md#decision) | [Native fixture checks](verification/vst3.md) cover discovery, processing and state. |
| Project and export | [Versioned JSON, collected assets and offline stereo WAV](project.md) | Engine and file workers operate on immutable project revisions. |
| External MIDI devices | [midir](https://github.com/Boddlnagg/midir) through Core MIDI | Deferred beyond V1. Internal Oscillator events stay in the engine. |

[Firewheel](https://github.com/BillyDM/firewheel) is a useful reference for compiling an acyclic audio graph and supporting custom processors. Diva needs direct control over shared processing, [Splitter alignment](audio-engine.md#keeping-parallel-paths-aligned) and state across edits. Keep those rules in Diva.

The [VST3 host decision](vst3.md#decision) lists the selected dependency versions and licenses. See the [product scope](product.md#scope-from-the-brief) for recording, export and plugin hosting.

## From Master to headphones

```text
Diva                 Device adapter        macOS              Hardware
Master L/R ────────▶ CPAL output stream ──▶ Core Audio ──────▶ Scarlett outputs 1–2
       └───────────▶ offline test buffer or WAV writer
```

Core Audio exposes the available devices. Diva uses the driver provided by macOS or the manufacturer. [Focusrite confirms](https://support.focusrite.com/hc/en-gb/articles/115003932669-My-Scarlett-doesn-t-show-as-an-Output-Device-on-macOS) that Scarlett, Clarett USB and Clarett+ work on Mac without an additional driver. The example assumes a compatible interface with a stereo output pair.

The adapter lists devices, negotiates a supported format and maps Master to the selected channels. It opens and restores streams outside the audio callback. Device names, identifiers and channel selections belong to local settings. A project can play on another Mac without changing its graph.

### Device behavior

| Situation | Expected behavior |
| --- | --- |
| First launch | Offer the system default output and show the actual device and format |
| System default changes | Follow the new output in System Default mode. Keep an explicitly selected device unchanged. |
| User selects an interface | Remember its [device ID](https://docs.rs/cpal/0.18.2/cpal/traits/trait.DeviceTrait.html#tymethod.id) and output pair |
| Selected interface disappears | Pause playback, show the missing device and keep the project editable. Avoid sending the mix to the built-in speakers. |
| Interface returns | Recheck its format and channels, reopen if compatible and leave playback paused until the user presses Play |
| Requested configuration is unavailable | Show supported choices. Keep the previous working stream when possible. |

Verify the two selection modes separately. CPAL distinguishes a [route change from a missing device](https://docs.rs/cpal/0.18.2/cpal/enum.ErrorKind.html#variant.DeviceChanged). The adapter must handle a stream that needs reopening.

### Buffer size and latency

Start measurements at **48 kHz and 128 frames** where supported. The adapter must handle the [actual callback size](https://docs.rs/cpal/0.18.2/cpal/enum.BufferSize.html), which can differ from the request. Split larger buffers into blocks that fit the prepared storage. Recalculate each event's offset within its block to preserve its absolute frame.

| Frames at 48 kHz | Audio duration | Approximate callbacks per second |
| ---: | ---: | ---: |
| 64 | 1.33 ms | 750 |
| 128 | 2.67 ms | 375 |
| 256 | 5.33 ms | 187.5 |

Block duration gives the pace of rendering. [Round-trip latency](https://help.ableton.com/hc/en-us/articles/360010545559-How-Latency-Works) also includes input, output, conversion and processing delays. Measure it separately if a musician needs to hear a live input through Diva's effects.

## When to compare direct Core Audio access

Playing virtual Instruments requires an output stream. Monitoring a guitar through Diva requires coordinated input and output. These paths can lead to different adapter choices.

The [CPAL 0.18.2 device API](https://docs.rs/cpal/0.18.2/cpal/traits/trait.DeviceTrait.html) exposes separate input and output streams. Check the version under test for a combined callback on macOS. With separate callbacks, measure the buffering needed to pass input to the renderer reliably.

If live monitoring becomes a requirement, compare CPAL with Apple's [AUHAL](https://developer.apple.com/library/archive/documentation/MusicAudio/Conceptual/CoreAudioOverview/ARoadmaptoCommonTasks/ARoadmaptoCommonTasks.html) through [coreaudio-rs](https://docs.rs/coreaudio-rs/latest/coreaudio/). AUHAL can use both directions of one capable device. Direct integration adds macOS-specific work. Adopt it only if the measurements or required device controls justify that cost.

## Evidence for the stack decision

Use the [D2 trials](delivery.md#candidate-work-packages) to choose the adapter and performance budgets. A generated tone and a fixed processing workload let these trials run before the sequencer exists. Record the Mac, macOS version, interface model, library revisions, negotiated format and actual buffer sizes for every run.

1. Play the tone through built-in output and a USB interface. Change the system default, then disconnect and reconnect a selected interface.
2. Repeat the same workload at supported buffer sizes. Record callback durations, missed deadlines and reported buffer underruns. Listen for interruptions.
3. Repeat with Rune under continuous editing load. Compare analysis off, one selected connection and all visible connections using the [performance review procedure](decisions.md#performance-review-proposal).
4. Verify offline rendering and export without an attached interface. Live input monitoring and its round-trip measurements are deferred.

Record which trials passed, which failed and which remain untested. The browser demo supplies no evidence about device compatibility or native performance.
