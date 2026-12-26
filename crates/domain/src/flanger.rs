use crate::{Effect, Param};

/// Fixed dry reference for the through-zero signal path.
pub const THROUGH_ZERO_REFERENCE_MS: f64 = 6.;

#[derive(Clone, Copy)]
pub struct FlangerKeys {
    pub base: Param,
    pub depth: Param,
    pub rate: Param,
    pub stereo_phase: Param,
    pub feedback: Param,
    pub mix: Param,
    pub sweep_mode: Param,
    pub position: Param,
}

impl Effect {
    pub const fn flanger_keys(self) -> Option<FlangerKeys> {
        match self {
            Self::Flanger | Self::ThroughZeroFlanger => {
                let [
                    base,
                    depth,
                    rate,
                    stereo_phase,
                    feedback,
                    mix,
                    sweep_mode,
                    position,
                ] = self.params()
                else {
                    unreachable!();
                };
                Some(FlangerKeys {
                    base: *base,
                    depth: *depth,
                    rate: *rate,
                    stereo_phase: *stereo_phase,
                    feedback: *feedback,
                    mix: *mix,
                    sweep_mode: *sweep_mode,
                    position: *position,
                })
            }
            _ => None,
        }
    }
}
