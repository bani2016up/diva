# Product brief

**Diva** is the working name of a native DAW for people who think in patterns, transformations and signal flow. The first customer is its creator, a long-time Ableton Live user. The first real test is finishing a song in Diva that they would otherwise make in Live.

## The idea

Start with an empty canvas. Put a pattern, an instrument and its processing where you can see them together. A connection carries data and shows what changed. A timeline spans the composition from its first event to its end.

A programmer can reason about inputs, outputs, rates and composition. A musician can enter notes on a keyboard, connect an instrument and hear a result without writing code.

| Question the musician asks | Where the answer lives |
| --- | --- |
| What notes play? | A named MIDI pattern from the project, chosen for each placement |
| When and how often does it play? | Explicit placements on any Oscillator's timeline row |
| What changes during the song? | Curves on graph parameters, edited on the timeline |
| What makes the sound? | The Instrument receiving those notes |
| What gets mixed, processed or split? | Connections between effects, Blender and Splitter on the canvas |
| Where did that peak appear? | Signal displays on individual connections |
| What reaches my headphones? | Audio routed to Master |

The project owns its MIDI patterns. Several Oscillators can play the same pattern through different Instruments. One Oscillator can play different patterns across the song. Each placement chooses the pattern by ID.

There is no required track object. A signal can split, pass through different effects and rejoin. A row in an editor is just a view of project data.

## A session to design for

1. Add an Oscillator. Enter a chord pattern. Copy its first placement on the timeline to repeat the intro.
2. Connect it to a keyboard Instrument. Send the Instrument to Master and start playback.
3. Use the same pattern on a second Oscillator. Duplicate the pattern there and edit the copy into a fill. The intro stays intact.
4. Choose EQ inside Splitter. Process its output and the remainder independently, then set their levels in Blender.
5. Compare signals before and after each effect. Find the loudest stage by following its connections.
6. Bring in a bass Instrument for the next section. Give its branch a distinct color. Edit the timing without rebuilding the graph.
7. Add the keyboard's Volume parameter to the timeline. Draw a rise across four bars. Play through the intro, fill and bass entrance.

The [signal model](signal-model.md) describes the ports. The [workspace proposal](workspace.md) explores how to edit them.

## Scope from the brief

| Horizon | Capability |
| --- | --- |
| Core | Free canvas, one timeline row per Oscillator, MIDI note entry, pattern placements, parameter curves, Instruments, audio routing and Master output |
| Core | Standalone effects, shared inputs, parallel paths, optional Blender and Splitter nodes, and visual groups on one canvas |
| Core design | Native responsiveness, true black theme, editable Instrument colors and signal displays with defaults and individual overrides |
| Next layer | MIDI processors between Oscillator and Instrument. Start with an Arpeggiator that turns a held chord into a sequence. |
| First sounds | A sampler with local SFZ banks. Built-in synths and hosted instruments use the same Instrument contract. |
| Deferred | VST hosting, a library storefront and in-app downloads |
| First platform | Native macOS desktop application written in Rust |
| Open | Final sound selection, effects, recording, export, persistence, distribution, licensing and economics |

The [local sound library](instruments.md) describes the starter selection and the boundary between nodes and their implementations. The first build is for personal use. Pricing and distribution remain open.

## What success feels like

- Turning a control, dragging a node and entering a note give immediate feedback, even during playback.
- A musician can trace a note to its sound and then to Master without opening a stack of hidden track panels.
- Moving an Instrument to clean up the canvas leaves the music intact.
- A dense project stays legible when multiple patterns share an Instrument or multiple Instruments share processing.
- The musician can hear a whole arrangement with distinct sections. Every pattern repetition has a visible placement.

The first useful implementation can be smaller than the core. See the [proposed sequence and risks](decisions.md). An interactive mockup can test comprehension and interaction. Audio quality and responsiveness require separate measurements in a native build.
