use super::{EffectValues, Splitter};
use crate::EngineError;
use diva_domain::{Controls, Effect, EqBand, Id, NodeKind, Param, Port, Project, Target, Time};

/// Only this plot uses a synthetic input. Meters in the workspace inspect the render plan.
#[derive(Clone, Debug)]
pub struct SplitPreview {
    pub input: Vec<f32>,
    pub a: Vec<f32>,
    pub b: Vec<f32>,
    pub sum: Vec<f32>,
    pub difference: f64,
    pub matches_input: bool,
}

/// All inputs to one synthetic comparison. The editor caches by these values,
/// so inactive processors and unrelated project edits cannot invalidate a plot.
#[derive(Clone, Debug, PartialEq)]
pub struct SplitPreviewSettings {
    kind: Effect,
    bypass: bool,
    controls: Controls,
    bands: Vec<EqBand>,
    gains: [f64; 2],
}

impl EffectValues for &SplitPreviewSettings {
    fn value(self, key: Param) -> f64 {
        self.controls[&key]
    }
    fn band(self, index: usize, key: Param) -> f64 {
        self.bands[index].controls[&key]
    }
}

pub fn splitter_preview(
    project: &Project,
    splitter: Id,
    blender: Option<Id>,
    time: Time,
) -> Result<SplitPreview, EngineError> {
    SplitPreviewSettings::capture(project, splitter, blender, time)?.render()
}

impl SplitPreviewSettings {
    pub fn capture(
        project: &Project,
        splitter: Id,
        blender: Option<Id>,
        time: Time,
    ) -> Result<Self, EngineError> {
        let invalid = || {
            EngineError::Project(diva_domain::Error::Invalid(
                "Choose a Splitter with a direct Blender pair",
            ))
        };
        let node = project
            .node(splitter)
            .filter(|n| n.kind == NodeKind::Splitter)
            .ok_or_else(invalid)?;
        let value = |param| {
            project
                .value(Target::Node(splitter, param), time)
                .ok_or_else(invalid)
        };
        let kind = *Effect::ALL
            .get(value(Param::Effect)? as usize)
            .ok_or_else(invalid)?;
        let mut controls = Controls::new();
        for &key in kind.params() {
            controls.insert(key, value(key)?);
        }
        let mut bands = Vec::new();
        if kind == Effect::Eq {
            for band in &node.bands {
                let mut controls = Controls::new();
                for &key in EqBand::PARAMS {
                    let v = project
                        .value(Target::Band(splitter, band.id, key), time)
                        .ok_or_else(invalid)?;
                    controls.insert(key, v);
                }
                bands.push(EqBand {
                    id: band.id,
                    controls,
                });
            }
        }
        let bypass = value(Param::Bypass)? == 1.;
        let gains = if let Some(id) = blender {
            if project.node(id).map(|n| n.kind) != Some(NodeKind::Blender)
                || project.connections.iter().filter(|c| c.to == id).count() != 2
            {
                return Err(invalid());
            }
            let gain = |port| {
                let edge = project
                    .connections
                    .iter()
                    .find(|c| c.to == id && c.from == splitter && c.port == port)
                    .ok_or_else(invalid)?;
                let db = project
                    .value(Target::Connection(edge.id, Param::Send), time)
                    .ok_or_else(invalid)?;
                Ok::<_, EngineError>(10f64.powf(db / 20.))
            };
            [gain(Port::A)?, gain(Port::B)?]
        } else {
            [1., 1.]
        };
        Ok(Self {
            kind,
            bypass,
            controls,
            bands,
            gains,
        })
    }

    /// Only complete, finite traces can participate in the comparison.
    pub fn render(&self) -> Result<SplitPreview, EngineError> {
        const RATE: u32 = 8000;
        const N: usize = 12000;
        let mut fx = Splitter::new(RATE, self.bands.len());
        let mut plot = SplitPreview {
            input: Vec::with_capacity(N),
            a: Vec::with_capacity(N),
            b: Vec::with_capacity(N),
            sum: Vec::with_capacity(N),
            difference: 0.,
            matches_input: false,
        };
        for frame in 0..N {
            let seconds = frame as f32 / RATE as f32;
            let phase = std::f32::consts::TAU * 65.41 * seconds;
            let wave = phase.sin()
                + 0.42 * (phase * 3.).sin()
                + 0.21 * (phase * 7.).sin()
                + 0.09 * (phase * 15.).sin();
            let input = 0.45 * wave * (seconds / 0.008).min(1.) * (-seconds / 0.16).exp();
            let (a, b) = fx.process([input; 2], self.kind, self, self.bypass);
            // Use the documented double-precision preview law independently of device quantization.
            let remainder = f64::from(input) - f64::from(a[0]);
            let sum = f64::from(a[0]) * self.gains[0] + remainder * self.gains[1];
            // The weighted sum may be finite in f64 but overflow the f32 trace.
            // Reject invalid samples before max() can silently discard a NaN.
            let sample = sum as f32;
            if !a.into_iter().chain(b).all(f32::is_finite) || !sample.is_finite() {
                return Err(EngineError::NonFinitePreview);
            }
            plot.input.push(input);
            plot.a.push(a[0]);
            plot.b.push(b[0]);
            plot.sum.push(sample);
            plot.difference = plot.difference.max((sum - f64::from(input)).abs());
        }
        plot.matches_input = plot.difference < 1e-10;
        Ok(plot)
    }
}
