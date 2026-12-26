# Graphical EQ

Select **Edit EQ** on an EQ node or a Splitter whose effect is EQ. The editor stays on the canvas while the song runs. Transport, Undo, and the automation timeline remain available.

![The native EQ during playback with measured input and output spectra and a dynamic cut at 820 Hz](screenshots/graphical-eq.png)

| Action | Gesture |
| --- | --- |
| Add a bell at a precise point | Double-click the graph |
| Adjust a resonance by ear | Pull the response vertically to create a band, then hold **Solo** and drag sideways |
| Pick a measured frequency | Select **Peak** and click near an input peak to create a narrow bell |
| Draw a broad response | Select **Draw** and drag across the graph. The stroke creates up to eight broad bells in one Undo step. |
| Choose a filter when adding it | Right-click the graph |
| Move a band | Drag its handle horizontally for frequency and vertically for gain |
| Change bandwidth | Scroll over a handle or Option-drag vertically |
| Move bands together | Shift-click handles to extend the selection, then drag one selected handle |
| Select overlapping bands | Use the band list |
| Enter a value | Click a numbered field and type a value |
| Automate a control | Right-click its field or switch |
| Bypass or delete bands | Use the inspector buttons. Delete and Backspace also remove the selection. |
| Close the editor | Click Close or press Escape |

The combined response uses the current filter transfer at the playback sample rate. The selected band's transfer is shaded. The Input and Output traces show Hann-windowed FFT measurements in dBFS. The input is the sum arriving at the EQ. The output is the processed signal before cable sends, or A on a Splitter. Both traces use the same frequency grid. In Peak mode, Diva interpolates FFT peaks between bins to choose the nearest measured frequency. The response follows applied modulation during playback. Handles and fields keep the editable control values.

The original Low cut, High shelf and Shelf frequency are available along the bottom. Each original filter has its own bypass switch. Additional bands support bell, low shelf, high shelf, low cut, high cut and notch. The cut shapes offer 12, 24, 36 and 48 dB/octave slopes. Q controls bandwidth for bell and notch, transition shape for shelves, and resonance at the corner for cuts. At the default Q the cut cascades have a Butterworth response.

## Dynamic gain and temporary solo

Bell and shelf bands accept a threshold and a signed gain range. A negative range cuts and a positive range boosts. The detector listens to the original EQ input around the band's frequency. For a shelf it listens to the corresponding side. The larger channel peak feeds one envelope, so both stereo channels receive the same gain change.

```mermaid
flowchart LR
    I["Summed stereo input"] --> E["EQ filters"]
    I --> D["Band detector"]
    D -->|Dynamic gain| E
    T["Song-time controls"] --> E
    D -.->|While Solo is held| M["Live monitor"]
    E --> O["Normal output / Splitter A"]
```

The envelope follows peaks with a 4 ms attack and a 140 ms recovery. Movement starts at the threshold and reaches the signed range 12 dB above it. The inspector reports the current gain change separately from the base Gain control. The response includes that movement when measurements are available. Automation still supplies Gain, Frequency, Q, Threshold, and Range on the song timeline.

Hold **Solo** on a selected band to hear the frequency region that drives its detector. Bell and notch solo a centered band-pass. Shelf solo monitors its side of the spectrum. Cut solo monitors the side it removes. Sweeping during the hold changes the temporary frequency. Release or cancel restores the mix and the preceding frequency without adding an Undo entry. Solo affects the live audio device after Master gain. The mix, Splitter reconstruction, and WAV export continue through their regular paths.

## Project compatibility

Each band owns a persistent ID. Changing its frequency or moving it in processing order preserves its automation targets. Adding, moving and removing bands updates the running score at a block boundary. Retained bands keep their filter memory and gain ramps. Undo restores a deleted band's ID, controls, and automation.

Existing projects keep the original fixed filters and restore older additional bands as high shelves with their saved frequency and gain. The default-Q high shelf preserves the established shelf tuning and automation. See the [renderer's frequency limits](audio-engine.md#eq-shelf-frequencies).

The workflow references were FabFilter's [EQ display](https://www.fabfilter.com/help/pro-q/using/eqdisplay), [band solo](https://www.fabfilter.com/help/pro-q/using/solo), [dynamic EQ](https://www.fabfilter.com/help/pro-q/using/dynamic-eq), [Spectrum Grab](https://www.fabfilter.com/help/pro-q/using/spectrumgrab), and [EQ Sketch](https://www.fabfilter.com/help/pro-q/using/eq-sketch). The [Audio EQ Cookbook](https://www.w3.org/TR/audio-eq-cookbook/) describes the digital filter conventions.
