//! Classify revisions using musical state. Neither camera nor group state can
//! invalidate the active voices or require another pass through the scheduler.
use crate::{
    PatchPaths,
    render::{Topology, is_ramped_gain},
};
use diva_domain::{Controls, NodeKind, Param, Project};

/// At a fixed sample rate, these changes preserve all scheduled transitions.
/// File availability is checked independently when the plan loads the patches.
pub fn same_schedule(old: &Project, new: &Project) -> bool {
    let paths = PatchPaths::new();
    matches!(
        Edit::classify(old, new, &paths, &paths, None),
        Edit::Visual | Edit::Gain
    )
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Edit {
    Visual,
    Gain,
    Score,
    Plan,
}

impl Edit {
    pub fn classify(
        old: &Project,
        new: &Project,
        before: &PatchPaths,
        after: &PatchPaths,
        rate: Option<u32>,
    ) -> Self {
        if before != after
            || old.assets != new.assets
            || !diva_vst3::same_processing_state(&old.requirements, &new.requirements)
            || !Topology::same(old, new, rate)
            || old.nodes.iter().zip(&new.nodes).any(|(a, b)| {
                a.patch != b.patch
                    || a.synth != b.synth
                    || a.recordings != b.recordings
                    || a.impulse_response != b.impulse_response
                    || a.disabled != b.disabled
                    || a.vst_instrument != b.vst_instrument
                    || a.vst_effect != b.vst_effect
                    || !a.same_sampler_mapping(b)
            })
        {
            return Self::Plan;
        }
        if old.length != new.length
            || old.bpm != new.bpm
            || old.meter != new.meter
            || old.loop_range != new.loop_range
            || old.metronome != new.metronome
            || ((old.scale.root, old.scale.mode) != (new.scale.root, new.scale.mode)
                && new
                    .nodes
                    .iter()
                    .any(|node| node.kind == NodeKind::Arpeggiator && !node.legacy_arpeggiator()))
            || old.placements != new.placements
            || old.audio_placements != new.audio_placements
            || old
                .nodes
                .iter()
                .zip(&new.nodes)
                .any(|(a, b)| a.audio_loops != b.audio_loops || a.audio_warps != b.audio_warps)
            || old.patterns.len() != new.patterns.len()
            || old.patterns.iter().zip(&new.patterns).any(|(a, b)| {
                a.id != b.id
                    || a.length != b.length
                    || a.notes != b.notes
                    || a.expression != b.expression
            })
            || old.curves.len() != new.curves.len()
        {
            return Self::Score;
        }
        let mut edit = Self::Visual;
        for (a, b) in old.curves.iter().zip(&new.curves) {
            if a.target != b.target
                || a.points != b.points
                || a.base != b.base
                || a.synced != b.synced
            {
                return Self::Score;
            }
            if a.override_value != b.override_value || a.override_synced != b.override_synced {
                edit.control_changed(a.target.param());
            }
        }
        for (a, b) in old.nodes.iter().zip(&new.nodes) {
            // Output identity and pitch membership matter, row order and labels do not.
            let (left, right) = (&a.midi_split, &b.midi_split);
            if a.sync != b.sync
                || a.vst_parameters != b.vst_parameters
                || left.enabled != right.enabled
                || (left.enabled
                    && left != right
                    && (0..=127).any(|pitch| left.route(pitch) != right.route(pitch)))
                || !a
                    .bands
                    .iter()
                    .map(|band| band.id)
                    .eq(b.bands.iter().map(|band| band.id))
            {
                return Self::Score;
            }
            edit.controls(&a.controls, &b.controls);
            for (previous, next) in a.layers().iter().zip(b.layers()) {
                if previous.sync != next.sync {
                    return Self::Score;
                }
                edit.controls(&previous.controls, &next.controls);
            }
            for (old_band, new_band) in a.bands.iter().zip(&b.bands) {
                edit.controls(&old_band.controls, &new_band.controls);
            }
        }
        for (a, b) in old.connections.iter().zip(&new.connections) {
            edit.controls(&a.controls, &b.controls);
        }
        edit
    }

    fn controls(&mut self, old: &Controls, new: &Controls) {
        for (&key, value) in new {
            if old.get(&key) != Some(value) {
                self.control_changed(key)
            }
        }
    }

    fn control_changed(&mut self, key: Param) {
        if !is_ramped_gain(key) {
            *self = Self::Score;
        } else if *self == Self::Visual {
            *self = Self::Gain;
        }
    }
}
