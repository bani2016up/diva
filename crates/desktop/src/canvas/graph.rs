use super::{Camera, Geometry, Rect};
use crate::{Workspace, ui::*};
use diva_domain::{Group, Node, NodeKind, PALETTE};
use rune::{Cursor, El, Tx, el};

impl Workspace {
    pub fn focus_node(&mut self, id: diva_domain::Id) {
        let layout = Geometry::new(self.project());
        if let Some(camera) = layout.focus(self.project(), id, self.canvas.size.get()) {
            self.canvas.previous.get_or_insert(self.canvas.camera());
            self.canvas.manual = Some(camera);
            self.canvas.focused = true;
        }
    }
}

pub fn render(mut graph: El, ws: &Workspace, geometry: &Geometry, camera: Camera) -> El {
    for group in &ws.project().groups {
        if let Some(&rect) = geometry.groups.get(&group.id) {
            graph = graph.child(place(group_frame(group, rect), rect, camera));
        }
    }
    for node in &ws.project().nodes {
        let rect = geometry.nodes[&node.id];
        graph = graph.child(place(node_frame(ws, node, rect), rect, camera));
    }
    graph
}

fn place(element: El, rect: Rect, camera: Camera) -> El {
    let [x, y] = camera.screen([rect.x, rect.y]);
    element
        .absolute(x, y)
        .size(rect.w, rect.h)
        .origin(0., 0.)
        .scale(camera.zoom)
}

fn group_frame(group: &Group, rect: Rect) -> El {
    let id = group.id;
    let color = rgb(PALETTE[group.color as usize]).mix(rune::Color::WHITE, 0.25);
    el().key(format!("group-{id}"))
        .radius(4.)
        .fill(color.alpha(0.045))
        .border(1., color.alpha(0.45))
        .child(icon(GROUP, 16., color).absolute(9., 8.))
        .child(
            label(&group.name)
                .color(color)
                .absolute(30., 9.)
                .w(rect.w - 100.),
        )
        .child(
            tool(&format!("fit-group-{id}"), "Fit group", FIT, false)
                .absolute(rect.w - 62., 2.)
                .on_press(move |s: &mut Workspace, tx: &mut Tx| {
                    tx.instant();
                    s.focus_node(id);
                }),
        )
}

fn glyph(kind: NodeKind) -> &'static str {
    match kind {
        NodeKind::Oscillator => OSC,
        NodeKind::Instrument => INST,
        NodeKind::MidiCombiner => COMBINER,
        NodeKind::Arpeggiator => ARP,
        NodeKind::Effect(_) => POWER,
        NodeKind::Blender => BLENDER,
        NodeKind::Splitter => SPLITTER,
        NodeKind::Master => MASTER,
    }
}

fn node_frame(ws: &Workspace, node: &Node, rect: Rect) -> El {
    let id = node.id;
    let header = if node.kind == NodeKind::Oscillator {
        32.
    } else {
        28.
    };
    let frame = el()
        .key(format!("node-{id}"))
        .role("group")
        .label(&node.name)
        .help(&node.name)
        .radius(3.)
        .fill(rgb(SURFACE))
        .border(1., rgb(LINE))
        .hover_border(rgb(MUTED));
    let title = el()
        .key(format!("header-{id}"))
        .size(rect.w - 2., header)
        .fill(rgb(RAISED))
        .child(icon(glyph(node.kind), 15., rgb(NEUTRAL)).absolute(8., (header - 15.) / 2.))
        .child(
            label(&node.name)
                .absolute(28., (header - 15.) / 2.)
                .w(rect.w - 60.),
        )
        .child(icon(FIT, 14., rgb(MUTED)).absolute(rect.w - 25., (header - 14.) / 2.));
    if ws.canvas.pan_tool {
        return frame.child(title);
    }
    let focus = move |s: &mut Workspace, tx: &mut Tx| {
        tx.instant();
        s.focus_node(id);
    };
    let title = title
        .cursor(Cursor::Grab)
        .on_drag(move |s: &mut Workspace, d, tx| s.node_drag(id, d, tx))
        .on_secondary_press(move |s: &mut Workspace, _, tx| s.node_menu(id, tx));
    let frame = frame.child(title).focusable(true);
    if ws.canvas.camera().zoom < 0.98 && !ws.canvas.focused {
        frame.cursor(Cursor::Pointer).on_press(focus)
    } else {
        frame
    }
}
