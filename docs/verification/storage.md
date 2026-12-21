# Project adapter verification

The [project lifecycle](../project.md) defines the manifest, dependency and export contracts.
`diva-storage` runs on file workers. An editing session hands it a committed project snapshot.

## Automatic snapshots

Run `cargo test --locked -p diva-storage -p diva-desktop autosave`.
The [storage suite](../../crates/storage/tests/autosave.rs) checks the 101st distinct save, restart, manual save ordering, cancellation, project identity and an unsafe directory.
It replaces an SFZ patch, removes the original bank and opens the earlier snapshot after moving the folder.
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
