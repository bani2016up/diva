//! One row exposes a registered target. Points live in absolute song time and original units.

mod menu;
pub(super) mod passage;

use super::{Axis, CURVE as HEIGHT};
use crate::{Workspace, controls::ControlScale, transport::bar_number, ui::*};
use diva_domain::{Command, Curve, Effect, Id, NodeKind, Param, Point, Target, Time};
use rune::{Cursor, Drag, El, Phase, Shape, TextStyle, Tx, canvas, el};

const PLOT: f32 = 48.;

fn bend_steps(width: f32, bend: f64, height: f32) -> usize {
    // Linear interpolation error is at most max(|y''|) / (8 * steps²).
    // For the rational bend this keeps even a full-height rise within 0.5 px.
    let k = 0.8 * bend.abs();
    let steps = (f64::from(height) * k * (1. + k)).sqrt() / (1. - k);
    (width / 3.).max(steps as f32).ceil().clamp(4., 128.) as usize
}

#[derive(Clone, Copy)]
pub(super) struct Bend {
    revision: u64,
    point: Id,
    original: f64,
    slope: f64,
}

fn pressed_bend(
    curve: &Curve,
    axis: Axis,
    point: Option<Id>,
    d: &Drag,
    revision: u64,
) -> Option<Bend> {
    if curve.stepped() {
        return None;
    }
    // A short segment may sit entirely under the hit boxes of its endpoints.
    // Normalize the press to plot coordinates even for offset jump handles.
    let (x, y) = if let Some(id) = point {
        let i = curve.points.iter().position(|p| p.id == id)?;
        let (cx, cy, _) = point_handles(axis, curve)[i];
        (cx - 6. + d.start_x, cy - 6. + d.start_y)
    } else {
        (d.start_x, d.start_y)
    };
    // One screen pixel may contain several segments. Search both sides of
    // the pointer, including a steep rise drawn on the first or last column.
    const RADIUS: f32 = 6.;
    let start = curve
        .points
        .partition_point(|p| axis.x(p.time) < x - RADIUS);
    let scale = ControlScale::new(curve.target.param(), false);
    let mut nearest = None;
    let mut best = RADIUS;
    // The line also extends horizontally before and after the defined points.
    // These visible holds own their stroke, just like interior flat segments.
    for (p, right) in [(curve.points.first()?, false), (curve.points.last()?, true)] {
        let edge = axis.x(p.time);
        if (right && x >= edge) || (!right && x <= edge) {
            best = best.min((y - PLOT * (1. - scale.normalized(p.value))).abs());
        }
    }
    for pair in curve.points[start.saturating_sub(1)..].windows(2) {
        let (a, b) = (&pair[0], &pair[1]);
        let (left, right) = (axis.x(a.time), axis.x(b.time));
        if left > x + RADIUS {
            break;
        }
        let steps = if a.bend == 0. {
            1
        } else {
            bend_steps(right - left, a.bend, PLOT)
        };
        let position = |i: usize| {
            let u = i as f64 / steps as f64;
            let v = Point::interpolate(a.value, b.value, a.bend, u);
            (
                left + (right - left) * u as f32,
                PLOT * (1. - scale.normalized(v)),
            )
        };
        let mut previous = position(0);
        for i in 1..=steps {
            let next = position(i);
            let (sx, sy) = previous;
            previous = next;
            let (dx, dy) = (next.0 - sx, next.1 - sy);
            let (rx, ry) = (x - sx, y - sy);
            let projected =
                ((dx * rx + dy * ry) / (dx * dx + dy * dy).max(f32::MIN_POSITIVE)).clamp(0., 1.);
            let distance = (rx - projected * dx).hypot(ry - projected * dy);
            // Give jumps and constant spans their own hit area. A press on
            // either must not grab the neighbouring ramp through its handle.
            let eligible = a.time < b.time && a.value != b.value;
            if distance < best || (distance == best && !eligible) {
                best = distance;
                nearest = eligible.then_some(Bend {
                    revision,
                    point: a.id,
                    original: a.bend,
                    slope: (b.value - a.value).signum(),
                });
            }
        }
    }
    nearest
}

fn bend_command(target: Target, press: Bend, d: &mut Drag) -> Option<Command> {
    // A click straightens the segment. Returning a drag to the starting
    // position restores the previous shape, including a nonzero bend.
    if d.dx.hypot(d.dy) >= 1. {
        d.data = 1.;
    }
    let bend = if d.data == 0. {
        if d.phase != Phase::Up {
            return None;
        }
        0.
    } else {
        let amount = 2. * f64::from(d.dy / PLOT) * press.slope;
        (press.original - amount).clamp(-1., 1.)
    };
    Some(Command::BendSegment(target, press.point, bend))
}

