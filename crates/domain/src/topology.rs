use crate::{
    AudioInput, Connection, Error, Id, Node, NodeKind, Param, Port, Project, Signal, Target, Time,
};
use std::collections::{HashMap, HashSet, VecDeque};

impl Project {
    /// Validate every port, including disconnected branches. The renderer prunes after this step.
    pub fn topological_order(&self) -> Result<Vec<Id>, Error> {
        let nodes: HashMap<_, _> = self.nodes.iter().map(|n| (n.id, n)).collect();
        if nodes.len() != self.nodes.len() {
            return Err(Error::Invalid("The graph has a duplicate node identity"));
        }
        let mut incoming = HashMap::<Id, usize>::new();
        let mut outgoing = HashMap::<Id, Vec<Id>>::new();
        let mut pairs = HashSet::new();
        let mut occupied = HashSet::new();
        let mut destinations = HashMap::<Id, HashSet<Target>>::new();
        for cable in &self.connections {
            let from = nodes
                .get(&cable.from)
                .ok_or(Error::Missing("source node", cable.from))?;
            let to = nodes
                .get(&cable.to)
                .ok_or(Error::Missing("destination node", cable.to))?;
            let invalid = |reason| port_error(from, to, cable, reason);
            if from.id == to.id {
                return Err(invalid("Choose a different node to avoid a self-link."));
            }
            let Some(output) = from.output(cable.port) else {
                return Err(invalid("Start at a MIDI, audio or Modulation output."));
            };
            let audio_input = match output {
                Signal::Audio => to.audio_input(cable.input),
                _ => None,
            };
            if output == Signal::Modulation {
                let targets = destinations
                    .entry(to.id)
                    .or_insert_with(|| self.modulation_targets(to.id).collect());
                if cable.input != 0 || !cable.target.is_some_and(|t| targets.contains(&t)) {
                    return Err(invalid(
                        "Choose a continuous Modulation input on this destination.",
                    ));
                }
            } else {
                if cable.target.is_some() {
                    return Err(invalid("Only a Modulation output can feed a parameter."));
                }
                if to.input() != Some(output) {
                    return Err(invalid(match output {
                        Signal::Midi => "Connect MIDI to an Instrument before routing audio.",
                        Signal::Audio => "Connect audio to an effect, Blender, Splitter or Master.",
                        Signal::Modulation => unreachable!(),
                    }));
                }
                let valid_input = match output {
                    Signal::Audio => audio_input.is_some(),
                    Signal::Midi => cable.input <= u8::from(to.kind == NodeKind::MidiCombiner),
                    Signal::Modulation => unreachable!(),
                };
                if !valid_input {
                    return Err(invalid("Choose an existing input on the destination."));
                }
            }
            if !pairs.insert((from.id, cable.port, to.id, audio_input, cable.target)) {
                return Err(invalid(
                    "This route already exists. Use a different output or destination.",
                ));
            }
            if cable.target.is_none() && !occupied.insert((to.id, cable.input)) {
                match to.kind {
                    NodeKind::Instrument | NodeKind::Arpeggiator => {
                        return Err(invalid("Insert a MIDI Combiner to merge multiple inputs."));
                    }
                    NodeKind::MidiCombiner => {
                        return Err(invalid("Use a free input or chain another MIDI Combiner."));
                    }
                    NodeKind::Splitter if to.midi_split.enabled => {
                        return Err(invalid("Insert a MIDI Combiner before the Splitter."));
                    }
                    NodeKind::Splitter => {
                        return Err(invalid("Insert a Blender before the Splitter."));
                    }
                    _ => {}
                }
            }
            *incoming.entry(to.id).or_default() += 1;
            outgoing.entry(from.id).or_default().push(to.id);
        }

        let mut ready: VecDeque<_> = self
            .nodes
            .iter()
            .map(|n| n.id)
            .filter(|id| !incoming.contains_key(id))
            .collect();
        let mut order = Vec::with_capacity(nodes.len());
        while let Some(node) = ready.pop_front() {
            order.push(node);
            for next in outgoing.get(&node).into_iter().flatten() {
                let count = incoming
                    .get_mut(next)
                    .expect("recorded incoming connection");
                *count -= 1;
                if *count == 0 {
                    ready.push_back(*next);
                }
            }
        }
        if order.len() != self.nodes.len() {
            // A blocked Master may be downstream of a cycle. Walk backwards to a repeated node.
            let blocked = |id| incoming.get(&id).is_some_and(|&n| n > 0);
            let previous: HashMap<_, _> = self
                .connections
                .iter()
                .filter(|edge| blocked(edge.from))
                .map(|edge| (edge.to, edge))
                .collect();
            let mut cursor = self
                .nodes
                .iter()
                .find(|n| blocked(n.id))
                .expect("blocked graph")
                .id;
            let mut visited = HashSet::new();
            while visited.insert(cursor) {
                cursor = previous[&cursor].from;
            }
            let edge = previous[&cursor];
            return Err(port_error(
                nodes[&edge.from],
                nodes[&edge.to],
                edge,
                "This introduces a cycle. Choose a destination that does not feed this output.",
            ));
        }
        Ok(order)
    }

