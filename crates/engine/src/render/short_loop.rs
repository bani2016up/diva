//! Control-side bound for repeated native work inside one processing block.
//! See docs/verification/engine.md for the release calibration and its limits.
use crate::{BLOCK, EngineError, clock::Clock, schedule::Sequence};
use diva_domain::{Id, Project};

const RENDER_AND_RESET_NS: u128 = 3_700;
const ATTACK_AND_RELEASE_NS: u128 = 2_600;

pub(super) fn check(
    project: &Project,
    live_order: &[Id],
    sequence: &Sequence,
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
        if project.node(id).unwrap().patch.is_none() {
            continue;
        }
        // Even a silent assigned Instrument renders and resets at every wrap.
        cycle[cycle.len() - 1] += RENDER_AND_RESET_NS;
        for cable in project
            .connections
            .iter()
            .filter(|c| c.to == id && c.target.is_none())
        {
            // A merged pitch can have several contributions but one attack.
            for gate in &sequence.gates[&cable.midi_source()] {
                let at = clock.at(gate.start)?;
                if (start..end).contains(&at) {
                    cycle[(at - start) as usize] += ATTACK_AND_RELEASE_NS;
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
