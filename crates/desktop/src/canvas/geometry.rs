//! Geometry is computed in world coordinates before a single uniform camera transform.

use super::Camera;
use diva_domain::{Connection, Effect, Group, Id, Node, NodeKind, Port, Project};
use std::collections::BTreeMap;

// The dots and frame extents use whole cells. Half steps let the centers
// of odd- and even-height frames share a row without moving their ports.
pub(super) const CELL: f32 = 24.;
pub(crate) const MIDI_FIRST: f32 = 92.;
pub(crate) const MIDI_STEP: f32 = 44.;
pub(super) const STEP: f32 = CELL / 2.;
pub(super) const MODULATION_ROW: f32 = 34.;

pub(super) fn nearest(value: f32) -> f32 {
    (value / STEP).round() * STEP
}

pub(super) fn ceil(value: f32) -> f32 {
    (value / STEP).ceil() * STEP
}

pub(super) fn floor(value: f32) -> f32 {
    (value / STEP).floor() * STEP
}

// Keep the manifest's precision until the editor has established its initial revision.
pub(crate) fn align_positions(project: &mut Project) {
    let step = f64::from(STEP);
    for node in &mut project.nodes {
        node.x = (node.x / step).round() * step;
        node.y = (node.y / step).round() * step;
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

/// Shared center of the bus label and its connection target.
pub(crate) fn vst_row(index: u32) -> f32 {
    120. + CELL * index as f32
}

impl Rect {
    pub(super) fn union(self, other: Self) -> Self {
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
            NodeKind::Lfo => (252., 204.),
            NodeKind::Instrument if node.sampler.is_some() => (504., 432.),
            NodeKind::Instrument if node.synth.is_some() => (260., 216.),
            NodeKind::Instrument => (
                260.,
                node.vst_instrument
                    .as_ref()
                    .map_or(180., |v| vst_row(v.outputs.len() as u32)),
            ),
            NodeKind::AudioPlayer => (384., 274.),
            #[cfg(feature = "registry-fixtures")]
            NodeKind::ModulationFixture { .. } => (168., 96.),
            NodeKind::MidiCombiner => (222., 162.),
            NodeKind::Arpeggiator if node.legacy_arpeggiator() => (198., 162.),
            NodeKind::Arpeggiator => (448., 332.),
            NodeKind::EnvelopeFollower => (264., 192.),
            NodeKind::Effect(Effect::Utility) => (510., 160.),
            NodeKind::Effect(Effect::ConvolutionReverb) => (408., 288.),
            NodeKind::Effect(Effect::AutoFilter) => (300., 198.),
            NodeKind::Effect(Effect::MultibandDynamics) => (312., 192.),
            NodeKind::Effect(Effect::Compressor | Effect::Gate | Effect::DrumGate) => (170., 146.),
            NodeKind::Effect(Effect::Tremolo | Effect::AutoPan) => (216., 146.),
            NodeKind::Effect(Effect::Vocoder) => (312., 222.),
            NodeKind::Effect(_) => (150., 146.),
            NodeKind::VstEffect => (232., 108.),
            NodeKind::Master => (190., 275. + 24. * inputs.saturating_sub(3) as f32),
            NodeKind::Splitter if node.midi_split.enabled => (
                336.,
                MIDI_FIRST + node.midi_split.groups.len() as f32 * MIDI_STEP + 27.,
            ),
            NodeKind::Splitter => (324., 196.),
            NodeKind::Blender => (202., 196. + 42. * inputs.saturating_sub(2) as f32),
        };
        let extent = |value: f32| (value / CELL).ceil() * CELL;
        Self {
            x: node.x as f32,
            y: node.y as f32,
            w: extent(w),
            h: extent(h),
        }
    }

    pub(super) fn output_y(self, node: &Node, port: Port) -> f32 {
        match port {
            Port::Out if node.kind == NodeKind::Lfo => self.y + 92.,
            Port::Out => self.y + self.h / 2.,
            Port::VstBus(_) => self.y + vst_row(node.vst_bus(port).expect("validated bus").index),
            Port::A => self.y + 36. + (self.h - 37.) * 0.25,
            Port::B => self.y + 36. + (self.h - 37.) * 0.75,
            Port::MidiGroup(_) | Port::Remainder => {
                let groups = &node.midi_split.groups;
                let index = groups
                    .iter()
                    .position(|g| Port::MidiGroup(g.id) == port)
                    .unwrap_or(groups.len());
                self.y + MIDI_FIRST + index as f32 * MIDI_STEP
            }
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
            .clamp(f32::EPSILON, limit);
        Camera {
            x: (w - self.w * zoom) / 2. - self.x * zoom,
            y: 18. + (h - 22. - self.h * zoom) / 2. - self.y * zoom,
            zoom,
        }
    }
}

pub struct Geometry<'a> {
    pub nodes: BTreeMap<Id, Rect>,
    pub groups: BTreeMap<Id, Rect>,
    inputs: BTreeMap<Id, Vec<&'a Connection>>,
    modulation: BTreeMap<Id, Vec<&'a Connection>>,
}

impl<'a> Geometry<'a> {
    pub fn new(project: &'a Project) -> Self {
        let mut inputs: BTreeMap<_, Vec<_>> = BTreeMap::new();
        let mut modulation: BTreeMap<_, Vec<_>> = BTreeMap::new();
        let mut destinations = BTreeMap::<Id, usize>::new();
        for edge in &project.connections {
            let list = if edge.target.is_some() {
                *destinations.entry(edge.from).or_default() += 1;
                &mut modulation
            } else {
                &mut inputs
            };
            list.entry(edge.to).or_default().push(edge);
        }
        let nodes: BTreeMap<_, _> = project
            .nodes
            .iter()
            .map(|n| {
                let mut rect = Rect::node(n, inputs.get(&n.id).map_or(0, Vec::len));
                if n.kind == NodeKind::Lfo {
                    let rows = destinations.get(&n.id).copied().unwrap_or_default();
                    rect.h +=
                        rows.saturating_sub(1) as f32 * crate::processors::LFO_DESTINATION_HEIGHT;
                }
                (n.id, rect)
            })
            .collect();
        // Sockets and channel rows share a visual order. A tie keeps the
        // project's connection order, including during a drag preview.
        let height = |edge: &Connection| {
            nodes[&edge.from].output_y(project.node(edge.from).unwrap(), edge.port)
        };
        for incoming in inputs.values_mut() {
            incoming.sort_by(|a, b| height(a).total_cmp(&height(b)));
        }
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
        Self {
            nodes,
            groups,
            inputs,
            modulation,
        }
    }

    pub(super) fn incoming(&self, node: Id) -> &[&'a Connection] {
        self.inputs.get(&node).map_or(&[], Vec::as_slice)
    }

    pub(super) fn modulation(&self, node: Id) -> &[&'a Connection] {
        self.modulation.get(&node).map_or(&[], Vec::as_slice)
    }

    fn node_extent(&self, id: Id) -> Rect {
        let mut frame = self.nodes[&id];
        frame.h += MODULATION_ROW * self.modulation(id).len() as f32;
        frame
    }

    pub fn overview(&self, size: [f32; 2]) -> Camera {
        let bounds = self
            .nodes
            .keys()
            .map(|&id| self.node_extent(id))
            .chain(self.groups.values().copied())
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
        let node = project.node(id)?;
        let frame = self.node_extent(id);
        if node.kind == NodeKind::Splitter {
            for blender in project.nodes.iter().filter(|n| n.kind == NodeKind::Blender) {
                if crate::processors::direct_splitter(project, blender.id) == Some(id) {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::canvas::dot_spacing;

    #[test]
    fn zoom_only_thins_dots_at_a_distance() {
        for zoom in [1., 1.75, 2., 2.4, 12.] {
            assert_eq!(dot_spacing(zoom), 24. * zoom);
        }
        assert_eq!(dot_spacing(0.5), 24.);
        assert_eq!(dot_spacing(0.125), 24.);
    }

    #[test]
    fn painted_dots_follow_the_panned_origin_without_zoom_subdivisions() {
        for zoom in [1., 2., 2.4] {
            let camera = Camera {
                x: -17.,
                y: 26.,
                zoom,
            };
            let mut ws = crate::Workspace::default();
            ws.canvas.manual = Some(camera);
            let mut rt =
                crate::application_for(ws).headless_runtime((960., 720.), rune::Env::new(true, 2.));
            rt.frame(0.);
            let image = rt.capture_subtree_pixels("canvas").unwrap();
            let pixels = image.rgba();
            let has_dot = |world| {
                let [x, y] = camera.screen(world).map(|p| (p * 2.).round() as usize);
                let i = (y * image.size().0 as usize + x) * 4;
                pixels[i] > 12
            };
            assert!(has_dot([48., 48.]), "{zoom}");
            assert!(has_dot([72., 48.]), "{zoom}");
            assert!(has_dot([48., 72.]), "{zoom}");
            assert!(!has_dot([60., 48.]), "{zoom}");
            assert!(!has_dot([48., 60.]), "{zoom}");
        }
    }

    #[test]
    fn extents_include_the_final_input_before_rounding() {
        for (kind, width, heights) in [
            (NodeKind::Master, 192., [288., 288., 312.]),
            (NodeKind::Blender, 216., [216., 240., 288.]),
        ] {
            let node = Node::new(kind, "Test", -24., 48.);
            for (inputs, height) in (2..=4).zip(heights) {
                let r = Rect::node(&node, inputs);
                assert_eq!([r.x, r.y, r.w, r.h], [-24., 48., width, height]);
            }
        }
    }

    #[test]
    fn example_frames_fit_the_grid_without_new_overlaps() {
        for name in ["Night Drive", "First Light"] {
            let ws = crate::Workspace::demo(name);
            assert_eq!(ws.project().name, name, "{:?}", ws.notice);
            let geometry = Geometry::new(ws.project());
            for edge in &ws.project().connections {
                if ws.project().node(edge.from).unwrap().kind == NodeKind::Oscillator
                    && ws.project().node(edge.to).unwrap().kind == NodeKind::Instrument
                {
                    let a = geometry.nodes[&edge.from];
                    let b = geometry.nodes[&edge.to];
                    assert_eq!(a.y + a.h / 2., b.y + b.h / 2., "{name} MIDI ports");
                }
            }
            for (i, a) in geometry.nodes.values().enumerate() {
                assert_eq!([a.x % 12., a.y % 12., a.w % 24., a.h % 24.], [0.; 4]);
                for b in geometry.nodes.values().take(i) {
                    assert!(
                        a.x + a.w <= b.x
                            || b.x + b.w <= a.x
                            || a.y + a.h <= b.y
                            || b.y + b.h <= a.y,
                        "{name}: {a:?} overlaps {b:?}"
                    );
                }
            }
        }
    }
}
