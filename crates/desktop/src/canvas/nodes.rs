//! Node creation and menus use project identities and world positions.

use super::{Geometry, Layout, Rect, insert::Insertion};
use crate::{Workspace, menu::Menu, ui::*};
use diva_domain::{Command, Effect, Id, Node, NodeKind, Pattern, Placement, Project, Time};
use rune::{El, TextStyle, Tx, el};

const TYPES: [(&str, &str, NodeKind); 11] = [
    ("osc", "Oscillator", NodeKind::Oscillator),
    ("combiner", "MIDI Combiner", NodeKind::MidiCombiner),
    ("arp", "Arpeggiator", NodeKind::Arpeggiator),
    ("inst", "Instrument", NodeKind::Instrument),
    ("eq", "EQ", NodeKind::Effect(Effect::Eq)),
    ("reverb", "Reverb", NodeKind::Effect(Effect::Reverb)),
    ("delay", "Delay", NodeKind::Effect(Effect::Delay)),
    (
        "compressor",
        "Compressor",
        NodeKind::Effect(Effect::Compressor),
    ),
    (
        "saturator",
        "Saturator",
        NodeKind::Effect(Effect::Saturator),
    ),
    ("splitter", "Splitter", NodeKind::Splitter),
    ("blender", "Blender", NodeKind::Blender),
];

fn named_node(project: &Project, kind: NodeKind, base: &str) -> Node {
    let mut name = base.to_owned();
    for serial in 2.. {
        if project.nodes.iter().all(|n| n.name != name) {
            break;
        }
        name = format!("{base} {serial}");
    }
    Node::new(kind, name, 0., 0.)
}

pub(super) fn new_node(project: &Project, kind: NodeKind, base: &str) -> Node {
    let count = project.nodes.iter().filter(|n| n.kind == kind).count();
    let mut node = named_node(project, kind, base);
    let geometry = Geometry::new(project);
    let mut rect = Rect::node(&node, 0);
    rect.x = match kind {
        NodeKind::Oscillator => -596. * (count / 3) as f32,
        NodeKind::MidiCombiner | NodeKind::Arpeggiator => 596.,
        NodeKind::Instrument => 894.,
        _ => 1280.,
    };
    rect.y = 194. + (count % 3) as f32 * 340. - rect.h / 2.;
    rect.x = super::geometry::nearest(rect.x);
    rect.y = super::geometry::nearest(rect.y);
    let obstacles = geometry.nodes.values().chain(geometry.groups.values());
    for _ in 0..=geometry.nodes.len() + geometry.groups.len() {
        let below = obstacles
            .clone()
            .filter(|r| {
                rect.x < r.x + r.w + 50.
                    && rect.x + rect.w + 50. > r.x
                    && rect.y < r.y + r.h + 30.
                    && rect.y + rect.h + 30. > r.y
            })
            .map(|r| r.y + r.h + 30.)
            .reduce(f32::max);
        let Some(y) = below else {
            break;
        };
        rect.y = super::geometry::ceil(y);
    }
    node.x = f64::from(rect.x);
    node.y = f64::from(rect.y);
    node
}

impl Workspace {
    fn add_node(&mut self, kind: NodeKind, title: &str, at: Option<Insertion>, tx: &mut Tx) {
        let node = match at {
            Some(target) => target.place(
                named_node(self.project(), kind, title),
                self.project(),
                &self.canvas,
            ),
            None => new_node(self.project(), kind, title),
        };
        let id = node.id;
        let edit = if kind == NodeKind::Oscillator {
            let pattern = Pattern::new(self.project().next_pattern_name(), Time::ONE);
            let placement = Placement::new(node.id, &pattern, Time::ZERO);
            Command::Compound(vec![
                Command::AddNode(node),
                Command::AddPattern(pattern),
                Command::AddPlacement(placement),
            ])
        } else {
            Command::AddNode(node)
        };
        if self.apply(edit) {
            if at.is_some() {
                tx.focus(format!("node-{id}"), false);
                self.canvas.manual = Some(self.canvas.camera());
            } else {
                self.canvas.fit();
            }
            self.canvas.pan_tool = false;
            self.selected.clear();
            self.canvas.members.clear();
            if kind == NodeKind::Oscillator && at.is_none() {
                self.dock.folded = false;
            }
        }
    }

