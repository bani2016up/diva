use crate::{Library, LibraryError, song::Song};
use diva_domain::*;
use diva_storage::ProjectFiles;

// Sixteenth position followed by the piano roll rows below B4 or B2, from mockup/index.html.
const CHORDS: &[&[u8]] = &[
    &[0, 2, 4, 7],
    &[3, 4, 7, 11],
    &[6, 0, 4, 7],
    &[8, 2, 6, 9],
    &[11, 2, 6, 9],
    &[14, 0, 4, 7],
];
const BASS: &[&[u8]] = &[
    &[0, 9],
    &[2, 9],
    &[3, 2],
    &[5, 7],
    &[6, 7],
    &[8, 5],
    &[10, 5],
    &[11, 0],
    &[12, 7],
    &[14, 9],
    &[15, 7],
];
const DRUMS: &[&[u8]] = &[
    &[0, 10, 5],
    &[1, 1],
    &[2, 5],
    &[3, 1],
    &[4, 7, 10],
    &[5, 1],
    &[6, 5],
    &[7, 10],
    &[8, 10, 5],
    &[9, 1],
    &[10, 5],
    &[11, 1],
    &[12, 7, 10],
    &[13, 1],
    &[14, 5],
    &[15, 1, 7],
];

fn motif(name: &str, top: u8, steps: &[&[u8]]) -> Pattern {
    let mut pattern = Pattern::new(name, Time::ONE);
    for step in steps {
        let x = i64::from(step[0]);
        for &y in &step[1..] {
            let velocity = 72 + ((x * 19 + i64::from(y) * 13) % 47) as u8;
            pattern.notes.push(Note::new(
                top - y,
                Time::new(x, 16),
                Time::new(1, 16),
                velocity,
            ));
        }
    }
    pattern
}

fn bridge(chords: &Pattern) -> Pattern {
    let mut result = Pattern::new("Bridge", Time::bars(4));
    for bar in 0..4 {
        for note in &chords.notes {
            if bar == 3 && note.start >= Time::new(10, 16) {
                continue;
            }
            let pitch = 60 + (note.pitch - 48 - bar * 2) % 12;
            result.notes.push(Note::new(
                pitch,
                Time::bars(bar.into()) + note.start,
                note.duration,
                note.velocity,
            ));
        }
    }
    result
}

impl Library {
    pub fn night_drive(&self, files: &mut ProjectFiles) -> Result<Project, LibraryError> {
        let mut song = Song::new(self, files, "Night Drive");
        let master = song.master();
        song.set(&master, Param::Volume, -3.);
        song.edits.push(Command::SetLoop(LoopRange {
            enabled: false,
            start: Time::bars(8),
            end: Time::bars(12),
        }));
        let (chords, keys) =
            song.voice(("Chords", "Glass Keys"), "glass-keys", 194., [40., 640.])?;
        let (bassline, bass) =
            song.voice(("Bassline", "Sub Pulse"), "lately-bass", 534., [5., 200.])?;
        let (drums, kit) = song.voice(("Drums", "Studio Kit"), "studio-kit", 874., [0., 90.])?;

        let theme = motif("MIDI 1", 71, CHORDS);
        let contrast = bridge(&theme);
        song.arrange(
            &chords,
            theme,
            (0..7).chain(8..15).chain(16..23).chain([26]),
        );
        song.arrange(
            &bassline,
            motif("MIDI 2", 47, BASS),
            (4..15).chain(16..24).chain(25..32),
        );
        song.arrange(
            &drums,
            motif("MIDI 3", 71, DRUMS),
            (2..8).chain(9..24).chain(26..32),
        );
        song.arrange(&chords, contrast, [27]);
        song.curve(
            Target::Node(keys.id, Param::Volume),
            &[
                (0, -24.),
                (4, -16.),
                (8, -16.),
                (12, 0.),
                (16, 0.),
                (20, -9.),
                (24, -9.),
                (26, -18.),
                (29, -3.),
                (32, -18.),
            ],
        );
        shared_effects(&mut song, &keys, &bass, &master);
        let split = song.node(NodeKind::Splitter, "Splitter", 1022., 436.);
        let blend = song.node(NodeKind::Blender, "Blender", 1490., 436.);
        song.route(&bass, &split);
        for port in [Port::A, Port::B] {
            song.edits
                .push(Command::Connect(Connection::new(&split, port, &blend, 0)));
        }
        song.route(&blend, &master);
        let eq = song.node(NodeKind::Effect(Effect::Eq), "EQ 2", 1262., kit.y + 12.);
        song.set(&eq, Param::LowCut, 44.);
        song.set(&eq, Param::HighShelf, 5.);
        song.route(&kit, &eq);
        song.route(&eq, &master);
        song.finish()
    }
}

fn shared_effects(song: &mut Song<'_>, keys: &Node, bass: &Node, master: &Node) {
    let eq = song.node(NodeKind::Effect(Effect::Eq), "EQ", 1022., keys.y + 12.);
    let delay = song.node(NodeKind::Effect(Effect::Delay), "Delay", 1262., 24.);
    let reverb = song.node(NodeKind::Effect(Effect::Reverb), "Reverb", 1262., 216.);
    let comp = song.node(
        NodeKind::Effect(Effect::Compressor),
        "Compressor",
        1502.,
        121.,
    );
    song.route(keys, &eq);
    song.route(&eq, &delay);
    song.route(&eq, &reverb);
    song.route(&delay, &comp);
    song.route(&reverb, &comp);
    song.route(&comp, master);
    song.route(bass, &reverb);
    song.edits.push(Command::AddGroup(Group::new(
        "Air & Space",
        0,
        vec![eq.id, delay.id, reverb.id, comp.id],
    )));
}
