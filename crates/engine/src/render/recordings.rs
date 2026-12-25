//! Native-rate PCM and warped copies are prepared off the audio thread.
//! Placements and Sampler layers read shared immutable buffers.
mod warp;

use super::{Frame, PatchPaths, Window};
use crate::{EngineError, clock::Clock, sampler::read_recording, with_verified_asset};
use diva_domain::{Asset, AudioLoop, Id, Node, Project, Time};
use std::collections::BTreeMap;
use std::io::{self, Seek};
use std::ops::Range;
use std::path::Path;
use std::sync::Arc;
use warp::Stretch;

pub(super) struct Recording {
    asset: Asset,
    pub(super) samples: Vec<Frame>,
    pub(super) rate: u32,
}

impl Recording {
    fn cycle(&self, node: &Node) -> Result<Option<AudioLoop>, EngineError> {
        let cycle = node.active_loop(self.asset.id);
        if cycle.is_some_and(|r| r.end > self.samples.len() as u64) {
            return Err(EngineError::Dependency(format!(
                "The loop in {} exceeds the recording. Shorten it or disable Loop.",
                node.name
            )));
        }
        Ok(cycle)
    }

    fn stretch(&self, node: &Node, bpm: f64) -> Result<Option<Stretch>, EngineError> {
        let take = self.asset.id;
        let Some(warp) = node.active_warp(take) else {
            return Ok(None);
        };
        let cycle = self.cycle(node)?;
        let frames = self.samples.len() as u64;
        if warp.first_beat >= frames {
            return Err(EngineError::Dependency(format!(
                "First beat in {} must be inside the recording. Move it or disable Warp.",
                node.name
            )));
        }
        Ok((warp.source_bpm != bpm).then(|| Stretch::new(take, frames, cycle, warp, bpm)))
    }

    fn load(asset: &Asset, path: &Path) -> Result<Self, EngineError> {
        with_verified_asset(asset, path, |mut file| {
            let info = read_recording(path, file.try_clone()?, None)?;
            let mut samples = Vec::new();
            samples
                .try_reserve_exact(info.frames as usize)
                .map_err(|_| io::Error::other("Not enough memory to prepare this recording"))?;
            file.rewind()?;
            let decoded = read_recording(
                path,
                file.try_clone()?,
                Some(&mut |chunk| {
                    if samples.len() + chunk.len() <= info.frames as usize {
                        samples.extend_from_slice(chunk);
                    }
                }),
            )?;
            if decoded != info || samples.len() as u64 != info.frames {
                return Err(io::Error::other(
                    "The recording changed while it was being prepared",
                ));
            }
            Ok(Self {
                asset: asset.clone(),
                samples,
                rate: info.sample_rate,
            })
        })
        .map_err(|error| EngineError::Patch {
            path: path.into(),
            reason: error.to_string(),
        })
    }
}

/// Only placed or mapped files are resident. Reuse unchanged recordings when the score
/// moves, a placement switches source or a graph edit replaces the plan.
#[derive(Default)]
pub(crate) struct Recordings {
    loaded: BTreeMap<Id, Arc<Recording>>,
    stretched: BTreeMap<Stretch, Arc<Recording>>,
}

impl Recordings {
    #[cfg(test)]
    pub(crate) fn buffer(&self, id: Id) -> Option<*const Frame> {
        self.loaded
            .get(&id)
            .map(|recording| recording.samples.as_ptr())
    }

    pub(super) fn source(&self, id: Id) -> Result<Arc<Recording>, EngineError> {
        self.loaded
            .get(&id)
            .cloned()
            .ok_or_else(|| EngineError::Dependency(format!("Recording {id}")))
    }

