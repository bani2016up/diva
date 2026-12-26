//! Connections share a single geometry for sockets, previews, click targets and final drawing.

mod inspector;
pub use inspector::source_title;
mod modulation;
mod path;
use super::{Camera, Geometry};
use crate::{Workspace, ui::*};
use diva_domain::{
    AudioInput, Command, Connection, Id, NodeKind, Param, Port, Project, Signal, Target,
};
use path::{Point, Wire};
use rune::{Cursor, Drag, El, Key, LineCap, Phase, Shape, Tx, canvas, el};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Side {
    Output(Port),
    Input(u8),
    Parameter(Target),
}

#[derive(Default)]
pub(super) struct Routing {
    pending: Option<(Id, Port)>,
    pointer: Option<Point>,
    inspected: Option<Id>,
}

impl Routing {
    pub(super) fn inspecting(&self) -> bool {
        self.inspected.is_some()
    }
    pub(super) fn connecting(&self) -> bool {
        self.pending.is_some()
    }
}

#[derive(Clone, Copy)]
struct Contact {
    node: Id,
    side: Side,
    point: Point,
    signal: Signal,
    cable: Option<Id>,
    slot: usize,
    gap: f32,
    node_width: f32,
}

impl Contact {
    fn contains(self, point: Point, camera: Camera) -> bool {
        let [x, y] = camera.screen(self.point);
        let [w, h] = self.dimensions(camera);
        if matches!(self.side, Side::Parameter(_)) {
            let left = x - modulation::SOCKET_GUTTER * camera.zoom;
            return (left..=left + w).contains(&point[0]) && (y - point[1]).abs() <= h / 2.;
        }
        (x - point[0]).abs() <= w / 2. && (y - point[1]).abs() <= h / 2.
    }

    fn dimensions(self, camera: Camera) -> Point {
        if matches!(self.side, Side::Parameter(_)) {
            return [
                (self.node_width + modulation::SOCKET_GUTTER) * camera.zoom,
                (self.gap - 3.) * camera.zoom,
            ];
        }
        let size = (camera.zoom * 17.).max(22.);
        // Keep the center of a distant editor clear of the expanded sockets.
        [
            size.min(self.node_width * camera.zoom * 0.6),
            size.min(self.gap * camera.zoom),
        ]
    }

    fn view(self, s: &Workspace, camera: Camera) -> El {
        if let Side::Parameter(target) = self.side {
            let (row, title) = self.parameter_row(s, camera, target);
            return self.interactive(row, title, s, rgb(MODULATION));
        }
        let node = s
            .project()
            .node(self.node)
            .expect("a socket belongs to a node");
        let (key, direction, pending) = match self.side {
            Side::Output(port) => (
                format!("out-{}-{port:?}", self.node),
                match port {
                    Port::MidiGroup(_) | Port::Remainder => {
                        format!("output {}", inspector::midi_label(node, port))
                    }
                    _ => node.vst_bus(port).map_or_else(
                        || format!("output {port:?}"),
                        |bus| format!("output {}", bus.label()),
                    ),
                },
                s.canvas.routing.pending == Some((node.id, port)),
            ),
            Side::Input(index) => (
                format!("in-{}-{}", self.node, self.slot),
                if node.audio_input(AudioInput::Sidechain.index()).is_some() {
                    node.audio_input_label(index).expect("valid input").into()
                } else {
                    format!("input {}", 1 + index)
                },
                false,
            ),
            Side::Parameter(_) => unreachable!("parameter rows have their own view"),
        };
        let signal = match self.signal {
            Signal::Midi => "MIDI",
            Signal::Audio => "audio",
            Signal::Modulation => "Modulation",
        };
        let title = format!("{} {signal} {direction}", node.name);
        let [x, y] = camera.screen(self.point);
        let [w, h] = self.dimensions(camera);
        let dot = (12. * camera.zoom).max(5.).min(h).min(w);
        let branch = self
            .cable
            .map(|id| s.project().connection_color(id))
            .unwrap_or_else(|| match self.side {
                Side::Output(Port::MidiGroup(id)) => s.project().midi_output_color(id),
                Side::Output(Port::Remainder) => s.project().midi_output_color(node.id),
                _ => s.project().branch_color(node.id),
            });
        let color = if self.signal == Signal::Modulation {
            rgb(MODULATION)
        } else {
            tint(branch)
        };
        let face = if self.signal == Signal::Modulation {
            modulation::socket(dot, pending)
        } else {
            el().size(dot, dot)
                .radius(if self.signal == Signal::Midi {
                    1.
                } else {
                    dot / 2.
                })
                .fill(if pending { rgb(ACCENT) } else { rgb(WELL) })
                .border((2. * camera.zoom).max(1.).min(dot / 3.), color)
        };
        let mut hit = el()
            .key(key)
            .absolute(x - w / 2., y - h / 2.)
            .size(w, h)
            .center()
            .child(face);
        let tag = match (node.kind, self.side, self.signal) {
            (NodeKind::Effect(diva_domain::Effect::Vocoder), Side::Input(0), Signal::Audio) => {
                Some("C")
            }
            (NodeKind::Effect(diva_domain::Effect::Vocoder), Side::Input(1), Signal::Audio) => {
                Some("M")
            }
            (_, Side::Input(index), Signal::Audio) if index == AudioInput::Sidechain.index() => {
                Some("SC")
            }
            _ => None,
        };
        if let Some(tag) = tag {
            hit = hit.child(
                mono(tag)
                    .color(rgb(MUTED))
                    .absolute(w * 0.5 - dot * 0.5 - 16., h * 0.5 - 6.),
            );
        }
        self.interactive(hit, title, s, color)
    }

