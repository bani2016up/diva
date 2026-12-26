use super::{EffectValues, RenderRate, Splitter};
use crate::{EngineError, clock::Clock, control_value_at};
use diva_domain::{
    Controls, Division, Effect, EqBand, Id, NodeKind, Param, Port, Project, Target, Time,
};

/// Only this plot uses a synthetic input. Meters in the workspace inspect the render plan.
#[derive(Clone, Debug)]
pub struct SplitPreview {
    pub input: Vec<f32>,
    pub a: Vec<f32>,
    pub b: Vec<f32>,
    pub sum: Vec<f32>,
    /// Peak error of the double-precision reference sum.
    pub difference: f64,
    /// Peak error of the plotted sum using the actual f32 branch samples.
    pub sample_difference: f32,
    pub matches_input: bool,
    pub precision_loss: bool,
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
        Self::capture_at_rate(project, splitter, blender, time, None)
    }

    /// Resolve timed curves at the live output rate before drawing the 8 kHz comparison.
    pub fn capture_at_rate(
        project: &Project,
        splitter: Id,
        blender: Option<Id>,
        time: Time,
        playback_rate: Option<u32>,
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
            control_value_at(project, Target::Node(splitter, param), time, playback_rate)
                .ok_or_else(invalid)
        };
        let kind = Effect::from_value(value(Param::Effect)?).ok_or_else(invalid)?;
        let mut controls = Controls::new();
        for &key in kind.params() {
            let target = Target::Node(splitter, key);
            let raw = value(key)?;
            let synced = project.synced(target);
            let mut v = key.physical(raw, synced, project.bpm).ok_or_else(invalid)?;
            if key.is_delay_time() {
                if synced {
                    let division = Division::from_fraction(raw).ok_or_else(invalid)?;
                    v = Clock::new(project, RenderRate::Preview.hz())?.delay_ms(division)?;
                }
                // The echo offset determines the size of the preview buffers.
                if !key.spec().accepts(v) {
                    return Err(invalid());
                }
            }
            controls.insert(key, v);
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
                || project
                    .connections
                    .iter()
                    .filter(|c| c.to == id && c.target.is_none())
                    .count()
                    != 2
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
        let rate = RenderRate::Preview.hz();
        // Retain at least half a second after the first echo at slow tempos.
        let frames = if let Some(params) = self.kind.delay_parameters() {
            let left = self.controls[&params.time];
            let right = self.controls[&params.right_time];
            let stereo = diva_domain::DelayStereo::from_value(self.controls[&params.stereo]);
            let millis = match stereo {
                diva_domain::DelayStereo::Linked => left,
                diva_domain::DelayStereo::Dual => left.max(right),
                diva_domain::DelayStereo::PingPong => left + right,
            };
            let tap = (millis * f64::from(rate) / 1000.).round() as usize;
            12_000.max(tap + rate as usize / 2)
        } else if let Some(keys) = self.kind.reverb_keys() {
            let tap = (self.controls[&keys.pre_delay] * f64::from(rate) / 1000.).ceil() as usize;
            12_000.max(tap + rate as usize / 2)
        } else {
            12_000
        };
        let lookahead = if self.kind == Effect::Compressor {
            super::lookahead_frames(self.controls[&Param::CompressorLookahead], rate)
        } else {
            0
        };
        let mut fx = Splitter::prepare(
            RenderRate::Preview,
            self.bands.len(),
            &[self.kind],
            lookahead,
        );
        let mut reference_delay = super::DelayLine::<f32>::new(fx.latency());
        let [gain_a, gain_b] = self.gains.map(|gain| gain as f32);
        let mut plot = SplitPreview {
            input: Vec::with_capacity(frames),
            a: Vec::with_capacity(frames),
            b: Vec::with_capacity(frames),
            sum: Vec::with_capacity(frames),
            difference: 0.,
            sample_difference: 0.,
            matches_input: false,
            precision_loss: false,
        };
        for frame in 0..frames {
            let seconds = frame as f32 / rate as f32;
            let phase = std::f32::consts::TAU * 65.41 * seconds;
            let wave = phase.sin()
                + 0.42 * (phase * 3.).sin()
                + 0.21 * (phase * 7.).sin()
                + 0.09 * (phase * 15.).sin();
            let input = 0.45 * wave * (seconds / 0.008).min(1.) * (-seconds / 0.16).exp();
            let (a, b) = fx.process([input; 2], self.kind, self, self.bypass);
            let input = reference_delay.delay(input, fx.latency());
            // Keep the double-precision reference, but plot the renderer's two
            // f32 sends. Recomputing B in f64 can hide cancellation in the pair.
            let remainder = f64::from(input) - f64::from(a[0]);
            let reference = f64::from(a[0]) * self.gains[0] + remainder * self.gains[1];
            let sample = a[0] * gain_a + b[0] * gain_b;
            // Reject invalid samples before max() can silently discard a NaN.
            if !a.into_iter().chain(b).all(f32::is_finite)
                || !sample.is_finite()
                || !reference.is_finite()
            {
                return Err(EngineError::NonFinitePreview);
            }
            plot.input.push(input);
            plot.a.push(a[0]);
            plot.b.push(b[0]);
            plot.sum.push(sample);
            plot.difference = plot.difference.max((reference - f64::from(input)).abs());
            plot.sample_difference = plot.sample_difference.max((sample - input).abs());
        }
        // Both the reference law and the live renderer's reconstruction
        // tolerance must hold. At unity no Send edit can explain a mismatch.
        let reference_matches = plot.difference < 1e-10;
        plot.matches_input = reference_matches && plot.sample_difference < 1e-6;
        plot.precision_loss = !plot.matches_input && (reference_matches || self.gains == [1., 1.]);
        Ok(plot)
    }
}
