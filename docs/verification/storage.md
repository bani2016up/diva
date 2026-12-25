# Project adapter verification

The [project lifecycle](../project.md) defines the manifest, dependency and export contracts.
`diva-storage` runs on file workers. An editing session hands it a committed project snapshot.

## Crash recovery

The recovery tests include a previously discarded snapshot folder returning after Open and a new session repeating the same musical change.
They cover two copies with the same song ID exchanging paths, a second manifest beside the selected one and a malformed manual asset path.
The desktop tests also cover an unavailable local journal, failed Discard followed by retry and manual Save while Autosave is inaccessible.

Run `cargo test --locked -p diva-storage -p diva-desktop recovery`.
The [storage suite](../../crates/storage/tests/recovery.rs) releases a lock in a separate process by exiting during an unpublished write.
It checks active sessions, manual save ordering, malformed snapshots, earlier Discard, deliberate reopening of a prior version and unavailable volumes.
The [Rune suite](../../crates/desktop/src/files/tests/recovery.rs) reopens a changed Night Drive phrase with its notes, automation, routes and collected assets.
It also covers a renamed folder, a second interruption, the manual dirty flag, a restored example, Save As cancellation and Discard.
These are simulated crashes on one Mac. The suite does not cut power or certify a storage device.

## Automatic snapshots

Run `cargo test --locked -p diva-storage -p diva-desktop autosave` and `cargo test --locked -p diva-storage --test recording_manifest`.
The [legacy SFZ round trip](../../crates/storage/tests/recording_manifest.rs) checks that only the two publication fields appear after the first Save.
The [storage suite](../../crates/storage/tests/autosave.rs) checks the 101st distinct save, restart, manual save ordering, cancellation, project identity and an unsafe directory.
It replaces an SFZ patch, removes the original bank and opens the earlier snapshot after moving the folder.
The [recording tests](../../crates/storage/tests/recordings.rs) transfer two snapshots with shared audio before a manual save. They also reject a change to an installed recording ID.
The [retention checks](../../crates/storage/tests/autosave.rs) cover retry without duplicate content and recovery from a damaged adjacent manual file.
The [staging test](../../crates/storage/src/project/autosave.rs) injects a storage-full error after a partial write in a temporary directory.
The [Rune suite](../../crates/desktop/src/files/tests/autosave.rs) advances the clock, interleaves Save As with edits and checks failure recovery while playback is active.
[Settings](../../crates/desktop/src/audio/tests/output.rs) cover persistence and defaults when an older preferences file lacks these fields.

## Portable projects

New projects reserve a new or empty child folder. The first manual save creates `project.diva.json`.
Save As changes the project folder only after the new manifest is published. The project name remains editable independently.

Each import gets a fresh UUID folder. The shared SFZ resolver rewrites nested includes and sample references.
The adapter records the SHA-256 digest and byte length of each file, then verifies the collected copy through sfizz.
An unpublished import stays in temporary storage. A saved bank resolves exclusively from its project folder.
Save keeps old files for Undo. Manifests reference only the current revision's dependencies.

On open, structural errors and escaping paths reject the document. Missing or incompatible resources become dependency issues instead.
Each issue retains the expected path or external product, version, affected nodes and reason.
Locate verifies replacements before publication. A failing dependency check withholds all playback paths.

Run `crates/engine/prepare-sfizz.sh` first on a new development Mac. Then run the following checks.

```sh
cargo test -p diva-storage --test projects --test assets --test sfz_review
cargo clippy -p diva-storage --all-targets --no-deps -- -D warnings
```

| Test | First failure | Verified result |
| --- | --- | --- |
| `projects` | Missing `ProjectFiles` and `StorageError` | 5 passed. Folder collisions, UTF-8 manifest, invalid schema, save cancellation, clean revision and Save As. |
| `assets` | Missing import, verification and repair APIs | 6 passed. Real sfizz sample, two nested includes, two equal filenames, moved project, removed source, missing and corrupt assets, unsupported host, repair, undo and path validation. |
| Storage review | A replaced root redirected a save. A same-size corrupt sample blocked Save As. | Both failures reproduced. The adapter now checks the original root and preserves unresolved asset records without copying corrupt bytes. |
| SFZ integration review | A truncated WAV and invalid format, rate and width fields reached the sampler. | 3 checks passed after sampler preflight fixes. A macro-defined sample directory in an included file also survived moving the project. |

All 16 checks passed on macOS 27.2 arm64 with Rust 1.100.1 and sfizz 1.2.3.
The move test uses a different local folder with the source bank removed. It does not claim verification on a second Mac.

## Standalone recordings

The first [manifest checks](../../crates/storage/tests/recording_manifest.rs) rejected `kind: "recording"` and silently accepted a dangling node reference.
The SFZ-only fixture opened and saved with identical JSON fields before and after the change.
A playback check also verifies that a running SFZ voice keeps producing samples after a corrupt recording import fails.

