# Edit and automate VST3 nodes

A VST3 Instrument or Effect stays in the graph while its native editor opens in a separate macOS window.
Use **Open editor** on its node. Use **Parameters** to show Diva's controls alongside the canvas.
Diva opens its own controls automatically when the plugin has no compatible NSView editor.

Each node has independent controls and plugin state. Opening and closing an editor leaves the live processor and its audio routes running.
Native windows use AppKit for keyboard focus and the plugin's own text controls. Close the focused native window with its title bar or the standard Close shortcut, Command-W.
Diva's canvas shortcuts are available when the Diva document window has focus.

## Automation

Right-click an automatable parameter in Diva, or choose it from the timeline's **Parameter** menu.
Diva stores values from zero to one and displays the installed controller's value text and units when the editor or parameter panel is available.
A stepped parameter snaps to the controller's supported normalized positions. Its curve holds each step until the next point.
Continuous curves use the same timeline points and bends as other Diva controls.

Changing a parameter from the native editor or Diva temporarily overrides its curve.
**Re-enable automation** restores the curve and its previous points. Use Undo and Redo to move between committed edits.
Diva groups callbacks from a native drag into a single history edit. The preview reaches the live processor through the score update.

The identity of a curve is the node ID and the plugin's exact VST3 parameter ID. The plugin's parameter order and displayed title may change.
If an ID is absent, Diva retains its saved binding and points. The processor receives values only for IDs in its prepared inventory.
A plugin with an incompatible class, version or bus layout uses the project's existing VST3 dependency checks.

## Project state

Installed class ID, vendor, version and separate opaque processor and controller streams stay in the node's VST3 requirement.
The project also retains normalized manual values and automation keyed by parameter ID.
Save As writes the same information. The local bundle path is resolved from the installation on reopen.
The host generates no machine-specific path, binary or credential fields in this metadata. A plugin controls the contents of its opaque streams.

A native editor can report updated titles, steps or control values after a preset change.
Diva refreshes the inventory and reapplies changed values by ID. Saving a controller-only change preserves the current processor when the parameter layout is compatible.
A changed parameter layout or opaque processor state goes through the normal graph preparation and dependency checks.

Diva supports NSView editors and the published writable parameter list.
Processor-specific editor meters, MIDI mapping changes, parameter-ID migration and the plugin's request for a full component reload need separate host support.
The editor uses an independently restored UI-side instance. Plugins that require direct access to an active processor for custom editor interactions may need the host parameter controls.

The native adapter uses the pinned [vst3 0.3.0 bindings](https://crates.io/crates/vst3/0.3.0) and the AppKit bindings shipped with Diva's [Rune revision](https://github.com/anomalyco/rune/tree/4c689150585389105ce1f3cc3bba7e77470d7fe0/crates/rune-objc).
The processor queues and window callbacks follow the SDK's [VST3 parameter changes](https://github.com/steinbergmedia/vst3_pluginterfaces/blob/master/vst/ivstparameterchanges.h) and [plug-in view](https://github.com/steinbergmedia/vst3_pluginterfaces/blob/master/gui/iplugview.h) interfaces.
