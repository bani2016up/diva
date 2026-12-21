//! One row exposes a registered target. Points live in absolute song time and original units.

mod menu;

use super::{Axis, CURVE as HEIGHT};
use crate::{Workspace, controls::ControlScale, ui::*};
use diva_domain::{Command, Curve, Effect, Id, NodeKind, Param, Point, Target, Time};
use rune::{Cursor, Drag, El, Shape, TextStyle, Tx, canvas, el};

const PLOT: f32 = 48.;

impl Workspace {
    fn unused(&self, target: Target) -> bool {
        if !self
            .project()
            .node(target.owner())
            .is_some_and(|n| n.kind == NodeKind::Splitter)
            || matches!(target.param(), Param::Effect | Param::Bypass)
        {
            return false;
        }
        let selected = self.value(Target::Node(target.owner(), Param::Effect)) as usize;
        !Effect::ALL[selected].owns(target)
    }

    pub(super) fn curve_row(&self, axis: Axis, curve: &Curve) -> El {
        let target = curve.target;
        let tint = self.target_tint(target);
        let id = curve.id;
        let key = target.param();
        let scale = ControlScale::new(key, curve.synced);
        let inactive = curve.override_value.is_some();
        let unused = self.unused(target);
        let mut controls = el()
            .absolute(0., 0.)
            .size(axis.sidebar - 1., HEIGHT - 1.)
            .fill(rgb(SURFACE))
            .child(icon(CURVE, 15., tint).absolute(9., 6.))
            .child(
                button(format!("curve-owner-{id}"), self.target_name(target))
                    .absolute(28., 1.)
                    .size(axis.sidebar - 62., 23.)
                    .child(
                        label(self.target_name(target))
                            .absolute(2., 4.)
                            .color(tint)
                            .w(axis.sidebar - 67.),
                    )
                    .on_press(move |s: &mut Workspace, tx: &mut Tx| {
                        tx.instant();
                        match target {
                            Target::Node(id, _) | Target::Band(id, _, _) => s.focus_node(id),
                            Target::Connection(id, _) => s.inspect(Some(id)),
                        }
                    }),
            )
            .child(
                tool(
                    &format!("curve-menu-{id}"),
                    "Automation options",
                    MORE,
                    false,
                )
                .absolute(axis.sidebar - 32., 0.)
                .size(28., 24.)
                .on_press(move |s: &mut Workspace, tx: &mut Tx| s.row_menu(target, tx)),
            )
            .child(
                label(self.full_parameter_name(target))
                    .absolute(12., 25.)
                    .w(axis.sidebar - 86.)
                    .font(TextStyle::new(11., 500.)),
            )
            .child(
                self.timing_reading("curve", target, 66.)
                    .absolute(axis.sidebar - 69., 25.)
                    .w(66.),
            )
            .child(
                self.fader("curve", target, axis.sidebar - 22.)
                    .absolute(10., 41.),
            );
        for (prefix, name, visible, x) in [
            ("inactive", "Inactive", inactive, axis.sidebar + 12.),
            (
                "unused",
                "Unused",
                unused,
                axis.sidebar + if inactive { 86. } else { 12. },
            ),
        ] {
            if visible {
                controls = controls.child(
                    el().key(format!("{prefix}-{id}"))
                        .absolute(x, 6.)
                        .size(67., 20.)
                        .center()
                        .fill(rgb(BAR))
                        .radius(2.)
                        .child(
                            label(name)
                                .color(rgb(if prefix == "inactive" { ACCENT } else { MUTED }))
                                .font(TextStyle::new(10., 500.)),
                        )
                        .inert(),
                );
            }
        }
        let mut plot = el()
            .key(format!("curve-{id}"))
            .label(format!("{} curve", key.spec().name))
            .absolute(axis.sidebar, 7.)
            .size(axis.width, PLOT)
            .cursor(Cursor::Crosshair)
            .child(self.curve_shape(axis, curve, PLOT))
            .on_drag(move |s: &mut Workspace, d, tx| s.draw_point(axis, target, None, d, tx));
        for point in &curve.points {
            let location = point.id;
            let x = axis.x(point.time);
            let y = (1. - scale.normalized(point.value)) * PLOT;
            let description = format!(
                "Bar {} · {}",
                crate::transport::decimal(point.time + Time::ONE),
                self.control_description(key, point.value, curve.synced)
            );
            let ink = if inactive || unused { rgb(MUTED) } else { tint };
            plot = plot.child(
                el().key(format!("point-{location}"))
                    .absolute(x - 6., y - 6.)
                    .size(12., 12.)
                    .role("slider")
                    .label(&description)
                    .help(description)
                    .cursor(Cursor::Grab)
                    .center()
                    .child(el().size(8., 8.).radius(4.).fill(rgb(WELL)).border(2., ink))
                    .on_drag(move |s: &mut Workspace, d, tx| {
                        s.draw_point(axis, target, Some(location), d, tx)
                    })
                    .on_secondary_press(move |s: &mut Workspace, _, tx| {
                        s.remove_point(target, location, tx)
                    }),
            );
        }
        el().key(format!("curve-row-{id}"))
            .size(axis.sidebar + axis.width, HEIGHT)
            .shrink_by(0.)
            .fill(rgb(WELL))
            .child(axis.lane_grid(HEIGHT - 1.).absolute(axis.sidebar, 0.))
            .child(plot)
            .child(controls)
    }