    fn interactive(self, hit: El, title: String, s: &Workspace, color: rune::Color) -> El {
        if s.canvas.pan_tool {
            return hit;
        }
        hit.role("button")
            .label(&title)
            .help(title)
            .cursor(Cursor::Pointer)
            .focusable(true)
            .radius(4.)
            .hover(color.alpha(0.17))
            .on_drag(move |s: &mut Workspace, d, tx| s.contact_drag(self, d, tx))
            .on_key(move |s: &mut Workspace, event, tx| {
                if event.key == Key::Enter {
                    tx.instant();
                    s.press_contact(self);
                    return true;
                }
                false
            })
    }
}

fn contacts(project: &Project, geometry: &Geometry, modulator: Option<Id>) -> Vec<Contact> {
    let mut list = Vec::new();
    for node in &project.nodes {
        let id = node.id;
        let rect = geometry.nodes[&id];
        let mid = rect.y + rect.h / 2.;
        // A single centered port must leave the title, Fit and bottom edge reachable.
        let single_gap = rect.h * 0.6;
        if let Some(signal) = node.input() {
            let incoming = geometry.incoming(id);
            let combiner = node.kind == NodeKind::MidiCombiner;
            let mut sockets = Vec::new();
            if node.audio_input(AudioInput::Sidechain.index()).is_some() {
                for input in [AudioInput::Program, AudioInput::Sidechain] {
                    let start = sockets.len();
                    let index = input.index();
                    sockets.extend(
                        incoming
                            .iter()
                            .filter(|edge| edge.input == index)
                            .map(|edge| (index, Some(*edge))),
                    );
                    if start == sockets.len() {
                        sockets.push((index, None));
                    }
                }
            } else if combiner && incoming.len() < 2 {
                sockets.extend((0..2).map(|index| {
                    (
                        index,
                        incoming.first().copied().filter(|edge| edge.input == index),
                    )
                }));
            } else {
                sockets.extend(incoming.iter().map(|edge| (edge.input, Some(*edge))));
                if sockets.is_empty() {
                    sockets.push((0, None));
                }
            }
            let count = sockets.len();
            let gap = if count == 1 {
                single_gap
            } else {
                let max = if node.kind == NodeKind::Master {
                    92.
                } else {
                    40.
                };
                ((rect.h - 46.) / (count - 1) as f32).min(max)
            };
            for (slot, (index, edge)) in sockets.into_iter().enumerate() {
                let offset = if count == 1 {
                    0.
                } else {
                    (slot as f32 - (count - 1) as f32 / 2.) * gap
                };
                list.push(Contact {
                    node: id,
                    side: Side::Input(index),
                    point: [rect.x, mid + offset],
                    signal,
                    cable: edge.map(|e| e.id),
                    slot,
                    gap,
                    node_width: rect.w,
                });
            }
        }
        modulation::append_contacts(&mut list, project, geometry, id, rect, modulator);
        for port in node.output_ports() {
            let Some(signal) = node.output(port) else {
                continue;
            };
            list.push(Contact {
                node: id,
                side: Side::Output(port),
                point: [rect.x + rect.w, rect.output_y(node, port)],
                signal,
                cable: None,
                slot: 0,
                node_width: rect.w,
                gap: if node.midi_split.enabled {
                    super::MIDI_STEP
                } else if matches!(port, Port::VstBus(_)) {
                    super::geometry::CELL
                } else if port == Port::Out {
                    single_gap
                } else {
                    (rect.h - 37.) / 2.
                },
            });
        }
    }
    list
}

