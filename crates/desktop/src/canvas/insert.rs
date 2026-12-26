//! Capture the canvas location before the pointer moves into the node chooser.

use super::geometry::{CELL, ceil, floor, nearest};
use super::{Canvas, Geometry, Rect, routing::Routes};
use crate::Workspace;
use diva_domain::{Node, Project};
use rune::{El, Key, KeyEvent, Mods, Tx, el};

#[cfg(test)]
mod tests;

const BACKGROUND: &str = "canvas-background";

// Rune sends secondary presses up the hit element's ancestor chain. Keep the
// background a sibling of the editors so unhandled clicks cannot bubble to it.
pub(super) fn background([w, h]: [f32; 2]) -> El {
    el().key(BACKGROUND)
        .role("group")
        .label("Node canvas. Right-click or press Shift+A to add a node.")
        .absolute(0., 0.)
        .size(w, h)
        .on_pointer_move_local(|s: &mut Workspace, p, tx| {
            s.canvas.pointer = Some([p.x, p.y]);
            tx.live_only();
        })
        .on_secondary_press_local(|s: &mut Workspace, p, tx| {
            let point = [p.x, p.y];
            if !p.pressing && s.can_insert(tx) && s.empty_canvas(point) {
                s.open_library(point, tx);
            }
        })
}

impl Workspace {
    fn can_insert(&self, tx: &Tx) -> bool {
        !tx.text_focused()
            && self.preview.is_none()
            && self.canvas.pan_start.is_none()
            && !self.canvas.routing.connecting()
    }

    fn empty_canvas(&self, point: [f32; 2]) -> bool {
        let camera = self.canvas.camera();
        let [x, y] = camera.world(point);
        let geometry = Geometry::new(self.project());
        // In Pan mode nodes pass presses through. Wires are drawn on a single layer.
        !geometry
            .nodes
            .values()
            .chain(geometry.groups.values())
            .any(|r| x >= r.x && x <= r.x + r.w && y >= r.y && y <= r.y + r.h)
            && !Routes::new(self.project(), &geometry, camera, None).contains(point, camera)
    }

    pub fn add_node_key(&mut self, event: &KeyEvent, tx: &mut Tx) -> bool {
        if event.mods != Mods::SHIFT
            || !matches!(&event.key, Key::Text(s) if s.eq_ignore_ascii_case("a")
                || tx.physical_key() == Some(rune::PhysicalKeyCode::KeyA))
            || !self.can_insert(tx)
            || self.pointer_held.get()
            || tx
                .focused()
                .is_some_and(|key| key.starts_with("roll-") || key.starts_with("stem-"))
        {
            return false;
        }
        let [w, h] = self.canvas.size.get();
        let point = self
            .canvas
            .pointer
            .filter(|&p| tx.hovered() == Some(BACKGROUND) && self.empty_canvas(p))
            .unwrap_or([w / 2., h / 2.]);
        self.open_library(point, tx);
        true
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Insertion {
    center: [f32; 2],
}

impl Insertion {
    pub(crate) fn new(point: [f32; 2], canvas: &Canvas) -> Self {
        Self {
            center: canvas.camera().world(point),
        }
    }

    pub(super) fn place(self, mut node: Node, project: &Project, canvas: &Canvas) -> Node {
        let Rect { w, h, .. } = Rect::node(&node, 0);
        // The window can resize while choosing a type. Keep the captured world
        // point, but clamp it against the current canvas.
        let camera = canvas.camera();
        let [width, height] = canvas.size.get();
        let [left, top] = camera.world([8., 8.]);
        let [right, bottom] = camera.world([width - 8., height - 8.]);
        let left = ceil(left);
        // Reserve a whole cell for the title when possible. At extreme
        // zoom the closest half step keeps part of the title within reach.
        let top = if ceil(top) + CELL > bottom {
            nearest(top)
        } else {
            ceil(top)
        };
        let right = floor(right - w).max(left);
        let bottom = floor(bottom - h).max(top);
        let x = nearest(self.center[0] - w / 2.).clamp(left, right);
        let y = nearest(self.center[1] - h / 2.).clamp(top, bottom);
        let geometry = Geometry::new(project);
        // A node's top-left corner cannot lie inside these open intervals.
        // Round outwards so the interval endpoints are legal grid positions.
        let gap = 12.;
        let mut blocked: Vec<_> = geometry
            .nodes
            .values()
            .chain(geometry.groups.values())
            .map(|r| Blocked {
                left: floor(r.x - w - gap),
                right: ceil(r.x + r.w + gap),
                top: floor(r.y - h - gap),
                bottom: ceil(r.y + r.h + gap),
            })
            .filter(|r| r.left < right && r.right > left && r.top < bottom && r.bottom > top)
            .collect();
        let mut position = [x, y];
        if blocked
            .iter()
            .any(|r| r.crosses(x) && r.top < y && y < r.bottom)
        {
            // The nearest free column is either the requested column or a
            // boundary. Different obstacles can determine the two coordinates.
            let mut columns = vec![x];
            for r in &blocked {
                columns.extend([r.left, r.right]);
            }
            columns.sort_unstable_by(f32::total_cmp);
            columns.dedup();
            blocked.sort_unstable_by(|a, b| a.top.total_cmp(&b.top));
            let mut best = f32::INFINITY;
            for u in columns.into_iter().filter(|u| (left..=right).contains(u)) {
                let mut consider = |v| {
                    let distance = (u + w / 2. - self.center[0]).hypot(v + h / 2. - self.center[1]);
                    if distance < best {
                        position = [u, v];
                        best = distance;
                    }
                };
                // Scan the free vertical spans once per column. If none fit
                // anywhere, keep the clamped target and the current camera.
                let mut start = top;
                for r in blocked.iter().filter(|r| r.crosses(u)) {
                    if start <= r.top {
                        consider(y.clamp(start, r.top));
                    }
                    start = start.max(r.bottom);
                }
                if start <= bottom {
                    consider(y.max(start));
                }
            }
        }
        let [left, top] = position;
        node.x = f64::from(left);
        node.y = f64::from(top);
        node
    }
}

struct Blocked {
    left: f32,
    right: f32,
    top: f32,
    bottom: f32,
}

impl Blocked {
    fn crosses(&self, x: f32) -> bool {
        self.left < x && x < self.right
    }
}
