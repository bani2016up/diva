use super::{BREAK, FULL, RESOLVE, phrase};
use crate::song::Song;
use diva_domain::Node;

type Line = &'static [(i64, u8)];

const HOOK: [Line; 4] = [
    &[(0, 69), (3, 65), (6, 64), (10, 62), (14, 65)],
    &[(2, 69), (6, 70), (9, 69), (12, 65)],
    &[(0, 64), (4, 65), (7, 69), (11, 72), (14, 69)],
    &[(0, 67), (5, 64), (8, 62), (12, 57)],
];

const ECHO: [Line; 4] = [
    HOOK[0],
    &[(2, 69), (6, 70), (9, 72), (13, 74)],
    &[(0, 72), (4, 69), (7, 65), (10, 64), (14, 65)],
    &[(0, 67), (3, 64), (6, 62), (10, 67), (13, 69)],
];

const ASCENT: [Line; 4] = [
    &[(0, 70), (4, 69), (7, 67), (10, 69)],
    &[(1, 72), (5, 69), (9, 65), (12, 69)],
    &[(0, 70), (3, 72), (6, 74), (11, 72), (14, 69)],
    &[(0, 67), (4, 62), (8, 64)],
];

const RESPONSE: [Line; 4] = [
    &[(0, 67), (3, 70), (6, 74), (9, 72), (12, 69)],
    &[(2, 65), (5, 69), (8, 72), (13, 74)],
    &[(0, 70), (4, 69), (8, 65), (11, 62), (14, 65)],
    &[(0, 64), (5, 67), (8, 69)],
];

const RELEASE: [Line; 4] = [
    &[(0, 69), (4, 65), (7, 62), (12, 65)],
    &[(0, 67), (6, 64), (10, 62)],
    &[(0, 57), (6, 64), (9, 65), (12, 69)],
    &[(0, 62)],
];

pub(super) fn hang(song: &mut Song<'_>, row: &Node) {
    let pickup = phrase("Pickup", FULL, |bar, i| {
        if i == 3 {
            bar.note(12, 64, 76, 90);
            bar.note(14, 65, 84, 86);
        }
    });
    song.arrange(row, pickup, [0, 16]);
    for (name, lines, starts, last_stop) in [
        ("First Light", HOOK, &[4, 20][..], FULL),
        ("Echo", ECHO, &[8][..], FULL),
        ("Ascent", ASCENT, &[12][..], BREAK),
        ("Response", RESPONSE, &[24][..], BREAK),
        ("A distant D", RELEASE, &[28][..], RESOLVE),
    ] {
        let melody = phrase(name, last_stop, |bar, i| {
            for (index, &(step, pitch)) in lines[i].iter().enumerate() {
                let velocity = [100, 81, 91, 85, 77][index];
                let gate = if index + 1 == lines[i].len() {
                    192
                } else {
                    115
                };
                bar.note(step, pitch, velocity, gate);
            }
        });
        song.arrange(row, melody, starts.iter().copied());
    }
}
