use crate::{Workspace, ui::*};
use diva_domain::{AudioInput, Command, Connection, Id, NodeKind, Port, Signal};
use rune::{El, Tx, el};

pub fn source_title(project: &diva_domain::Project, id: Id, port: Port) -> String {
    let Some(node) = project.node(id) else {
        return String::new();
    };
    match port {
        Port::Out => node.name.clone(),
        Port::VstBus(_) => node.vst_bus(port).map_or_else(
            || format!("{} · Missing output", node.name),
            |bus| format!("{} · {}", node.name, bus.label()),
        ),
        Port::A => format!("{} A · Effect", node.name),
        Port::B => format!("{} B · Remainder", node.name),
        Port::MidiGroup(_) | Port::Remainder => {
            format!("{} · {}", node.name, midi_label(node, port))
        }
    }
}

pub(super) fn midi_label(node: &diva_domain::Node, port: Port) -> String {
    let Port::MidiGroup(id) = port else {
        return "Remainder".into();
    };
    node.midi_split
        .groups
        .iter()
        .find(|g| g.id == id)
        .map(|group| format!("{} · {}", group.name, crate::processors::group_notes(group)))
        .unwrap_or_else(|| "Missing MIDI group".into())
}

impl Workspace {
    pub fn route_title(&self, id: Id) -> String {
        let p = self.project();
        let Some(cable) = p.connection(id) else {
            return String::new();
        };
        let Some(dest) = p.node(cable.to) else {
            return String::new();
        };
        let from = source_title(p, cable.from, cable.port);
        let suffix = if let Some(target) = cable.target {
            format!(" · {}", self.modulation_target_title(target))
        } else if dest.kind == NodeKind::MidiCombiner {
            format!(" {}", 1 + cable.input)
        } else if (dest.kind == NodeKind::Effect(diva_domain::Effect::Vocoder)
            || dest.audio_input(cable.input) == Some(AudioInput::Sidechain))
            && let Some(label) = dest.audio_input_label(cable.input)
        {
            format!(" · {label}")
        } else {
            String::new()
        };
        format!("{from}  →  {}{suffix}", dest.name)
    }

    fn insert_arp(&mut self, id: Id) {
        let Some(edge) = self.project().connection(id) else {
            return;
        };
        let Some(source) = self.project().node(edge.from) else {
            return;
        };
        let Some(dest) = self.project().node(edge.to) else {
            return;
        };
        let arp =
            super::super::nodes::new_node(self.project(), NodeKind::Arpeggiator, "Arpeggiator");
        let from = Connection::new(source, edge.port, &arp, 0);
        let to = Connection::new(&arp, Port::Out, dest, edge.input);
        if self.apply(Command::Compound(vec![
            Command::Disconnect(id),
            Command::AddNode(arp),
            Command::Connect(from),
            Command::Connect(to),
        ])) {
            self.canvas.fit();
        }
    }

    pub(super) fn inspector(&self, graph: El) -> El {
        let routes = &self.canvas.routing;
        let [w, h] = self.canvas.size.get();
        if let Some((id, port)) = routes.pending {
            let source = source_title(self.project(), id, port);
            let prompt = if self.pending_modulator().is_some() {
                "Choose a parameter"
            } else {
                "Choose an input"
            };
            let panel = el()
                .absolute((w - 420.) / 2., 8.)
                .size(420., 38.)
                .fill(rgb(BAR))
                .radius(4.)
                .border(1., rgb(LINE))
                .child(
                    label(format!("{source}   →   {prompt}"))
                        .absolute(10., 11.)
                        .w(275.),
                )
                .child(
                    button("cancel-connection", "Cancel connection (Esc)")
                        .absolute(300., 5.)
                        .size(114., 28.)
                        .child(label("Cancel   Esc").color(rgb(ACCENT)))
                        .on_press(|s: &mut Workspace, tx: &mut Tx| {
                            tx.instant();
                            s.inspect(None);
                        }),
                );
            return graph.child(panel);
        }
        let Some(id) = routes.inspected else {
            return graph;
        };
        let Some(edge) = self.project().connection(id) else {
            return graph;
        };
        let Some(node) = self.project().node(edge.from) else {
            return graph;
        };
        let midi = node.output(edge.port) == Some(Signal::Midi);
        let modulated = edge.target.is_some();
        let (width, height, title_width, color) = if modulated {
            (580., 105., 410., rgb(MODULATION))
        } else if midi {
            (550., 100., 220., tint(self.project().connection_color(id)))
        } else {
            (840., 156., 220., tint(self.project().connection_color(id)))
        };
        let mut panel = el()
            .key("inspector")
            .role("group")
            .label("Connection inspector")
            .absolute((w - width) / 2., (h - height - 11.).max(0.))
            .size(width, height)
            .fill(rgb(BAR))
            .radius(4.)
            .border(1., rgb(0x505158))
            .shadow(6., 16., rune::Color::BLACK.alpha(0.55))
            .child(
                label(self.route_title(id))
                    .absolute(12., 13.)
                    .w(title_width)
                    .color(color),
            )
            .child(
                button("disconnect", "Disconnect")
                    .absolute(width - 146., 8.)
                    .size(100., 28.)
                    .child(label("Disconnect").color(rgb(ACCENT)))
                    .on_press(move |s: &mut Workspace, tx: &mut Tx| {
                        tx.instant();
                        s.apply(Command::Disconnect(id));
                    }),
            )
            .child(
                tool("close-inspector", "Close (Esc)", CLOSE, false)
                    .absolute(width - 38., 8.)
                    .on_press(|s: &mut Workspace, tx: &mut Tx| {
                        tx.instant();
                        s.inspect(None);
                    }),
            );
        if midi {
            panel = panel.child(
                button("insert-arp", "Insert Arpeggiator")
                    .absolute(240., 8.)
                    .size(148., 28.)
                    .fill(rgb(RAISED))
                    .child(label("Insert Arpeggiator"))
                    .on_press(move |s: &mut Workspace, tx: &mut Tx| {
                        tx.instant();
                        s.insert_arp(id);
                    }),
            );
        }
        let panel = if let Some(target) = edge.target {
            self.modulation_inspection(panel, id, target)
        } else if midi {
            self.midi_inspection(panel, edge)
        } else {
            self.audio_inspection(panel, edge)
        };
        graph.child(panel)
    }
}
