# Project adapter verification

The [project lifecycle](../project.md) defines the manifest, dependency and export contracts.
`diva-storage` runs on file workers. An editing session hands it a committed project snapshot.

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
