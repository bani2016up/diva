# Native audio checks

Use the [decision index](../decisions.md) for the V1 contracts. Results below distinguish device-free tests from measurements on real outputs.

## Native dependencies

This Mac runs macOS 27.2 (26B123), Apple Silicon, Rust 1.100.1, Cargo 1.100.1 and CMake 4.5.1.
The [official sfizz 1.2.3 release](https://github.com/sfztools/sfizz/releases/tag/1.2.3) ships an Intel-only Mac binary.
Diva builds its SHA-256 pinned source archive locally with Command Line Tools and CMake.
Run `crates/engine/prepare-sfizz.sh` once before testing or using SFZ playback.
The first run downloads sources. Subsequent runs reuse the checked archive.
Package the resolved `target/sfizz/$(uname -m)/lib/libsfizz.1.dylib` in the application's `Contents/Frameworks` directory.

The initial executable check failed with no library. Building required explicitly targeting `sfizz_shared` before installation.
The ARM32 flags failed on this Mac until CMake used `aarch64` for the upstream processor check.
Current clang also rejects a redundant template prefix in sfizz's bundled `atomic_queue` without a compatibility flag.
The script now builds and verifies the native architecture and exported `sfizz_render_block` symbol.

## SFZ definitions and portable banks

`cargo test --offline -p diva-sfz --test collection` initially failed with unresolved `collect`, `open` and `SfzError`.
Four tests now cover nested includes, definition-relative samples, path separators, spacing, comments, macros, simultaneous opcodes and round robin.
They reopen a collected bank after deleting its source. Missing samples, escaping links, absolute paths and recursive definitions fail independently.
`cargo clippy --offline -p diva-sfz --all-targets -- -D warnings` passed.

The sampler and storage share this resolver. Each include keeps a portable file, while sfizz receives a validated flattened definition.
Imported samples resolve beside their definition with a fallback to the main SFZ directory.
Explicit `default_path` starts at the declaring definition. Imported sibling paths are rewritten before collection.
Stored references cannot be absolute or traverse parents. V1 accepts local WAV and FLAC files.
Embedded samples and SFZ generators are outside the local sample contract.

## Local Instruments

`cargo test --offline -p diva-engine --lib sampler_tests` first failed to resolve the native sampler.
Seven tests now verify pitch, velocity layers, round robin, stereo balance, unmapped pitches, separate voices, envelopes and invalid replacements.
One test removes the sample tree after preparation, then verifies the end of a 44,000-frame render.
The native adapter injects two unused high-resolution CCs for Attack and Release. It samples them at note onset.
Every Instrument owns an sfizz instance. Samples are loaded into RAM before activation.
The first native run emitted an incorrect voice-stealing diagnostic for every RAM preload.
The script now terminates the upstream `hint_ram_based` case before `hint_stealing`. Rebuilding and repeating the test eliminated these diagnostics.

The generated stereo fixture measured a maximum channel ratio error of 0.154% through sfizz's pan stages.
The test allows 0.2%. Envelope timing tests distinguish audible energy from voice retirement.
A 440 Hz tone at 48 kHz initially took 2,397 frames to drop below −60 dB after note-off at Release 0.
At 1 ms it took only 221 frames. sfizz 1.2.3 uses a 50 ms linear fade at zero and floors positive exponential releases at 6 ms.
Diva maps 0–6 ms to that shortest exponential release. The low-level final fade can keep a voice active for about 56 ms.
A separate regression asserts that the other held pitch continues and reset silences the very next sample.
A filename without a directory also failed initially. It now resolves from the working directory.

### FreePats input banks

Run `cargo run --offline -p diva-engine --example bank_probe -- <paths to source .sfz files>`.
The input banks below precede any arrangement-specific remapping. The probe rendered each MIDI pitch independently for 100 ms at 48 kHz.
It used velocity 100 and Attack 0. Peaks are before Diva pan, Volume and sends.
The number of audible keys can be smaller than the span. Preparation times are one run in a debug Rust build with a release sfizz library.

| Source bank and revision | Channels | Load ms | First–last key | Audible keys | Peak dBFS |
| --- | --- | ---: | --- | ---: | ---: |
| Clarinet-20190818 | Mono | 51.6 | 45-91 | 47 | -15.7 |
| ConcertHarp-20200702 | Mono | 96.3 | 28-102 | 75 | -11.3 |
| DrawbarOrganEmulation-20190712 | Mono | 23.5 | 33-98 | 66 | -15.7 |
| EGuitarFSBS-clean bridge small 20260807 | Mono | 53.9 | 35-86 | 52 | -15.6 |
| EGuitarFSBS-jazz bridge small 20260807 | Mono | 63.3 | 35-86 | 52 | -15.6 |
| FM-Piano2 20161112 | Mono | 80.5 | 26-103 | 78 | -15.4 |
| FingerBassYR 20190930 | Mono | 27.7 | 26-45 | 20 | -15.7 |
| Glass-20191227 | Mono | 215.8 | 69-93 | 25 | -15.5 |
| Hang-D-minor 20220330 | Stereo | 133.2 | 57-74 | 9 | -15.7 |
| Kalimba-20190723 | Mono | 54.9 | 48-84 | 37 | -15.2 |
| LatelyBass 20240409 | Mono | 22.4 | 21-103 | 83 | -15.7 |
| NewAge 20190730 | Mono | 48.1 | 34-98 | 65 | -15.6 |
| PickedBassYR 20190930 | Mono | 24.8 | 26-46 | 21 | -15.7 |
| SpanishClassicalGuitar-20190618 | Mono | 99.1 | 29-88 | 60 | -15.7 |
| SweepPad 20190813 | Mono | 38.1 | 33-96 | 64 | -15.7 |
| SynthBassLead 20200522 | Stereo | 46.1 | 21-108 | 88 | -15.3 |
| SynthBrass2 20240610 | Stereo | 24.5 | 36-100 | 65 | -16.6 |
| SynthCrystal 20190812 | Mono | 27.9 | 32-103 | 72 | -15.7 |
| SynthPadChoir 20200516 | Stereo | 58.9 | 33-108 | 76 | -15.2 |
| SynthStrings2 20200528 | Mono | 47.7 | 24-101 | 78 | -15.8 |
| SynthesizerPercussion-20220718 | Mono | 15.8 | 48-66 | 19 | -15.7 |
| TenorSaxophone-small-20200717 | Mono | 41.0 | 38-90 | 53 | -15.7 |
| TubularBells small 20241130 | Mono | 41.1 | 57-85 | 29 | -15.0 |
| Ukulele 20260811 | Mono | 23.7 | 47-86 | 31 | -18.7 |
| UprightPianoKW-20220221 | Stereo | 253.0 | 21-108 | 88 | -15.6 |
| WorldPercussion 20200905 | Mono | 172.0 | 48-71 | 24 | -15.7 |
| Xylophone-MediumMallets-20200706 | Stereo | 30.1 | 46-99 | 54 | -15.5 |

Repeating the probe with `--release=48` before the SynthesizerPercussion file measured a 20 ms kick gate.
After note-off, the last frame above −60 dB relative to its attack was 181 at Release 0, 1 and 6 ms.
At 50 ms it was 1,543 and at 350 ms it was 7,147. Explicit reset immediately returned silent samples.

## D4 and D12 timing

`cargo test --offline -p diva-engine --lib schedule_tests` first reported unresolved clock and schedule modules.
The seven tests passed against both the validated model at `d5544f8` and the working dispatcher.
The [D4 reference phrase](../delivery.md#reference-event-log) produced this frame log at 48 kHz, 4/4 and 120 BPM.

| Absolute frame | Expected | Observed |
| ---: | --- | --- |
| 0 | C4 on, 100 | C4 on, 100 |
| 24,000 | C4 off | C4 off |
| 48,000 | E4 on, 80 | E4 on, 80 |
| 96,000 | E4 off, C4 on | E4 off, C4 on, 100 |
| 120,000 | C4 off | C4 off |
| 144,000 | E4 on, 80 | E4 on, 80 |
| 192,000 | E4 off | E4 off once |

The same records passed at fixed 64, 127, 128 and 256 frames and repeating 64, 3, 511, 128, 127 and 7 frames.
The 96,000 boundary fell at offsets 115 and 0 in the 127 and 128 cases.
Further tests cover half-frame rounding, one-frame minimum gates, 7/8, fractional tempo, trim, rate and velocity.
MIDI tests cover transitive same-pitch intersections, touching intervals, stable wire order, mute/solo and Arpeggiator direction/bypass.
Plans reject over 4,096 elementary transitions in a 128-frame window across Instrument and MIDI display feeds.
A 3,000-note sparse track passes. A 3,000-note burst fails preparation.

## D9, D11 and D15 processors

`cargo test --offline -p diva-engine --lib dsp_tests` first reported unresolved DSP and Splitter preview modules.
The DSP tests cover mono pan, stereo balance, EQ bands, linked compression, saturator mix, stereo reverb decay and delay cancellation.
They include a two-stage Splitter chain, bypass, reset on selection, a simulated 240-frame lookahead and a 1,920-frame intentional echo.
The 8 kHz synthetic display uses at least 1.5 seconds. It checks the actual float32 sum against 10⁻⁶ and the double-precision reference against 10⁻¹⁰.
Live and offline signals use stereo 32-bit floating-point frames.

Diva's five processors have zero technical latency. EQ uses a second-order Butterworth low cut and a high shelf that defaults to 5 kHz at delivery rates.
The [Compressor](compressor.md) links stereo peaks with 2 ms attack and 80 ms recovery in its legacy configuration. Saturator blends the input with selectable nonlinear processing. See [Saturator](saturator.md) for the controls and measurements.
Reverb uses eight damped feedback delay lines, orthogonal mixing and independent input diffusion.
Delay is fully wet everywhere. This follows the documented signed-impulse example and the Splitter comparison plot.
The browser's playback approximation uses a fixed 40% mix. A parallel cable can provide the dry path in the native graph.

### Tempo Sync

Before the change, Delay returned the first sample at frame 15,552 for its 324 ms default.
The explicit quarter-note fixture expects frame 22,500 at 128 BPM. An attempted three-second SFZ Attack reached nearly full level after just 300 ms.

Run the following checks after [preparing sfizz](#native-dependencies).

```sh
cargo test --locked -p diva-domain --test tempo_sync
cargo test --locked -p diva-engine -p diva-storage -p diva-desktop -p diva-library tempo_sync
```

The [player](../../crates/engine/src/tempo_sync_tests.rs) uses a one-frame gate, 7/8 meter and 31- and 511-frame requests.
The [Float32 WAV check](../../crates/storage/tests/export.rs) compares each delayed stereo sample with the dry recording in 4/4.
Both run at 128 BPM and 48 kHz.

| Whole-note fraction | Milliseconds | First echo frame |
| --- | ---: | ---: |
| 1/2 | 937.5 | 45,000 |
| 1/4 | 468.75 | 22,500 |
| 1/6 | 312.5 | 15,000 |
| 1/8 | 234.375 | 11,250 |
| 1/12 | 156.25 | 7,500 |
| 1/16 | 117.1875 | 5,625 |

A quarter-note delay initially left stopped keyboard audition silent at the starter tempo.
For both Delay and Splitter output A, the 1/6 default produces its first sample at frame 15,484 at 124 BPM and frame 15,000 at 128 BPM.
The preview clears at frame 18,240. Normal playback still renders a selected quarter note at frame 22,500.
A native sfizz tone through the default Attack and Delay also reaches Master before the preview ends at 124 BPM.
The audio callback processes 127-frame blocks without Rust heap allocations.

At 44.1 kHz and 112 BPM an eighth lands on frame 11,813. Direct rounding through milliseconds previously produced 11,812.
Switching to Free on frame 11,813 then lost the only echo. The player now produces that echo exactly once, including on an overridden Splitter.
A saved Free value of 267.85714285714283 ms still yields frame 11,812. The tests also check the opposite rounding direction at 51.2 BPM and 48 kHz.
A slow whole note fills all 288,000 frames of the 48 kHz line. The Splitter preview extends past the first echo at 8 kHz.
The player checks tempo changes during an echo and counts Rust heap operations during rendering.
One Free Delay ramp jumps from 875 to 468.75 ms at the first quarter note in 7/8.
After a 1/8 Sync override ends, the outgoing tap produces the first echo at frame 22,500 for both block sizes.
The [timeline tests](../../crates/desktop/src/tests/automation.rs) verify Option-drag under both opposite-mode overrides.
The [menu tests](../../crates/desktop/src/tests/processors.rs) advance the playhead from 1/4 to 1/2 while the menu stays open.
Both node and automation menus move the checkmark to 1/2. Seeking back restores 1/4. The checkmark also follows Free overrides and resumed automation.
At 128 BPM, choosing Free or opening the numeric prompt reads 937.5 ms. Both previously captured 468.75 ms when the menu opened.
A Free ramp from 300 to 600 ms kept moving after choosing Free at its midpoint.
The [automation test](../../crates/desktop/src/tests/automation.rs) verifies a 450 ms hold at 128 BPM, Undo, Redo and a return to 600 ms on resume.
At 124 BPM, frame 46,452 of 92,903 gives about 450.001615 ms. Free holds that exact interpolated value.

At 124 BPM in 4/4, a 512-frame loop at 48 kHz starts at frame 92,903 and ends just before 93,415.
After each block the controller reports about 0.999997569 bars. The 1/2 step at one bar already applies throughout that loop.
The [Rune test](../../crates/desktop/src/audio/tests/replay.rs) previously showed 1/4 there. Both menus now show 1/2 and Free holds about 967.742 ms.
A paused edit at the same fractional position still selects 1/4.

The same loop tests a Free jump from 2 to 8 ms and a linear ramp that reaches 8 ms in one frame.
Previously the menu held 2 ms and the numeric prompt showed 6.5414 ms. A native sfizz render moved the first echo to frames 96 and 314 respectively.
Both paths now keep the 8 ms value and the first echo at frame 384.
Delay Time, Reverb Decay, Attack and Release also match the renderer on both sides of a shared frame.
Three points round to frame 92,903. The seven successive values across both ramps are 2, 3, 4, 8, 6, 4 and 2.

In 7/8 at 143 BPM, the [Splitter and Blender](../../crates/desktop/src/tests/splitter.rs) follow frame 64,762 at 44.1 kHz.
Checking that position at 48 kHz would select the previous step.
The [domain checks](../../crates/domain/tests/tempo_sync.rs) cover both override directions, legacy curves, history and one cycle per period in Hz.
The Hz check exercises the shared rate conversion. It uses no LFO node or device output.
Both starter songs were saved, reopened and rendered using `render_songs`.
Their complete PCM24 WAVs matched the [published release hashes](release.md#portable-projects-and-application).

### Effect parameters

The [parameter registry](../signal-model.md#parameter-registry) serves fixed controls and independent high shelf bands.
Before the extension, adding bands to the manifest left both the rendered signal and the control list unchanged.
The following checks run with `cargo test --locked --workspace`.

| Fixture | What it checks |
| --- | --- |
| [Band edits](../../crates/domain/tests/effect_parameters.rs) | Reordering keeps each Gain target. Undo restores deleted bands and their exact curves. Invalid owners, IDs and controls fail validation. |
| [Native controls](../../crates/desktop/src/tests/processors.rs) | Both EQ editors expose the third fixed control. Right-click, **+ Parameter**, override, resume, effect switching and Undo use the same targets. |
| [Renderer](../../crates/engine/src/render_tests.rs) | An older High shelf curve reproduces eight recorded reference samples within 10⁻⁶. Identical stereo input gives identical output with 1, 7, 31, 64, 127 and 128 frames. |
| [Shelf tuning](../../crates/engine/src/dsp/eq.rs) | A settled stereo level survives jumps between 20 Hz and 10 kHz at both gain limits. |
| [Splitter comparison](../../crates/engine/src/dsp_tests.rs) | Check both precision thresholds. Apply the two Send gains once in float32. Reject overflow in either branch or the sum. |
| [Preview recovery](../../crates/desktop/src/tests/splitter.rs) | Keep finite traces visible with a precision warning. Hide invalid traces. Bypass restores all three plots and the comparison. |
| [Live callback](../../crates/engine/src/live_tests.rs) | Compare live and offline output at matching 31, 128 and 511 frame requests. Check bypass, A + B, live edits and zero Rust heap events during rendering. |
| [WAV export](../../crates/storage/tests/export.rs) | Reopen a schema 1 project, add two bands, reorder and save. Float WAV samples match 128 and 512 frame offline reads at 44.1 and 48 kHz. |

The Splitter fixture stacks +9 dB shelves at 20 Hz. With 16 bands, the double-precision reference passes while the actual sum loses nonzero samples.
The 16-band preview measured peak errors of 5.82 × 10⁻¹¹ for the reference and 0.249 for the plotted samples.
With 17 bands, both checks fail. At 86 bands, the branches remain finite until +12 dB sends overflow, even with equal gains.
At 100 bands, the branches themselves overflow. These cases test the computation without setting a limit on band count.

The device-rate tests use a deterministic stereo step in a prepared render plan.
At 32 kHz, 8, 9 and 10 kHz settings give distinct responses for the main shelf and an additional band.
Both EQ and Splitter follow the same automated sweep. A separate 8 kHz playback test distinguishes 2 and 3 kHz settings.
The synthetic preview retains its 2 kHz ceiling. Four reference samples verify legacy tuning at 8, 16 and 32 kHz.
Alternating the frequency limits every frame produces finite samples at 8, 16 and 20 kHz.

The frequency automation fixture drives the main shelf and an additional band separately with the same 440 Hz sample.
At 48 kHz, the frequency jumps from 20 Hz to 5 kHz for one frame every 480 frames.
After two and forty pulses, the +3 dB shelf boosts the peak by less than a factor of two.
Each comparison uses the same 128-frame reads and the same 5 kHz baseline.

The WAV writer requests 4096 frames. The renderer splits these and the 512 frame reads into 128 frame blocks.
The block independence check uses a deterministic test voice.
Local SFZ samples varied with different sampler block boundaries even on the dry path.
The live check therefore supplies the same boundaries to the sampler in both renders.
These callback checks run without a physical output device.

### Collected sample integrity

The D14 cross-check imported an incomplete RIFF file with intact channel metadata.
`cargo test --offline -p diva-engine --test sampler_integrity` reproduced this and an incomplete FLAC.
Both returned a one-region patch. The loader now checks RIFF bounds, nonempty whole frames and complete FLAC block decoding with Claxon.
The two tests and `cargo test --offline -p diva-storage --test sfz_review` passed after the change.
A separate output check found that the bank probe labeled every curated sound as `patch`. It now uses the directory name.

`cargo run --offline -p diva-engine --example bank_probe -- assets/sounds/*/patch.sfz` passed on all 27 curated banks.
Summed preparation time in two local runs changed from 23.81 s in plain debug to 3.49 s with optimized decoder and engine profiles.
The curated Glass Keys covered 60–93 and Studio Kit covered 48–71, both contiguous. These replace the source ranges in the table for desktop use.

A follow-up review found that an intact data chunk still passed with invalid PCM metadata.
`rejects_broken_wav_format_rate_width_and_alignment` returned a one-region patch before the correction.
The loader now checks sample format, rate, byte rate, sample width and frame alignment.
All three sampler integrity tests, all three corresponding storage checks and the 27-bank input probe passed.

[Compatibility tests](../../crates/engine/tests/sampler_integrity.rs) exercise a FLAC sample starting at frame one and a WAV sample with four trailing RIFF bytes.
Applying the standalone checks to SFZ samples rejected both patches.
Both now pass `inspect_patch` and render nonzero samples through sfizz. Standalone inspection still rejects these two files.
The same FLAC audio starting at frame zero passes both paths.
A local check collected both patches, removed the source folder and used Save As.
Reopening preserved the sample bytes and both patches produced audio.

## Shared render plan

`cargo test --offline -p diva-engine --lib render_tests` first reported unresolved renderer, Offline and PatchPaths.
Eight tests pass. A second Instrument implementation renders deterministic stereo frames through the same graph.
The tests distinguish processing a shared sum once from saturating each source, prune disconnected branches and preserve headroom above unity.
Separate Pre/Post cables include pan, mute and solo. Splitter → Blender recombination and gain automation are checked per sample.
A direct gain change and return from an override ramp in amplitude for 240 frames at 48 kHz.
A scheduled point bypasses that ramp. Trimming a held gate changes its release without creating a late attack.
The native SFZ test rendered 216,000 frames over two bars plus 0.5 s using 511-frame host buffers.
Its first one-shot fixture ended before note-off because E4 transposed a one-second C4 sample upward.
The revised fixture loops the sample so the test observes the release beyond the export boundary.
Starting a range during an earlier held note produces silence until the next onset. A start-boundary attack plays.

Two more live MIDI probes distinguish a muted contribution from the whole merged pitch.
A fractional overlap of 0.1 frames initially retriggered the note when both endpoints rounded to frame 192.
The renderer now retains the sounding voice across that boundary. A genuine touch still emits Off before On.
All ten render tests passed after the change.

## Transport and audition

`cargo test --offline -p diva-engine --lib transport_tests` failed to import Player, then passed all seven tests.
A two-bar run alternated 64, 127, 128, 256, 1,025 and 3-frame requests. Playback stopped exactly at frame 192,000.
Tests covered loop wrap at frame 110 of a callback, silence after Pause and seek, and clearing a pending 40 ms echo.
At a tempo and meter edit, 12,000 frames became 13,500 while remaining at 1/8 bar. The held release moved to frame 27,000.
An incompatible replacement was rejected while playing. A prepared topology change preserved position and paused.
A forced event overflow cleared the buffer and required explicit Play.

A key previews its pitch once per connected Instrument through its normal audio paths.
Oscillator velocity, Mute and Solo and the Instrument mix apply at the cursor. A scheduled note takes priority over an identical preview pitch.
The preview stops on release or after 380 ms, including when playback is paused. It never advances the paused cursor.

## Parallel sampler lifecycle

An independent storage run trapped in sfizz's silence wavetable initialization.
The pinned Wavetables.cpp uses a plain static flag around that shared allocation.
The new cold-start regression reproduced two allocator aborts during sfizz_create_synth.
The first failed on trial 22 and the second on trial 211.
The fix serializes native creation, preparation and destruction. The rendering and MIDI APIs never take this lock.
An early preparation error releases the guard before destroying its newly created synth.

`cargo test --offline -p diva-engine --lib sampler_tests` passed, including invalid replacements.
The lifecycle test explicitly starts its ignored child test in five fresh processes.
Repeating that test 100 times passed 500 cold starts with 12 workers each.
Each process created one playback synth, three offline renderers and 24 short-lived synths, totaling 14,000 lifecycles.
The separate storage review passed 20 rounds across four integration processes with eight test threads, including 500 checks.

## Monitoring metronome

The mock shows a visual pulse. The native Stop and export contracts also name the metronome as separately audible.
A quiet 16.7 ms click now plays after Master only while transport runs. The first pulse of a bar is higher and louder.
Auto uses the meter's beat count. The other modes divide musical time into eighths or sixteenths.
The initial metronome test failed on a silent first beat. All eight transport tests now pass.
At 120 BPM in 3/4, accents repeat after 72,000 frames. Eighths and sixteenths repeat at 12,000 and 6,000 frames.
A mid-click seek and Stop clear the click. Both Master measurements and offline export remain silent in the isolated test.

## Analysis

`cargo test --offline -p diva-engine --lib analysis_tests` first reported unresolved Analysis and MeterReading, then passed all four tests.
Actual cable samples after +6 dB Send clipped on the left. Master after −6 dB did not clip.
Peaks stayed for 48,000 frames. A sample at unity did not clip. A −1.01 sample latched the right channel until reset.
With a two-packet queue and a stalled analyzer, all 97,001 Master frames matched the unobserved render exactly.
Both meters and clipping are independent of that queue.

A background worker uses a 4,096-frame Hann FFT and publishes at most 30 times per second per signal.
The 64 logarithmic bands span 20 Hz to 20 kHz. Each band retains the larger channel magnitude.
Opposite-polarity channels at 1,125 Hz measured −6.02 dBFS at half amplitude. Silence yields −∞. Missing data uses empty arrays.
Off disables spectra. Selected measures the chosen cable and Master. All includes every rendered audio connection.
Changing visibility invalidates old results, including delayed packets in the queue.

## Held MIDI observation and total event density

The initial MIDI observer probe failed to find Player::midi. Live Oscillator, MIDI Combiner and Arpeggiator output now exposes held gates.
The renderer writes atomic flags next to immutable gate data. A seek drops previous gates. A retune never invents a late Note On.
The instrument preflight previously admitted 6,000 simultaneous transitions when each fan-out track held only 3,000.
The compiler now also checks the aggregate in every 128-frame window, including live MIDI display events.
All ten transport tests and the seven schedule tests passed. The full library suite passed 47 tests, including the subprocess lifecycle check.

## Live control bridge

`cargo test --offline -p diva-engine --lib live_tests` failed to import Controller, AudioStatus and DeviceSettings, then passed all four tests.
Prepared plans and scores travel on a fixed single-producer queue. The renderer returns old resources on a separate queue for destruction.
Consecutive pending gain changes coalesce before activation. Node position, connection display and pattern names bypass activation.
A rejected patch or graph left the current plan sounding. A structural replacement paused at frame 1,533.
Forced queue saturation with 500 Play requests silenced the block and left playback paused until an explicit Play.

A thread-local System allocator probe counted zero Rust allocations and deallocations during the tested render calls.
The probe covered real sfizz playback, replacing a graph and score, audition, seek, retirement and overflow.
It cannot measure heap activity inside C++ or system frameworks.

## Core Audio adapter

The device tests initially reported missing Endpoint and Backend. The integration probe then failed on the missing AudioEngine API.
All five deterministic adapter tests and the public API test now pass. The full engine run passed 60 tests.
`cargo clippy --offline -p diva-engine --all-targets -- -D warnings` passed.

The macOS adapter uses CPAL 0.18.2 with F32 or I16 output, selected zero-based stereo pair and silence on unused channels.
A four-channel fixture tested 64, 127, 128, 256 and 1,025-frame interleaved buffers. It preserved the exact 1,600-frame cursor.
Default local settings follow System Default. Zero rate and buffer use the host's current rate and buffer.
Manual selections negotiate against the device capabilities. An unsupported request keeps the working output.
A missing explicit ID never falls back to speakers. Disconnection and invalidation stop playback.
Recovery checks the route each second and restores the cursor while paused. A system-default reroute follows the new endpoint.
These route changes used deterministic device doubles. The separate public API test requests an absent ID on the real host.

## Initial device measurements

`cargo test --offline -p diva-engine --example device_probe` first reported unresolved statistics and attenuation functions. Both tests now pass.
The probe removes Master automation and attenuates Master by 30 dB and its incoming sends by 36 dB on a memory-only copy.
It disables the metronome and loop. No project, system device, physical volume or system buffer preference was edited.
`cargo run --offline -p diva-engine --example device_probe` lists stereo outputs outside the restricted sandbox.
This Mac14,9 reported MacBook Pro Speakers at 44,100 Hz and BlackHole 2ch at 48,000 Hz, both stereo F32.
The speakers also advertised 48, 88.2 and 96 kHz. Their current rate remained unchanged.

At `63dd75b` the short speaker trial used `target/debug/examples/device_probe 'target/Examples/Night Drive' 'MacBook Pro Speakers'`.
During 707 ms, 61 callbacks each delivered 512 frames. Duration p50/p95/max was 1.165/1.595/1.954 ms against an 11.610 ms budget.
It reported zero deadline misses, xruns and skipped analysis packets. The attenuated maximum was −103.9 dBFS.
The first 12-mode Night Drive run on BlackHole at 48 kHz and 512 frames also reported no misses.
The longest structural preparation took 342.795 ms. Reloading unchanged Instruments dominated this work.

## Stereo export cross-check

Both final PCM24 stereo files under `dist/Examples` use 48 kHz. All frames were decoded independently with Python wave and NumPy.
Mono is the arithmetic mean of L and R. The level change compares its mean square with the average channel mean square.

| File | Frames | Peak L/R dBFS | RMS L/R dBFS | Normalized L/R correlation | Mono change |
| --- | ---: | --- | --- | ---: | ---: |
| Night Drive | 3,068,903 | −1.000 / −1.014 | −17.390 / −17.491 | 0.9511 | −0.108 dB |
| First Light | 3,912,000 | −1.292 / −1.000 | −20.996 / −19.946 | 0.7775 | −0.526 dB |

Both files retain stereo difference energy. Neither showed a silent channel, full-scale clipping or negative overall correlation.
First Light includes a randomly selected Hang take. These readings were repeated after isolating sfizz generators for each Instrument.

## Stable processor transfer and rewiring

Three probes exposed absent processor transfer slots, stale same-path sample data and structural pauses clearing a clip latch.
The compiler now identifies reusable processors by project, node, configuration and source versions.
The callback resets voices and histories, then transfers ownership by a prepared index.
An Instrument factory that panics on a second load was never called on a rewire.
The rerouted signal included the direct path and a fresh echo at 1,920 frames.

For reused SFZ trees the control side checks file identity, size and nanosecond modification and change times.
Storage still owns checksums and manifest validation. In-place damage rejected activation while the previous voice kept sounding.
A repaired WAV and a subsequent same-size replacement produced 0.1 and 0.5 of the original peak.
Structural pauses now retain clip latches for Master and surviving cable IDs. Stop clears them.
All 59 library tests and strict Clippy passed.

### Virtual device trials

Run `target/debug/examples/device_probe 'target/Examples/Night Drive' 'BlackHole 2ch' --full` and repeat for First Light.
Each run used stereo F32 at 48,000 Hz, with 512-frame callbacks and a 10.667 ms budget. These are virtual Core Audio output results.
The editing probe sent changes roughly every 33 ms and requested a routing change roughly every 160 ms.
Each rewire row checked seven pause-and-clear transitions followed by explicit Play.
The control column is the worst synchronous update time, including preparation. Other timing columns measure callback work.
All 2,634 callbacks met the duration budget. CPAL reported zero xruns and the worker skipped zero packets.
A deadline comparison alone cannot establish uninterrupted audible playback.

| Song | Trial | Analysis | ms | Callbacks | p50 µs | p95 µs | Worst µs | Control ms |
| --- | --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Night Drive | Playing | off | 1164 | 109 | 912.29 | 1039.50 | 2061.42 | 0.000 |
| Night Drive | Playing | one | 1161 | 109 | 954.83 | 1904.08 | 2149.33 | 0.000 |
| Night Drive | Playing | all | 1181 | 111 | 916.58 | 1594.75 | 2135.46 | 0.000 |
| Night Drive | Notes | off | 1187 | 112 | 898.12 | 1984.79 | 2300.25 | 13.104 |
| Night Drive | Notes | one | 1184 | 111 | 973.12 | 2112.58 | 2343.88 | 18.318 |
| Night Drive | Notes | all | 1158 | 108 | 1083.50 | 2245.25 | 2513.08 | 14.956 |
| Night Drive | Panning | off | 1178 | 111 | 1122.92 | 2187.46 | 2338.96 | 13.022 |
| Night Drive | Panning | one | 1175 | 110 | 915.12 | 1589.00 | 2063.08 | 13.741 |
| Night Drive | Panning | all | 1162 | 109 | 918.62 | 2209.46 | 2393.50 | 9.661 |
| Night Drive | Rewire | off | 1161 | 109 | 867.71 | 1846.38 | 2134.00 | 17.164 |
| Night Drive | Rewire | one | 1160 | 109 | 873.71 | 1481.00 | 1984.42 | 16.506 |
| Night Drive | Rewire | all | 1166 | 109 | 890.42 | 1915.08 | 1978.83 | 17.799 |
| First Light | Playing | off | 1170 | 110 | 1499.25 | 2194.12 | 2978.62 | 0.000 |
| First Light | Playing | one | 1181 | 111 | 1884.50 | 2407.50 | 2603.12 | 0.000 |
| First Light | Playing | all | 1158 | 109 | 1776.58 | 2343.50 | 2461.38 | 0.000 |
| First Light | Notes | off | 1161 | 109 | 1399.50 | 2241.71 | 2589.71 | 24.511 |
| First Light | Notes | one | 1180 | 111 | 1374.25 | 2130.96 | 2687.38 | 23.647 |
| First Light | Notes | all | 1157 | 108 | 1245.83 | 2340.42 | 2462.33 | 14.863 |
| First Light | Panning | off | 1185 | 111 | 1176.33 | 1758.42 | 2613.67 | 10.969 |
| First Light | Panning | one | 1185 | 111 | 1197.96 | 1481.67 | 2472.62 | 11.902 |
| First Light | Panning | all | 1177 | 110 | 1317.17 | 2464.25 | 2726.88 | 14.227 |
| First Light | Rewire | off | 1173 | 110 | 1228.79 | 1970.54 | 2375.12 | 24.032 |
| First Light | Rewire | one | 1153 | 108 | 1121.00 | 1656.75 | 1859.88 | 126.887 |
| First Light | Rewire | all | 1158 | 109 | 1221.83 | 1880.38 | 2148.17 | 29.228 |

Night Drive's longest observed rewire preparation fell from 342.795 to 17.799 ms under the same debug profile.
First Light had one 126.887 ms control-side stall. Its largest observed audio callback remained under 3 ms.

### Fixed callback sizes at 48 kHz

The real outputs supplied 512 frames. To test smaller blocks without reconfiguring hardware, a temporary release test drove the production
`device::output::Output::render::<f32>` on a regular Rust test thread. No Core Audio stream, GUI or real-time scheduling was involved.
The host was the same Mac14,9. The renderer and native library included the changes through `8ce614c`.

The test reused the [device probe](../../crates/engine/examples/device_probe.rs) project loader, attenuation and percentile calculation.
For each project under `dist/Examples` it sent Play at bar 13 into a preallocated stereo buffer.
It rendered 196,608 frames without pacing, equivalent to 4.096 seconds of music, with a status poll every 1,536 frames.
Three cases covered playback with analysis off, playback with all displays, and all displays with a note edit every 32 ms of song time.
The 127 edits alternated the first note's velocity between 83 and 94. Each score update ran outside the measured callback.
Analysis on and off produced identical non-silent stereo buffers for unedited playback in every trial. No analysis packets were skipped.

Each row covers five repetitions of three cases. Times are microseconds. The p50 and p95 ranges show the minimum and maximum across those 15 runs.
The last two repetitions also used `clock_gettime(CLOCK_THREAD_CPUTIME_ID)` around each render call.
The last two columns report the largest per-run CPU p95 and the largest single CPU duration in those six runs.

| Song | Frames | Calls | Wall p50 | Wall p95 | Wall max | Over budget | CPU p95 | CPU max |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Night Drive | 64 | 46,080 | 35.46–37.83 | 39.50–52.54 | 3,008.46 | 7 | 49.83 | 266.50 |
| Night Drive | 128 | 23,040 | 62.17–68.79 | 73.04–310.62 | 7,710.83 | 5 | 87.42 | 270.54 |
| Night Drive | 256 | 11,520 | 124.92–130.38 | 146.33–184.00 | 7,169.25 | 1 | 163.92 | 235.96 |
| Night Drive | 512 | 5,760 | 249.17–268.04 | 286.33–399.58 | 1,276.96 | 0 | 343.00 | 867.25 |
| First Light | 64 | 46,080 | 52.08–56.04 | 60.79–111.46 | 11,217.04 | 4 | 105.04 | 420.42 |
| First Light | 128 | 23,040 | 87.42–89.79 | 104.54–156.29 | 2,171.79 | 0 | 131.29 | 396.75 |
| First Light | 256 | 11,520 | 173.54–183.17 | 205.71–268.04 | 2,473.67 | 0 | 247.58 | 638.33 |
| First Light | 512 | 5,760 | 347.21–396.08 | 398.25–842.50 | 25,349.29 | 3 | 482.17 | 1,136.67 |

Elapsed time exceeded frames divided by 48,000 in 20 of 172,800 calls. None of the 69,120 paired thread CPU measurements exceeded that budget.
The only elapsed overrun in the paired trials used 0.774 ms of thread CPU during 25.349 ms of wall time.
The other 19 outliers lack CPU data. This offline experiment cannot establish device reliability at smaller buffer sizes.
USB output, physical reconnect and changing the system default were not tried on this Mac.

## Deployment floor

The pinned Rune bundle CLI uses 13.0 by default. Its GPU policy also names macOS 13 as the presentation policy floor.
Both local binaries initially reported macOS 11.0, failing the new target checks.
Cargo now supplies MACOSX_DEPLOYMENT_TARGET 13.0 in development and release.
The sfizz build adjusts the upstream unconditional CMake 10.9 value to the same floor.
`scripts/macos/check-target.sh target/debug/diva target/release/diva target/sfizz/arm64/lib/libsfizz.1.dylib` passed.
The binary load commands and the bundle declare macOS 13.0. Runtime verification used macOS 27.2 on arm64.
No macOS 13 or Intel test machine was available.

## Local application

Run `scripts/package-macos.sh` from the checkout on macOS with Rust, Command Line Tools, CMake and Python 3.
It builds the pinned sfizz source if needed and compiles the locked release for the local architecture.
This build of `dist/Diva.app` included a resolved sampler dylib, the original 27 banks and dependency notices. See [pianos](pianos.md) for the subsequent additions.
The build creates a rounded icon from the six Signals strokes in the HTML mock using native Core Graphics.
It signs the dylib and bundle ad hoc, verifies the result, then swaps a previous signed local build atomically.
A symlink, an unmarked bundle or a modified application is preserved. The command leaves Applications and example projects untouched.

Initial checks found no build script, app, ignore rule or icon helper.
`scripts/test-package-macos.sh --helpers` passed the 10 image sizes, atomic exchange, unmanaged directory and symlink tests.
The restricted sandbox rejected native icon conversion. The same tool passed in a normal macOS process.
`scripts/test-package-macos.sh` passed after copying the signed app to a fresh directory with spaces in its name.
Strict deep signature verification, executable architecture, deployment metadata and complete resource comparison passed.
The copied app rendered a 1,512 × 982 Rune frame from an empty working directory.
An isolated test executable beside that copy then loaded the packaged sfizz and rendered every bundled bank.
The application executable and the sampler only linked system libraries. The sampler carries its own @rpath install name.
This is a local ad-hoc signature. Distribution signing and notarization were outside scope.

### Native window check

Launch Services opened `dist/Diva.app` without arguments in a separate process with a temporary home.
The test did not activate another application or change device settings.
A capture of this process's window showed Night Drive, Glass Keys, Lately Bass and Studio Kit, with Project clear of the macOS window controls.
The app reported ready and exited cleanly on request.

A second run used Rune's `--window-script` in a real window. The script file lived in a temporary directory.
It opened Export WAV through Project, cancelled, opened Audio Settings with `⌘,`, refreshed devices and closed the panel.
It then selected Blank canvas, added an Oscillator and sent ⌘Z.
The [independent editor review](review-desktop.md) covers the related click targets, keyboard shortcuts and graph checks.

Rune injected the events into the test window. Its separate headless menu test exercised the registered Export, Settings and Dependencies callbacks.
Accessibility permission was absent. The checks did not send physical clicks to the macOS menu bar or invoke Finder.
The harness captured only Diva's window using existing screen capture access.
An earlier script path under Documents stalled during script loading. No extra access was requested. Ordinary launch needed no external script.

## Native random take isolation

Review found mutable file-scope random generators in sfizz 1.2.3.
Two regressions failed with `cargo test --locked -p diva-engine --lib random_takes`.
Interleaving two synths changed their 32-take sequences. Four live and offline workers each diverged from one isolated export at sample zero.

The pinned source patch gives each synth a region selector and its own modulation generator.
Both advance with musical events. Two fresh instances reading the same events now choose the same takes.
No callback lock, thread-local initialization or allocation was added.
The other shared setup caches remain inside serialized preparation. The buffer counters are atomic and Diva leaves SIMD dispatch settings untouched.
The build and loader require a marker symbol. An old local dylib passed a bank probe before this guard and was rejected afterward.

A clean archive extraction plus the patch matched the compiled sources byte for byte.
Both regressions passed in 100 fresh processes. Each run compared four 96,000-frame stereo results with an isolated export.
The engine suite passed 61 checks plus the child process exercised by its parent. Strict Clippy passed for all engine targets.

## Live gain timing

Four regressions failed with `cargo test --locked -p diva-engine --lib transport_tests::gain_`.
With a stationary playhead, a −20 dB edit held the previous gain of 1.0 through sample 511.
A tempo edit at sample 120 instead jumped to 0.1, skipping the expected midpoint of 0.55.
The plan now counts rendered frames separately from musical time.
Idle edits take effect before the next note. Audible edits ramp over 5 ms, including returns to a frozen curve.
The regressions cover Instrument Volume, cable Send, Master Volume and faster or slower tempo changes.
All four passed with the full engine suite and strict Clippy.

The [EQ band Gain tests](../../crates/engine/src/render_tests.rs) cover both a manual change and a return from override in EQ and Splitter.
After 16 frames at 0 dB, a 20 Hz band moves to +9 dB.
At 48 kHz, both stereo channels match a sample-by-sample reference ramp over 240 frames within 10⁻⁶.
The test changes tempo after 80 ramp frames and checks for Rust heap activity during both refresh and rendering.
Other checks cover frozen audition, retargeting, reset, reordered band IDs and joining a moving curve at 44.1, 48 and 96 kHz.

In EQ and Splitter, adding a curve 16 frames into a +9 dB edit preserves the remaining 224 frames of the original ramp.
A populated curve still reaches its second point at frame 17.
When the curve starts with the manual value alone, subsequent edits take effect on schedule.
After adding points at frame 32, the band reaches −9 dB at frame 33 and +9 dB at frame 34.
Both processors match a single combined edit through frame 240, including after an extra score refresh at frame 24.
Editing the same curve during a return from override preserves the remaining 208 frames and reaches the updated −3 dB endpoint.
Moving the first point to 1/300,000 of a bar ends the manual ramp at both 48 and 96 kHz, despite different frame rounding.

During audition in EQ and Splitter, releasing a 0 dB override starts a ramp toward −9 dB at the stationary playhead.
Playback resumes after 80 frames. The remaining 160 frames reach +9 dB on the moving curve.
Both channels match a sample-by-sample reference within 10⁻⁶, including the scheduled voice that joins the audition at playback.

The [live EQ and Splitter tests](../../crates/engine/src/live_tests.rs) queue three consecutive band Gain edits, then repeat with overrides and a release.
Each batch skips two pending scores. The desktop can reuse its preflight result for these edits at a fixed sample rate.
A simultaneous frequency or curve point edit prevents that reuse. The controller still prepares each score and its MIDI routes.

At 48 kHz, the test curve reaches 0, +9 and 0 dB at frames 16, 136 and 256.
Applying a −3 dB override and releasing it between callbacks used to flatten the peak.
The tests release Gain alone and together with a 301 Hz override on the flat main shelf's 5 kHz curve.
They repeat both releases after an intervening frequency edit to 700 Hz.
Undo and Redo of the combined release also arrive between callbacks. Both scores activate and restore the original project.
Both channels match the untouched offline render within 10⁻⁶ at every frame with identical block boundaries.
A note deletion immediately after a gain edit still releases the held note.
Separate checks preserve frequency edits and prevent coalescing across Pause or a graph replacement.

The [transport tests](../../crates/engine/src/transport_tests.rs) check Instrument Volume, Master Volume and cable Send.
A point edit followed by an override before the next block still starts the ramp from the previously rendered curve.
During audition, undoing an unheard edit after 80 ramp frames preserves the remaining 160 frames and the frozen playhead.
Playback resumes after 0, 80 or 239 ramp frames. Each return to automation ends at the correct moving curve value.
Adding a curve after 0 or 16 frames and undoing the link after 80 frames preserves the original 240-frame direct edit.
Replacing the first point with −6 dB immediately takes over from the manual Volume or Send ramp.

## Preview and source audibility

Two `transport_tests::muted_` regressions reproduced a stale audition after source mute.
The scheduled voice and preview still sounded together at frames 61 and 94 despite an intervening mute.
Active previews now retain their source ID. The player splits at source switches and releases the preview at exclusion.
Paused direct mute, a solo on a different Oscillator and a running automated mute all passed.
Unmuting did not create an attack. The scheduled note remained audible throughout.

## Overlap after live edits

The independent review found a lost continuation and a phantom MIDI gate.
Two `merged_chain` tests failed. One held C4 stopped 24,000 frames early after unmuting another source behind the seek point.
A second case displayed an unplayed note moved behind the cursor. A further regression caught a stuck marker for two sub-frame onsets.

A shared contribution tracker now drives both Instrument events and live MIDI activity.
It adopts only previously active note identities. An active pitch accepts intersecting future contributions across a seek.
The display publishes one atomic gate index per pitch. Final release clears that pitch regardless of which contribution started it.
All four chain tests passed, including the control case where seeking past an initial attack stays silent.
The engine suite passed 71 tests and its child process. Strict Clippy passed for every engine target.

## Loop preflight

The independent loop trial found an enabled 0.000001-bar loop at 124 BPM whose endpoints both rounded to frame zero at 48 kHz.
Two `loop_tests` cases first failed because the renderer reported an unrelated WAV export error. The editor lacked a shared preflight.
Both editor and score preparation now use the same absolute-frame calculation. Invalid active loops return `ShortLoop` before activation.
At 124 BPM in 4/4, [0.000003, 0.000006) spans one frame. [0.000006, 0.000012) collapses despite its greater duration.
The tests cover 8–384 kHz, tempo and meter changes, one-frame wrapping, first Play, edits and structural replacement.
Failed preparation retained the working transport. Disabled bounds remain usable. Full-song and custom exports ignore the active loop.
All three tests and strict Clippy passed. The one-frame transport test observed no Rust heap work.

### Density at the loop boundary

A one-frame loop sustained nine pitches at 120 BPM. The first regression incorrectly accepted 4,608 transitions in 128 rendered frames.
The former check saw the linear score once. The periodic check now includes every wrap, including releases forced on the last rendered frame.
Each Instrument and each MIDI display consumes its own copy. The 4,097th transition must lie outside the current 128-frame window.
Both checks run before activation. WAV export keeps its linear schedule.

Tests accepted exactly 4,096 transitions and rejected 4,097, including wrapped remainders with a nonzero start.
Eight pitches fit a one-frame cycle. At 16 frames all 128 pitches fit. Rejection preserved the previous plan.
The independent review matched 28 brute-force counts. It observed 1,024 physical attacks and 1,024 releases for the eight-pitch case.
The display accounted for another 2,048 transitions. No Rust heap work occurred on this path.
All five loop checks, 81 engine tests overall, the nested lifecycle process and strict Clippy passed.

A release harness checked 1, 4 and 32 bars at 48 kHz, with 201 checks per case on the two delivery projects.
Enabled-loop preflight took at most 0.915 ms. The highest p95 was 0.669 ms for Night Drive and 0.790 ms for First Light.
This measures control-side preparation without loading samplers.

The first disabled-loop test wrongly admitted 1,025 one-frame notes on a displayed source and an Instrument, or 4,100 transitions.
`validate_schedule` now checks linear density at every loop setting. Disabled loop endpoints never enter the calculation.
The same dense pattern passed while unused or muted. The active 1,024-note boundary passed.
`same_schedule` shares the edit classifier with the control worker. At a fixed rate it allows preflight reuse for visual and gain changes.
The two new regressions and strict Clippy passed.

### Very short loop cost

The independent release harness fed the same C4 onset into separate local stereo samplers with one shared Oscillator.
The first Instrument also sent to Delay and Reverb. Each wrapped cycle resets the processors.
The table gives the upper median and maximum elapsed microseconds for 12 unpaced calls after one warm-up, at 48 kHz with 128 frames.

| Loop frames | One Instrument | Three Instruments | Seven Instruments |
| ---: | ---: | ---: | ---: |
| 96,000 | 17 / 35 | 29 / 32 | 50 / 56 |
| 128 | 20 / 21 | 37 / 38 | 66 / 71 |
| 16 | 63 / 64 | 144 / 151 | 292 / 303 |
| 1 | 778 / 844 | 1,988 / 2,383 | 4,430 / 4,745 |

Seven Instruments with a one-frame cycle use 2,048 transitions. All 12 calls exceeded the nominal 2,667 µs deadline, as in the original run.
All other rows met the deadline. The probe found no Rust heap work and Stop produced silence.
The transition budget limits schedule density. Device capacity still depends on processing cost, especially with sub-millisecond loops.

### Preflight for repeated sampler resets

The overload above justified a separate check for enabled loops shorter than 128 frames.
It applies only to assigned Instruments routed to Master. Empty Instruments and disconnected branches consume no sampler budget.
Ordinary loops and bounded WAV export skip this estimate.

A second release harness tested 164 cases at 48 kHz on the same Mac.
The sources were the local test tone, Glass Keys, Upright Piano and Synth Lead.
Each scenario used one shared source, 1, 3, 4 or 7 native Instruments and parallel Delay and Reverb sends from the first Instrument.
The matrix varied 0–8 simultaneous pitches and periods of 1, 2, 4 and 16 frames within the existing event limit.
Each case used two warm-up calls and 31 timed calls of 128 frames. The harness recorded both elapsed and thread CPU times.

| Cost per sampler | Largest measured median at one frame | Rounded estimate |
| --- | ---: | ---: |
| Render and reset | 471 µs ÷ 128 resets, Upright Piano | 3,700 ns |
| Each extra attack and release | (2,155 − 1,181) µs ÷ (3 Instruments × 128 resets), Glass Keys | 2,600 ns |

Both figures round up to the nearest 100 ns.
The second row subtracts the matching silent run, then divides by the number of pitches, Instruments and cycles.
A one-frame loop with three single-pitch samplers costs an estimated 2,419,200 ns, below the 2,666,667 ns nominal window at 48 kHz.
Four such samplers exceed it. Seven samplers at 16 frames cost 352,800 ns.

Preparation checks the most expensive 128-frame interval across all loop phases. A merged pitch counts as one attack per consumer.
The check never runs in the audio callback. The proposed limit excluded 52 recorded cases, including all repeated deadline misses.
The other 112 cases had one elapsed overrun across 3,472 calls. The highest thread CPU p95 among these cases was 2,503 µs.
This estimate can conservatively reject a cheaper patch. It cannot guarantee deadlines on a different Mac or for every imported patch.

Four tests initially accepted overloaded plans. They now pass, including the staggered-onset case across a three-frame cycle.
An active seven-layer plan survived a rejected edit. Longer loops, disabling Loop, full-song WAV and custom WAV remained usable.

Two post-fix runs rejected exactly the same 52 cases before activation. In the first run, 69 of 3,472 unpaced calls exceeded the elapsed deadline.
The isolated repeat observed 14 of 3,472, all for one-frame cycles. Its highest median thread CPU was 2,165 µs and highest p95 was 2,775 µs.
All 2,232 calls at 2, 4 and 16 frames met the deadline in that repeat.
These are elapsed overruns of a release test function. They do not measure physical device dropouts.
Independent review also verified the original seven-layer rejection, nine complete or partial exports, six device rates and 28 brute-force MIDI schedule comparisons.
An independent sweep simulated every 128-frame phase for 2,100 combinations of rate, period, sampler count and attack placement.
The shared preflight agreed in every case.

## Callback signal timing

The D7 editor trial needed the first non-silent output block separately from later meter updates.
`callback_observes_first_signal_even_after_a_silent_internal_block` initially reported missing timestamp and signal fields.
The timing queue now carries the existing callback entry timestamp and a digital-signal flag accumulated during sample conversion.
A four-channel I16 test placed the onset 130 frames into a 256-frame callback. Seek, Play and Stop yielded false, true and false.
The timestamp was inside the measured interval, and the callback used no Rust heap operations.
The device probe tests and strict Clippy passed. These timestamps cannot measure hardware output latency.

### Continuous automation bends

Run `cargo test --locked --workspace bend_segment` for the domain, editor, live and WAV regressions.
[Renderer tests](../../crates/engine/src/render_tests.rs) check every sample of a curved fall, an immediate jump and a curved rise with 31, 128 and 511 frame requests.
They seek to both midpoints and each boundary and count Rust heap operations during rendering.
An overridden timing parameter is checked against the stopped cursor and the running readout.
[Partial export](../../crates/storage/tests/export.rs) starts halfway down a ramp after save and reopen. It compares all 960 frames with an unautomated render scaled in dB.
[Editor tests](../../crates/desktop/src/tests/automation.rs) verify Rune's macOS Control-click hit policy and the primary drag path.
The [Live reference](https://www.ableton.com/en/live-manual/12/automation-and-editing-envelopes/) uses Option on Mac. Diva reserves Option-drag on a point for jump creation.

### Live automation recording

Run `cargo test --locked --workspace automation_write`.
The [Rune tests](../../crates/desktop/src/tests/automation.rs) record a Reverb control from its node and its linked row.
They check undo steps, dial holds, motionless clicks, stale display values, cancellation and ordinary overrides after disarming.
The [callback test](../../crates/engine/src/live_tests.rs) skips UI polls across five loops and checks that retired outputs invalidate their clock.
The [take tests](../../crates/engine/tests/automation_write.rs) cover same-frame input, boundary jumps, point edits, repeated EQ bands, Sync steps, gesture limits and serialization.
The [render test](../../crates/engine/src/render_tests.rs) checks the same return sample with buffers of 1, 63, 256 and 1,024 frames.
The [export test](../../crates/storage/tests/export.rs) saves and reopens the project, then compares a 960-frame excerpt at 48 kHz against the unedited export.
The gain follows a ramp from frame 181, holds from frame 437 and returns to the underlying signal at frame 703.
