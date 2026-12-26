use crate::{Effect, Error, Id, NodeKind, Project, Target};

impl Project {
    pub(super) fn copy_rhythm(&mut self, id: Id, effect: Effect) -> Result<(), Error> {
        let Some(partner) = effect.rhythm_partner() else {
            return Err(Error::Invalid("Choose Tremolo or Auto Pan"));
        };
        let node = self.node_mut(id)?;
        if node.kind != NodeKind::Splitter || node.midi_split.enabled {
            return Err(Error::Invalid("Copy rhythms on an audio Splitter"));
        }

        for (&source, &destination) in effect.params().iter().zip(partner.params()) {
            node.controls.insert(destination, node.controls[&source]);
            if let Some(division) = node.sync.get(&source).copied() {
                node.sync.insert(destination, division);
            } else {
                node.sync.remove(&destination);
            }
        }

        for (&source, &destination) in effect.params().iter().zip(partner.params()) {
            let from = Target::Node(id, source);
            let to = Target::Node(id, destination);
            let original = self.curve(from).cloned();
            self.curves.retain(|curve| curve.target != to);
            if let Some(mut copy) = original {
                copy.id = Id::new();
                copy.target = to;
                for point in &mut copy.points {
                    point.id = Id::new();
                }
                self.curves.push(copy);
            }
        }
        Ok(())
    }
}
