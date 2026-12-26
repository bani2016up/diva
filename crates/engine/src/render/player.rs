//! Transport owns discontinuities. The same plan renders playing and auditioned audio.
use super::{EffectListen, Fault, Observer, Plan, Score, Stage, Window};
use crate::{BLOCK, dsp::Frame, schedule::scale_velocity};
use diva_domain::{Id, Param, Time};

struct Preview {
    source: Id,
    pitch: u8,
    remaining: u64,
}

/// Device-independent live rendering. The output adapter uses the same transport.
pub struct Player {
    plan: Plan,
    pub(crate) cursor: u64,
    pub(crate) since: u64,
    pub(crate) playing: bool,
    preview: Option<Preview>,
    response_preview: Option<(usize, usize)>,
    drain: usize,
    /// Audition and playback share instruments and nonlinear effect state.
    /// Ignore the contaminated pass until that state is reset.
    pub(crate) programme_held: bool,
    // At a clean loop restart, delayed audio can still contain the prior preview.
    programme_skip: usize,
}

impl Player {
    /// Prepare on the macOS main thread or a worker with a running main queue.
    pub fn prepare(
        project: &diva_domain::Project,
        patches: &super::PatchPaths,
        instruments: &diva_vst3::Instruments,
        rate: u32,
    ) -> Result<Self, crate::EngineError> {
        Plan::with_instruments(project, patches, instruments, rate, None).map(Self::new)
    }

    pub fn read(&mut self, out: &mut [Frame]) -> Result<(), Fault> {
        self.render(out, &mut ())
    }

    pub(crate) fn new(plan: Plan) -> Self {
        Self {
            plan,
            cursor: 0,
            since: 0,
            playing: false,
            preview: None,
            response_preview: None,
            drain: 0,
            programme_held: false,
            programme_skip: 0,
        }
    }

    pub(crate) fn listen_effect(&mut self, target: Option<EffectListen>) {
        if let Some(monitor) = &mut self.plan.monitor {
            monitor.select(target);
        }
    }

    pub(crate) fn convolution_memory(&self) -> usize {
        self.plan.owned_convolution_memory()
    }

    pub(crate) fn midi(&self) -> std::sync::Arc<super::MidiScreen> {
        self.plan.score.midi()
    }

    pub fn active(&self) -> bool {
        self.playing || self.preview.is_some() || self.response_preview.is_some() || self.drain != 0
    }

    pub fn position(&self) -> f64 {
        self.plan.score.clock.bars(self.cursor)
    }

    pub fn play(&mut self) {
        self.response_preview = None;
        if self.drain != 0 {
            self.pause();
        }
        if self.cursor >= self.plan.score.end {
            self.jump(0);
        }
        self.follow_loop();
        if !self.playing && self.preview.is_some() {
            // Release can arrive in the same batch, but processors may
            // still contain this preview when playback resumes.
            self.programme_held = true;
            // An audition ramp was targeting the frozen cursor. Its endpoint
            // now advances with the song for the remaining audio frames.
            self.plan
                .resume_gains(Window::running(self.cursor, self.since));
        }
        self.playing = true;
    }

    pub fn pause(&mut self) {
        self.playing = false;
        self.jump(self.cursor);
    }

    pub fn stop(&mut self) {
        self.playing = false;
        self.jump(0);
    }

    pub fn seek(&mut self, time: Time) {
        let clock = self.plan.score.clock;
        let frame = clock
            .at(time.max(Time::ZERO))
            .unwrap_or(self.plan.score.end);
        self.jump(frame.min(self.plan.score.end));
        if self.cursor == self.plan.score.end {
            self.playing = false;
        }
    }

    fn jump(&mut self, frame: u64) {
        self.listen_effect(None);
        self.drain = 0;
        self.plan.release();
        self.plan.reset();
        self.preview = None;
        self.response_preview = None;
        self.programme_held = false;
        self.programme_skip = 0;
        self.cursor = frame;
        self.since = frame;
    }

    fn follow_loop(&mut self) {
        if let Some((start, end)) = self.plan.score.loop_range
            && !(start..end).contains(&self.cursor)
        {
            self.jump(start);
        }
    }

    fn finish_pass(&mut self, cycle: Option<(u64, u64)>) {
        self.preview = None;
        if let Some((start, _)) = cycle {
            self.plan.wrap();
            if self.programme_held {
                self.programme_skip = self.plan.history.latency();
            }
            self.programme_held = false;
            self.cursor = start;
            self.since = start;
        } else {
            self.drain = self.plan.drain_frames(self.cursor.saturating_sub(1));
            if self.drain == 0 {
                self.pause();
            } else {
                self.plan.release();
            }
        }
    }

