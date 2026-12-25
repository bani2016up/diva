# Native project dialogs

The [project contract](../project.md) covers editing history, manual files, [autosaves](storage.md#automatic-snapshots) and stereo WAV.
The [storage adapter](storage.md) validates and publishes files.
The desktop tests exercise Rune controls, keyboard events and completed workers through the same workspace.

## Checks

Prepare sfizz with `crates/engine/prepare-sfizz.sh`. Run the following in the workspace root.

```sh
cargo test --locked -p diva-desktop files::
cargo clippy --locked -p diva-desktop --all-targets --no-deps -- -D warnings
```

| Path | Observed behavior |
| --- | --- |
| Startup | The worker first [checks interrupted sessions](storage.md#crash-recovery). Otherwise it collects Night Drive's three banks. Rune wakes without input. A late result cannot overwrite another revision. |
| File and Project menus | New, Open, Save, Save As, Rename Project, Dependencies, Export WAV and three starting points share one action table. |
| Templates | Night Drive, First Light and Blank canvas use temporary storage. Saving asks for a parent and a new or empty child folder. |
| History | Saving a revision leaves Undo and Redo intact. Editing during Save leaves the newer revision dirty. A failed operation preserves the working project. |
| Resources | Import checks the collected SFZ before one global command. Failed or stale results preserve the Instrument. Locate verifies the original bytes. |
| WAV | Full song, disabled loop bounds, selection including gaps and one-based custom bars reach the same range checks. Fractions preserve triplets exactly. |
| Warnings | Silence, PCM clipping and replacement require separate consent. Cancellation preserves existing files. A scratch project requires a destination. |
| Modals | Open, export, close and quit cannot overlay output settings with a second dialog. File and audio controls enforce the same rule. |

All 26 file checks and strict desktop Clippy passed on the Apple Silicon development Mac.

## Regression evidence

Startup, file lifecycle, resource assignment and export tests first failed on missing APIs and actions.
Follow-up checks reproduced an obsolete dependency panel after replacing a saved project, and file errors hidden behind open dialogs.
A positive range rounding to zero frames could start a worker with Return even though the Export button was disabled.
Return and the button now use one validation path.
The native menu and a dirty close request separately reproduced stacked settings and document dialogs.
These regressions passed after the fixes and were independently reviewed.

The headless runtime simulates the answer to each native file chooser. It executes real commands, file operations and offline rendering.
It does not operate a physical Finder panel.
The full-song test opens both portable manifests, exports the stereo Master, checks frame count and peak, and measures the final 100 ms.
For an existing pair of [example songs](library.md), run the test below.
It reads the original projects and WAVs without changing them. Temporary outputs are checked against the level of each four-bar phrase.

```sh
DIVA_TEST_PORTABLE_EXAMPLES="$PWD/dist/Examples" cargo test --locked -p diva-desktop files::tests::export::portable_examples
```

## Independent renderer review

An isolated copy of the engine at `8ce614c` passed 16 extra probes.
These included 30 queued plan changes, 48 concurrent edit and load cycles, 6 simultaneous Hang renders and full-queue recovery.
The tested callback paths used no Rust heap operations. This probe cannot count C++ allocations.
Further checks covered late releases, Undo during playback, frozen tail controls and 7/8 clicks at both export rates.
The review reproduced shared sample selection, interrupted gain ramps, preview mute and MIDI contribution errors.
The corresponding [engine regressions](engine.md) are permanent. The independent probes were temporary.