pub(super) struct Routes {
    contacts: Vec<Contact>,
    wires: Vec<(Id, Wire, Signal)>,
}

impl Routes {
    fn wire_at(&self, point: Point) -> Option<Id> {
        self.wires
            .iter()
            .map(|(id, wire, _)| (*id, wire.distance(point)))
            .filter(|(_, d)| *d < 7.)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(id, _)| id)
    }

    pub(super) fn contains(&self, point: Point, camera: Camera) -> bool {
        self.contacts.iter().any(|c| c.contains(point, camera)) || self.wire_at(point).is_some()
    }

    pub fn new(
        project: &Project,
        geometry: &Geometry,
        camera: Camera,
        modulator: Option<Id>,
    ) -> Self {
        let contacts = contacts(project, geometry, modulator);
        let wires = project
            .connections
            .iter()
            .filter_map(|edge| {
                let source = contacts
                    .iter()
                    .find(|c| c.node == edge.from && c.side == Side::Output(edge.port))?;
                let dest = contacts.iter().find(|c| c.cable == Some(edge.id))?;
                let fan_out = project
                    .connections
                    .iter()
                    .any(|e| e.id != edge.id && e.from == edge.from && e.port == edge.port);
                let path = if dest.point[0] <= source.point[0] {
                    Wire::return_wire(
                        source.point,
                        dest.point,
                        geometry.nodes[&source.node],
                        geometry.nodes[&dest.node],
                        camera,
                    )
                } else {
                    Wire::route(source.point, dest.point, geometry, camera, fan_out)
                };
                Some((edge.id, path, source.signal))
            })
            .collect();
        Self { contacts, wires }
    }

    pub fn lines(&self, mut graph: El, s: &Workspace, camera: Camera) -> El {
        let [width, height] = s.canvas.size.get();
        let mut wire_layer = Shape::new();
        for (id, wire, signal) in &self.wires {
            let color = if *signal == Signal::Modulation {
                rgb(MODULATION)
            } else {
                tint(s.project().connection_color(*id))
            };
            let selected = s.canvas.routing.inspected == Some(*id);
            wire_layer = wire.draw(wire_layer, color, *signal, selected, camera.zoom);
            if !s.canvas.pan_tool {
                let cable = *id;
                let [x, y] = wire.middle;
                let title = s.route_title(cable);
                graph = graph.child(
                    el().key(format!("wire-{id}"))
                        .absolute(x - 11., y - 10.)
                        .size(22., 20.)
                        .role("button")
                        .label(&title)
                        .help(title)
                        .cursor(Cursor::Pointer)
                        .focusable(true)
                        .radius(4.)
                        .hover(color.alpha(0.12))
                        .press_on_return()
                        .on_press(move |s: &mut Workspace, tx: &mut Tx| {
                            tx.instant();
                            s.inspect(Some(cable));
                        }),
                );
            }
        }
        if let (Some((from, port)), Some(point)) =
            (s.canvas.routing.pending, s.canvas.routing.pointer)
            && let Some(source) = self
                .contacts
                .iter()
                .find(|c| c.node == from && c.side == Side::Output(port))
        {
            wire_layer = wire_layer.line(
                camera.screen(source.point),
                point,
                2.,
                LineCap::Round,
                if source.signal == Signal::Modulation {
                    rgb(MODULATION)
                } else {
                    rgb(ACCENT)
                },
            );
        }
        for (id, wire, signal) in &self.wires {
            if wire.can_display && *signal != Signal::Modulation {
                graph = graph.child(s.cable_display(*id, *signal, wire.middle, camera.zoom));
            }
        }
        // Keep directional arrows and sloped wires continuous across compact telemetry plots.
        graph.child(canvas(wire_layer).absolute(0., 0.).size(width, height))
    }

    pub fn ports(&self, mut graph: El, s: &Workspace, camera: Camera) -> El {
        for socket in &self.contacts {
            graph = graph.child(socket.view(s, camera));
        }
        s.inspector(graph)
    }
}

impl Workspace {
    pub(crate) fn dismiss_cable_inspector(&mut self) {
        self.canvas.routing.inspected = None;
    }

    pub fn inspect(&mut self, cable: Option<Id>) {
        self.canvas.routing = Routing {
            inspected: cable,
            ..Routing::default()
        };
        self.canvas.members.clear();
        self.notice = None;
    }

    pub(super) fn select_route(&mut self, point: Point) {
        let geometry = Geometry::new(self.project());
        let routes = Routes::new(self.project(), &geometry, self.canvas.camera(), None);
        self.inspect(routes.wire_at(point));
    }

