use super::{Camera, Geometry, Rect, groups::group_frame, palette::Tint};
use crate::{Workspace, ui::*};
use diva_domain::{Id, Node, NodeKind, Param};
use rune::{Color, Cursor, Drag, El, Mods, Phase, Tx, el};

enum NodeTarget {
    Frame,
    DistantEditor,
}

impl Workspace {
    fn node_drag(&mut self, id: Id, target: NodeTarget, d: &mut Drag, tx: &mut Tx) {
        tx.instant();
        tx.set_cursor((d.phase != Phase::Up).then_some(Cursor::Grabbing));
        if d.phase == Phase::Down {
            // Rune pairs clicks even when Shift was released between them.
            self.canvas.modified_click =
                d.press_mods() != Mods::NONE || (d.clicks > 1 && self.canvas.modified_click);
            d.set_data_xy([self.canvas.camera().zoom, 0.]);
            return;
        }
        if d.cancelled() {
            self.preview = None;
            self.canvas.movement = None;
            return;
        }
        // Rune reports window points. Returning to the press still ends a drag, never a click.
        let [zoom, travel] = d.data_xy();
        let travel = travel.max(d.dx.hypot(d.dy));
        d.set_data_xy([zoom, travel]);
        if travel < 3. {
            if d.phase == Phase::Up {
                if d.press_mods().shift {
                    self.select_member(id);
                } else if matches!(target, NodeTarget::DistantEditor) {
                    self.focus_node(id);
                    return;
                } else {
                    self.canvas.members.clear();
                    self.canvas.members.push(id);
                }
                if let Some(selected) = self.canvas.members.last() {
                    tx.focus(format!("node-{selected}"), false);
                } else {
                    tx.blur();
                }
            }
            return;
        }
        self.move_frame(id, d, zoom, tx);
        if d.phase == Phase::Up && self.canvas.members.contains(&id) {
            tx.focus(format!("node-{id}"), false);
        }
    }

    pub fn focus_node(&mut self, id: Id) {
        self.focus_frame(id, false);
    }

    pub(super) fn fit_node(&mut self, id: Id) {
        self.focus_frame(id, true);
    }

    fn focus_frame(&mut self, id: Id, explicit: bool) {
        let geometry = Geometry::new(self.project());
        let width = self.canvas.size.get()[0];
        let window = (width, self.canvas.window_height.get());
        let layout = super::Layout::new(window, self.dock);
        let size = [width, layout.canvas_height()];
        if let Some(mut camera) = geometry.focus(self.project(), id, size) {
            let compact = explicit
                && !self.dock.folded
                && camera.zoom < 0.9
                && self
                    .project()
                    .node(id)
                    .is_some_and(|node| node.sampler.is_some());
            if compact {
                let mut dock = self.dock;
                dock.folded = true;
                let height = super::Layout::new(window, dock).canvas_height();
                camera = geometry.nodes[&id].camera([width, height], 2.4);
            }
            self.canvas.sampler_fit = compact.then_some(id);
            self.canvas.members.clear();
            self.canvas.previous.get_or_insert(self.canvas.camera());
            self.canvas.manual = Some(camera);
            self.canvas.focused = true;
        }
    }
}

fn grip(element: El, id: Id) -> El {
    element
        .cursor(Cursor::Grab)
        .on_drag(move |s: &mut Workspace, d, tx| s.node_drag(id, NodeTarget::Frame, d, tx))
        .on_secondary_press(move |s: &mut Workspace, _, tx| s.node_menu(id, tx))
}

fn frame_edges(mut frame: El, id: Id, rect: Rect, zoom: f32, distant: bool) -> El {
    // At low zoom the outside strip must fit between nearby nodes. An active editor
    // owns every point up to its two-unit margin, including the last note edge.
    let outer = (4. / zoom).min(12.);
    let inner = if distant { (2. / zoom).min(6.) } else { 2. };
    let width = rect.w + 2. * outer;
    let band = outer + inner;
    for (edge, x, y, w, h) in [
        ("top", -outer, -outer, width, outer),
        ("bottom", -outer, rect.h - inner, width, band),
        ("left", -outer, 0., band, rect.h),
        ("right", rect.w - inner, 0., band, rect.h),
    ] {
        let strip = el().key(edge).absolute(x, y).size(w, h);
        frame = frame.child(grip(strip, id));
    }
    frame
}

fn frame_outline(rect: Rect, zoom: f32, selected: bool) -> El {
    // Draw above the title and piano keys but below the ports. The dark inner
    // edge separates bright keys from the highlight at every working zoom.
    let edge = el()
        .absolute(0., 0.)
        .size(rect.w, rect.h)
        .radius(3.)
        .border(1., rgb(LINE))
        .inert();
    let points = if selected { 2.5 } else { 1.75 };
    let width = (points / zoom).min(12.);
    let ring = el()
        .absolute(-width, -width)
        .size(rect.w + 2. * width, rect.h + 2. * width)
        .radius(3. + width);
    edge.child(if selected {
        ring.border(width, rgb(ACCENT))
    } else {
        ring.border(width, Color::TRANSPARENT)
            .group_border(rgb(NEUTRAL))
    })
}