    pub fn prepare<'a>(
        project: &Project,
        paths: &PatchPaths,
        previous: impl Fn(Id) -> Option<&'a Self>,
    ) -> Result<Self, EngineError> {
        let mut loaded = BTreeMap::new();
        let layers = project.nodes.iter().flat_map(|node| node.layers());
        let placed = project.audio_placements.iter().map(|clip| clip.recording);
        for id in placed.chain(layers.clone().map(|layer| layer.recording)) {
            if loaded.contains_key(&id) {
                continue;
            }
            let asset = project
                .assets
                .iter()
                .find(|asset| asset.id == id)
                .ok_or_else(|| EngineError::Dependency(format!("Recording {id}")))?;
            let data = if let Some(data) = previous(id)
                .and_then(|cache| cache.loaded.get(&id))
                .filter(|data| data.asset == *asset)
            {
                Arc::clone(data)
            } else {
                let path = paths
                    .get(&id)
                    .ok_or_else(|| EngineError::Dependency(format!("Recording {id}")))?;
                Arc::new(Recording::load(asset, path)?)
            };
            loaded.insert(id, data);
        }
        for layer in layers {
            if !layer.valid_region(loaded[&layer.recording].samples.len() as u64) {
                return Err(EngineError::Dependency(format!(
                    "Layer {} extends beyond its recording",
                    layer.id
                )));
            }
        }
        // The entire active region is prepared once. Trimming, moving,
        // seeking and exporting a selection all read the same grain joins.
        let mut stretched = BTreeMap::new();
        for clip in &project.audio_placements {
            let id = clip.recording;
            let raw = &loaded[&id];
            let node = project.node(clip.player).expect("validated Audio Player");
            let Some(key) = raw.stretch(node, project.bpm)? else {
                continue;
            };
            if let std::collections::btree_map::Entry::Vacant(slot) = stretched.entry(key) {
                let cached = previous(id)
                    .filter(|old| {
                        old.loaded
                            .get(&id)
                            .is_some_and(|original| Arc::ptr_eq(raw, original))
                    })
                    .and_then(|old| old.stretched.get(&key));
                slot.insert(match cached {
                    Some(buffer) => Arc::clone(buffer),
                    None => Arc::new(key.prepare(raw)?),
                });
            }
        }
        Ok(Self { loaded, stretched })
    }

    pub(super) fn schedule(
        &self,
        project: &Project,
        player: Id,
        clock: Clock,
        rate: u32,
        range: Option<(Time, Time)>,
    ) -> Result<Vec<Region>, EngineError> {
        let mut regions = Vec::new();
        let node = project.node(player).expect("scheduled Audio Player");
        for clip in project
            .audio_placements
            .iter()
            .filter(|p| p.player == player)
        {
            // Export duration and absolute endpoints round separately.
            if range.is_some_and(|(start, end)| clip.start >= end || clip.end() <= start) {
                continue;
            }
            let start = clock.at(clip.start)?;
            let end = clock.at(clip.end())?;
            if start == end {
                continue;
            }
            let raw = self
                .loaded
                .get(&clip.recording)
                .ok_or_else(|| EngineError::Dependency(format!("Recording {}", clip.recording)))?;
            let cycle = raw.cycle(node)?;
            let first = node
                .active_warp(clip.recording)
                .map_or(0, |w| w.first_frame(cycle));
            let mut range = cycle.map_or(first as usize..raw.samples.len(), |r| {
                r.start as usize..r.end as usize
            });
            let phase = first.saturating_sub(range.start as u64);
            let denominator = u64::from(rate) * 1_000_000_000;
            let mut period = range.len() as u128 * u128::from(denominator);
            let mut offset =
                u128::from(clip.offset_nanos) * u128::from(raw.rate) * u128::from(rate)
                    + u128::from(phase) * u128::from(denominator);
            let source = if let Some(key) = raw.stretch(node, project.bpm)? {
                period = key.scale(period);
                offset = key.scale(offset);
                range = 0..period.div_ceil(u128::from(denominator)) as usize;
                &self.stretched[&key]
            } else {
                raw
            };
            let fade = if cycle.is_some_and(|r| r.smooth) {
                (raw.rate as usize / 500).min((range.len() - 1) / 2)
            } else {
                0
            };
            regions.push(Region {
                range,
                looping: cycle.is_some(),
                fade,
                start,
                end,
                offset,
                period,
                step: u64::from(source.rate) * 1_000_000_000,
                denominator,
                source: Arc::clone(source),
            });
        }
        regions.sort_unstable_by_key(|region| region.start);
        Ok(regions)
    }
}

pub(super) struct Region {
    start: u64,
    end: u64,
    // Source position in native frames = (offset + elapsed * step) / denominator.
    offset: u128,
    period: u128,
    step: u64,
    denominator: u64,
    range: Range<usize>,
    looping: bool,
    fade: usize,
    source: Arc<Recording>,
}

pub(super) fn render(regions: &[Region], window: Window, out: &mut [Frame]) {
    // A frozen clock feeds only effect tails or an auditioned instrument.
    if !window.moving {
        return;
    }
    let first = regions.partition_point(|region| region.end <= window.start);
    let limit = window.start.saturating_add(out.len() as u64);
    for clip in &regions[first..] {
        if clip.start >= limit {
            break;
        }
        let first = clip.start.max(window.start);
        let last = clip.end.min(limit);
        let span = &mut out[(first - window.start) as usize..(last - window.start) as usize];
        let samples = &clip.source.samples[clip.range.clone()];
        // Recompute the exact phase from the absolute output frame. Only
        // interpolation needs floating point. No rounding at file end or seek.
        let mut position = clip.offset + u128::from(first - clip.start) * u128::from(clip.step);
        let denominator = u128::from(clip.denominator);
        // Offset is elapsed time inside the chosen source window. It remains
        // meaningful after a left trim longer than one revolution.
        if clip.looping {
            position %= clip.period;
        } else if position >= clip.period {
            continue;
        }
        let fade = clip.fade;
        let mut index = (position / denominator) as usize;
        let mut phase = (position % denominator) as u64;
        // A warped loop can end partway through its last native frame.
        // Retain that remainder on every wrap, including after a seek.
        let final_index = samples.len() - 1;
        let final_width = (clip.period - final_index as u128 * denominator) as u64;
        // Optional short, linear fades reach zero at each joined edge.
        // Leave the original attacks and the exact loop period intact in Exact.
        let sample = |i: usize| {
            let value = samples[i];
            if fade == 0 {
                return value;
            }
            let edge = i.min(samples.len() - 1 - i);
            if edge >= fade {
                value
            } else {
                value.map(|v| v * edge as f32 / fade as f32)
            }
        };
        for dest in span {
            if index > final_index || (index == final_index && phase >= final_width) {
                if !clip.looping {
                    break;
                }
                let wrapped = (index as u128 * denominator + u128::from(phase)) % clip.period;
                index = (wrapped / denominator) as usize;
                phase = (wrapped % denominator) as u64;
            }
            let a = sample(index);
            let b = if index + 1 < samples.len() {
                sample(index + 1)
            } else if clip.looping {
                sample(0)
            } else {
                a
            };
            let width = if index == final_index {
                final_width
            } else {
                clip.denominator
            };
            let f = phase as f32 / width as f32;
            *dest = std::array::from_fn(|ch| a[ch] * (1. - f) + b[ch] * f);
            phase += clip.step;
            index += (phase / clip.denominator) as usize;
            phase %= clip.denominator;
        }
    }
}
