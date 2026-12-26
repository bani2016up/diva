use crate::{Connection, Error, Id, MidiGroup, NodeKind, Port, Project, Signal};

impl Project {
    pub(super) fn split_mode(&mut self, id: Id, enabled: bool) -> Result<(), Error> {
        if self.splitter_connected(id) {
            return Err(Error::Invalid(
                "Disconnect the Splitter before changing signal type",
            ));
        }
        let split = self.node_mut(id)?;
        if split.kind != NodeKind::Splitter {
            return Err(Error::Invalid("Choose a Splitter"));
        }
        split.midi_split.enabled = enabled;
        Ok(())
    }

    fn splitter_connected(&self, id: Id) -> bool {
        self.connections
            .iter()
            .any(|edge| edge.from == id || edge.to == id)
    }

    pub(super) fn connect(&mut self, cable: Connection) -> Result<(), Error> {
        // Only a completely disconnected Splitter can adapt. The graph
        // validator still checks the entire proposed revision atomically.
        if self
            .node(cable.to)
            .is_some_and(|n| n.kind == NodeKind::Splitter)
            && !self.splitter_connected(cable.to)
            && let Some(signal @ (Signal::Midi | Signal::Audio)) =
                self.node(cable.from).and_then(|n| n.output(cable.port))
        {
            self.node_mut(cable.to)?.midi_split.enabled = signal == Signal::Midi;
        }
        self.connections.push(cable);
        Ok(())
    }

    pub(super) fn midi_groups(&mut self, id: Id) -> Result<&mut Vec<MidiGroup>, Error> {
        let node = self.node_mut(id)?;
        if !node.midi_split.enabled || node.kind != NodeKind::Splitter {
            return Err(Error::Invalid("Choose a MIDI Splitter"));
        }
        Ok(&mut node.midi_split.groups)
    }

    fn group_index(groups: &[MidiGroup], group: Id) -> Result<usize, Error> {
        groups
            .iter()
            .position(|g| g.id == group)
            .ok_or(Error::Missing("MIDI group", group))
    }

    pub(super) fn edit_midi_group(&mut self, id: Id, group: MidiGroup) -> Result<(), Error> {
        let groups = self.midi_groups(id)?;
        let pos = Self::group_index(groups, group.id)?;
        groups[pos] = group;
        Ok(())
    }

    pub(super) fn move_midi_group(
        &mut self,
        id: Id,
        group: Id,
        position: usize,
    ) -> Result<(), Error> {
        let groups = self.midi_groups(id)?;
        let old = Self::group_index(groups, group)?;
        if position >= groups.len() {
            return Err(Error::Invalid("Choose a valid MIDI group position"));
        }
        let entry = groups.remove(old);
        groups.insert(position, entry);
        Ok(())
    }

    pub(super) fn remove_midi_group(&mut self, id: Id, group: Id) -> Result<(), Error> {
        let groups = self.midi_groups(id)?;
        let pos = Self::group_index(groups, group)?;
        groups.remove(pos);
        let routes: Vec<_> = self
            .connections
            .iter()
            .filter(|edge| edge.from == id && edge.port == Port::MidiGroup(group))
            .map(|edge| edge.id)
            .collect();
        for cable in routes {
            self.disconnect(cable)?;
        }
        Ok(())
    }
}
