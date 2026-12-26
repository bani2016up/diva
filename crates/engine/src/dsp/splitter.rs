//! Processor and delay storage are prepared on the control thread.
//! A selector change at a sample boundary only resets wet state.
use super::{
    AutoFilterResponse, DelayLine, EffectUnit, EffectValues, Frame, MultibandReading, RenderRate,
    SaturatorReading, compressor_lookahead, lookahead_frames,
};
use diva_domain::{Effect, Node, NodeKind, Param, Project, Target};

/// The two rhythmic modes share one clock. Their saved selector and controls
/// stay distinct. The internal slot follows Tremolo for both.
fn processor_kind(effect: Effect) -> Effect {
    match effect {
        Effect::AutoPan => Effect::Tremolo,
        _ => effect,
    }
}

/// Include every possible stepped selection, even under a manual override.
/// An invalid selector returns None because same_schedule can inspect unchecked edits.
pub(crate) fn split_choices(p: &Project, node: &Node) -> Option<Vec<Effect>> {
    if node.kind != NodeKind::Splitter {
        return None;
    }
    node.controls.get(&Param::Effect)?;
    let mut needed = Effect::SPLITTER.map(|fx| fx.info().warm);
    for value in selector_values(p, node) {
        let slot = processor_kind(Effect::from_value(value)?).selector()?;
        needed[slot] = true;
    }
    Some(
        Effect::SPLITTER
            .into_iter()
            .zip(needed)
            .filter_map(|(fx, yes)| yes.then_some(fx))
            .collect(),
    )
}

pub(super) fn selector_values<'a>(
    p: &'a Project,
    node: &'a Node,
) -> impl Iterator<Item = f64> + 'a {
    node.controls
        .get(&Param::Effect)
        .copied()
        .into_iter()
        .chain(
            p.curve(Target::Node(node.id, Param::Effect))
                .into_iter()
                .flat_map(|curve| {
                    [Some(curve.base), curve.override_value]
                        .into_iter()
                        .flatten()
                        .chain(curve.points.iter().map(|point| point.value))
                }),
        )
}

/// At a block boundary each new processor is swapped with the retired unit.
/// The retired score carries removed processors back to the control thread.
pub(crate) struct SplitChange {
    slot: usize,
    unit: Option<EffectUnit>,
}

impl SplitChange {
    pub fn prepare(before: &[Effect], after: &[Effect], rate: u32, bands: usize) -> Vec<Self> {
        Effect::SPLITTER
            .into_iter()
            .enumerate()
            .filter_map(|(slot, effect)| {
                if effect.info().warm || before.contains(&effect) == after.contains(&effect) {
                    return None;
                }
                Some(Self {
                    slot,
                    unit: after
                        .contains(&effect)
                        .then(|| EffectUnit::new(effect, rate, bands)),
                })
            })
            .collect()
    }
}

pub(crate) struct Splitter {
    effects: Box<[Option<EffectUnit>]>,
    current: Option<Effect>,
    alignment: DelayLine<[Frame; 2]>,
}

impl Splitter {
    pub fn for_node(p: &Project, node: &Node, rate: u32) -> Self {
        let choices = split_choices(p, node).expect("validated Splitter");
        let look = compressor_lookahead(p, node).expect("validated Compressor lookahead");
        Self::prepare(
            RenderRate::Audio(rate),
            node.bands.len(),
            &choices,
            lookahead_frames(look as f64, rate),
        )
    }

    pub(super) fn prepare(
        output: RenderRate,
        bands: usize,
        choices: &[Effect],
        lookahead: usize,
    ) -> Self {
        let mut effects: Box<[_]> = std::iter::repeat_with(|| None)
            .take(Effect::SPLITTER.len())
            .collect();
        let mut latency = 0;
        for &choice in choices {
            let kind = processor_kind(choice);
            let fx = EffectUnit::prepare(kind, output, bands, lookahead);
            latency = latency.max(fx.latency());
            effects[kind.selector().expect("registered Splitter effect")] = Some(fx);
        }
        Self {
            effects,
            current: None,
            alignment: DelayLine::new(latency),
        }
    }