    /// The native VST3 harness runs on the main thread. Compile its test
    /// score here, then exercise the same handoff used by the live callback.
    #[cfg(feature = "vst3-test")]
    #[doc(hidden)]
    pub fn refresh_fixture(
        &mut self,
        project: &diva_domain::Project,
    ) -> Result<(), crate::EngineError> {
        let mut next = Score::with_audio(
            project,
            self.plan.score.rate,
            None,
            &super::Recordings::default(),
        )?;
        Ok(self.refresh(&mut next)?)
    }

    /// Keep the musical position, including the boundary that rejects late attacks.
    pub(crate) fn refresh(&mut self, next: &mut Score) -> Result<(), Fault> {
        // A pitch edit can close a path while a preview note is held.
        // Release the old audition without attacking in the new destination.
        if let Some(preview) = &self.preview {
            let bit = 1u128 << preview.pitch;
            let source = preview.source;
            let active = |(index, mask): &(usize, u128)| (*mask & bit != 0).then_some(*index);
            let previous = &self.plan.score.audition[&source].destinations;
            if next.audition.get(&source).is_none_or(|new| {
                previous
                    .iter()
                    .filter_map(active)
                    .ne(new.destinations.iter().filter_map(active))
            }) {
                self.release();
            }
        }
        let old = &self.plan.score;
        let convert = |frame| (old.clock.bars(frame) * next.clock.frames_per_bar()).round() as u64;
        let converted = convert(self.cursor);
        let at = converted.min(next.end);
        let since = convert(self.since);
        let follow = old.loop_range != next.loop_range;
        // A faster clock may round the next input frame onto a boundary.
        // A normal wrap or drain keeps the samples already inside processors.
        let rounded_end = self.playing
            && self.drain == 0
            && old.clock.frames_per_bar() != next.clock.frames_per_bar()
            && match (old.loop_range, next.loop_range) {
                (Some((_, before)), Some((_, end))) => self.cursor < before && converted == end,
                (None, None) => self.cursor < old.end && converted == next.end,
                _ => false,
            };
        let target = if self.playing {
            Some(Window::running(at, since))
        } else if self.preview.is_some() {
            Some(Window::frozen(at))
        } else {
            None
        };
        self.plan.refresh(next, self.cursor, target)?;
        self.cursor = at;
        self.since = since;
        if rounded_end {
            self.finish_pass(self.plan.score.loop_range);
            return Ok(());
        }
        if follow {
            self.follow_loop();
        }
        if self.cursor == self.plan.score.end && self.drain == 0 {
            self.pause();
        }
        Ok(())
    }

    /// Hand the entire retired graph back to the control thread, including all voices.
    pub(crate) fn replace(&mut self, next: &mut Self) {
        if self.same_project(next) {
            let at = (self.position() * next.plan.score.clock.frames_per_bar()).round() as u64;
            next.cursor = at.min(next.plan.score.end);
            next.since = next.cursor;
        }
        self.pause();
        next.plan.activate(&mut self.plan);
        std::mem::swap(self, next);
    }

    pub(crate) fn same_project(&self, other: &Self) -> bool {
        self.plan.score.topology.project == other.plan.score.topology.project
    }

    pub(crate) fn audition_impulse(&mut self, id: Id) {
        if self.playing {
            return;
        }
        let position = self
            .plan
            .score
            .ops
            .iter()
            .zip(&self.plan.states)
            .position(|(op, state)| {
                op.id == id && matches!(&state.stage, Stage::Effect(fx) if fx.impulse_audition())
            });
        if let Some(position) = position {
            self.jump(self.cursor);
            self.response_preview = Some((position, 0));
        }
    }

    pub fn audition(&mut self, id: Id, pitch: u8, velocity: u8) {
        self.response_preview = None;
        self.release();
        if self.drain != 0 {
            self.pause();
        }
        let Some(source) = self.plan.score.audition.get(&id) else {
            return;
        };
        if pitch > 127 || velocity == 0 || !source.audible.at(self.cursor) {
            return;
        }
        let scaled = source
            .oscillator
            .as_ref()
            .map_or(velocity.min(127), |controls| {
                scale_velocity(velocity, controls.at(Param::VelocityScale, self.cursor))
            });
        for &(index, mask) in &source.destinations {
            if (mask & (1u128 << pitch)) == 0 {
                continue;
            }
            let op = &mut self.plan.score.ops[index];
            if op.audible(self.cursor)
                && let Stage::Instrument(Some(synth)) = &mut self.plan.states[index].stage
            {
                if !op.part.as_mut().unwrap().preview(
                    synth,
                    pitch,
                    scaled,
                    &op.controls,
                    self.cursor,
                ) {
                    continue;
                }
                self.programme_held |= self.playing;
                self.preview = Some(Preview {
                    source: id,
                    pitch,
                    remaining: (u64::from(self.plan.score.rate) * 380 + 500) / 1000,
                });
            }
        }
    }

