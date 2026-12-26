# Recovering missing VST3 plugins

When Diva opens a project, **Dependencies** lists each affected Instrument or Effect with its node name and saved product, vendor and version. Open **File → Dependencies** to return to the list. **Scan VST3** refreshes the installed catalog from trusted VST3 folders.

- **Disable** keeps the node on the canvas with its position, connections, automation, parameter values and plugin state. Disabled Instruments and Effects emit silence on every output. Diva skips their dependency checks and native processing. Ordinary Effect Bypass keeps its existing behavior.
- **Enable** checks and restores the original installation and saved state. If it fails, the node stays disabled and Diva reports the reason. Install the original version, check the plugin's own content manager if applicable, then scan and retry.
- **Replace** opens the Library for the node's VST3 role. Choosing an installed plugin prepares and restores a candidate before opening the mapping preview. Confirm to replace the instance in one edit. Cancel or a preparation error leaves the project and Undo history intact.

Disabled state is saved in the project, including after Save As. Disabled nodes no longer block playback, audition or WAV export. Missing collected files and unresolved enabled dependencies still block those operations.

## Replacement mappings

A replacement keeps the node's canvas identity and uses the new plugin's initial opaque state.

- Instrument outputs keep their project port IDs when Diva can map them unambiguously. One old and one new output map if the speaker layouts match. For multiple outputs, Diva matches the native index and layout within the same class and version. Otherwise it requires a unique matching output name and speaker layout. The preview lists unmapped outputs and the cables and cable automation that will be removed. Removing a cable also removes Modulation targeting its Send and any automation on that Modulation cable.
- Effect connections use Diva's main audio input and output. Mono and stereo layouts are supported by the host. The preview shows the old and new native main buses. Cable identities and Diva's Bypass control are preserved.
- VST3 parameter values and automation carry over within the same vendor and class only when the ParamID, name, units, step count and automation flag match. The preview lists plugin automation that will be removed. Diva controls and their automation remain on the node.
- Undo reinstates the exact previous instance including cables, curves and disabled state. Redo reinstates the confirmed replacement.

## Detectable failures

The host can identify missing or duplicate classes, version and layout mismatches, unusable bundles and failures that the plugin reports during loading, initialization, saved state restore or activation. A scan failure can identify the bundle path when its class metadata is unavailable.

A plugin can load, accept its state and activate while its own sample library is missing. The VST3 interfaces Diva reads provide no inventory of the content an instance needs. Diva cannot reliably distinguish that condition from a plugin that intentionally emits silence. When the plugin reports a failure, Diva shows the host operation and the diagnostic it received. Plugin-specific diagnostics may also appear in the plugin's own editor or content manager.

## Verify with the Diva fixture

Run the focused macOS integration check from the repository root.

```sh
cargo test --locked --offline -p diva-vst3 --test host -- --missing-plugin-recovery
cargo test --locked --offline -p diva-desktop --features registry-fixtures --bin diva missing_vst
cargo test --locked --offline -p diva-domain --features registry-fixtures --test vst_parameters replacing_a_vst3
```

The native check uses the repository's synthetic test plugin in a temporary directory. It exercises missing classes, rejected native state, Save As, audition, playback, WAV, replacement, and Undo and Redo.
