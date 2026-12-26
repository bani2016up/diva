//! A control connection ends on a stable parameter identity. An audio Send
//! is evaluated where the receiving node consumes that connection.
use crate::{Id, Node, NodeKind, Param, Project, Target};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ModulationRange {
    #[default]
    Unipolar,
    Bipolar,
}

impl ModulationRange {
    pub const fn from_bipolar(bipolar: bool) -> Self {
        if bipolar {
            Self::Bipolar
        } else {
            Self::Unipolar
        }
    }

    pub const fn min(self) -> f64 {
        match self {
            Self::Unipolar => 0.,
            Self::Bipolar => -1.,
        }
    }
}

impl Node {
    /// Event-time MIDI and Instrument envelope settings cannot consume a
    /// per-sample stream. Synced durations remain continuous in processor units.
    fn accepts_modulation(&self, key: Param) -> bool {
        !key.stepped()
            && !self.emits_midi()
            && (self.kind != NodeKind::Instrument || matches!(key, Param::Pan | Param::Volume))
    }

    pub fn modulation_range(&self) -> Option<ModulationRange> {
        #[cfg(feature = "registry-fixtures")]
        if let NodeKind::ModulationFixture { bipolar, .. } = self.kind {
            return Some(ModulationRange::from_bipolar(bipolar));
        }
        if self.kind == NodeKind::EnvelopeFollower {
            return Some(ModulationRange::from_bipolar(
                self.controls.get(&Param::FollowerPolarity) == Some(&1.),
            ));
        }
        if self.kind == NodeKind::Lfo {
            return Some(ModulationRange::lfo_polarity(
                self.controls[&Param::LfoPolarity],
            ));
        }
        None
    }
}

impl Project {
    /// Both graph validation and the canvas use this list. Each Send belongs
    /// to its cable, even if several cables arrive from the same source.
    pub fn modulation_targets(&self, id: Id) -> impl Iterator<Item = Target> + '_ {
        let local = self.node(id).into_iter().flat_map(|node| {
            node.targets().filter(move |target| {
                !matches!(target, Target::Layer(..) | Target::Vst3(..))
                    && node.accepts_modulation(target.param())
            })
        });
        let sends = self.connections.iter().filter_map(move |c| {
            (c.to == id && c.target.is_none() && c.controls.contains_key(&Param::Send))
                .then_some(Target::Connection(c.id, Param::Send))
        });
        local.chain(sends)
    }
}
