//! Processor and delay storage are prepared on the control thread.
//! A selector change at a sample boundary only resets wet state.
use super::{
    DelayLine, EffectUnit, EffectValues, Frame, MultibandReading, RenderRate, SaturatorReading,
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
    let mut needed = Effect::SPLITTER.map(|fx| fx.info().warm);
    let mut mark = |value| {
        let slot = processor_kind(Effect::from_value(value)?).selector()?;
        needed[slot] = true;
        Some(())
    };
    mark(*node.controls.get(&Param::Effect)?)?;
    if let Some(curve) = p.curve(Target::Node(node.id, Param::Effect)) {
        mark(curve.base)?;
        if let Some(value) = curve.override_value {
            mark(value)?;
        }
        for point in &curve.points {
            mark(point.value)?;
        }
    }
    Some(
        Effect::SPLITTER
            .into_iter()
            .zip(needed)
            .filter_map(|(fx, yes)| yes.then_some(fx))
            .collect(),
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
    alignment: DelayLine<Frame>,
}

impl Splitter {
    pub fn for_node(p: &Project, node: &Node, rate: u32) -> Self {
        let choices = split_choices(p, node).expect("validated Splitter");
        Self::prepare(RenderRate::Audio(rate), node.bands.len(), &choices)
    }

    pub(super) fn prepare(output: RenderRate, bands: usize, choices: &[Effect]) -> Self {
        let mut effects: Box<[_]> = std::iter::repeat_with(|| None)
            .take(Effect::SPLITTER.len())
            .collect();
        let mut latency = 0;
        for &choice in choices {
            let kind = processor_kind(choice);
            let fx = EffectUnit::prepare(kind, output, bands);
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

    pub fn latency(&self) -> usize {
        self.alignment.len()
    }

    pub fn saturator(&self) -> Option<SaturatorReading> {
        let slot = (self.current == Some(Effect::Saturator))
            .then(|| Effect::Saturator.selector().unwrap())?;
        self.effects[slot].as_ref()?.saturator()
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

    pub(crate) fn reset_wet_on_loop(&mut self) {
        if self
            .current
            .is_none_or(|kind| kind.rhythm_parameters().is_none())
        {
            self.reset_wet();
        }
    }

    pub(crate) fn reset_wet(&mut self) {
        self.current = None;
    }

    pub fn process(
        &mut self,
        input: Frame,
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
        let source = if pad == 0 {
            input
        } else {
            self.alignment.tap(pad)
        };
        let aligned = self.alignment.delay(input, latency);
        let a = fx.process_aligned(source, aligned, controls, bypass);
        (a, [aligned[0] - a[0], aligned[1] - a[1]])
    }
}