    #[cfg(test)]
    pub(crate) fn prepared(&self, kind: Effect) -> bool {
        processor_kind(kind)
            .selector()
            .is_some_and(|slot| self.effects[slot].is_some())
    }

    pub fn update(&mut self, changes: &mut [SplitChange]) {
        for change in changes {
            std::mem::swap(&mut self.effects[change.slot], &mut change.unit);
            if self.current.map(processor_kind).and_then(Effect::selector) == Some(change.slot) {
                self.current = None;
            }
        }
    }

    pub fn update_eq(&mut self, change: &mut super::EqChange) {
        self.effects[Effect::Eq.selector().expect("registered EQ")]
            .as_mut()
            .expect("warm EQ")
            .update_eq(change);
    }

    pub fn aligned_input(&self, input: Frame) -> Frame {
        if self.latency() == 0 {
            input
        } else {
            self.alignment.tap(self.latency())[0]
        }
    }

    pub fn eq_movement(&self, index: usize) -> f64 {
        self.effects[Effect::Eq.selector().expect("registered EQ")]
            .as_ref()
            .expect("warm EQ")
            .eq_movement(index)
    }

    pub fn latency(&self) -> usize {
        self.alignment.len()
    }

    pub fn saturator(&self) -> Option<SaturatorReading> {
        let slot = (self.current == Some(Effect::Saturator))
            .then(|| Effect::Saturator.selector().unwrap())?;
        self.effects[slot].as_ref()?.saturator()
    }

    pub fn auto_filter(&self) -> Option<AutoFilterResponse> {
        self.effects[self.current?.selector()?]
            .as_ref()?
            .auto_filter()
    }

    pub fn multiband(&self) -> Option<MultibandReading> {
        self.effects[self.current?.selector()?]
            .as_ref()?
            .multiband()
    }

    pub fn reset(&mut self) {
        self.reset_wet();
        self.alignment.reset();
    }

    pub(crate) fn reset_on_loop(&mut self) {
        if self
            .current
            .is_none_or(|kind| kind.rhythm_parameters().is_none())
        {
            self.reset();
        }
    }

    pub(crate) fn wrap_wet(&mut self) {
        if !self.current.is_some_and(super::preserve_wet_on_wrap) {
            self.reset_wet();
        }
    }

    fn reset_wet(&mut self) {
        self.current = None;
    }

    pub fn process(
        &mut self,
        input: Frame,
        kind: Effect,
        controls: impl EffectValues,
        bypass: bool,
    ) -> (Frame, Frame) {
        self.process_keyed(input, None, kind, controls, bypass)
    }

    pub fn gate(&self) -> Option<super::GateReading> {
        let slot = self.current?.selector()?;
        self.effects[slot].as_ref()?.gate()
    }

    pub fn compressor_gain(&self) -> Option<f32> {
        let slot = self.current?.selector()?;
        self.effects[slot].as_ref()?.compressor_gain()
    }

    pub fn process_keyed(
        &mut self,
        input: Frame,
        sidechain: Option<Frame>,
        kind: Effect,
        controls: impl EffectValues,
        bypass: bool,
    ) -> (Frame, Frame) {
        let prepared = processor_kind(kind);
        let fx = self.effects[prepared.selector().expect("validated Splitter selector")]
            .as_mut()
            .expect("prepared Splitter choice");
        if self.current.map(processor_kind) != Some(prepared) {
            fx.reset_wet();
        }
        self.current = Some(kind);
        fx.kind = kind;

        // All choices share one aligned input. Shorter processors receive
        // earlier input samples to make up the difference in technical delay.
        let latency = self.alignment.len();
        let pad = latency - fx.latency();
        let pair = [input, sidechain.unwrap_or_default()];
        let [source, key] = if pad == 0 {
            pair
        } else {
            self.alignment.tap(pad)
        };
        let [aligned, _] = self.alignment.delay(pair, latency);
        let a = fx.process_aligned(source, aligned, sidechain.map(|_| key), controls, bypass);
        (a, [aligned[0] - a[0], aligned[1] - a[1]])
    }
}
