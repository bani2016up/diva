//! First Light is an original, editable 32-bar arrangement in D minor.
mod harmony;
mod melody;
mod rhythm;

use crate::{Library, LibraryError, song::Song};
use diva_domain::*;
use diva_storage::ProjectFiles;

impl Library {
    pub fn showcase(&self, files: &mut ProjectFiles) -> Result<Project, LibraryError> {
        let mut song = Song::new(self, files, "First Light");
        let master = song.master();
        song.edits.extend([
            Command::SetTempo(96.),
            Command::SetScale(Scale {
                enabled: true,
                root: 2,
                mode: Mode::Minor,
            }),
            Command::MoveNode(master.id, 1720., 1076.5),
        ]);
        let (piano_row, piano) = song.voice(
            ("Arpeggios", "Upright Piano"),
            "upright-piano",
            194.,
            [2., 570.],
        )?;
        let (strings_row, strings) = song.voice(
            ("Swell", "Synth Strings"),
            "synth-strings",
            534.,
            [185., 840.],
        )?;
        let (guitar_row, guitar) =
            song.voice(("Answer", "Nylon Guitar"), "nylon-guitar", 874., [4., 360.])?;
        let (hang_row, hang) =
            song.voice(("Hook", "Hang in D Minor"), "hang", 1214., [0., 920.])?;
        let (percussion_row, percussion) = song.voice(
            ("Shaker", "World Percussion"),
            "world-percussion",
            1554.,
            [0., 150.],
        )?;
        let (drums_row, drums) =
            song.voice(("Backbeat", "Studio Kit"), "studio-kit", 1894., [0., 130.])?;
        let (bass_row, bass) =
            song.voice(("Roots", "Finger Bass"), "finger-bass", 2234., [2., 165.])?;

        harmony::piano(&mut song, &piano_row);
        harmony::strings(&mut song, &strings_row);
        harmony::guitar(&mut song, &guitar_row);
        melody::hang(&mut song, &hang_row);
        rhythm::percussion(&mut song, &percussion_row);
        rhythm::kit(&mut song, &drums_row);
        rhythm::bass(&mut song, &bass_row);

        let room = song.node(NodeKind::Effect(Effect::Reverb), "Room", 1140., 801.);
        song.set(&room, Param::ReverbMix, 100.);
        song.set(&room, Param::Decay, 2.8);
        song.route(&room, &master);
        for (voice, volume, pan, send) in [
            (&piano, 0., -19., Some(-16.)),
            (&strings, -14., 12., Some(-18.)),
            (&guitar, -4., 25., Some(-14.)),
            (&hang, -2., -4., Some(-10.)),
            (&percussion, -14., 28., Some(-18.)),
            (&drums, -1.5, 0., None),
            (&bass, -1., 0., None),
        ] {
            song.set(voice, Param::Volume, volume);
            song.set(voice, Param::Pan, pan);
            song.route(voice, &master);
            if let Some(level) = send {
                let mut cable = Connection::new(voice, Port::Out, &room, 0);
                cable.controls.insert(Param::Send, level);
                let target = Target::Connection(cable.id, Param::Send);
                song.edits.push(Command::Connect(cable));
                if voice.id == hang.id {
                    song.curve(
                        target,
                        &[
                            (0, -9.),
                            (4, -13.),
                            (12, -11.),
                            (15, -6.),
                            (20, -13.),
                            (28, -11.),
                            (31, -6.),
                        ],
                    );
                }
            }
        }
        song.curve(
            Target::Node(strings.id, Param::Volume),
            &[
                (0, -21.),
                (8, -21.),
                (12, -10.),
                (15, -11.),
                (16, -16.),
                (18, -18.),
                (20, -11.),
                (24, -12.),
                (27, -9.),
                (28, -15.),
                (31, -12.),
                (32, -28.),
            ],
        );
        song.finish()
    }
}

// 960 ticks per bar places a swung sixteenth 10 ticks late and a rolled attack 3 ticks apart.
const TICKS: i64 = 960;
const STEP: i64 = TICKS / 16;
const FULL: i64 = 16;
const BREAK: i64 = 12;
const RESOLVE: i64 = 8;

struct Bar<'a> {
    notes: &'a mut Vec<Note>,
    start: i64,
    stop: i64,
}

impl Bar<'_> {
    fn note(&mut self, step: i64, pitch: u8, velocity: u8, duration: i64) {
        self.strike(step * STEP, pitch, velocity, duration);
    }

    fn strike(&mut self, tick: i64, pitch: u8, velocity: u8, duration: i64) {
        if tick < self.stop {
            let gate = duration.min(self.stop - tick);
            self.notes.push(Note::new(
                pitch,
                Time::new(self.start + tick, TICKS),
                Time::new(gate, TICKS),
                velocity,
            ));
        }
    }

    fn roll(&mut self, step: i64, pitches: &[u8], velocity: u8, duration: i64) {
        for (index, &pitch) in pitches.iter().enumerate() {
            let spread = index as i64 * 3;
            self.strike(
                step * STEP + spread,
                pitch,
                velocity + index as u8 * 2,
                duration - spread,
            );
        }
    }
}

fn phrase(name: &str, last_stop: i64, mut write: impl FnMut(&mut Bar<'_>, usize)) -> Pattern {
    let mut pattern = Pattern::new(name, Time::bars(4));
    for index in 0..4 {
        let mut bar = Bar {
            notes: &mut pattern.notes,
            start: index as i64 * TICKS,
            stop: if index == 3 { last_stop * STEP } else { TICKS },
        };
        write(&mut bar, index);
    }
    pattern
}
