//! Saved selector positions are part of the project and automation format.
use crate::{Node, NodeKind, Param};

macro_rules! styles {
    ($($kind:ident => $name:literal),+ $(,)?) => {
        #[derive(Clone, Copy, Debug, Eq, PartialEq)]
        pub enum ArpeggioStyle { $($kind),+ }

        impl ArpeggioStyle {
            pub const ALL: &'static [Self] = &[$(Self::$kind),+];
            pub const NAMES: &'static [&'static str] = &[$($name),+];
        }
    };
}

styles! {
    Up => "Up",
    Down => "Down",
    UpDown => "UpDown",
    DownUp => "DownUp",
    UpAndDown => "Up & Down",
    DownAndUp => "Down & Up",
    Converge => "Converge",
    Diverge => "Diverge",
    ConAndDiverge => "Con & Diverge",
    PinkyUp => "Pinky Up",
    PinkyUpDown => "Pinky UpDown",
    ThumbUp => "Thumb Up",
    ThumbUpDown => "Thumb UpDown",
    PlayOrder => "Play Order",
    ChordTrigger => "Chord Trigger",
    Random => "Random",
    RandomOther => "Random Other",
    RandomOnce => "Random Once",
}

impl ArpeggioStyle {
    /// One cycle of pitch indices. Play Order expects arrival order. The
    /// scheduler supplies the randomized order for the three Random styles.
    pub fn order(self, count: usize) -> Vec<usize> {
        use ArpeggioStyle::*;
        if count < 2 {
            return (0..count).collect();
        }
        let reverse = || (0..count).rev().collect::<Vec<_>>();
        let mut order = match self {
            Down | DownUp | DownAndUp => reverse(),
            Converge | Diverge | ConAndDiverge => (0..count)
                .map(|step| {
                    if step % 2 == 0 {
                        step / 2
                    } else {
                        count - 1 - step / 2
                    }
                })
                .collect(),
            PinkyUp => (0..count - 1).flat_map(|i| [i, count - 1]).collect(),
            PinkyUpDown => (0..count - 1)
                .chain((1..count - 2).rev())
                .flat_map(|i| [i, count - 1])
                .collect(),
            ThumbUp => (1..count).flat_map(|i| [0, i]).collect(),
            ThumbUpDown => (1..count)
                .chain((2..count - 1).rev())
                .flat_map(|i| [0, i])
                .collect(),
            _ => (0..count).collect(),
        };
        match self {
            Diverge => order.reverse(),
            UpAndDown | DownAndUp => {
                let size = order.len();
                order.extend_from_within(..);
                order[size..].reverse();
            }
            UpDown | DownUp | ConAndDiverge => {
                let size = order.len();
                order.extend_from_within(1..size - 1);
                order[size..].reverse();
            }
            _ => {}
        }
        order
    }
}

pub(crate) const CONTROLS: &[Param] = &[
    Param::ArpStyle,
    Param::ArpRate,
    Param::ArpGate,
    Param::ArpHold,
    Param::ArpDistance,
    Param::ArpUnit,
    Param::ArpSteps,
    Param::ArpFollowScale,
    Param::ArpRoot,
    Param::ArpScale,
    Param::ArpOffset,
    Param::ArpGroove,
    Param::ArpGrooveAmount,
    Param::ArpRetrigger,
    Param::ArpInterval,
    Param::ArpRepeats,
    Param::ArpVelocity,
    Param::ArpTarget,
    Param::ArpDecay,
    Param::ArpVelocityReset,
    Param::Bypass,
];

impl Node {
    /// Direction belongs exclusively to the original single-pass processor.
    pub fn legacy_arpeggiator(&self) -> bool {
        self.kind == NodeKind::Arpeggiator
            && self.controls.len() == 2
            && self.controls.contains_key(&Param::Direction)
            && self.controls.contains_key(&Param::Bypass)
            && self.sync.is_empty()
    }
}
