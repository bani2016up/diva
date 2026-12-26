//! MIDI Splitter partitions. Output IDs survive edits to a group's label or position.

use crate::{Connection, Error, Id, NodeKind, Port};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct PitchRange {
    pub first: u8,
    pub last: u8,
}

impl PitchRange {
    pub const fn new(first: u8, last: u8) -> Self {
        Self { first, last }
    }

    pub const fn one(pitch: u8) -> Self {
        Self::new(pitch, pitch)
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct MidiGroup {
    pub id: Id,
    pub name: String,
    pub ranges: Vec<PitchRange>,
}

impl MidiGroup {
    pub fn new(name: impl Into<String>, ranges: Vec<PitchRange>) -> Self {
        Self {
            id: Id::new(),
            name: name.into(),
            ranges,
        }
    }

    /// The renderer compiles these sets on its preparation thread.
    pub fn mask(&self) -> u128 {
        self.ranges.iter().fold(0, |mask, range| {
            if range.first > range.last || range.last > 127 {
                return mask;
            }
            mask | ((u128::MAX << range.first) & (u128::MAX >> (127 - range.last)))
        })
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MidiSplit {
    pub enabled: bool,
    pub groups: Vec<MidiGroup>,
}

impl MidiSplit {
    pub(crate) fn is_default(&self) -> bool {
        !self.enabled && self.groups.is_empty()
    }

    pub fn route(&self, pitch: u8) -> Port {
        self.groups
            .iter()
            .find(|group| {
                group
                    .ranges
                    .iter()
                    .any(|r| (r.first..=r.last).contains(&pitch))
            })
            .map_or(Port::Remainder, |group| Port::MidiGroup(group.id))
    }

    pub(crate) fn validate(&self, kind: NodeKind) -> Result<(), Error> {
        if self.is_default() {
            return Ok(());
        }
        if kind != NodeKind::Splitter {
            return Err(Error::Invalid("Only Splitter supports MIDI groups"));
        }
        let mut assigned = [None; 128];
        for group in &self.groups {
            if group.name.trim().is_empty() || group.ranges.is_empty() {
                return Err(Error::Invalid(
                    "Enter a group name and at least one note or range",
                ));
            }
            for range in &group.ranges {
                if range.first > range.last || range.last > 127 {
                    return Err(Error::Invalid("Use ascending MIDI notes from 0 to 127"));
                }
                for pitch in range.first..=range.last {
                    let owner = &mut assigned[usize::from(pitch)];
                    if let Some((id, name)) = *owner
                        && id != group.id
                    {
                        return Err(Error::Routing(format!(
                            "MIDI note {pitch} belongs to both {name} and {}. Use disjoint groups.",
                            group.name
                        )));
                    }
                    *owner = Some((group.id, group.name.as_str()));
                }
            }
        }
        Ok(())
    }
}

impl Connection {
    /// The single output and Remainder use the node identity. Named MIDI
    /// outputs use project-wide group identities, independent of display order.
    pub fn midi_source(&self) -> Id {
        match self.port {
            Port::MidiGroup(id) => id,
            _ => self.from,
        }
    }
}