pub fn render(mut graph: El, ws: &Workspace, geometry: &Geometry, camera: Camera) -> El {
    for group in &ws.project().groups {
        if let Some(&rect) = geometry.groups.get(&group.id) {
            graph = graph.child(place(group_frame(group, rect), rect, camera));
        }
    }
    let routes =
        super::routing::Routes::new(ws.project(), geometry, camera, ws.pending_modulator());
    graph = routes.lines(graph, ws, camera);
    for node in &ws.project().nodes {
        let rect = geometry.nodes[&node.id];
        graph = graph.child(place(node_frame(ws, node, geometry), rect, camera));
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
        NodeKind::Lfo => LFO_WAVE,
        NodeKind::Instrument => INST,
        NodeKind::AudioPlayer => SIGNALS,
        #[cfg(feature = "registry-fixtures")]
        NodeKind::ModulationFixture { .. } => SIGNALS,
        NodeKind::MidiCombiner => COMBINER,
        NodeKind::Arpeggiator => ARP,
        NodeKind::EnvelopeFollower => SIGNALS,
        NodeKind::Effect(_) | NodeKind::VstEffect => POWER,
        NodeKind::Blender => BLENDER,
        NodeKind::Splitter => SPLITTER,
        NodeKind::Master => MASTER,
    }
}

fn node_frame(ws: &Workspace, node: &Node, geometry: &Geometry) -> El {
    let id = node.id;
    let rect = geometry.nodes[&id];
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
        .hover_group();
    let title_width = match node.kind {
        NodeKind::Oscillator => 124.,
        NodeKind::Instrument if node.sampler.is_some() => rect.w - 220.,
        NodeKind::Instrument => 114.,
        NodeKind::Splitter if !node.midi_split.enabled => 108.,
        NodeKind::Splitter | NodeKind::AudioPlayer => rect.w - 118.,
        _ => rect.w - 2.,
    };
    let title = el()
        .key(format!("header-{id}"))
        .size(title_width, header)
        .child(icon(glyph(node.kind), 15., color).absolute(8., (header - 15.) / 2.))
        .child(
            label(&node.name)
                .color(color)
                .absolute(28., (header - 15.) / 2.)
                .w(
                    if node.kind.is_audio_source()
                        || matches!(node.kind, NodeKind::Oscillator | NodeKind::Splitter)
                    {
                        title_width - 30.
                    } else {
                        rect.w - 57.
                    },
                ),
        );
    let zoom = ws.canvas.camera().zoom;
    let distant = zoom < 0.98 && !ws.canvas.focused;
    let focus = move |s: &mut Workspace, tx: &mut Tx| {
        tx.instant();
        s.fit_node(id);
    };
    let bar = el()
        .absolute(0., 0.)
        .size(rect.w - 2., header)
        .corners([3., 3., 0., 0.])
        .fill(rgb(RAISED))
        .child(title);
    // Rune's click slop is per axis. Even a diagonal double click must stay
    // inside the three-point drag threshold.
    let bar =
        grip(bar, id)
            .click_slop(2.)
            .on_double_press(move |s: &mut Workspace, tx: &mut Tx| {
                if !s.canvas.modified_click && tx.mods() == Mods::NONE && s.canvas.members == [id] {
                    focus(s, tx);
                }
            });
    frame = frame.child(bar).focusable(true);
    if node.kind.is_audio_source() {
        frame = frame.child(
            button(format!("swatch-{id}"), "Audio source color")
                .absolute(rect.w - 58., 1.)
                .size(26., 26.)
                .child(el().size(12., 12.).radius(2.).fill(rgb(assigned(branch))))
                .on_press(move |s: &mut Workspace, tx: &mut Tx| {
                    s.pick_color(Tint::Instrument(id), tx)
                }),
        );
    }
    if node.is_vst_hosted() {
        let action = if node.disabled { "Enable" } else { "Disable" };
        let role = if node.kind == NodeKind::VstEffect {
            "Effect"
        } else {
            "Instrument"
        };
        frame = frame.child(
            button(format!("vst-toggle-{id}"), format!("{action} {role}"))
                .absolute(
                    rect.w
                        - if node.kind == NodeKind::VstEffect {
                            58.
                        } else {
                            85.
                        },
                    2.,
                )
                .size(24., 24.)
                .fill(rgb(RAISED))
                .child(icon(
                    POWER,
                    16.,
                    if node.disabled {
                        rgb(MUTED)
                    } else {
                        tint(Some(node.color))
                    },
                ))
                .on_press(move |s: &mut Workspace, tx: &mut Tx| {
                    tx.instant();
                    s.toggle_vst_node(id);
                }),
        );
    }
    let body = ws.processor_view(node, rect.w - 2., rect.h - 2., geometry.incoming(id));
    frame = frame.child(if distant { body.inert() } else { body });
    // Keep the header switches reachable even when the piano roll is dormant.
    if node.kind.has_placements() {
        let x = rect.w
            - if node.kind == NodeKind::AudioPlayer {
                114.
            } else {
                90.
            };
        let y = (header - 24.) / 2.;
        frame = frame
            .child(ws.flag("node", id, Param::Mute).absolute(x, y))
            .child(ws.flag("node", id, Param::Solo).absolute(x + 26., y));
    }
    frame = frame.child(
        button(format!("fit-node-{id}"), "Fit node")
            .absolute(rect.w - 31., 1.)
            .size(26., header - 2.)
            .child(icon(FIT, 14., rgb(MUTED)))
            .on_press(focus),
    );
    let outline = frame_outline(rect, zoom, ws.canvas.members.contains(&id));
    if ws.canvas.pan_tool {
        return frame.child(outline).inert();
    }
    let frame = frame_edges(frame, id, rect, zoom, distant).child(outline);
    if distant {
        frame
            .cursor(Cursor::Pointer)
            .on_drag(move |s: &mut Workspace, d, tx| {
                s.node_drag(id, NodeTarget::DistantEditor, d, tx)
            })
            .on_press(move |s: &mut Workspace, tx: &mut Tx| {
                // Keyboard and accessibility activation have no pointer gesture.
                if tx.press_point().is_none() {
                    focus(s, tx);
                }
            })
    } else {
        frame
    }
}
