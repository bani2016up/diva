# Product brief

**Diva** is the working name of a native DAW for people who think in patterns, transformations and signal flow. The first customer is its creator, a long-time Ableton Live user. The first real test is finishing a song in Diva that they would otherwise make in Live.

## The idea

Start with an empty canvas. Put a pattern, an instrument and its processing where you can see them together. A connection carries data and shows what changed. A timeline spans the composition from its first event to its end.

A programmer can reason about inputs, outputs, rates and composition. A musician can enter notes on a keyboard, connect an instrument and hear a result without writing code.

| Question the musician asks | Where the answer lives |
| --- | --- |
| What plays, how fast, and how often? | A MIDI pattern in an Oscillator, its rate and repetition settings |
| When does it enter the song? | Its placement on the project timeline |
| What makes the sound? | The Instrument receiving those notes |
| What gets mixed, processed or split? | Connections between effects, Blender and Splitter on the canvas |
| Where did that peak appear? | Signal displays on individual connections |
| What reaches my headphones? | Audio routed to Master |

There is no required track object. One Instrument can play several patterns. A signal can split, pass through different effects and rejoin. A row in an editor is just a view of project data.

## A session to design for

1. Place an Oscillator on the canvas. Enter a chord pattern, give it a rate and repeat it for the intro.
2. Connect it to a keyboard Instrument. Send the Instrument to Master and start playback.
3. Add a second Oscillator for a short fill. Send it to the same Instrument later in the song.
4. Connect EQ and Compressor on the canvas. Use Splitter to process two frequency bands separately. Set their levels in Blender.
5. Compare signals before and after each effect. Find the loudest stage by following its connections.
6. Bring in a bass Instrument for the next section. Give its branch a distinct color. Edit the timing without rebuilding the graph.
7. Play through the full arrangement. The intro, fill and bass entrance happen in sequence even when individual patterns repeat.

The [signal model](signal-model.md) describes the ports. The [workspace proposal](workspace.md) explores how to edit them.

## Scope from the brief

| Horizon | Capability |
| --- | --- |
| Core | Free canvas, full-song timeline, MIDI note entry, Oscillator rate and repetition, Instruments, audio routing and Master output |
| Core | Standalone effects, shared inputs, parallel paths, optional Blender and Splitter nodes, and visual groups on one canvas |
| Core design | Native responsiveness, true black theme, editable Instrument colors and signal displays with defaults and individual overrides |
| Next layer | MIDI processors between Oscillator and Instrument. Start with an Arpeggiator that turns a held chord into a sequence. |
| Deferred | VST hosting. A future plugin node would expose the ports its plugin supports. No plugin host is required for the first version. |
| First platform | Native macOS desktop application written in Rust |
| Open | Exact instrument and effect library, recording, export, persistence, distribution, licensing and economics |

A synth and a guitar are examples of Instruments. EQ and compression are examples of effects. The first library still needs a decision. A different economic model is part of the ambition. Pricing and a business model have yet to be defined.

## What success feels like

- Turning a control, dragging a node and entering a note give immediate feedback, even during playback.
- A musician can trace a note to its sound and then to Master without opening a stack of hidden track panels.
- Moving an Instrument to clean up the canvas leaves the music intact.
- A dense project stays legible when multiple patterns share an Instrument or multiple Instruments share processing.
- The musician can hear a whole arrangement with distinct sections. Looping is a local composition tool.

The first useful implementation can be smaller than the core. See the [proposed sequence and risks](decisions.md). An interactive mockup can test comprehension and interaction. Audio quality and responsiveness require separate measurements in a native build.
