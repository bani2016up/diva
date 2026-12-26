//! Node creation and menus use project identities and world positions.

use super::{Geometry, Layout, Rect, insert::Insertion};
use crate::{Workspace, menu::Menu, ui::*};
use diva_domain::{Command, Id, Node, NodeKind, Pattern, Placement, Project, SynthPreset, Time};
use rune::{El, Key, KeyEvent, TextStyle, Tx, el};

fn unique_name(project: &Project, base: &str) -> String {
    let mut name = base.to_owned();
    for serial in 2.. {
        if project.nodes.iter().all(|n| n.name != name) {
            break;
        }
        name = format!("{base} {serial}");
    }
    name
}

pub(super) fn new_node(project: &Project, kind: NodeKind, base: &str) -> Node {
    let count = project.nodes.iter().filter(|n| n.kind == kind).count();
    let mut node = Node::new(kind, unique_name(project, base), 0., 0.);
    let geometry = Geometry::new(project);
    let mut rect = Rect::node(&node, 0);
    rect.x = match kind {
        NodeKind::Oscillator => -596. * (count / 3) as f32,
        NodeKind::MidiCombiner | NodeKind::Arpeggiator => 596.,
        NodeKind::Instrument | NodeKind::AudioPlayer => 894.,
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
    pub(crate) fn sampler_at(&self, at: Insertion) -> Node {
        at.place(
            Node::sampler(unique_name(self.project(), "Sampler"), 0., 0.),
            self.project(),
            &self.canvas,
        )
    }

    pub(crate) fn synth_at(&self, preset: SynthPreset, at: Insertion) -> Node {
        at.place(
            Node::synth(preset, unique_name(self.project(), preset.label()), 0., 0.),
            self.project(),
            &self.canvas,
        )
    }

    pub(crate) fn node_at(&self, kind: NodeKind, title: &str, at: Insertion) -> Node {
        at.place(
            Node::new(kind, unique_name(self.project(), title), 0., 0.),
            self.project(),
            &self.canvas,
        )
    }

    pub(crate) fn vst_node_at(
        &self,
        id: Id,
        title: &str,
        at: Insertion,
        layout: &diva_domain::VstInstrument,
    ) -> Node {
        // Placement needs the final bus count. The binding command owns
        // the actual bus identities and the instance state in the edit.
        let mut node = Node::new(
            NodeKind::Instrument,
            unique_name(self.project(), title),
            0.,
            0.,
        );
        node.id = id;
        node.vst_instrument = Some(layout.clone());
        let mut node = at.place(node, self.project(), &self.canvas);
        node.vst_instrument = None;
        node
    }

    pub(crate) fn insert_node(&mut self, node: Node, tx: &mut Tx) -> bool {
        let kind = node.kind;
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
        if !self.apply(edit) {
            return false;
        }
        self.finish_insert(id, tx);
        true
    }

    pub(crate) fn finish_insert(&mut self, id: Id, tx: &mut Tx) {
        tx.focus(format!("node-{id}"), true);
        self.canvas.manual = Some(self.canvas.camera());
        self.canvas.pan_tool = false;
        self.selected.clear();
        self.canvas.members.clear();
        self.canvas.members.push(id);
    }

    pub fn focused_frame(&self, tx: &Tx) -> Option<Id> {
        let key = tx.focused()?.strip_prefix("node-")?;
        self.project()
            .nodes
            .iter()
            .find(|node| node.id.to_string() == key)
            .map(|node| node.id)
    }

    fn frame_visible(&self, id: Id) -> bool {
        let Some(node) = self.project().node(id) else {
            return false;
        };
        let rect = Rect::node(
            node,
            self.project()
                .connections
                .iter()
                .filter(|c| c.to == id && c.target.is_none())
                .count(),
        );
        let camera = self.canvas.camera();
        let [w, h] = self.canvas.size.get();
        let [x, y] = camera.screen([rect.x, rect.y]);
        x < w && y < h && x + rect.w * camera.zoom > 0. && y + rect.h * camera.zoom > 0.
    }

    pub fn frame_key(&mut self, event: &KeyEvent, tx: &mut Tx) -> bool {
        if event.key == Key::Enter
            && !tx.key_repeat()
            && tx.focus_visible()
            && event.mods == rune::Mods::NONE
            && let Some(id) = self.focused_frame(tx)
            && self.frame_visible(id)
            && !self.pointer_held.get()
            && !self.canvas.pan_tool
            && !self.canvas.routing.connecting()
            && self.preview.is_none()
        {
            self.canvas.members.clear();
            self.canvas.members.push(id);
            return true;
        }
        if !matches!(event.key, Key::Backspace | Key::Delete) {
            return false;
        }
        // Releasing Command first must not send a held key into timeline deletion.
        if tx.key_repeat() {
            return true;
        }
        if !event.mods.cmd {
            return false;
        }
        // Native Mac events set both cmd and logo for the same key.
        if event.mods.alt
            || event.mods.ctrl
            || event.mods.shift
            || self.pointer_held.get()
            || self.preview.is_some()
            || self.canvas.routing.connecting()
            || self.canvas.pan_tool
        {
            return true;
        }
        let Some(active) = self.focused_frame(tx) else {
            return true;
        };
        // A modal can restore an old focus path. Navigation alone must never
        // stand in for an explicit, highlighted canvas selection.
        if !self.canvas.members.contains(&active) || !self.frame_visible(active) {
            return true;
        }
        let master = self.project().master().id;
        let edits: Vec<_> = self
            .canvas
            .members
            .iter()
            .copied()
            .filter(|id| *id != master)
            .map(Command::DeleteNode)
            .collect();
        if !edits.is_empty() && self.apply(Command::Compound(edits)) {
            self.canvas.members.clear();
            tx.blur();
        }
        true
    }

    pub(super) fn node_menu(&mut self, id: Id, tx: &mut Tx) {
        let Some(node) = self.project().node(id) else {
            return;
        };
        let name = node.name.clone();
        let mut menu = Menu::new(&name)
            .item("focus-node", "Fit node", false, move |s, _| s.fit_node(id))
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

    pub fn node_controls(&self, bar: El) -> El {
        if self.canvas.members.len() >= 2 {
            bar.child(self.group_control())
        } else {
            bar
        }
    }

    pub(super) fn blank_hint(&self, stage: El, layout: Layout) -> El {
        if self.browser.is_some()
            || self.project().nodes.len() != 1
            || self.canvas.manual.is_some()
            || self.canvas.pan_tool
        {
            return stage;
        }
        let x = layout.width * 0.34;
        let y = layout.canvas_height() / 2.;
        stage.child(
            el().key("blank-hint")
                .inert()
                .absolute(x - 200., y - 40.)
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
                    label("Right-click the canvas or press Shift+A to add a node.")
                        .absolute(0., 55.)
                        .color(rgb(ACCENT)),
                ),
        )
    }
}
