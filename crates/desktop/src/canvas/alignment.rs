//! Magnetic alignment chooses between neighboring legal cells. A guide always
//! describes the actual preview, even when a center falls between two dots.

use super::{
    Camera, Geometry, Rect,
    geometry::{STEP, nearest},
};
use crate::{
    Workspace,
    ui::{mono, rgb},
};
use diva_domain::{Command, Id, Project};
use rune::{Drag, El, Phase, Shape, Tx, canvas, el};
use std::time::Duration;

#[cfg(test)]
mod tests;

const MAGNET_POINTS: f32 = 4.5;
type Point = [f32; 2];

pub(super) struct Movement {
    start: Rect,
    targets: Vec<(Id, Rect)>,
    guides: Vec<Guide>,
    enabled: bool,
}

impl Movement {
    fn new(project: &Project, id: Id) -> Self {
        let mut frames = Geometry::new(project).nodes;
        // A group's extra padding is adjustable and can end between dots.
        let start = if let Some(group) = project.group(id) {
            group
                .members
                .iter()
                .filter_map(|member| frames.remove(member))
                .reduce(Rect::union)
                .expect("a validated group has members")
        } else {
            frames.remove(&id).expect("the dragged node exists")
        };
        Self {
            start,
            targets: frames.into_iter().collect(),
            guides: Vec::new(),
            enabled: false,
        }
    }

    fn resolve(&mut self, travel: Point, zoom: f32, enabled: bool) -> Point {
        self.enabled = enabled;
        self.guides.clear();
        let base = travel.map(nearest);
        if !enabled || self.targets.is_empty() {
            return base;
        }
        // Each position already owns half a step on either side. Extend that
        // interval for an aligned position without swallowing its neighbor at Fit.
        let tolerance = (MAGNET_POINTS / zoom).min(STEP / 4.);
        let options = |axis: usize| {
            let error = travel[axis] - base[axis];
            let other = (error.abs() >= STEP / 2. - tolerance)
                .then_some(base[axis] + STEP * error.signum());
            std::iter::once(base[axis]).chain(other)
        };
        let mut best = base;
        let mut score = None;
        for dx in options(0) {
            for dy in options(1) {
                let frame = Rect {
                    x: self.start.x + dx,
                    y: self.start.y + dy,
                    ..self.start
                };
                let mut guides = Vec::new();
                let x = matches_on_axis(frame, &self.targets, 0, &mut guides);
                let y = matches_on_axis(frame, &self.targets, 1, &mut guides);
                if (dx != base[0] && x.is_none()) || (dy != base[1] && y.is_none()) {
                    continue;
                }
                let distance = (travel[0] - dx).hypot(travel[1] - dy);
                let rank = (
                    u8::from(x.is_none()) + u8::from(y.is_none()),
                    distance,
                    x,
                    y,
                );
                if score.is_none_or(|old| rank < old) {
                    score = Some(rank);
                    best = [dx, dy];
                    self.guides = guides;
                }
            }
        }
        best
    }
}

impl Workspace {
    pub(super) fn move_frame(&mut self, id: Id, d: &Drag, zoom: f32, tx: &mut Tx) {
        let project = self.session.project();
        let node = project.node(id);
        if d.cancelled() || (node.is_none() && project.group(id).is_none()) {
            self.canvas.movement = None;
            self.preview = None;
            return;
        }
        let movement = self
            .canvas
            .movement
            .get_or_insert_with(|| Movement::new(project, id));
        let enabled = self.snap_to_nodes && !tx.mods().ctrl;
        if d.phase == Phase::Move && self.snap_to_nodes {
            // Control can change with the pointer stationary. A repeat with
            // unchanged modifiers never rebuilds a project or a guide layer.
            tx.drag_repeat_after(Duration::from_millis(25));
            if tx.drag_repeat() && enabled == movement.enabled {
                tx.live_only();
                return;
            }
        }
        let [dx, dy] = movement
            .resolve([d.dx / zoom, d.dy / zoom], zoom, enabled)
            .map(f64::from);
        let command = match node {
            Some(node) => Command::MoveNode(id, node.x + dx, node.y + dy),
            None => Command::MoveGroup(id, dx, dy),
        };
        if d.phase == Phase::Up {
            self.canvas.movement = None;
        }
        if self.gesture(command, d) {
            self.canvas.manual = Some(self.canvas.camera());
        }
    }
}

// Project either axis onto a common row. The perpendicular span determines
// which frames actually share a row or column for spacing measurements.
#[derive(Clone, Copy)]
struct Span {
    start: f32,
    end: f32,
    near: f32,
    far: f32,
}

impl Span {
    fn new(r: Rect, axis: usize) -> Self {
        let [x, y] = orient(axis, r.x, r.y);
        let [w, h] = orient(axis, r.w, r.h);
        Self {
            start: x,
            end: x + w,
            near: y,
            far: y + h,
        }
    }

    fn anchors(self) -> [f32; 3] {
        [self.start, (self.start + self.end) / 2., self.end]
    }

    fn extent(self, anchor: usize) -> (f32, f32) {
        if anchor == 1 {
            let middle = (self.near + self.far) / 2.;
            (middle, middle)
        } else {
            (self.near, self.far)
        }
    }
}

