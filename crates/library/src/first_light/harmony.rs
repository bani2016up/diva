use super::{BREAK, FULL, RESOLVE, STEP, phrase};
use crate::song::Song;
use diva_domain::Node;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Chord {
    Dm9,
    BbMaj7,
    FMaj7A,
    CAdd9,
    Gm9,
    Dm7F,
    A7Sus,
    C6,
}

use Chord::*;

pub(super) const THEME: [Chord; 4] = [Dm9, BbMaj7, FMaj7A, CAdd9];
pub(super) const LIFT: [Chord; 4] = [Gm9, Dm7F, BbMaj7, A7Sus];
const BRIDGE: [Chord; 4] = [BbMaj7, C6, Dm9, FMaj7A];
pub(super) const CODA: [Chord; 4] = [BbMaj7, CAdd9, Dm9, Dm9];

impl Chord {
    pub(super) fn root(self) -> u8 {
        match self {
            Dm9 => 38,
            BbMaj7 => 34,
            FMaj7A | A7Sus => 33,
            CAdd9 | C6 => 36,
            Gm9 => 31,
            Dm7F => 41,
        }
    }

    fn upper(self) -> [u8; 4] {
        match self {
            Dm9 | FMaj7A => [53, 57, 60, 64],
            BbMaj7 => [53, 57, 62, 65],
            CAdd9 => [52, 55, 60, 62],
            Gm9 => [53, 58, 62, 69],
            Dm7F => [50, 57, 60, 65],
            A7Sus => [52, 55, 57, 62],
            C6 => [52, 55, 57, 60],
        }
    }
}

pub(super) fn piano(song: &mut Song<'_>, row: &Node) {
    let opening = phrase("Window", FULL, |bar, i| {
        let [a, b, c, d] = THEME[i].upper();
        bar.note(0, THEME[i].root() + 12, 84, 392);
        bar.strike(5, a, 76, 195);
        bar.note(2, b, 72, 196);
        bar.strike(4 * STEP + 4, c, 79, 165);
        bar.note(6, d, 88, 220);
        bar.roll(8, &[a, b], 71, 240);
        bar.strike(11 * STEP + 10, c, 74, 164);
        if i != 3 {
            bar.note(14, d, 69, 84);
        }
    });
    song.arrange(row, opening, [0, 4]);

    for (name, start, answer) in [("Reflection", 8, false), ("High answer", 20, true)] {
        let pattern = phrase(name, FULL, |bar, i| {
            let [a, b, c, d] = THEME[i].upper();
            bar.roll(0, &[a, b, c], 75, 350);
            bar.note(3, d, 84, 184);
            bar.strike(7 * STEP + 10, b, 68, 124);
            bar.note(9, c, 74, 201);
            if answer {
                bar.note(11, [76, 77, 76, 74][i], 84, 112);
                bar.note(14, [72, 74, 69, 67][i], 73, 90);
            } else {
                bar.note(12, d, 78, 160);
            }
        });
        song.arrange(row, pattern, [start]);
    }

    for (name, start, accent) in [("Open voicings", 12, 0), ("Turnaround", 24, 6)] {
        let held = phrase(name, BREAK, |bar, i| {
            let upper = LIFT[i].upper();
            bar.roll(0, &upper, 79 + accent, 415);
            if i == 3 {
                bar.roll(8, &[52, 55, 57, 61], 82 + accent, 205);
            } else {
                bar.roll(8, &upper[1..], 71 + accent, 255);
                if accent > 0 {
                    bar.note(14, upper[2] + 12, 75, 105);
                }
            }
        });
        song.arrange(row, held, [start]);
    }
    let bridge = phrase("Through the glass", FULL, |bar, i| {
        let upper = BRIDGE[i].upper();
        bar.note(0, BRIDGE[i].root() + 12, 76, 410);
        bar.note(5, upper[2] + 12, 69, 280);
        if i != 3 {
            bar.note(12, upper[3] + 12, 62, 185);
        }
    });
    song.arrange(row, bridge, [16]);
    let ending = phrase("Landing", RESOLVE, |bar, i| {
        let upper = CODA[i].upper();
        bar.note(0, CODA[i].root(), 75, 435);
        if i == 3 {
            bar.roll(0, &[50, 53, 57, 62, 64], 67, 385);
        } else {
            bar.roll(0, &upper, 72, 416);
            bar.note(10, upper[2] + 12, 64, 200);
        }
    });
    song.arrange(row, ending, [28]);
}

pub(super) fn guitar(song: &mut Song<'_>, row: &Node) {
    let answer = phrase("Nylon answers", FULL, |bar, i| {
        let [_, b, c, d] = THEME[i].upper();
        bar.strike(3 * STEP + 10, d + 12, 74, 126);
        bar.note(7, c + 12, 71, 122);
        bar.note(10, b + 12, 77, 130);
        if i != 3 {
            bar.strike(13 * STEP + 10, c + 12, 69, 82);
        }
    });
    song.arrange(row, answer, [0, 4, 8, 20]);
    let lift = phrase("Copper", BREAK, |bar, i| {
        let [_, b, c, d] = LIFT[i].upper();
        bar.roll(2, &[b, c], 78, 172);
        bar.note(6, d, 80, 144);
        if i == 3 {
            bar.note(10, 61, 83, 99);
        } else {
            bar.roll(11, &[b + 12, c + 12], 73, 152);
        }
    });
    song.arrange(row, lift, [12, 24]);
    let bridge = phrase("Nylon solo", FULL, |bar, i| {
        let [a, b, c, d] = BRIDGE[i].upper();
        for (step, pitch, velocity) in [
            (0, a, 91),
            (2, c, 82),
            (5, d, 87),
            (6, b + 12, 83),
            (8, c + 12, 92),
            (11, d + 12, 78),
        ] {
            bar.note(step, pitch, velocity, 102);
        }
        if i != 3 {
            bar.note(14, b + 12, 77, 89);
        }
    });
    song.arrange(row, bridge, [16]);
    let coda = phrase("Last word", RESOLVE, |bar, i| {
        let upper = CODA[i].upper();
        bar.note(3, upper[1] + 12, 66, 125);
        if i != 3 {
            bar.note(7, upper[2] + 12, 68, 151);
        }
    });
    song.arrange(row, coda, [28]);
}

pub(super) fn strings(song: &mut Song<'_>, row: &Node) {
    for (name, progression, starts, last_stop) in [
        ("Rising line", THEME, &[8, 20][..], FULL),
        ("Suspension", LIFT, &[12, 24][..], BREAK),
        ("Horizon", BRIDGE, &[16][..], FULL),
        ("Evening air", CODA, &[28][..], RESOLVE),
    ] {
        let pad = phrase(name, last_stop, |bar, i| {
            let harmony = progression[i];
            let [a, b, c, d] = harmony.upper();
            if harmony == A7Sus {
                bar.roll(0, &[a, b, c, d], 74, 420);
                bar.roll(8, &[a, b, c, 61], 73, 200);
            } else {
                bar.roll(0, &[a, b, d], 71, 846);
                if progression == THEME {
                    bar.note(8, [69, 70, 72, 74][i], 75, 402);
                }
            }
        });
        song.arrange(row, pad, starts.iter().copied());
    }
}
