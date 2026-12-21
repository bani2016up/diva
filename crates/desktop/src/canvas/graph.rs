use super::{Camera, Geometry, Rect, groups::group_frame, palette::Tint};
use crate::{Workspace, ui::*};
use diva_domain::{Command, Id, Node, NodeKind};
use rune::{Cursor, Drag, El, Phase, Tx, el};

impl Workspace {
    fn node_drag(&mut self, id: Id, d: &mut Drag, tx: &mut Tx) {
        tx.instant();
        if d.phase == Phase::Down {
            d.data = self.canvas.camera().zoom;
            return;
        }
        if d.dx.hypot(d.dy) < 3. {
            self.preview = None;
            if d.phase == Phase::Up && !d.cancelled() {
                if !d.press_mods().shift {
                    self.canvas.members.clear();
                }
                self.select_member(id);
            }
            return;
        }
        let Some(node) = self.session.project().node(id) else {
            return;
        };
        let x = node.x + f64::from(d.dx / d.data);
        let y = node.y + f64::from(d.dy / d.data);
        if self.gesture(Command::MoveNode(id, x, y), d) {
            self.canvas.manual = Some(self.canvas.camera());
        }
    }

    pub fn focus_node(&mut self, id: Id) {
        let layout = Geometry::new(self.project());
        if let Some(camera) = layout.focus(self.project(), id, self.canvas.size.get()) {
            self.canvas.members.clear();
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
    let routes = super::routing::Routes::new(ws.project(), geometry, camera);
    graph = routes.lines(graph, ws, camera);
    for node in &ws.project().nodes {
        let rect = geometry.nodes[&node.id];
        graph = graph.child(place(node_frame(ws, node, rect), rect, camera));
    }
    routes.ports(graph, ws, camera)
}

fn place(element: El, rect: Rect, camera: Camera) -> El {
    let [x, y] = camera.screen([rect.x, rect.y]);
    element
        .absolute(x, y)
        .size(rect.w, rect.h)
        .origin(0., 0.)
        .scale(camera.zoom)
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
    let branch = ws.project().branch_color(id);
    let color = tint(branch);
    let mut frame = el()
        .key(format!("node-{id}"))
        .role("group")
        .label(&node.name)
        .help(&node.name)
        .radius(3.)
        .fill(rgb(SURFACE))
        .border(
            1.,
            if ws.canvas.members.contains(&id) {
                rgb(ACCENT)
            } else {
                rgb(LINE)
            },
        )
        .hover_border(rgb(MUTED));
    frame = frame.child(
        el().absolute(0., 0.)
            .size(rect.w - 2., header)
            .fill(rgb(RAISED)),
    );
    let title_width = match node.kind {
        NodeKind::Oscillator => 124.,
        NodeKind::Instrument => 114.,
        _ => rect.w - 2.,
    };
    let title = el()
        .key(format!("header-{id}"))
        .size(title_width, header)
        .fill(rgb(RAISED))
        .child(icon(glyph(node.kind), 15., color).absolute(8., (header - 15.) / 2.))
        .child(
            label(&node.name)
                .color(color)
                .absolute(28., (header - 15.) / 2.)
                .w(
                    if matches!(node.kind, NodeKind::Instrument | NodeKind::Oscillator) {
                        title_width - 30.
                    } else {
                        rect.w - 57.
                    },
                ),
        );
    let distant = ws.canvas.camera().zoom < 0.98 && !ws.canvas.focused;
    let focus = move |s: &mut Workspace, tx: &mut Tx| {
        tx.instant();
        s.focus_node(id);
    };
    let title = title
        .cursor(Cursor::Grab)
        .on_drag(move |s: &mut Workspace, d, tx| s.node_drag(id, d, tx))
        .on_secondary_press(move |s: &mut Workspace, _, tx| s.node_menu(id, tx));
    frame = frame.child(title).focusable(true);
    if node.kind == NodeKind::Instrument {
        frame = frame.child(
            button(format!("swatch-{id}"), "Instrument color")
                .absolute(rect.w - 58., 1.)
                .size(26., 26.)
                .child(el().size(12., 12.).radius(2.).fill(rgb(assigned(branch))))
                .on_press(move |s: &mut Workspace, tx: &mut Tx| {
                    s.pick_color(Tint::Instrument(id), tx)
                }),
        );
    }
    let body = ws.processor_view(node, rect.w - 2., rect.h - 2.);
    frame = frame.child(if distant { body.inert() } else { body });
    frame = frame.child(
        button(format!("fit-node-{id}"), "Fit node")
            .absolute(rect.w - 31., 1.)
            .size(26., header - 2.)
            .child(icon(FIT, 14., rgb(MUTED)))
            .on_press(focus),
    );
    if ws.canvas.pan_tool {
        return frame.inert();
    }
    if distant {
        frame.cursor(Cursor::Pointer).on_press(focus)
    } else {
        frame
    }
}