A review reproduced two FLAC failures in both collection and decoding.
Changing only `STREAMINFO` could produce a peak of 255.93 or change the reported rate from 44,100 Hz to 7,236 Hz.
Swapping entire frames also passed their individual checksums. Both paths now reject those files.
The [frame checks](../audio-engine.md#preparing-recordings) cover changes after the first frame and valid short tails with both blocking strategies.

A second review replaced one FLAC frame with another of the same size, number and format, with its own valid CRC.
Collection, inspection and decoding accepted changed audio despite the original PCM checksum.
All three now reject the mismatch. Matching and all-zero `STREAMINFO` digests pass.
Bundled 16-bit mono and 24-bit stereo recordings also pass with their original digests.
A separate local check used `flac` 1.5.0 with `--verify` to encode 64 stereo frames at each tested bit depth.
Inspection and decoding preserved the expected rate, layout and values at 8, 12, 16, 20 and 24 bits.
Claxon rejected the valid 32-bit file.

A stereo frame with valid CRCs produced an 8-bit right channel value of 382.
Truncating it to one byte gave 126, so a checksum over those bytes could miss the error.
The reader now rejects the entire frame before delivering any samples, even if the PCM digest is absent.
Tests cover both channels, both signed limits and a digest matching the truncated bytes.

| Check | Coverage |
| --- | --- |
| [Domain](../../crates/domain/tests/recordings.rs) | Shared assets, independent controls, immutable IDs, atomic edits, patch replacement and history |
| [Reader](../../crates/engine/tests/recordings.rs) | Mono and stereo WAV and FLAC, sample values, sample rates, bounded output, truncated chunks and nonfinite samples |
| [Storage](../../crates/storage/tests/recordings.rs) | Staged playback data, cancelled saves, hidden history, offline ZIP relocation, invalid imports, checksum and format checks, links and dependency repair |
| [Desktop](../../crates/desktop/src/files/tests/dependencies.rs) | Worker checks after Undo and Redo, all affected consumers, stale checks and the Locate dialog |

Run the focused checks from the repository root with the usual native dependencies prepared.

```sh
cargo test --locked -p diva-domain --test recordings
cargo test --locked -p diva-engine --test recordings --test sampler_integrity
cargo test --locked -p diva-engine --lib -- changing_which_node_uses_a_recording
cargo test --locked -p diva-storage --test recording_manifest --test recordings
cargo test --locked -p diva-desktop -- recording_references_refresh
```

The local ZIP test removes both original `take.wav` files before Save, then uses Save As.
It archives the new folder, removes both project folders and reopens the extracted copy in a fresh directory.
It compares the entire manifest, both files and their decoded frames. This test ran on one Mac.

### Second Mac handoff

The physical handoff remains unverified. Run the following on the first Mac to retain a fresh archive.
Choose an unused path. The test refuses to overwrite an existing archive.

```sh
DIVA_HANDOFF_ZIP="$HOME/Portable.zip" cargo test --locked -p diva-storage --test recordings -- --exact same_named_takes_survive_save_as_and_offline_zip_relocation
```

Transfer only `Portable.zip` to a second Mac with this checkout and dependencies already installed.
Disconnect the network and original storage. Extract into a fresh folder and run the receiver check there.

```sh
destination="$(mktemp -d)"
unzip -q "$HOME/Portable.zip" -d "$destination"
DIVA_HANDOFF_DIRECTORY="$destination/Portable" cargo test --locked --offline -p diva-storage --test recordings -- --ignored --exact verify_transferred_recordings
```

The receiver checks both asset references, independent Attack values, original bytes and decoded channel values.
Record the receiving Mac, operating system, revision and outcome separately from local relocation.

## Stereo WAV

The export worker calls the same isolated `Offline` renderer used in device-independent engine tests.
With normalization enabled, it spools the original floating-point output to a temporary file before applying one gain.
This keeps random and round-robin sample choices unchanged between measuring and encoding. The worker streams 4,096 frames at a time.

Run `cargo test -p diva-storage --test export`. The initial test run failed because the WAV options and export adapter were absent.
The first seven tests then passed. Two review checks reproduced replacement of a staged resource and a case alias of the manifest.
Both checks now pass after protecting staged resources and resolving output paths before publication.

The nine tests compare interleaved samples with `Offline` and cover 44.1/48 kHz, 16/24-bit PCM and 32-bit float.
The reference at 120 BPM yields 192,000 frames for two bars and 216,000 with a 0.5-second tail.
Tests check pan, excluded onsets, preserved echoes, saturation, float overs, normalization, silence, consent, cancellation, unresolved resources and excess RIFF size.

A parallel storage run exposed an allocator abort during cold sfizz initialization.
The engine now serializes native setup and teardown outside playback.
Twenty fresh runs of all four storage test executables passed with eight test threads each, for 500 successful checks.

Save As now accepts the same cancellation signal as Save.
An integration test first failed on the missing adapter method, then cancelled after the first two collected files.
A temporary directory under the destination contains all new banks until publication.
The chosen folder remained empty after cancellation, and retrying the same name created a complete portable project.
All 26 storage checks and strict adapter Clippy passed after the change.

The export dialog also needs frame and destination previews.
Tests first failed on absent `suggested_wav` and `ExportOptions::frames`.
The frame preview and actual export now share range, minimum frame and RIFF capacity checks.
The suggested filename cannot add path components, and a linked Exports directory is rejected.
The worker creates Exports only after validating the snapshot, dependencies and render plan.
All 28 storage tests passed with these two checks.

### Save As and hidden instruments

Two additional review cases reproduced dependency failures after deleting an Instrument, then using Save As.
Moving the first folder broke Undo. Locating a missing sample after Undo wrote back to the original project.

Save As now keeps assets from earlier revisions in a private temporary directory.
They stay out of the new manifest and destination until restored by Undo and saved.
An unresolved asset remains repairable without touching the old project.
All 30 storage checks and strict adapter Clippy passed. Independent review confirmed the original folder was no longer needed.
