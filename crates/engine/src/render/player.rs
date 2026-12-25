//! Transport owns discontinuities. The same plan renders playing and auditioned audio.
use super::{Fault, Observer, Plan, Score, Stage, Window};
use crate::{BLOCK, dsp::Frame, schedule::scale_velocity};
use diva_domain::{Id, Param, Time};

struct Preview {
    source: Id,
    remaining: u64,
}

pub(crate) struct Player {
    plan: Plan,
    pub cursor: u64,
    pub since: u64,
    pub playing: bool,
    preview: Option<Preview>,
    drain: usize,
    /// Audition and playback share instruments and nonlinear effect state.
    /// Ignore the contaminated pass until that state is reset.
    pub programme_held: bool,
    // At a clean loop restart, delayed audio can still contain the prior preview.
    programme_skip: usize,
}

impl Player {
    pub fn new(plan: Plan) -> Self {
        Self {
            plan,
            cursor: 0,
            since: 0,
            playing: false,
            preview: None,
            drain: 0,
            programme_held: false,
            programme_skip: 0,
        }
    }

    pub fn midi(&self) -> std::sync::Arc<super::MidiScreen> {
        self.plan.score.midi()
    }

    pub fn active(&self) -> bool {
        self.playing || self.preview.is_some() || self.drain != 0
    }

    pub fn programme_running(&self) -> bool {
        self.playing || self.drain != 0
    }

    pub fn position(&self) -> f64 {
        self.plan.score.clock.bars(self.cursor)
    }

    pub fn play(&mut self) {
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
        self.drain = 0;
        self.plan.release();
        self.plan.reset();
        self.preview = None;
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

    /// Keep the musical position, including the boundary that rejects late attacks.
    pub fn refresh(&mut self, next: &mut Score) -> Result<(), Fault> {
        let old = &self.plan.score;
        let convert = |frame| (old.clock.bars(frame) * next.clock.frames_per_bar()).round() as u64;
        let at = convert(self.cursor).min(next.end);
        let since = convert(self.since);
        let follow = old.loop_range != next.loop_range;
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
        if follow {
            self.follow_loop();
        }
        if self.cursor == self.plan.score.end {
            self.pause();
        }
        Ok(())
    }

    /// Hand the entire retired graph back to the control thread, including all voices.
    pub fn replace(&mut self, next: &mut Self) {
        if self.same_project(next) {
            let at = (self.position() * next.plan.score.clock.frames_per_bar()).round() as u64;
            next.cursor = at.min(next.plan.score.end);
            next.since = next.cursor;
        }
        self.pause();
        next.plan.activate(&mut self.plan);
        std::mem::swap(self, next);
    }

    pub fn same_project(&self, other: &Self) -> bool {
        self.plan.score.topology.project == other.plan.score.topology.project
    }

    pub fn audition(&mut self, id: Id, pitch: u8, velocity: u8) {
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
        let scaled = scale_velocity(
            velocity,
            source.controls.at(Param::VelocityScale, self.cursor),
        );
        for &index in &source.destinations {
            let op = &mut self.plan.score.ops[index];
            if op.audible(self.cursor)
                && let Stage::Instrument(Some(synth)) = &mut self.plan.states[index].stage
            {
                let attack = op.controls.at(Param::Attack, self.cursor) as f32;
                if !op
                    .part
                    .as_mut()
                    .unwrap()
                    .preview(synth.as_mut(), pitch, scaled, attack)
                {
                    continue;
                }
                self.programme_held |= self.playing;
                self.preview = Some(Preview {
                    source: id,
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
                part.end_preview(synth.as_mut());
            }
        }
        if !self.playing {
            self.plan.reset();
        }
    }

    pub fn render(&mut self, out: &mut [Frame], observer: &mut impl Observer) -> Result<(), Fault> {
        let mut offset = 0;
        while offset < out.len() {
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
            let window = if self.drain != 0 {
                size = size.min(self.drain);
                Window::frozen(self.cursor.saturating_sub(1)).ending_in(self.drain as u64)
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
            if self.programme_running() {
                let output = &mut out[offset..offset + size];
                if !self.programme_held {
                    let start = reduction_start
                        .unwrap_or(0)
                        .max(self.programme_skip.min(size));
                    if start < size {
                        observer.programme(
                            &output[start..],
                            reduction_start.map(|start| &self.plan.reduction[start..size]),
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
            if self.playing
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
            if self.drain != 0 {
                self.drain -= size;
                if self.drain == 0 {
                    self.pause();
                }
            } else if self.playing {
                self.cursor += size as u64;
                if self.cursor == limit {
                    self.preview = None;
                    if let Some((start, _)) = cycle {
                        self.plan.wrap();
                        if self.programme_held {
                            self.programme_skip = self.plan.history.latency();
                        }
                        self.programme_held = false;
                        self.cursor = start;
                        self.since = start;
                    } else if self.plan.history.latency() != 0 {
                        self.plan.release();
                        self.playing = false;
                        self.drain = self.plan.history.latency();
                    } else {
                        self.pause();
                    }
                }
            }
        }
        Ok(())
    }
}
