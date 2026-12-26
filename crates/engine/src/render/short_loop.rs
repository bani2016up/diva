//! Control-side bound for repeated native work inside one processing block.
//! See docs/verification/engine.md for the release calibration and its limits.
use crate::{
    BLOCK, EngineError,
    clock::Clock,
    schedule::{Sequence, expression::Prepared},
};
use diva_domain::{Id, Project};
use std::collections::BTreeMap;

const RENDER_AND_RESET_NS: u128 = 3_700;
const ATTACK_AND_RELEASE_NS: u128 = 2_600;
const LAYER_RENDER_AND_RESET_NS: u128 = 1_000;
const LAYER_ATTACK_NS: u128 = 300;
const LAYER_START_NS: u128 = 125;

pub(super) fn check(
    project: &Project,
    live_order: &[Id],
    sequence: &Sequence,
    expression: &BTreeMap<Id, Prepared>,
    clock: Clock,
    rate: u32,
    (start, end): (u64, u64),
) -> Result<(), EngineError> {
    if end - start >= BLOCK as u64 {
        return Ok(());
    }
    let mut costs = [0; BLOCK];
    let cycle = &mut costs[..(end - start) as usize];
    for &id in live_order {
        let node = project.node(id).unwrap();
        let synth_regions = node.synth.map_or(1, super::synth::regions) as u128;
        let reset = if node.sampler.is_some() {
            LAYER_RENDER_AND_RESET_NS
        } else if node.patch.is_some() || node.synth.is_some() {
            RENDER_AND_RESET_NS * synth_regions
        } else {
            continue;
        };
        // Even a silent assigned Instrument renders and resets at every wrap.
        cycle[cycle.len() - 1] += reset;
        for cable in project
            .connections
            .iter()
            .filter(|c| c.to == id && c.target.is_none())
        {
            if let Some(controls) = expression.get(&cable.midi_source()) {
                for change in controls.range(start, end) {
                    // A controller can close the current native sub-block.
                    cycle[(change.at - start) as usize] += reset;
                }
                for lane in controls.lanes() {
                    if controls.before(lane, start).is_some() {
                        cycle[0] += reset;
                    }
                }
            }
            // A merged pitch can have several contributions but one attack.
            for gate in &sequence.gates[&cable.midi_source()] {
                let at = clock.at(gate.start)?;
                if (start..end).contains(&at) {
                    let attack = if node.sampler.is_some() {
                        // Every matching layer starts, even if a later attack
                        // steals its voice before any samples can be rendered.
                        let matches = node
                            .layers()
                            .iter()
                            .filter(|layer| layer.matches(gate.pitch, gate.velocity))
                            .count();
                        LAYER_ATTACK_NS + matches as u128 * LAYER_START_NS
                    } else {
                        ATTACK_AND_RELEASE_NS * synth_regions
                    };
                    cycle[(at - start) as usize] += attack;
                }
            }
        }
    }

    // Every possible block phase contains the same complete cycles. Slide
    // the partial cycle over the boundary to find the largest remainder.
    let complete = (BLOCK / cycle.len()) as u128 * cycle.iter().sum::<u128>();
    let extra = BLOCK % cycle.len();
    let mut total = complete + cycle[..extra].iter().sum::<u128>();
    let available = BLOCK as u128 * 1_000_000_000 / u128::from(rate);
    for offset in 0..cycle.len() {
        if total > available {
            return Err(EngineError::LoopOverload);
        }
        total -= cycle[offset];
        total += cycle[(offset + extra) % cycle.len()];
    }
    Ok(())
}
