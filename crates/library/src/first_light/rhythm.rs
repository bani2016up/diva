use super::harmony::{CODA, LIFT, THEME};
use super::{BREAK, FULL, RESOLVE, STEP, phrase};
use crate::song::Song;
use diva_domain::Node;

pub(super) fn bass(song: &mut Song<'_>, row: &Node) {
    for (name, progression, starts, last_stop) in [
        ("Footsteps", THEME, &[4, 8, 20][..], FULL),
        ("Fifths", LIFT, &[12, 24][..], BREAK),
        ("Anchor", CODA, &[28][..], RESOLVE),
    ] {
        let pattern = phrase(name, last_stop, |bar, i| {
            let root = progression[i].root();
            if progression == CODA {
                bar.note(0, root, 84, 360);
                return;
            }
            let answer = match root {
                31 | 33 => root + 12,
                41 => root - 5,
                _ => root + 7,
            };
            bar.note(0, root, 103, 278);
            bar.note(if i == 1 { 5 } else { 6 }, answer, 81, 102);
            bar.note(8, root, 95, 199);
            if i == 0 || i == 2 {
                bar.strike(13 * STEP + 10, answer, 74, 85);
            } else if i == 1 {
                bar.note(15, progression[2].root(), 73, 47);
            }
        });
        song.arrange(row, pattern, starts.iter().copied());
    }
}

pub(super) fn kit(song: &mut Song<'_>, row: &Node) {
    for (name, starts, fill) in [
        ("Pocket", &[4, 8][..], false),
        ("Downbeat", &[20][..], false),
        ("Held breath", &[12][..], true),
        ("Tom fill", &[24][..], true),
    ] {
        let drums = phrase(name, if fill { BREAK } else { FULL }, |bar, i| {
            if i == 0 && starts[0] == 20 {
                bar.note(0, 56, 70, 289);
            }
            bar.note(0, 48, 113, 102);
            bar.note(4, 51, 97, 96);
            bar.note(8, 48, 103, 102);
            bar.note(12, 51, 104, 96);
            if i == 1 || i == 3 {
                bar.strike(7 * STEP + 10, 49, 85, 44);
            } else {
                bar.note(10, 49, 78, 79);
            }
            if i == 2 {
                bar.strike(11 * STEP + 10, 50, 45, 46);
            }
            for (index, step) in [0, 2, 4, 6, 8, 10, 12, 14].into_iter().enumerate() {
                let pitch = if i == 3 && step == 14 {
                    54
                } else {
                    52 + (index % 2) as u8
                };
                let velocity = [57, 74, 49, 65, 55, 72, 48, 68][index];
                bar.note(step, pitch, velocity, 65);
            }
            if fill && i == 3 {
                let strokes = if starts[0] == 24 {
                    [50, 62, 60, 57]
                } else {
                    [50, 51, 60, 59]
                };
                for (j, pitch) in strokes.into_iter().enumerate() {
                    bar.note(8 + j as i64, pitch, 77 + 5 * j as u8, 52);
                }
            }
        });
        song.arrange(row, drums, starts.iter().copied());
    }
}

pub(super) fn percussion(song: &mut Song<'_>, row: &Node) {
    for (name, starts, last_stop) in [
        ("Dust", &[8, 20][..], FULL),
        ("Hand percussion", &[12, 24][..], BREAK),
    ] {
        let texture = phrase(name, last_stop, |bar, i| {
            for (j, step) in [1, 3, 5, 7, 9, 11, 13, 15].into_iter().enumerate() {
                bar.strike(
                    step * STEP + 10,
                    if j % 3 == 0 { 54 } else { 56 },
                    [74, 66, 79, 71][j % 4],
                    44,
                );
            }
            if last_stop == BREAK && i % 2 == 0 {
                bar.note(4, 59, 80, 74);
                bar.note(12, 59, 85, 74);
            }
        });
        song.arrange(row, texture, starts.iter().copied());
    }
}
