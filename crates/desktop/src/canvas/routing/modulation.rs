//! Keep parameter ports attached below the destination without changing audio or MIDI sockets.
use super::{Camera, Contact, Geometry, Side, source_title};
use crate::{
    Workspace,
    canvas::{Rect, geometry::MODULATION_ROW},
    controls::{control_id, parameter_value},
    ui::*,
};
use diva_domain::{Id, ModulationRange, Param, Project, Signal, Target};
use diva_engine::ModulationReading;
use rune::{El, Shape, TextStyle, canvas, el};

pub(super) const SOCKET_GUTTER: f32 = 9.;

pub(super) fn append_contacts(
    contacts: &mut Vec<Contact>,
    project: &Project,
    geometry: &Geometry,
    id: Id,
    rect: Rect,
    pending: Option<Id>,
) {
    let connected = geometry.modulation(id);
    let mut slot = 0;
    let mut push = |target, cable| {
        contacts.push(Contact {
            node: id,
            side: Side::Parameter(target),
            point: [
                rect.x,
                rect.y + rect.h + MODULATION_ROW * (slot as f32 + 0.5),
            ],
            signal: Signal::Modulation,
            cable,
            slot,
            gap: MODULATION_ROW,
            node_width: rect.w,
        });
        slot += 1;
    };
    for cable in connected {
        push(
            cable.target.expect("a Modulation cable has a parameter"),
            Some(cable.id),
        );
    }
    if let Some(source) = pending.filter(|&source| source != id) {
        for target in project.modulation_targets(id) {
            if !connected
                .iter()
                .any(|c| c.from == source && c.target == Some(target))
            {
                push(target, None);
            }
        }
    }
}

pub(super) fn socket(size: f32, active: bool) -> El {
    let color = rgb(MODULATION);
    let diamond = |pad: f32| {
        let middle = size / 2.;
        vec![
            [middle, pad],
            [size - pad, middle],
            [middle, size - pad],
            [pad, middle],
        ]
    };
    let mut shape = Shape::new().fill(diamond(0.), color);
    if !active {
        shape = shape.fill(diamond(size * 0.24), rgb(WELL));
    }
    canvas(shape).size(size, size)
}

impl Contact {
    pub(super) fn parameter_row(
        self,
        ws: &Workspace,
        camera: Camera,
        target: Target,
    ) -> (El, String) {
        let [x, y] = camera.screen([
            self.point[0] - SOCKET_GUTTER,
            self.point[1] - (self.gap - 3.) / 2.,
        ]);
        let width = self.node_width;
        let height = self.gap - 3.;
        let name = ws.modulation_target_title(target);
        let connected = self.cable.and_then(|id| ws.project().connection(id));
        let (key, title) = if let Some(edge) = connected {
            (format!("mod-cable-{}", edge.id), ws.route_title(edge.id))
        } else {
            (
                control_id("mod-in", target),
                format!(
                    "Modulate {} {name}",
                    ws.project().node(self.node).unwrap().name
                ),
            )
        };
        let color = rgb(MODULATION);
        let selected = connected.is_some_and(|edge| ws.canvas.routing.inspected == Some(edge.id));
        let mut card = el()
            .absolute(SOCKET_GUTTER, 0.)
            .size(width, height)
            .fill(rgb(RAISED))
            .radius(3.)
            .border(
                1.,
                if connected.is_some() && !selected {
                    color.alpha(0.35)
                } else {
                    color
                },
            )
            .child(
                label(name)
                    .absolute(12., if connected.is_some() { 1. } else { 8. })
                    .w(width - 22.),
            );
        if let Some(edge) = connected {
            let reading = ws.modulation_reading(edge.id);
            let depth = reading.map_or_else(
                || ws.value(Target::Connection(edge.id, Param::Depth)),
                |r| r.depth,
            );
            let from = source_title(ws.project(), edge.from, edge.port);
            card = card
                .child(
                    label(from)
                        .font(TextStyle::new(10., 500.))
                        .color(rgb(MUTED))
                        .absolute(12., 15.)
                        .w(width - 66.),
                )
                .child(
                    mono(parameter_value(Param::Depth, depth))
                        .font(TextStyle::new(10., 500.).mono())
                        .color(color)
                        .absolute(width - 49., 15.)
                        .w(44.),
                );
            if let Some(reading) = reading {
                card = card.child(motion(reading, width - 18.).absolute(9., height - 5.));
            }
        }
        let row = el()
            .key(key)
            .absolute(x, y)
            .size(width + SOCKET_GUTTER, height)
            .origin(0., 0.)
            .scale(camera.zoom)
            .child(card)
            .child(
                socket(13., connected.is_some()).absolute(SOCKET_GUTTER - 6.5, (height - 13.) / 2.),
            );
        (row, title)
    }
}

