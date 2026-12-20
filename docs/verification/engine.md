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
