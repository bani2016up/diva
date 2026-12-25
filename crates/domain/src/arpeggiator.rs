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