    pub(super) fn add_menu(&mut self, point: Option<[f32; 2]>, tx: &mut Tx) {
        let mut menu = Menu::new("Add node");
        let target = point.map(|point| Insertion::new(point, &self.canvas));
        for (key, title, kind) in TYPES {
            menu = menu.item(format!("add-{key}"), title, false, move |s, tx| {
                s.add_node(kind, title, target, tx);
            });
        }
        if let Some(point) = point {
            menu = menu.on_canvas(point);
        }
        menu.show(self, tx);
    }

    pub(super) fn node_menu(&mut self, id: Id, tx: &mut Tx) {
        let Some(node) = self.project().node(id) else {
            return;
        };
        let name = node.name.clone();
        let mut menu = Menu::new(&name)
            .item("focus-node", "Fit node", false, move |s, _| {
                s.focus_node(id)
            })
            .item("rename-node", "Rename node…", false, move |s, tx| {
                s.ask("Rename node", &name, tx, move |s, value, _| {
                    s.apply(Command::RenameNode(id, value));
                });
            });
        if node.kind != NodeKind::Master {
            menu = menu.item("delete-node", "Delete node", false, move |s, _| {
                s.apply(Command::DeleteNode(id));
            });
        }
        menu.show(self, tx);
    }

    pub fn node_controls(&self, mut bar: El) -> El {
        bar = bar.child(
            button("add", "Add node (Shift+A)")
                .absolute(156., 6.)
                .size(112., 28.)
                .fill(rgb(RAISED))
                .child(icon(PLUS, 16., rgb(TEXT)).absolute(7., 6.))
                .child(label("Add node").absolute(30., 6.))
                .child(icon(DOWN, 12., rgb(MUTED)).absolute(94., 8.))
                .on_press(|s: &mut Workspace, tx: &mut Tx| s.add_menu(None, tx)),
        );
        if self.canvas.members.len() >= 2 {
            return bar.child(self.group_control());
        }
        if self
            .project()
            .nodes
            .iter()
            .any(|n| n.kind == NodeKind::Oscillator)
            && !self
                .project()
                .nodes
                .iter()
                .any(|n| n.kind == NodeKind::Instrument)
            && self.canvas.previous.is_none()
        {
            bar = bar.child(
                button("next-instrument", "Add Instrument")
                    .absolute(388., 6.)
                    .size(120., 28.)
                    .child(label("Add Instrument").color(rgb(ACCENT)))
                    .on_press(|s: &mut Workspace, tx: &mut Tx| {
                        tx.instant();
                        s.add_node(NodeKind::Instrument, "Instrument", None, tx);
                    }),
            );
        }
        bar
    }

    pub(super) fn blank_hint(&self, stage: El, layout: Layout) -> El {
        if self.project().nodes.len() != 1 || self.canvas.manual.is_some() || self.canvas.pan_tool {
            return stage;
        }
        let x = layout.width * 0.34;
        let y = layout.canvas_height() / 2.;
        stage.child(
            el().absolute(x - 200., y - 46.)
                .size(400., 92.)
                .child(
                    label("Start with a pattern")
                        .absolute(0., 0.)
                        .font(TextStyle::new(17., 600.)),
                )
                .child(
                    label("Connect an Oscillator to an Instrument, then send its audio to Master.")
                        .absolute(0., 30.)
                        .color(rgb(MUTED)),
                )
                .child(
                    primary_button("first", "Add Oscillator")
                        .absolute(0., 62.)
                        .size(130., 30.)
                        .child(label("Add Oscillator").color(rgb(WELL)))
                        .on_press(|s: &mut Workspace, tx: &mut Tx| {
                            tx.instant();
                            s.add_node(NodeKind::Oscillator, "Oscillator", None, tx);
                        }),
                ),
        )
    }
}