/// Separate close handles without moving the vertical line or either musical time.
fn point_handle(axis: Axis, curve: &Curve, index: usize) -> (f32, f32, &'static str) {
    let point = &curve.points[index];
    let x = axis.x(point.time);
    let scale = ControlScale::new(curve.target.param(), curve.synced);
    let at = |p: &Point| (1. - scale.normalized(p.value)) * PLOT;
    let y = at(point);
    let (other, side, offset) =
        if let Some(next) = curve.points.get(index + 1).filter(|p| p.time == point.time) {
            (next, "Incoming · ", -6.)
        } else if index > 0 && curve.points[index - 1].time == point.time {
            (&curve.points[index - 1], "Outgoing · ", 6.)
        } else {
            return (x, y, "");
        };
    let center = if (y - at(other)).abs() < 12. {
        x.clamp(12., axis.width - 12.) + offset
    } else {
        x
    };
    (center, y, side)
}

/// Keep ordinary points fixed. A displaced jump handle has a leader to the
/// actual time/value so dragging continues to edit the original endpoint.
fn point_handles(axis: Axis, curve: &Curve) -> Vec<(f32, f32, &'static str)> {
    let mut handles: Vec<_> = (0..curve.points.len())
        .map(|index| point_handle(axis, curve, index))
        .collect();
    if handles.iter().all(|handle| handle.2.is_empty()) {
        return handles;
    }
    // Bin centers by horizontal hit area. Dense automation elsewhere on the
    // timeline must not slow down a single jump.
    let mut occupied = std::collections::BTreeMap::<i32, Vec<(f32, f32)>>::new();
    let bin = |x: f32| (x / 12.).floor() as i32;
    for &(x, y, side) in &handles {
        if side.is_empty() {
            occupied.entry(bin(x)).or_default().push((x, y));
        }
    }
    for (x, y, side) in &mut handles {
        if side.is_empty() {
            continue;
        }
        let clear = |a: f32, b: f32| {
            occupied
                .range(bin(a) - 1..=bin(a) + 1)
                .flat_map(|(_, points)| points)
                .all(|&(other_x, other_y)| (a - other_x).abs() >= 12. || (b - other_y).abs() >= 12.)
        };
        // Prefer moving vertically, so the two sides remain in order.
        // Keep leaders local, even on a packed lane. The endpoint menu
        // gives exact access once the viewport has no room for distinct hits.
        'place: for dx in
            std::iter::once(0.).chain((1..=8).flat_map(|i| [-12. * i as f32, 12. * i as f32]))
        {
            let a = *x + dx;
            if a < 0. || a > axis.width {
                continue;
            }
            for dy in [0., -12., 12., -24., 24., -36., 36., -48., 48.] {
                let b = (*y + dy).clamp(0., PLOT);
                if clear(a, b) {
                    (*x, *y) = (a, b);
                    break 'place;
                }
            }
        }
        occupied.entry(bin(*x)).or_default().push((*x, *y));
    }
    handles
}

impl Workspace {
    fn unused(&self, target: Target) -> bool {
        let Some(node) = self
            .project()
            .node(target.owner())
            .filter(|n| n.kind == NodeKind::Splitter)
        else {
            return false;
        };
        if node.midi_split.enabled {
            return true;
        }
        if matches!(target.param(), Param::Effect | Param::Bypass) {
            return false;
        }
        let selected = self.value(Target::Node(target.owner(), Param::Effect)) as usize;
        !Effect::SPLITTER[selected].owns(target)
    }

