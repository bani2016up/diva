# Playing the starter sounds

Start with **Upright Piano** for chords, **Finger Bass** for a bass line and **Studio Kit** for a beat.
Press **Shift+A** and type a name to add an Instrument with that sound.
Give each Instrument its own Oscillator. Connect each Instrument to Master.
Change the octave in the piano roll to reach a different register. This keeps the pitches of existing notes intact.

Click the current sound or **Choose sound** on an Instrument to open the [library](workspace.md#adding-and-moving-nodes) for that node.
The checkmark identifies the current sound. Choose another bank to replace it, or use **Import SFZ…** for a local definition.
If collection fails, the previous patch stays in place. Use **⌘Z** to undo a successful replacement.

![The sound picker on Glass Keys with a checkmark beside the current bank](screenshots/library-sounds.png)

The [starter library](../assets/sounds/README.md) contains local SFZ banks. The [piano comparison](verification/pianos.md) covers the four Keys pianos.
The [bass comparison](verification/basses.md) covers the electric and acoustic basses.
The [guitar comparison](verification/guitars.md) shows how to route a direct guitar through an amp and cabinet.
For a sound without sample files, try [Circuit Bass, Pulse Lead or Drift Pad](verification/synths.md). Use Cutoff and Motion to shape the sound.
To trigger your own recordings, [map them in Sampler](sampler.md). For an installed [VST3 Instrument](vst3-instruments.md), scan the Library and connect its audio buses.
The [Instrument contract](instruments.md) defines sample preparation and voice ownership.
The [piano roll](workspace.md#piano-roll) uses C4 for MIDI 60.

## Find a playable register

These are the ranges of the installed patches. Both endpoints sound. Numeric ranges use absolute MIDI pitch.
For instruments with gaps, the table lists every playable note.

| Bank | MIDI pitches | A starting point |
| --- | --- | --- |
| Upright Piano | 21–108 | Play C4, E4 and G4 together. Compare velocities 70 and 100 to hear the two layers. |
| Concert Grand | 21–108 | Try a quiet chord followed by a hard accent above a bass line. Note-off triggers recorded releases in the damped range. |
| Soft Piano | 21–108 | Play sparse voicings at velocity 40–70. The soft pedal was down during recording. |
| FM Piano | 26–103 | Try syncopated chords in the C4 octave. |
| Drawbar Organ | 33–98 | Hold a chord while the bass changes underneath. |
| Glass Keys | 60–93 | Repeat A4 to hear alternating recordings. |
| Concert Harp | 28–102 | Stagger notes across C3 and C4. |
| Kalimba | 48–84 | Try a short answering phrase at C4. |
| Xylophone | 46–99 | Use short notes with alternating velocities. |
| Tubular Bells | 57–85 | Leave a rest after each accent. |
| Hang in D Minor | 57, 62, 64, 65, 67, 69, 70, 72, 74 | Try A4, F4, E4 and D4. The supplied SFZ skips C4. |
| Nylon Guitar | 29–88 | Break a chord into eighth notes at C3 and C4. |
| Ukulele | 47, 48, 58–86 | B2 plays a body tap. C3 plays a muted strum. |
| Clean Electric Guitar | 35–86 | Pick out an upper voice with a little Reverb. |
| Jazz Guitar | 35–86 | Leave space after each offbeat chord. |
| Direct Electric Guitar | 35–86 | Run through Guitar Amp and Guitar Cabinet. Try repeated low E2 notes with different velocities. |
| Archtop Acoustic | 40–84 | Stagger notes in a chord and leave short rests for the picked release sounds. |
| Finger Bass | 26–45 | Start at C2. Try D2, B♭1, A1 and C2. |
| Picked Bass | 26–46 | Reuse the same bass pattern to compare the attack. |
| Lately Bass | 21–103 | Start in the C2 octave with a short Attack. |
| Hollow Bass | 23–64 | Play repeated low B0 and E1 notes to hear the alternating finger plucks. |
| Growl Bass | 25–63 | Use harder accents to bring out the string rattle. |
| Upright Bass | 21–60 | Give each pluck some room. Short notes work well between kick hits. |
| Synth Strings | 24–101 | Let long notes swell between phrases. |
| Synth Brass | 36–100 | Try short chords on the offbeats. |
| Synth Bass & Lead | 21–108 | Move the phrase up two octaves for a lead. |
| Crystal | 32–103 | Double two or three upper notes of the hook. |
| Choir Pad | 33–108 | Hold a quiet chord behind the piano. |
| Sweep Pad | 33–96 | Leave enough time for each note to evolve. |
| New Age | 34–98 | Try a few slow chord changes around C4. |
| Clarinet | 45–91 | Start with a single melody around C4. |
| Tenor Saxophone | 38–90 | Leave breaths between phrases. |
| Studio Kit | 48–71 | Use C♯4, E4, F♯4 and A♯4 for the Night Drive groove. |
| World Percussion | 48–71 | Layer a shaker or a cajón under the kit. |

## Drum maps

Two adjacent octaves cover each kit. Switch [Attack to Free](workspace.md#sync-and-free) and set it to 0 ms to preserve the initial hit.
Try a 90 ms Release for the short Studio Kit notes in Night Drive.

| Pitch | Studio Kit | World Percussion | Pitch | Studio Kit | World Percussion |
| --- | --- | --- | --- | --- | --- |
| C3 · 48 | Kick 1 | Cajón 1 | C4 · 60 | Mid tom 2 | Claves |
| C♯3 · 49 | Kick 2 | Cajón 3 | C♯4 · 61 | Kick 1 | Castanets |
| D3 · 50 | Snare 1 | Cajón 2 | D4 · 62 | High tom 2 | Conga |
| D♯3 · 51 | Snare 2 | Muted bongo | D♯4 · 63 | Clap | Low conga |
| E3 · 52 | Closed hat 1 | High bongo | E4 · 64 | Snare 2 | High conga |
| F3 · 53 | Closed hat 2 | Low bongo | F4 · 65 | Long shaker | Muted conga |
| F♯3 · 54 | Open hat | Slow egg shaker | F♯4 · 66 | Closed hat 1 | Muted low conga |
| G3 · 55 | Cymbal 1 | Fast egg shaker | G4 · 67 | High tom 1 | Maracas forward |
| G♯3 · 56 | Cymbal 2 | Soft egg shaker | G♯4 · 68 | Claves | Maracas back |
| A3 · 57 | Low tom 1 | Tambourine | A4 · 69 | Open hat | Darbuka doom |
| A♯3 · 58 | Low tom 2 | Fast tambourine | A♯4 · 70 | Shaker | Darbuka tak |
| B3 · 59 | Mid tom 1 | Hand clap | B4 · 71 | Closed hat 2 | Darbuka pa |

## How the example patches differ from their sources

The FreePats glass recordings originally start at MIDI 69. [Glass Keys](../assets/sounds/glass-keys/patch.sfz) extends the lowest five takes down to C4.
[Studio Kit](../assets/sounds/studio-kit/patch.sfz) maps the recorded hits to the two octaves above.
These changes preserve the notes and placement timing of the [reference project](../mockup/index.html).
The [original probe](verification/engine.md) lists the unmodified banks separately.
