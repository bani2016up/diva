//! Geometry is computed in world coordinates before a single uniform camera transform.

use super::Camera;
use diva_domain::{Effect, Group, Id, Node, NodeKind, Port, Project};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    fn union(self, other: Self) -> Self {
        let x = self.x.min(other.x);
        let y = self.y.min(other.y);
        Self {
            x,
            y,
            w: (self.x + self.w).max(other.x + other.w) - x,
            h: (self.y + self.h).max(other.y + other.h) - y,
        }
    }

    pub fn node(node: &Node, inputs: usize) -> Self {
        let (w, h) = match node.kind {
            NodeKind::Oscillator => (496., 310.),
            NodeKind::Instrument => (260., 180.),
            NodeKind::MidiCombiner => (222., 162.),
            NodeKind::Arpeggiator => (198., 162.),
            NodeKind::Effect(Effect::Compressor) => (170., 146.),
            NodeKind::Effect(_) => (150., 146.),
            NodeKind::Master => (190., 275. + 24. * inputs.saturating_sub(3) as f32),
            NodeKind::Splitter => (324., 196.),
            NodeKind::Blender => (202., 196. + 42. * inputs.saturating_sub(2) as f32),
        };
        Self {
            x: node.x as f32,
            y: node.y as f32,
            w,
            h,
        }
    }

    fn group(self, group: &Group) -> Self {
        Self {
            x: self.x - 22.,
            y: self.y - 39.,
            w: self.w + 44. + group.right as f32,
            h: self.h + 55. + group.bottom as f32,
        }
    }

    pub fn camera(self, [w, h]: [f32; 2], limit: f32) -> Camera {
        let margin = (w * 0.035).clamp(24., 90.);
        let zoom = ((w - 2. * margin) / self.w)
            .min((h - 40.) / self.h)
            .clamp(0.001, limit);
        Camera {
            x: (w - self.w * zoom) / 2. - self.x * zoom,
            y: 18. + (h - 22. - self.h * zoom) / 2. - self.y * zoom,
            zoom,
        }
    }
}

pub struct Geometry {
    pub nodes: BTreeMap<Id, Rect>,
    pub groups: BTreeMap<Id, Rect>,
}

impl Geometry {
    pub fn new(project: &Project) -> Self {
        let mut counts = BTreeMap::new();
        for edge in &project.connections {
            *counts.entry(edge.to).or_insert(0) += 1;
        }
        let nodes: BTreeMap<_, _> = project
            .nodes
            .iter()
            .map(|n| (n.id, Rect::node(n, *counts.get(&n.id).unwrap_or(&0))))
            .collect();
        let groups = project
            .groups
            .iter()
            .filter_map(|group| {
                let frame = group
                    .members
                    .iter()
                    .filter_map(|id| nodes.get(id).copied())
                    .reduce(Rect::union)?;
                Some((group.id, frame.group(group)))
            })
            .collect();
        Self { nodes, groups }
    }

    pub fn overview(&self, size: [f32; 2]) -> Camera {
        let bounds = self
            .nodes
            .values()
            .chain(self.groups.values())
            .copied()
            .reduce(Rect::union)
            .expect("A validated project contains Master");
        let mut camera = bounds.camera(size, 1.3);
        if self.nodes.len() == 1 {
            camera.x += size[0] * 0.22;
        }
        camera
    }

    pub fn focus(&self, project: &Project, id: Id, size: [f32; 2]) -> Option<Camera> {
        if let Some(frame) = self.groups.get(&id) {
            return Some(frame.camera(size, 2.4));
        }
        let frame = self.nodes.get(&id)?;
        if project.node(id)?.kind == NodeKind::Splitter {
            for blender in project.nodes.iter().filter(|n| n.kind == NodeKind::Blender) {
                let inputs: Vec<_> = project
                    .connections
                    .iter()
                    .filter(|edge| edge.to == blender.id)
                    .collect();
                if inputs.len() == 2
                    && [Port::A, Port::B].iter().all(|port| {
                        inputs
                            .iter()
                            .any(|edge| edge.from == id && edge.port == *port)
                    })
                {
                    let pair = frame.union(self.nodes[&blender.id]).camera(size, 1.85);
                    if pair.zoom >= 1. {
                        return Some(pair);
                    }
                }
            }
        }
        Some(frame.camera(size, 2.4))
    }
}
