# VST3 host checks

The [shared host](../vst3.md) loaded a native arm64 VST3 bundle, classified twelve audio classes and rendered MIDI and audio.
Save As, relocation and restoration preserved two independent instances of one product.
The trial covered the adapter and the storage layer. No audio device, editor window or commercial plugin was involved.

## Reproduce

Run from the repository root on macOS with Rust and the Command Line Tools installed.

```sh
cargo test --locked -p diva-vst3
cargo clippy --locked -p diva-vst3 -p diva-vst3-fixture --all-targets -- -D warnings
```

The [host executable](../../crates/vst3/tests/host.rs) uses a custom test harness to exercise main-thread initialization.
It builds the [test plugin](../../crates/vst3-fixture/src/lib.rs) offline from the locked workspace and creates temporary bundles.
The scanner subprocess uses the same entry point as the desktop.
No installation into the user's Library is required.

To test the desktop scanner with the same module, leave the fixture in a fresh directory under `target`.

```sh
cargo build --locked -p diva-desktop -p diva-vst3-fixture
root=$(mktemp -d "$PWD/target/vst3-test.XXXXXX")
contents="$root/Diva Tests.vst3/Contents"
mkdir -p "$contents/MacOS"
cp target/debug/libdiva_vst3_fixture.dylib "$contents/MacOS/Test"
plutil -create xml1 "$contents/Info.plist"
plutil -insert CFBundleExecutable -string Test "$contents/Info.plist"
plutil -insert CFBundleIdentifier -string org.diva.fixture "$contents/Info.plist"
plutil -insert CFBundlePackageType -string BNDL "$contents/Info.plist"
target/debug/diva --scan-vst3 "$root"
```