fn motion(reading: ModulationReading, width: f32) -> El {
    let min = reading.range.min() as f32;
    let at = |amount: f32| width * ((amount - min) / (1. - min)).clamp(0., 1.);
    let [start, end] = [at(0.), at(reading.source as f32)];
    el().size(width, 3.).fill(rgb(WELL)).child(
        el().absolute(start.min(end), 0.)
            .size((end - start).abs(), 3.)
            .fill(rgb(MODULATION)),
    )
}

impl Workspace {
    pub(super) fn modulation_target_title(&self, target: Target) -> String {
        let name = self.full_parameter_name(target);
        if let Target::Connection(id, _) = target
            && let Some(edge) = self.project().connection(id)
        {
            let source = source_title(self.project(), edge.from, edge.port);
            return format!("{name} · {source}");
        }
        name
    }

    pub(super) fn modulation_reading(&self, id: Id) -> Option<ModulationReading> {
        if self.status.playing {
            self.status.modulation.get(&id).copied()
        } else {
            None
        }
    }

    pub(super) fn modulation_inspection(&self, panel: El, id: Id, target: Target) -> El {
        let edge = self.project().connection(id).expect("inspected cable");
        let reading = self.modulation_reading(id);
        let range = reading
            .map(|r| r.range)
            .or_else(|| self.project().node(edge.from)?.modulation_range())
            .unwrap_or_default();
        let range = match range {
            ModulationRange::Unipolar => "Unipolar · 0 to +1",
            ModulationRange::Bipolar => "Bipolar · −1 to +1",
        };
        let depth = Target::Connection(id, Param::Depth);
        let key = target.param();
        let base_label = match self.project().curve(target) {
            Some(curve) if curve.override_value.is_some() => "Override",
            Some(_) => "Automation",
            None => "Base",
        };
        let base = reading.map_or_else(|| self.value(target), |r| r.base);
        let final_value = reading.map_or_else(|| "—".into(), |r| parameter_value(key, r.value));
        let source =
            reading.map_or_else(|| "—".into(), |r| parameter_value(Param::Depth, r.source));
        let color = rgb(MODULATION);
        let mut panel = panel
            .child(
                label(range)
                    .key("modulation-range")
                    .absolute(12., 46.)
                    .w(185.),
            )
            .child(
                mono(format!("Source  {source}"))
                    .absolute(12., 65.)
                    .color(color),
            )
            .child(
                label(format!(
                    "Depth  {}",
                    parameter_value(
                        Param::Depth,
                        reading.map_or_else(|| self.value(depth), |r| r.depth)
                    )
                ))
                .absolute(215., 46.),
            )
            .child(self.fader("inspector", depth, 150.).absolute(215., 67.))
            .child(
                label(format!("{base_label}  {}", parameter_value(key, base))).absolute(390., 46.),
            )
            .child(
                label(format!("Modulated  {final_value}"))
                    .key("modulation-value")
                    .absolute(390., 65.)
                    .color(color),
            );
        if let Some(reading) = reading {
            panel = panel.child(motion(reading, 170.).absolute(12., 87.));
        }
        panel
    }
}