    pub(super) fn curve_shape(&self, axis: Axis, curve: &Curve, height: f32) -> El {
        let scale = ControlScale::new(curve.target.param(), curve.synced);
        let at = |point: &Point| {
            [
                axis.x(point.time),
                (1. - scale.normalized(point.value)) * height,
            ]
        };
        let mut line = Vec::new();
        if let Some(first) = curve.points.first() {
            let mut last = at(first)[1];
            line.push([0., last]);
            for point in &curve.points {
                let [x, y] = at(point);
                if curve.stepped() {
                    line.push([x, last]);
                }
                line.push([x, y]);
                last = y;
            }
            line.push([axis.width, last]);
        }
        let mut shape = Shape::new();
        let color = self.target_tint(curve.target);
        if line.len() > 1 {
            let mut fill = line.clone();
            fill.extend([[axis.width, height], [0., height]]);
            shape = shape.fill(fill, color.alpha(0.10)).stroke(line, 1.8, color);
        }
        let inactive = curve.override_value.is_some() || self.unused(curve.target);
        canvas(shape)
            .absolute(0., 0.)
            .size(axis.width, height)
            .opacity(if inactive { 0.42 } else { 1. })
    }

    fn draw_point(
        &mut self,
        axis: Axis,
        target: Target,
        point: Option<Id>,
        d: &mut Drag,
        tx: &mut Tx,
    ) {
        tx.instant();
        self.selected.clear();
        let Some(curve) = self.session.project().curve(target) else {
            return;
        };
        let scale = ControlScale::new(target.param(), curve.synced);
        let command = if let Some(id) = point {
            let Some(original) = curve.points.iter().find(|p| p.id == id) else {
                return;
            };
            if d.dx.hypot(d.dy) < 1. {
                self.preview = None;
                return;
            }
            let delta = axis.snapped(d.dx);
            let time = (original.time + delta).clamp(Time::ZERO, axis.length);
            let ratio = scale.normalized(original.value) - d.dy / PLOT;
            Command::MovePoint(target, id, time, scale.scaled(ratio))
        } else {
            let time = axis.snapped(d.x).clamp(Time::ZERO, axis.length);
            Command::SetPoint(target, time, scale.scaled(1. - d.y / PLOT))
        };
        self.gesture(command, d);
    }

    fn remove_point(&mut self, target: Target, id: Id, tx: &mut Tx) {
        tx.instant();
        if self
            .project()
            .curve(target)
            .is_some_and(|c| c.points.len() <= 1)
        {
            self.row_menu(target, tx);
        } else {
            self.apply(Command::DeletePoint(target, id));
        }
    }
}