    pub fn close_route(&mut self, key: &Key) -> bool {
        if *key == Key::Escape
            && (self.canvas.routing.pending.is_some() || self.canvas.routing.inspected.is_some())
        {
            self.inspect(None);
            return true;
        }
        if *key == Key::Escape && self.canvas.meter_open {
            self.canvas.meter_open = false;
            return true;
        }
        false
    }

    pub fn clean_routes(&mut self) {
        let routes = &self.canvas.routing;
        if routes.pending.is_some_and(|(id, port)| {
            self.project()
                .node(id)
                .and_then(|n| n.output(port))
                .is_none()
        }) || routes
            .inspected
            .is_some_and(|id| self.project().connection(id).is_none())
        {
            self.inspect(None);
        }
    }

    pub(super) fn pending_modulator(&self) -> Option<Id> {
        let (id, port) = self.canvas.routing.pending?;
        (self.project().node(id)?.output(port) == Some(Signal::Modulation)).then_some(id)
    }

    fn press_contact(&mut self, contact: Contact) {
        match contact.side {
            Side::Output(port) => {
                let next = (contact.node, port);
                let changed = self.canvas.routing.pending != Some(next);
                self.inspect(None);
                self.canvas.routing.pending = changed.then_some(next);
            }
            Side::Parameter(_) if contact.cable.is_some() => self.inspect(contact.cable),
            side @ (Side::Input(_) | Side::Parameter(_)) => {
                let Some((from, port)) = self.canvas.routing.pending else {
                    if contact.cable.is_some() {
                        self.inspect(contact.cable);
                    } else {
                        self.notice =
                            Some("Choose an output, then click a compatible input.".into());
                    }
                    return;
                };
                let Some(source) = self.project().node(from) else {
                    return;
                };
                let Some(dest) = self.project().node(contact.node) else {
                    return;
                };
                let route = match side {
                    Side::Input(input) => Connection::new(source, port, dest, input),
                    Side::Parameter(target) => {
                        Connection::modulation(source, dest, target, Param::Depth.spec().default)
                    }
                    Side::Output(_) => unreachable!("an input finishes a connection"),
                };
                if self.apply(Command::Connect(route)) {
                    self.inspect(None);
                }
            }
        }
    }

    fn contact_drag(&mut self, contact: Contact, d: &mut Drag, tx: &mut Tx) {
        tx.instant();
        if d.cancelled() {
            self.inspect(None);
            return;
        }
        if d.phase == Phase::Down {
            return;
        }
        if d.dx.hypot(d.dy) < 3. {
            if d.phase == Phase::Up {
                self.press_contact(contact);
            }
            return;
        }
        let Side::Output(port) = contact.side else {
            return;
        };
        let [x, y] = d.window_point();
        let point = [x, y - crate::layout::TOOLBAR];
        self.canvas.routing = Routing {
            pending: Some((contact.node, port)),
            pointer: Some(point),
            inspected: None,
        };
        if d.phase == Phase::Up {
            self.canvas.routing.pointer = None;
            let camera = self.canvas.camera();
            let geometry = Geometry::new(self.project());
            let mut sockets =
                contacts(self.project(), &geometry, self.pending_modulator()).into_iter();
            let hit = if contact.signal == Signal::Modulation {
                sockets.rfind(|c| {
                    matches!(c.side, Side::Parameter(_))
                        && c.cable.is_none()
                        && c.contains(point, camera)
                })
            } else {
                sockets.find(|c| matches!(c.side, Side::Input(_)) && c.contains(point, camera))
            };
            if let Some(dest) = hit {
                self.press_contact(dest);
            }
        }
    }
}

#[cfg(test)]
#[test]
fn master_meter_keeps_the_export_result_and_canvas_selection_visible() {
    use crate::tests::{click, run_workspace};

    let mut rt = run_workspace();
    let result = "WAV · -17.5 LUFS · -1.3 dBTP · -2.0 dBFS";
    let master = rt.state.project().master().id;
    rt.update(|s, tx| {
        s.canvas.members = vec![master];
        s.notice = Some(result.into());
        tx.instant();
    });
    rt.frame(0.);
    click(&mut rt, "signals");
    click(&mut rt, "signals-master-meter");
    assert!(rt.find("master-meter").is_some());
    assert_eq!(rt.state.notice.as_deref(), Some(result));
    assert_eq!(rt.state.canvas.members, [master]);
    click(&mut rt, "meter-close");
    assert_eq!(rt.state.notice.as_deref(), Some(result));
    assert_eq!(rt.state.canvas.members, [master]);
}