The result contains classes, buses, role eligibility and failures in JSON.
An unsuccessful probe produces a nonzero command exit status while retaining the other results.
With the fixture above, `target/debug/diva --scan-vst3 README.md "$root" "$root/missing"` returned 1 with twelve classes and two path failures.
The valid root alone returned 0.
A mixed scan with a missing path containing byte `0xFF` returned 1 and preserved all twelve classes.
The JSON failure retained the exact path bytes.
The scan found the same classes through `Contents/..`, an extensionless symlink and a `.vst3` symlink to an extensionless target.
The tests supplied aliases and canonical paths in both orders.
The scanner returned only the twelve outer classes when another VST3 bundle appeared under `Contents/Resources`.
The scanner also excluded private outgoing links, a broken symlink and a link back to the parent directory.
A `.vst3` link to the current directory and a link to a normal folder each produced one diagnostic while preserving the valid classes.
The result still included twelve classes when a link was the only path to a separate vendor directory.
A public link to a private plugin yielded zero classes, including when it was the only root.
The application-local `Contents/VST3` directory still yielded twelve classes.
With no explicit root, `--scan-vst3` probes installed bundles in the [standard directories](../vst3.md#ownership-and-failures).
Scanning executes third-party native code in child processes. Only scan trusted locations.

## Native fixture results

The December 21, 2026 run used Mac14,9, macOS 27.2 build 26B123, Rust 1.100.1 and the debug profile.
The host and plugin both used `aarch64-apple-darwin`.
`file` reported arm64 for the desktop executable and the test library.
`otool -l` reported macOS 13.0 as their deployment floor and SDK 27.2.
The fixture package version was 0.1.0. Nine classes used extended metadata and resolved to version 0.1.0 and vendor `Diva Tests`.
Drums supplied whitespace for its vendor. The host used the trimmed factory vendor.
Hybrid and Score only exposed Unicode metadata, with vendor `Diva Tests 音` and version 0.1.0.
Surround exposed basic metadata only. The host retained the factory vendor `Diva Tests` and reported version `unknown`.

| Class | Buses | Verified behavior |
| --- | --- | --- |
| Pulse | Event input, stereo output | A note started at offset 46 of 128. It ended at offset 2 of the next five-frame block. Reset cleared a held note. |
| Drums | Event input, three stereo outputs | Kick, Snare and Overheads started at offsets 1, 2 and 3. Velocities 127, 64 and 32 remained separate. |
| Echo | Stereo main input, stereo sidechain, stereo output | A signed stereo impulse emerged at half gain after three frames. The echo arrived four frames later at quarter gain. The inactive sidechain stayed separate. |
| Hybrid | Event input and output, stereo input and output | Both roles were available. The processor combined a note and audio. It observed 90 BPM and three quarter notes at frame 96,000 at 48 kHz. It reported an infinite tail. |
| Surround | Six-channel output | Discovery retained the 5.1 speaker mask. Both roles reported the unsupported layout. |
| CV Main | Stereo control voltage output | Both roles rejected the class in both modes. |
| CV Auxiliary | Stereo audio and auxiliary control voltage outputs | The host rejected a control signal on an auxiliary output that defaults to inactive. |
| CV Input | Stereo audio and auxiliary control voltage inputs | The host rejected the class before processing setup. |
| Score | Hybrid layout | `OnlyARA` excluded both modes. |
| Batch | Hybrid layout | `OnlyOfflineProcess` allowed offline processing only. |
| Stream | Hybrid layout | `NoOfflineProcess` allowed live processing only. |
| Monitor | Hybrid layout | `OnlyRT` allowed live processing only. |

A native counter verified that incompatible modes and CV buses never reached `setupProcessing`, even with stale catalog metadata.
The supported modes rendered a note in both roles. Hybrid's synthetic `OnlyRTPreview` tag matched no restriction.
A saved audio layout without the new control voltage field still restored.

With the `analyzers` fixture feature, Echo advertised `Analyzer` and Hybrid advertised `Fx|Analyzer`.
Echo was ineligible for the Effect role in live and offline modes.
Hybrid processed the test input in both modes.

With `instrument-only`, Hybrid advertised `Instrument|Synth` while keeping the same audio and event buses.
It rendered notes in both modes and failed Effect preparation even when a stale catalog advertised both roles.
The role matrix also covered legacy metadata, specialized categories and both orders of the `Fx` and `Instrument` tags.

With `invalid-class-ids`, the basic, extended and Unicode factories returned all-zero IDs at indices 4, 0 and 3.
The scanner kept nine valid classes and reported three indexed failures. Drums still saved and restored its state.

The harness also built the test plugin with the `malformed-factory` feature.
The scanner kept five classes and reported seven failures by factory index.
Six entries had a missing or blank name, vendor or version. At index 4, every class metadata interface failed.
Pulse and Monitor, listed before and after the damaged entry, both rendered notes.
Each retained class eligible for live processing passed project validation and Save As.

The scanner skipped the separate controller class and followed a directory cycle only once.
Rescanning after installation found the new classes.
A bad bundle, a probe exiting with code 42 and a probe sleeping for 30 seconds produced separate failures.
The three-second test timeout terminated the sleeping child. This matrix took 3.209 seconds on the recorded host run.
One earlier test with a one-second limit returned zero healthy classes. The assertion did not show the individual probe errors.
A repeat passed. The test now records probe failures on a count mismatch and allows extra startup time.
The CLI retains its ten-second timeout.
A pre-existing live instance retained its state and sustained tone across the failed probes.

The test rejected stale bus metadata and preparation from a worker thread.
Native counters verified processor, controller and handler teardown, including retirement through the main queue.
Hybrid exposed a combined controller. The separate controllers required an early class query and a message with an integer attribute during connection.
Both variants checked that the host attached a handler, declined edits and restart requests, and detached the handler before termination.
[Message tests](../../crates/vst3/src/host/tests.rs) covered value ownership, wrong types, UTF-16 byte lengths, binary data and interface rejection.

Drums rendered across reset with `kNotImplemented` processing notifications. A deliberate `kResultFalse` at 8 kHz still raised a processing fault.
Out-of-range or unordered events, more than 4,096 transitions, mismatched buffers and nonfinite output failed without exposing a stale block.

The storage test set different opaque gain and controller bytes for two Pulse instances.
A normal Save As wrote only the manifest. Reopening its moved directory preserved all requirements.
New offline instances reproduced amplitudes 0.5 and 0.25 for the same note.
The quieter Pulse restored successfully with `kNotImplemented` from `controller.setComponentState`.
An explicit refusal failed. Both mandatory stream reads also failed when their respective plugin implementations returned `kNotImplemented`.
Mismatched nodes, products, versions, duplicate classes and malformed state streams were rejected.
A separate Echo restored from an active instance had independent delay memory.

## Timing

The [timing loop](../../crates/vst3/tests/host.rs) ran a Pulse instance into an Echo instance on an ordinary worker thread.
Each block had one attack and one release. Both processors used stereo 32-bit floating-point audio at 120 BPM in 4/4.
These are elapsed times on the host test run at `2c201f5`, including scheduling delays.
Each row covers 512 consecutive blocks without pacing.

| Mode | Sample rate | Frames | p50 | p99 | Maximum | Longer than one block |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Live | 48,000 Hz | 64 | 136 µs | 464 µs | 1,277 µs | 0 |
| Live | 48,000 Hz | 128 | 265 µs | 436 µs | 2,050 µs | 0 |
| Offline | 44,100 Hz | 256 | 525 µs | 605 µs | 757 µs | 0 |

Timing varied between runs. An earlier run at 44,100 Hz recorded one 8.732 ms offline block above its 5.805 ms audio duration.
During review, a run exceeded the audio duration in one of 512 live blocks at each size and ten of 512 offline blocks.
The corresponding maxima were 1.660 ms, 2.898 ms and 34.473 ms.
Another run recorded one 1.611 ms live block at 64 frames.

The workspace test run at the same revision recorded larger delays.

| Mode | Sample rate | Frames | p50 | p99 | Maximum | Longer than one block |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Live | 48,000 Hz | 64 | 138 µs | 8,196 µs | 24,895 µs | 26 |
| Live | 48,000 Hz | 128 | 271 µs | 14,734 µs | 24,599 µs | 33 |
| Offline | 44,100 Hz | 256 | 545 µs | 2,995 µs | 9,138 µs | 1 |

A package test of the twelve-class fixture at `6ef88d0` overlapped a desktop test run.
A subsequent workspace run used `RUST_TEST_THREADS=3` without a concurrent package test.

| Run | Mode | Sample rate | Frames | p50 | p99 | Maximum | Longer than one block |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Package | Live | 48,000 Hz | 64 | 134 µs | 190 µs | 1,950 µs | 2 |
| Package | Live | 48,000 Hz | 128 | 270 µs | 6,823 µs | 26,705 µs | 7 |
| Package | Offline | 44,100 Hz | 256 | 543 µs | 22,529 µs | 45,277 µs | 23 |
| Workspace | Live | 48,000 Hz | 64 | 132 µs | 230 µs | 454 µs | 0 |
| Workspace | Live | 48,000 Hz | 128 | 263 µs | 309 µs | 487 µs | 0 |
| Workspace | Offline | 44,100 Hz | 256 | 524 µs | 883 µs | 2,040 µs | 0 |

A later run at `a5b69b7` exceeded the audio duration in 14 live blocks at 64 frames and seven at 128 frames.
The same run recorded 29 long offline blocks, with a 55.329 ms maximum.
A repeat at `4b439d4` recorded no overruns across the three configurations.
The workspace run at `7434f6a` recorded one offline block of 11.765 ms above its audio duration and no live overruns.
The measurements do not separate scheduling delays from execution time.
Offline rendering has no device deadline. No device dropout rate can be derived from this experiment.
The test executable counted zero Rust host heap allocations and deallocations during the measured loops and resets.
It does not observe an independently linked plugin's allocator.

## Commercial and platform coverage

No commercial plugin was tested. Neither standard VST3 installation directory existed on this Mac at inspection time.
There was no runtime test on Intel, macOS 13 or another Mac.
The fixture is a deterministic implementation of the VST3 ABI.
It cannot establish compatibility with another vendor's initialization, content libraries, GUI or licensing.