    pub fn audible(&self, id: Id, time: Time) -> bool {
        let Some(node) = self.node(id) else {
            return false;
        };
        if !node.kind.is_audio_source() && node.kind != NodeKind::Oscillator {
            return true;
        }
        let on = |owner, key| self.value(Target::Node(owner, key), time) == Some(1.);
        !node.disabled
            && !on(id, Param::Mute)
            && (on(id, Param::Solo)
                || !self.nodes.iter().any(|other| {
                    (other.kind == node.kind
                        || (node.kind.is_audio_source() && other.kind.is_audio_source()))
                        && !other.disabled
                        && on(other.id, Param::Solo)
                }))
    }

    /// Reachable audio sources once each, in project order regardless of connection order.
    pub fn branch_instruments(&self, id: Id) -> Vec<&Node> {
        self.node(id)
            .map(|node| self.branch(node).collect())
            .unwrap_or_default()
    }

    /// Sharing depends on the audio source identity, even when two colors match.
    pub fn branch_color(&self, id: Id) -> Option<u8> {
        let node = self.node(id)?;
        if node.kind == NodeKind::Master {
            return None;
        }
        Self::single_color(self.branch(node))
    }

    /// The frame follows all downstream Instruments. A MIDI plot or output socket
    /// only follows cables attached to that particular output, including Remainder.
    pub fn midi_output_color(&self, source: Id) -> Option<u8> {
        if let Some(node) = self.node(source)
            && !node.midi_split.enabled
        {
            return self.branch_color(source);
        }
        let targets = self
            .connections
            .iter()
            .filter(|edge| edge.midi_source() == source)
            .map(|edge| edge.to)
            .collect();
        Self::single_color(self.trace_branch(targets, true))
    }

    fn single_color<'a>(mut instruments: impl Iterator<Item = &'a Node>) -> Option<u8> {
        let first = instruments.next()?;
        instruments.next().is_none().then_some(first.color)
    }

    /// Follow MIDI downstream and audio upstream, stopping at each audio source.
    fn branch(&self, node: &Node) -> impl Iterator<Item = &Node> {
        self.trace_branch(vec![node.id], node.emits_midi())
    }

    fn trace_branch(&self, mut pending: Vec<Id>, midi: bool) -> impl Iterator<Item = &Node> {
        let mut visited = HashSet::new();
        while let Some(next) = pending.pop() {
            if !visited.insert(next) {
                continue;
            }
            if self.node(next).is_none_or(|n| n.kind.is_audio_source()) {
                continue;
            }
            pending.extend(self.connections.iter().filter_map(|edge| {
                if edge.target.is_some() {
                    return None;
                }
                if midi {
                    (edge.from == next).then_some(edge.to)
                } else {
                    (edge.to == next && edge.input == AudioInput::Program.index())
                        .then_some(edge.from)
                }
            }));
        }
        self.nodes
            .iter()
            .filter(move |n| n.kind.is_audio_source() && visited.contains(&n.id))
    }

    pub fn connection_color(&self, id: Id) -> Option<u8> {
        let cable = self.connection(id)?;
        match self.node(cable.from)?.output(cable.port)? {
            Signal::Midi => self.branch_color(cable.to),
            Signal::Audio => self.branch_color(cable.from),
            Signal::Modulation => None,
        }
    }
}

fn port_error(from: &Node, to: &Node, cable: &Connection, reason: &'static str) -> Error {
    let output = match cable.port {
        Port::MidiGroup(id) => from
            .midi_split
            .groups
            .iter()
            .find(|g| g.id == id)
            .map_or_else(|| "Missing MIDI group".to_owned(), |g| g.name.clone()),
        Port::VstBus(_) => from
            .vst_bus(cable.port)
            .map_or_else(|| "Missing output".to_owned(), crate::VstBus::label),
        port => format!("{port:?}"),
    };
    let input = cable.target.map_or_else(
        || format!("input {}", u16::from(cable.input) + 1),
        |t| t.param().spec().name.to_owned(),
    );
    Error::Routing(format!(
        "{} {output} → {} {input}. {reason}",
        from.name, to.name
    ))
}