    pub(super) fn curve_row(&self, axis: Axis, curve: &Curve) -> El {
        let target = curve.target;
        let tint = self.target_tint(target);
        let id = curve.id;
        let key = target.param();
        let scale = ControlScale::new(key, curve.synced);
        let inactive = curve.override_value.is_some();
        let unused = self.unused(target) || !self.vst_parameter_available(target);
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
                            Target::Node(id, _)
                            | Target::Band(id, _, _)
                            | Target::Layer(id, _, _)
                            | Target::Vst3(id, _) => s.focus_node(id),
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
            .focusable(true)
            .help("Shift-drag selects a range. Shift-click sets a paste position. Drag a selected range to move it.")
            .on_focus_change(move |s: &mut Workspace, focused, _| {
                if !focused { s.leave_passage(id); }
            })
            .control_click_presses()
            .child(self.passage_plot(axis, curve))
            .on_drag(move |s: &mut Workspace, d, tx| s.draw_point(axis, target, None, d, tx));
        let handles = point_handles(axis, curve);
        let mut guides = Shape::new();
        let ink = if inactive || unused { rgb(MUTED) } else { tint };
        for (point, &(x, y, side)) in curve.points.iter().zip(&handles) {
            let source = [
                axis.x(point.time),
                (1. - scale.normalized(point.value)) * PLOT,
            ];
            if !side.is_empty() && [x, y] != source {
                guides = guides.stroke(vec![source, [x, y]], 1., ink.alpha(0.7));
            }
        }
        plot = plot.child(canvas(guides).absolute(0., 0.).size(axis.width, PLOT));
        // A completely packed lane can exhaust the local search. Jump sides
        // also have a list editor, so keep ordinary points on top for hit tests.
        let points = curve.points.iter().zip(handles.iter().copied());
        let jumps = points.clone().filter(|(_, handle)| !handle.2.is_empty());
        let singles = points.filter(|(_, handle)| handle.2.is_empty());
        for (point, (x, y, side)) in jumps.chain(singles) {
            if self.previewing_passage(id) {
                break;
            }
            let location = point.id;
            let description = format!(
                "{side}Bar {} · {}",
                bar_number(point.time),
                self.control_description(key, point.value, curve.synced)
            );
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
            for (index, point) in curve.points.iter().enumerate() {
                let [x, y] = at(point);
                if curve.stepped() {
                    line.push([x, last]);
                } else if index > 0 && curve.points[index - 1].bend != 0. {
                    let a = &curve.points[index - 1];
                    let left = axis.x(a.time);
                    let width = x - left;
                    let steps = bend_steps(width, a.bend, height);
                    for i in 1..steps {
                        let u = i as f64 / steps as f64;
                        let value = Point::interpolate(a.value, point.value, a.bend, u);
                        line.push([
                            left + width * u as f32,
                            (1. - scale.normalized(value)) * height,
                        ]);
                    }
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
        if !d.press_mods().ctrl && self.passage_drag(axis, target, point, d, tx) {
            self.selected.clear();
            return;
        }
        let Some(curve) = self.session.project().curve(target) else {
            return;
        };
        if d.press_mods().ctrl {
            if d.phase == Phase::Down {
                self.timeline.bend = pressed_bend(curve, axis, point, d, self.session.revision());
                return;
            }
            // Press belongs to the original curve even after a window resize.
            let press = self.timeline.bend;
            if d.phase == Phase::Up {
                self.timeline.bend = None;
            }
            if let Some(press) = press.filter(|p| p.revision == self.session.revision())
                && let Some(command) = bend_command(target, press, d)
            {
                self.gesture(command, d);
            } else if self.preview.take().is_some() {
                self.refresh_audio();
            }
            return;
        }
        self.selected.clear();
        let scale = ControlScale::new(target.param(), curve.synced);
        let command = if let Some(id) = point {
            let Some(original) = curve.points.iter().find(|p| p.id == id) else {
                return;
            };
            if d.dx.hypot(d.dy) < 1. {
                if self.preview.take().is_some() {
                    self.refresh_audio();
                }
                return;
            }
            let delta = axis.snapped(d.dx);
            // Check the clamped end first. A fine imported time and the
            // snap grid can have an unrepresentable common denominator.
            let time = if delta < Time::ZERO && delta <= Time::ZERO - original.time {
                Time::ZERO
            } else if delta > Time::ZERO
                && axis
                    .length
                    .checked_sub(delta)
                    .is_ok_and(|at| original.time >= at)
            {
                axis.length
            } else {
                match original.time.checked_add(delta) {
                    Ok(time) => time.clamp(Time::ZERO, axis.length),
                    Err(error) => {
                        if self.preview.take().is_some() {
                            self.refresh_audio();
                        }
                        if d.phase == Phase::Up && !d.cancelled() {
                            self.notice = Some(error.to_string());
                        }
                        return;
                    }
                }
            };
            let value = if d.dy == 0. {
                original.value
            } else {
                scale.scaled(scale.normalized(original.value) - d.dy / PLOT)
            };
            if d.press_mods().alt && !curve.stepped() {
                Command::InsertPoint(target, time, value)
            } else {
                Command::MovePoint(target, id, time, value)
            }
        } else {
            let time = axis.snapped(d.x).clamp(Time::ZERO, axis.length);
            let value = scale.scaled(1. - d.y / PLOT);
            if time == Time::ZERO {
                // There is no preceding ramp before the first frame. Keep the
                // initial base handle directly editable by clicking its grid line.
                Command::SetPoint(target, time, value)
            } else {
                Command::InsertPoint(target, time, value)
            }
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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bend_segment_short_ramps_draw_within_half_a_pixel_of_the_hit_test() {
        for bend in [-1., -0.5, 0.2, 0.75, 1.] {
            let count = bend_steps(10.16, bend, PLOT) as f64;
            let sample = |u| Point::interpolate(0., 1., bend, u) * f64::from(PLOT);
            for i in 0..1000 {
                let u = i as f64 / 1000.;
                let start = (u * count).floor();
                let a = sample(start / count);
                let b = sample((start + 1.) / count);
                let drawn = a + (b - a) * (u * count - start);
                assert!((sample(u) - drawn).abs() <= 0.5, "{bend} at {u}");
            }
        }
    }
}