    pub fn release(&mut self) {
        if self.preview.take().is_none() {
            return;
        }
        for (state, op) in self.plan.states.iter_mut().zip(&mut self.plan.score.ops) {
            if let (Stage::Instrument(Some(synth)), Some(part)) = (&mut state.stage, &mut op.part) {
                part.end_preview(synth);
            }
        }
        if !self.playing {
            // The audible end of the preview can follow release. The song
            // cursor and programme meter stay stopped for this whole pass.
            self.drain = self.plan.drain_frames(self.cursor);
            if self.drain == 0 {
                self.plan.reset();
            }
        }
    }

    pub(crate) fn render(
        &mut self,
        out: &mut [Frame],
        observer: &mut impl Observer,
    ) -> Result<(), Fault> {
        let mut offset = 0;
        while offset < out.len() {
            if let Some((index, from)) = self.response_preview {
                let end = (offset + BLOCK).min(out.len());
                let output = &mut out[offset..end];
                let Stage::Effect(fx) = &self.plan.states[index].stage else {
                    return Err(Fault::Topology);
                };
                let (written, finished) = fx.audition_response(from, output);
                output[written..].fill([0.; 2]);
                observer.master(output);
                self.response_preview = (!finished).then_some((index, from + written));
                offset = end;
                continue;
            }
            if !self.active() {
                out[offset..].fill([0.; 2]);
                break;
            }
            let mut size = (out.len() - offset).min(BLOCK);
            let cycle = self
                .plan
                .score
                .loop_range
                .filter(|&(_, end)| self.cursor < end);
            let limit = cycle.map_or(self.plan.score.end, |(_, end)| end);
            let draining = self.drain != 0;
            let window = if draining {
                size = size.min(self.drain);
                Window::frozen(self.cursor.saturating_sub(u64::from(self.playing)))
                    .ending_in(self.drain as u64)
            } else if self.playing {
                size = size.min((limit - self.cursor) as usize);
                Window::running(self.cursor, self.since)
            } else {
                Window::frozen(self.cursor)
            };
            if let Some(preview) = &self.preview {
                let source = &self.plan.score.audition[&preview.source];
                if !source.audible.at(self.cursor) {
                    self.release();
                    continue;
                }
                size = size.min(preview.remaining as usize);
                if self.playing
                    && let Some(boundary) = source.audible.next_switch(self.cursor)
                {
                    size = size.min((boundary - self.cursor) as usize);
                }
            }
            let reduction_start = self.plan.limiter.as_ref().map(|_| {
                self.plan
                    .history
                    .preroll(self.plan.history.latency())
                    .min(size)
            });
            if let Err(fault) = self
                .plan
                .process(window, &mut out[offset..offset + size], observer)
            {
                self.pause();
                out.fill([0.; 2]);
                return Err(fault);
            }
            if self.playing {
                let output = &mut out[offset..offset + size];
                if !self.programme_held {
                    let start = reduction_start
                        .unwrap_or(0)
                        .max(self.programme_skip.min(size));
                    if start < size {
                        observer.programme(
                            &output[start..],
                            reduction_start.map(|_| &self.plan.reduction[start..size]),
                        );
                    }
                }
                self.programme_skip = self.programme_skip.saturating_sub(size);
                self.plan.history.monitor(
                    self.plan.score.click.as_ref(),
                    self.plan.score.clock,
                    window,
                    output,
                );
            }
            if let Some(monitor) = &self.plan.monitor {
                monitor.apply(&mut out[offset..offset + size]);
            }
            if self.playing
                && !draining
                && let Err(fault) = self.plan.score.activity.observe(window, size)
            {
                self.pause();
                out.fill([0.; 2]);
                return Err(fault);
            }
            offset += size;
            if let Some(preview) = &mut self.preview {
                preview.remaining -= size as u64;
                if preview.remaining == 0 {
                    self.release();
                }
            }
            if draining {
                self.drain -= size;
                if self.drain == 0 {
                    self.pause();
                }
            } else if self.playing {
                self.cursor += size as u64;
                if self.cursor == limit {
                    self.finish_pass(cycle);
                }
            }
        }
        Ok(())
    }
}