fn orient(axis: usize, along: f32, across: f32) -> Point {
    if axis == 0 {
        [along, across]
    } else {
        [across, along]
    }
}

struct Guide {
    from: Point,
    to: Point,
    gap: Option<f32>,
}

fn matches_on_axis(
    frame: Rect,
    targets: &[(Id, Rect)],
    axis: usize,
    guides: &mut Vec<Guide>,
) -> Option<Id> {
    let moving = Span::new(frame, axis);
    let mut matched = None;
    let mut lines = [None; 3];
    let mut same_size = true;
    let mut before = Vec::new();
    let mut after = Vec::new();
    for &(id, rect) in targets {
        let target = Span::new(rect, axis);
        for (i, anchor) in moving.anchors().into_iter().enumerate() {
            if let Some(j) = target.anchors().iter().position(|&a| a == anchor) {
                matched.get_or_insert(id);
                same_size &= moving.start == target.start && moving.end == target.end;
                let (lo, hi) = lines[i].get_or_insert(moving.extent(i));
                let (from, to) = target.extent(j);
                *lo = lo.min(from);
                *hi = hi.max(to);
            }
        }
        if target.near < moving.far && target.far > moving.near {
            if target.end <= moving.start {
                before.push((id, target));
            } else if target.start >= moving.end {
                after.push((id, target));
            }
        }
    }
    // A single center line is sufficient for three coincident anchors.
    for (i, line) in lines.into_iter().enumerate() {
        if let Some((lo, hi)) = line
            && lo < hi
            && (!same_size || i == 1)
        {
            let anchor = moving.anchors()[i];
            guides.push(Guide {
                from: orient(axis, anchor, lo),
                to: orient(axis, anchor, hi),
                gap: None,
            });
        }
    }

    before.sort_by(|a, b| b.1.end.total_cmp(&a.1.end));
    after.sort_by(|a, b| a.1.start.total_cmp(&b.1.start));
    // Try the space between neighbors first, then extend a row at either end.
    let mut spacing = |a: Span, b: Span, c: Span, id: Id| {
        let gap = b.start - a.end;
        let top = a.near.max(b.near).max(c.near);
        let bottom = a.far.min(b.far).min(c.far);
        if gap <= 0. || c.start - b.end != gap || top >= bottom {
            return false;
        }
        // Keep the measurements clear of the center guide and the ports.
        let at = top + (bottom - top) * 0.75;
        for (from, to) in [(a.end, b.start), (b.end, c.start)] {
            guides.push(Guide {
                from: orient(axis, from, at),
                to: orient(axis, to, at),
                gap: Some(gap),
            });
        }
        matched = Some(matched.map_or(id, |other| other.min(id)));
        true
    };
    if let (Some(&(a, left)), Some(&(b, right))) = (before.first(), after.first())
        && spacing(left, moving, right, a.min(b))
    {
        return matched;
    }
    if let [(a, near), (b, far), ..] = before.as_slice() {
        spacing(*far, *near, moving, *a.min(b));
    }
    if let [(a, near), (b, far), ..] = after.as_slice() {
        spacing(moving, *near, *far, *a.min(b));
    }
    matched
}

impl Movement {
    pub(super) fn overlay(&self, stage: El, camera: Camera, [w, h]: Point) -> El {
        if self.guides.is_empty() {
            return stage;
        }
        let color = rgb(0xff595e);
        let mut shape = Shape::new();
        let mut labels = el().absolute(0., 0.).size(w, h);
        for guide in &self.guides {
            let [x, y] = camera.screen(guide.from);
            let [u, v] = camera.screen(guide.to);
            let vertical = x == u;
            shape = shape.rect(
                [
                    x.min(u) - 0.5,
                    y.min(v) - 0.5,
                    (u - x).abs() + 1.,
                    (v - y).abs() + 1.,
                ],
                color,
            );
            for [a, b] in [[x, y], [u, v]] {
                if guide.gap.is_some() {
                    let tick = if vertical {
                        [a - 4., b - 0.5, 8., 1.]
                    } else {
                        [a - 0.5, b - 4., 1., 8.]
                    };
                    shape = shape.rect(tick, color);
                } else {
                    for d in [-3., 3.] {
                        shape = shape.line(
                            [a - 3., b - d],
                            [a + 3., b + d],
                            1.,
                            rune::LineCap::Butt,
                            color,
                        );
                    }
                }
            }
            if let Some(gap) = guide.gap {
                let value = format!("{gap:.0}");
                let width = value.len() as f32 * 7. + 10.;
                let (cx, cy) = ((x + u) / 2., (y + v) / 2.);
                let (lx, ly) = if vertical {
                    (cx + 6., cy - 8.)
                } else {
                    (cx - width / 2., cy - 20.)
                };
                labels = labels.child(
                    el().absolute(lx, ly)
                        .size(width, 16.)
                        .radius(3.)
                        .fill(color)
                        .center()
                        .child(mono(value).color(rune::Color::BLACK)),
                );
            }
        }
        stage.child(
            el().key("node-guides")
                .absolute(0., 0.)
                .size(w, h)
                .inert()
                .child(canvas(shape).absolute(0., 0.).size(w, h))
                .child(labels),
        )
    }
}
