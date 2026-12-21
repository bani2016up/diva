//! Capture the canvas location before the pointer moves into the node chooser.

use super::geometry::{ceil, floor, nearest};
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
        .absolute(0., 0.)
        .size(w, h)
        .on_pointer_move_local(|s: &mut Workspace, p, tx| {
            s.canvas.pointer = Some([p.x, p.y]);
            tx.live_only();
        })
        .on_secondary_press_local(|s: &mut Workspace, p, tx| {
            let point = [p.x, p.y];
            if !p.pressing && s.can_insert(tx) && s.empty_canvas(point) {
                s.add_menu(Some(point), tx);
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
            && !Routes::new(self.project(), &geometry, camera).contains(point, camera)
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
        self.add_menu(Some(point), tx);
        tx.focus("add-osc", true);
        true
    }
}

#[derive(Clone, Copy)]
pub(super) struct Insertion {
    center: [f32; 2],
}

impl Insertion {
    pub(super) fn new(point: [f32; 2], canvas: &Canvas) -> Self {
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
        // If a node is larger than the viewport keep its title and drag handle visible.
        let (left, top) = (ceil(left), ceil(top));
        let right = floor(right - w).max(left);
        let bottom = floor(bottom - h).max(top);
        let x = nearest(self.center[0] - w / 2.).clamp(left, right);
        let y = nearest(self.center[1] - h / 2.).clamp(top, bottom);
        let geometry = Geometry::new(project);
        let obstacles = geometry.nodes.values().chain(geometry.groups.values());
        let overlaps =
            |x: f32, y: f32, r: &Rect| x < r.x + r.w && x + w > r.x && y < r.y + r.h && y + h > r.y;
        // Nudge only to an adjacent free edge. A crowded view must not send
        // the new node out of sight or trigger a global Fit.
        let gap = 12.;
        let [left, top] = obstacles
            .clone()
            .filter(|r| overlaps(x, y, r))
            .flat_map(|r| {
                [
                    [floor(r.x - w - gap), y],
                    [ceil(r.x + r.w + gap), y],
                    [x, floor(r.y - h - gap)],
                    [x, ceil(r.y + r.h + gap)],
                ]
            })
            .filter(|&[u, v]| {
                (left..=right).contains(&u)
                    && (top..=bottom).contains(&v)
                    && !obstacles.clone().any(|r| overlaps(u, v, r))
            })
            .min_by(|a, b| {
                let distance = |p: &[f32; 2]| (p[0] - x).hypot(p[1] - y);
                distance(a).total_cmp(&distance(b))
            })
            .unwrap_or([x, y]);
        node.x = f64::from(left);
        node.y = f64::from(top);
        node
    }
}
