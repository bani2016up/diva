# Product brief

**Diva** is the working name of a native DAW for people who think in patterns, transformations and signal flow. The first customer is its creator, a long-time Ableton Live user. The first real test is finishing a song in Diva that they would otherwise make in Live.

## The idea

Start with an empty canvas. Put a pattern, an instrument and its processing where you can see them together. A connection carries data and shows what changed. A timeline spans the composition from its first event to its end.

A programmer can reason about inputs, outputs, rates and composition. A musician can enter notes in a piano roll, connect an instrument and hear a result without writing code.

| Question the musician asks | Where the answer lives |
| --- | --- |
| What notes play? | A named MIDI pattern from the project, chosen for each placement |
| Which recording plays? | A project recording selected for one Audio Player placement |
| When and how often does it play? | Explicit placements on an Oscillator or Audio Player row |
| What changes during the song? | Curves on graph parameters, edited on the timeline |
| How do two rows play one patch? | MIDI Combiner merges their notes before the Instrument |
| What makes the sound? | An Instrument receiving notes or an Audio Player reading a recording |
| What gets mixed, processed or split? | Connections between effects, Blender and Splitter on the canvas |
| Where did that peak appear? | Signal displays on individual connections |
| What reaches my headphones? | Audio routed to Master |

The project owns its MIDI patterns. Several Oscillators can play the same pattern through different Instruments. One Oscillator can play different patterns across the song. Each MIDI placement chooses the pattern by ID.
An Audio Player can alternate recordings on one row and start at different offsets in the same file.
Its stereo connections stay in place when the musician switches a recording.

There is no required track object. A signal can split, pass through different effects and rejoin. A row in an editor is just a view of project data.

## A session to design for

1. Add an Oscillator. Enter a chord pattern. Copy its first placement on the timeline to repeat the intro.
2. Connect it to a keyboard Instrument. Send the Instrument to Master and start playback.
3. Use the same pattern on a second Oscillator. Choose **Make independent** on its placement and edit the copy into a fill. The intro stays intact. Route both rows through a MIDI Combiner into the keyboard Instrument.
4. Choose EQ inside Splitter. Process its output and the remainder independently, then set their levels in Blender.
5. Compare signals before and after each effect. Find the loudest stage by following its connections.
6. Bring in a bass Instrument for the next section. Give its branch a distinct color. Edit the timing without rebuilding the graph.
7. Add the keyboard's Volume parameter to the timeline. Draw a rise across four bars. Play through the intro, fill and bass entrance.
8. Save the project. Move its folder to another Mac, open it and export the selected section as stereo WAV.

Use the [decision index](decisions.md) to locate the specification for each behavior.

## Scope from the brief

V1 is a personal macOS DAW written in Rust. [Writing and mixing in Diva](writing-and-mixing.md) connects these tools in one session.

| V1 includes | Boundary |
| --- | --- |
| [Piano roll](workspace.md#piano-roll), shared patterns, placements, group moves and [expression](midi-expression.md) | One song tempo and meter. Extending a shared pattern preserves the lengths of its other placements. |
| [Quantize](quantize.md), [Humanize](humanize.md) and [Grooves](grooves.md) | Apply changes to the chosen pattern. Make an independent copy to edit a single occurrence. |
| MIDI Combiner, [Arpeggiator](arpeggiator.md) and [MIDI Splitter](midi-splitter.md) | An Oscillator has one MIDI output. Fan it out for duplicate paths. Pitch groups in a Splitter are disjoint. |
| [Bundled instruments](playing-sounds.md), local SFZ patches and [Sampler](sampler.md) | Sampler maps project recordings to keys and velocities. Each Instrument takes one MIDI connection. |
| [Project recordings](project.md#standalone-recordings) and [Audio Player placements](signal-model.md#audio-placements) | Import from the node and choose a recording per placement. [Warp](audio-warp.md) and Loop are independent per recording and Audio Player. |
| [VST3 Instruments](vst3-instruments.md), [Effects](vst3-effects.md), [editors and automation](vst3-editors.md) | Route Instrument buses separately. Plugins and vendor sound banks require local installation. Use [Replace or Disable](vst3-recovery.md) for missing dependencies. |
| [Built-in effects](verification/effects.md), [graphical EQ](graphical-eq.md), Splitter and Blender | Shared effects process summed inputs. Splitter reconstructs the latency-aligned input at unity gain. |
| [Modulation](modulation.md) from an [LFO](lfo.md) or [Envelope Follower](envelope-follower.md) | Cable Depth sets the signed contribution to a continuous target. |
| [Automation](signal-model.md#parameter-curves), [touch recording](workspace.md#record-a-control-gesture), temporary overrides and [Sync or Free timing](workspace.md#sync-and-free) | Curves remain at song time during placement moves. Re-enable automation to resume a curve. |
| Canvas, visual groups, signal inspection, Follow and branch colors | No mandatory track hierarchy. |
| Undo and Redo, manual saves, [autosaves](project.md#autosaves), [crash recovery](project.md#recovering-an-interrupted-session) and portable project folders | Saved content survives a folder move. Undo history lasts for the editing session. |
| [Master meters](workspace.md#master-meters), [true-peak limiter](workspace.md#master-limiter) and [WAV export](project.md) | Export the stereo Master with a chosen range, tail, rate, format and peak settings. Check the encoded result. |

**P2** covers hardware MIDI, MIDI recording and file exchange, audio recording and take editing, user presets, Freeze, Render to Audio, stem export and tempo or meter changes within a song.
Custom signal generators and scripted sound design belong to P3.
In-app downloads, a store, additional MIDI merge modes and moving automation with placements remain outside V1.

## What success feels like

- Turning a control, dragging a node and entering a note give immediate feedback, even during playback.
- A musician can trace a note to its sound and then to Master without opening a stack of hidden track panels.
- Moving an Instrument to clean up the canvas leaves the music intact.
- A dense project stays legible when multiple patterns share an Instrument or multiple Instruments share processing.
- The musician can hear a whole arrangement with distinct sections. Every pattern repetition has a visible placement.

The [first integrated phrase](delivery.md#candidate-work-packages) establishes the foundation. V1 acceptance requires arranging, saving, reopening, listening to and exporting a complete song. The browser study cannot establish native responsiveness or sound quality.
