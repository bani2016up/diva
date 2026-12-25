//! Native-rate PCM is prepared off the audio thread. Every placement
//! holds an immutable reference. The render thread only reads the selected span.
use super::{Frame, PatchPaths, Window};
use crate::{EngineError, clock::Clock, sampler::read_recording, with_verified_asset};
use diva_domain::{Asset, Id, Project, Time};
use std::collections::BTreeMap;
use std::io::{self, Seek};
use std::path::Path;
use std::sync::Arc;

pub(super) struct Recording {
    asset: Asset,
    pub(super) samples: Vec<Frame>,
    pub(super) rate: u32,
}

impl Recording {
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
pub(crate) struct Recordings(BTreeMap<Id, Arc<Recording>>);

impl Recordings {
    #[cfg(test)]
    pub(crate) fn buffer(&self, id: Id) -> Option<*const Frame> {
        self.0.get(&id).map(|recording| recording.samples.as_ptr())
    }

    pub(super) fn source(&self, id: Id) -> Result<Arc<Recording>, EngineError> {
        self.0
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
                .and_then(|cache| cache.0.get(&id))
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
        Ok(Self(loaded))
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
            let source = self
                .0
                .get(&clip.recording)
                .ok_or_else(|| EngineError::Dependency(format!("Recording {}", clip.recording)))?;
            let cycle = node
                .audio_loops
                .get(&clip.recording)
                .filter(|r| r.enabled)
                .copied();
            if let Some(region) = cycle
                && region.end > source.samples.len() as u64
            {
                return Err(EngineError::Dependency(format!(
                    "The loop in {} exceeds the recording. Shorten it or disable Loop.",
                    node.name
                )));
            }
            regions.push(Region {
                cycle,
                start,
                end,
                offset: u128::from(clip.offset_nanos) * u128::from(source.rate) * u128::from(rate),
                step: u64::from(source.rate) * 1_000_000_000,
                denominator: u64::from(rate) * 1_000_000_000,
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
    step: u64,
    denominator: u64,
    cycle: Option<diva_domain::AudioLoop>,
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
        let samples = &clip.source.samples;
        // Recompute the exact phase from the absolute output frame. Only
        // interpolation needs floating point. No rounding at file end or seek.
        let position = clip.offset + u128::from(first - clip.start) * u128::from(clip.step);
        let denominator = u128::from(clip.denominator);
        // Offset is elapsed time inside the chosen source window. It remains
        // meaningful after a left trim longer than one revolution.
        let (samples, fade, position) = if let Some(cycle) = clip.cycle {
            let samples = &samples[cycle.start as usize..cycle.end as usize];
            let fade = if cycle.smooth {
                (clip.source.rate as usize / 500).min((samples.len() - 1) / 2)
            } else {
                0
            };
            (
                samples,
                fade,
                position % (samples.len() as u128 * denominator),
            )
        } else {
            if position >= samples.len() as u128 * denominator {
                continue;
            }
            (samples.as_slice(), 0, position)
        };
        let mut index = (position / denominator) as usize;
        let mut phase = (position % denominator) as u64;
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
            if index >= samples.len() {
                if clip.cycle.is_none() {
                    break;
                }
                index %= samples.len();
            }
            let a = sample(index);
            let b = if index + 1 < samples.len() {
                sample(index + 1)
            } else if clip.cycle.is_some() {
                sample(0)
            } else {
                a
            };
            let f = phase as f32 / clip.denominator as f32;
            *dest = std::array::from_fn(|ch| a[ch] * (1. - f) + b[ch] * f);
            phase += clip.step;
            index += (phase / clip.denominator) as usize;
            phase %= clip.denominator;
        }
    }
}
