# macOS VST3 host

Diva uses one [Rust adapter](../crates/vst3/src/lib.rs) for both Instrument and Effect roles.
The adapter discovers installed classes, prepares instances and processes audio independently of a window or device.
The [host checks](verification/vst3.md) cover native test plugins on Apple Silicon.

The [#13 adapter](https://github.com/bani2016up/diva/issues/13) powers [VST3 Instruments](vst3-instruments.md) and [VST3 Effects](vst3-effects.md) in the Library and render plan.
Opening a project never loads an executable named by its manifest.

See [editors and automation](vst3-editors.md) for native windows, fallback controls and saved parameter bindings.

## Decision

Use Rust bindings and Core Foundation for macOS 13 or later.
Probe each bundle in a disposable process.
Run explicitly selected, trusted processors in Diva's address space.

| Question | Rust adapter, selected | Steinberg SDK bridge, considered |
| --- | --- | --- |
| Native dependency | [vst3 0.3.0](https://github.com/coupler-rs/vst3-rs) provides generated COM bindings. Diva implements the host interfaces it uses. | Build a C++ and Objective-C++ bridge against the [VST 3.8.0 SDK](https://github.com/steinbergmedia/vst3sdk). Export a separate C interface to Rust. |
| Module ownership | Keep the CFBundle alive through the last COM release. Main-thread ownership is explicit in the Rust adapter. | Reuse the SDK's [macOS module loader](https://github.com/steinbergmedia/vst3_public_sdk/blob/master/source/vst/hosting/module_mac.mm) and [PlugProvider](https://github.com/steinbergmedia/vst3_public_sdk/blob/master/source/vst/hosting/plugprovider.cpp). Bridge their lifetimes to Rust handles. |
| Rendering | Bind preallocated channel buffers and events to the existing Rust renderer's frame format. The adapter owns the unsafe calls. | Translate buffers and errors across a second interface. The SDK supplies more hosting helpers and examples. |
| Editor | An [AppKit window](vst3-editors.md) hosts the controller’s plug view through NSView. | The same view contract applies. The SDK supplies an [editor host example](https://github.com/steinbergmedia/vst3_public_sdk/tree/master/samples/vst-hosting). |
| Failure boundary | The scanner isolates bundle failures. A crash or hang inside an active processor can still crash or stall Diva. | Linking a C++ bridge offers the same process boundary. Isolating processing also requires audio, event, UI and state exchange between processes. |

Rust keeps scheduling, sample storage and control ownership in the existing toolchain.
Its cost is maintaining the host side of an unsafe ABI.
The comparison used source review of the SDK and native trials of the Rust adapter. No C++ performance comparison was run.

The [SDK interface version](https://github.com/steinbergmedia/vst3_pluginterfaces/blob/master/vst/vsttypes.h) is 3.8.0.
The [SDK license](https://github.com/steinbergmedia/vst3sdk/blob/master/LICENSE.txt) is MIT.
Diva builds from [Cargo.lock](../Cargo.lock) without downloading or linking the C++ SDK.
These dependencies have separate licenses from any installed plugin.

| Dependency | Use | License |
| --- | --- | --- |
| vst3 0.3.0, com-scrape-types 0.1.1 | VST3 interfaces, COM ownership and host callbacks | MIT or Apache-2.0 |
| core-foundation-sys 0.8.7 | macOS bundle functions | MIT or Apache-2.0 |
| objc2 0.6.5 | Main-thread checks and autorelease pools | MIT |
| dispatch2 0.3.1 | Return retired processors to the main queue | MIT, Apache-2.0 or Zlib |
| base64 0.22.1 | Encode opaque streams in project JSON | MIT or Apache-2.0 |
| libloading 0.9.1 | Test-only lifecycle observation | ISC |

## Ownership and failures

```mermaid
flowchart LR
    W["Control worker"] -->|"One bundle per process"| P["Probe · main thread"]
    P -->|"Metadata or failure"| W
    W -->|"Trusted local class"| M["Diva main thread"]
    S["Project requirement"] -->|"Class ID, node ID and state"| M
    M -->|"Prepare"| L["Live instance"]
    M -->|"Prepare separately"| O["Offline instance"]
    L -->|"Return ownership"| M
    O -->|"Return ownership"| M
    M -->|"Capture streams"| S
```

[Discovery](../crates/vst3/src/scan.rs) uses the user and system `Library/Audio/Plug-Ins/VST3` directories and the app's `Contents/VST3`.
An explicit scan can supply different roots. Walk nested directories once per canonical path. Stop at bundle boundaries.
A `.vst3` extension on a path or symlink requests a probe. Each canonical target receives one probe, regardless of root order.
A `.vst3` link to an ordinary directory produces one failed probe. The scanner still walks the directory, even when the link is its only entry point.
Resolve package boundaries before probing. The scanner checks canonical ancestors, including when a link points directly into private resources.
A canonical VST3 directory or [macOS executable package](https://developer.apple.com/library/archive/documentation/CoreFoundation/Conceptual/CFBundles/BundleTypes/BundleTypes.html) containing `Contents/Info.plist` and `Contents/MacOS` forms a boundary.
The application's [embedded plugin library](https://github.com/steinbergmedia/vst3_public_sdk/blob/master/source/vst/hosting/module_mac.mm) at `Contents/VST3` remains a valid scan root.
Absent standard directories are optional. A missing explicit root or an ordinary file supplied as a root produces a failure.
The command exits unsuccessfully on any failure and still reports classes from healthy roots.
Probe and CLI JSON use strings for UTF-8 paths. Other paths use arrays of native bytes to preserve the exact name.
Rescans rebuild a separate catalog. A failed probe never replaces an open project or its running instance.

Call `diva_vst3::command()` at executable entry before UI, project or device startup.
The probe runs the same executable with one bundle path.
The parent drains up to 4 MiB of output, rejects malformed replies and terminates an overdue probe.
The CLI allows ten seconds per bundle. A caller of `scan` supplies its own timeout.
An isolated probe can still execute arbitrary native plugin code with the user's permissions. It provides no security sandbox.

The main thread calls `Installed::prepare` or `Installed::restore` before transferring an instance to a renderer.
It checks the selected class, current buses and requested setup again.
Preparation failure drops the candidate. Keep the existing plan until the candidate succeeds.

The renderer alone calls `Instance::process` and `reset` while it owns the instance.
Return ownership before capturing state or disposing of an instance.
A control worker can retire the instance asynchronously through the main queue.
Keep teardown outside the audio callback. The main run loop must still be servicing that queue.

## Discovery and rendering contract

[Steinberg's component interface](https://github.com/steinbergmedia/vst3_pluginterfaces/blob/master/vst/ivstcomponent.h) describes buses independently by medium, direction and index.
The adapter enumerates every audio class in the factory, including multiple classes in one bundle.
For each class, [factory lookups](https://github.com/steinbergmedia/vst3_public_sdk/blob/master/source/vst/hosting/module.cpp#L128-L132) try Unicode metadata first, then extended and basic metadata.
Trim surrounding whitespace from the name, vendor and version. A blank class vendor falls back to the trimmed factory vendor.
Skip a class with no name or vendor, or a blank version in extended or Unicode metadata.
Reject an [all-zero class ID](https://github.com/steinbergmedia/vst3_pluginterfaces/blob/master/base/funknown.cpp#L174-L179) before creating an instance or saving a requirement.
A failed metadata lookup or incomplete identity produces a diagnostic with the zero-based factory index.
Other classes in that bundle remain available for scanning, preparation and saving.
The filename only identifies a bundle candidate.
A class can support both roles.

| Capability | Current contract |
| --- | --- |
| Instrument | Require a main event input and a main audio output. Send notes to the first main event input. Any audio inputs receive silence. |
| Effect | Require exactly one main audio input and one main audio output. Supply one mixed input block. A class with an event input can also receive notes. |
| Audio buses | Preserve names, indices, default activation, main or auxiliary status, channel counts and speaker masks. Activate all Instrument audio outputs or the single main Effect output. Keep auxiliary inputs inactive with zeroed storage. |
| Control voltage | Preserve the [control voltage flag](https://github.com/steinbergmedia/vst3_pluginterfaces/blob/master/vst/ivstcomponent.h#L95-L105) as `control_voltage`. Reject the entire class if any bus carries control signals, including auxiliary inputs and outputs. |
| Layout | Use the plugin's reported mono or stereo layouts. Request those arrangements and verify the result. A mono input receives the mean of left and right. Duplicate a mono output into both channels. |
| Other configurations | Reject unsupported counts, speaker masks and sample formats. Report the reason for each role. Skip controller classes in the product list. Event outputs remain inactive. |

The scanner retains [factory subcategories](https://github.com/steinbergmedia/vst3_pluginterfaces/blob/master/base/ipluginbase.h#L226-L227) from Unicode and extended metadata.
`Class::supports(role)` checks live eligibility. `Class::supports_mode(role, mode)` checks a specific mode.
The CLI reports these results in `roles` for live and `offline_roles` for offline processing.

Diva checks explicit roles in the [SDK subcategories](https://github.com/steinbergmedia/vst3_pluginterfaces/blob/master/vst/ivstaudioprocessor.h#L43-L86) before checking buses.
An [`Instrument`](https://github.com/steinbergmedia/vst3_pluginterfaces/blob/master/vst/ivstaudioprocessor.h#L68-L74) with an audio input needs an additional `Fx` tag to act as an insert Effect.
A MIDI-capable `Fx` needs the `Instrument` tag for the Instrument role.
[`Fx|Instrument`](https://github.com/steinbergmedia/vst3_pluginterfaces/blob/master/vst/ivstaudioprocessor.h#L55-L56) allows both roles when the buses and processing mode are compatible.

Diva has no dedicated slots for standalone `Analyzer`, `Spatial`, `Up-Downmix` or `Ambisonics` classes.
An [`Fx|Analyzer`](https://github.com/steinbergmedia/vst3_pluginterfaces/blob/master/vst/ivstaudioprocessor.h#L44) or [`Spatial|Fx`](https://github.com/steinbergmedia/vst3_pluginterfaces/blob/master/vst/ivstaudioprocessor.h#L81-L82) can still qualify as an Effect.
When no recognized role or specialized category is present, including legacy metadata, Diva uses the advertised buses and mode restrictions.

| [Processing restriction](https://github.com/steinbergmedia/vst3_pluginterfaces/blob/master/vst/ivstaudioprocessor.h#L77-L80) | Live | Offline |
| --- | --- | --- |
| `OnlyARA` | Requires ARA, unsupported | Requires ARA, unsupported |
| `OnlyOfflineProcess` | Unsupported | Eligible |
| `NoOfflineProcess` or `OnlyRT` | Eligible | Unsupported |

Restrictions apply to both roles. Match whole tokens in the pipe-separated list and require every restriction to pass.
The caller must pace a live `OnlyRT` instance at real-time speed.
The host checks the catalog entry and current native metadata before `setupProcessing` and bus activation.

The scanner reports the advertised layout. It does not exhaustively search alternative channel arrangements.
An individual product may still reject negotiation, activation or a sample rate.
The host accepts 32-bit floating-point audio, 8–384 kHz and a maximum block size of 1–16,384 frames.
It limits each media and direction pair to 128 buses and each bundle to 4,096 classes.

The [processing interface](https://github.com/steinbergmedia/vst3_pluginterfaces/blob/master/vst/ivstaudioprocessor.h) takes one call per block across all active outputs.
Read `Instance::output` by audio bus index before processing the next block.
Provide a positive frame count up to the prepared maximum and at most 4,096 ordered notes per block.
Offsets use the half-open interval `[0, frames)`. A velocity of zero releases a pitch on MIDI channel 1.
The scheduler supplies release-before-attack order for equal offsets.

Supply the project frame, tempo, meter and playing state for each block.
The adapter computes musical position and bar start from the constant song tempo.
A reset stops processing and invalidates the previous output. The next valid block starts processing again.
The [SDK's default audio effect](https://github.com/steinbergmedia/vst3_public_sdk/blob/master/source/vst/vstaudioeffect.cpp#L149-L152) returns `kNotImplemented` from `setProcessing`.
The adapter accepts that response for start and stop notifications. A refusal such as `kResultFalse` still fails processing.
The plugin owns voice and delay history. Verify its reset behavior before relying on it for loop transitions.

Preparation reads technical latency and finite or infinite tail length in frames.
A controller's [latency change notification](https://github.com/steinbergmedia/vst3_pluginterfaces/blob/master/vst/ivsteditcontroller.h) invalidates the prepared alignment.
The renderer stops at a block boundary. The control worker restores the instance and rechecks latency before the next start.
Processing errors and nonfinite samples invalidate every output of the failed block.
The caller applies the [renderer fault policy](audio-engine.md#changes-during-playback).
The adapter provides no automatic recovery from native crashes. Third-party code can allocate, block or miss a deadline inside a callback.

## State and editor boundary

The [project contract](project.md#manual-projects) stores one requirement per instance.
The adapter keeps a local bundle path only in the machine's scan result.
Resolve by the 32-digit hexadecimal class ID. Reject duplicate matches, vendor mismatches and different reported versions.
Basic `PClassInfo` has no version field. Record `unknown` for that legacy format. Compatibility cannot be inferred from that value.

`Instance::requirement` captures the component and optional controller streams on the main thread.
Each stream has a 16 MiB limit. Exceeding it fails the snapshot.
`Installed::restore` validates the class, node, role and saved layout before loading.
Restore the component first. Then give the controller a fresh copy of the component stream followed by its own optional stream.
The [SDK preset reader](https://github.com/steinbergmedia/vst3_public_sdk/blob/master/source/vst/vstpresetfile.cpp#L452) [accepts `kNotImplemented`](https://github.com/steinbergmedia/vst3_public_sdk/blob/master/source/vst/vstpresetfile.cpp#L47-L50) when the controller receives the component stream through `setComponentState`.
Diva still requires successful `setState` calls for the component and every saved controller stream. A rejected or oversized stream fails restoration.

Diva queries the [controller class ID](https://github.com/steinbergmedia/vst3_pluginterfaces/blob/master/vst/ivstcomponent.h#L149-L151) before component initialization.
Separate controllers initialize and terminate independently. Combined controllers share the component's lifetime.
Both receive an [IComponentHandler](https://github.com/steinbergmedia/vst3_pluginterfaces/blob/master/vst/ivsteditcontroller.h#L476-L478) before the host connects any separate endpoints.
Connections close and the handler detaches before termination.
The [controller handler](../crates/vst3/src/controller.rs) groups begin, perform and end callbacks into edit gestures on the main thread.
It accepts parameter title and value refreshes and invalidates timing on a latency change. Other restart flags return `kNotImplemented`.

When both endpoints expose [IConnectionPoint](https://github.com/steinbergmedia/vst3_pluginterfaces/blob/master/vst/ivstmessage.h), the host connects them directly in both directions.
[Host services](../crates/vst3/src/host.rs) create messages and [attribute lists](https://github.com/steinbergmedia/vst3_pluginterfaces/blob/master/vst/ivstattributes.h) with integer, floating-point, UTF-16 and binary values.
Message creation and mutation can allocate and lock. Keep these operations on the control side of the [VST3 threading model](https://steinbergmedia.github.io/vst3_dev_portal/pages/Technical+Documentation/API+Documentation/Index.html).

The host preserves the plugin's opaque project bytes. Diva cannot inspect their internal format or guarantee a vendor omits private metadata.
Diva never searches for or collects activation files, executables or external library content.
A successful load cannot prove the plugin found all of its own samples.

| Host feature | Boundary |
| --- | --- |
| [#14](https://github.com/bani2016up/diva/issues/14) | [Per-instance dependency recovery](vst3-recovery.md) for VST3 Instruments and Effects. |
| [#15](https://github.com/bani2016up/diva/issues/15) | Parameter IDs, host edits, controller notifications, automation and windows. Use [IPlugView](https://github.com/steinbergmedia/vst3_pluginterfaces/blob/master/gui/iplugview.h) with an NSView on the main thread. |
| [#17](https://github.com/bani2016up/diva/issues/17) | [Effect nodes, bypass and compensated export](vst3-effects.md). |

The host supplies [parameter queues and editor windows](vst3-editors.md). Changes to the active bus layout require a new binding.
