use super::{Action, CAPACITY, CLEAR, Edit, Graph, Message, Progress, STOP};
use crate::{Fault, analysis::Feed, dsp::Frame};
use rtrb::{Consumer, Producer};
use std::sync::{Arc, atomic::Ordering::Relaxed};

pub(crate) struct Callback {
    rx: Consumer<Message>,
    retire: Producer<Message>,
    progress: Arc<Progress>,
    feed: Feed,
    graph: Option<Box<Graph>>,
    coalesced: u64,
    capture_run: u64,
    elapsed: u64,
}

impl Drop for Callback {
    fn drop(&mut self) {
        // A UI status can outlive its output stream during device changes.
        self.progress
            .capture
            .publish(self.capture_run, self.elapsed, None);
    }
}

impl Callback {
    pub(super) fn new(
        rx: Consumer<Message>,
        retire: Producer<Message>,
        progress: Arc<Progress>,
        feed: Feed,
    ) -> Self {
        Self {
            rx,
            retire,
            progress,
            feed,
            graph: None,
            coalesced: 0,
            capture_run: super::capture::new_run(),
            elapsed: 0,
        }
    }

    #[cfg(test)]
    pub fn coalesced(&self) -> u64 {
        self.coalesced
    }

    fn transport(&mut self, action: Action) {
        if let Action::Analysis(mode) = action {
            self.feed.select(mode);
            return;
        }
        if matches!(
            action,
            Action::Play | Action::PlayFrom(_) | Action::Pause | Action::Seek(_) | Action::Stop
        ) {
            self.capture_run = super::capture::new_run();
        }
        let Some(graph) = &mut self.graph else { return };
        let player = &mut graph.player;
        let was_held = player.programme_held;
        match action {
            Action::Play | Action::PlayFrom(_) => {
                if let Action::PlayFrom(at) = action {
                    player.seek(at);
                    graph.levels.reset_meter();
                } else {
                    graph.levels.start_meter();
                }
                self.progress.report(None);
                player.play();
            }
            Action::Pause => player.pause(),
            Action::Stop => {
                player.stop();
                graph.levels.reset_clip();
                graph.levels.finish_meter();
            }
            Action::Seek(at) => {
                player.seek(at);
                graph.levels.reset_meter();
            }
            Action::ResetMeter => graph.levels.reset_meter(),
            Action::Audition(source, pitch, velocity) => player.audition(source, pitch, velocity),
            Action::AuditionImpulse(node) => player.audition_impulse(node),
            Action::ListenEffect(target) => player.listen_effect(target),
            Action::Release => player.release(),
            Action::ResetClip => graph.levels.reset_clip(),
            Action::Analysis(_) => unreachable!(),
        }
        // A preview or pause can end before this callback publishes its next reading.
        if (!was_held && player.programme_held) || matches!(action, Action::Pause) {
            graph.levels.pause_interpolation();
        }
        if action.clears_activity() || !player.active() {
            graph.levels.reset_envelopes();
            self.feed.invalidate();
        }
    }

    fn activate(&mut self, slot: &mut Option<Box<Graph>>) {
        self.capture_run = super::capture::new_run();
        if let (Some(active), Some(next)) = (&mut self.graph, &mut *slot) {
            if active.player.same_project(&next.player) {
                next.levels.adopt(&mut active.levels);
                // Replacing a graph pauses playback, even when Play follows in this callback.
                next.levels.pause_interpolation();
            }
            active.player.replace(&mut next.player);
            std::mem::swap(&mut active.levels, &mut next.levels);
        } else {
            std::mem::swap(&mut self.graph, slot);
        }
        self.feed.invalidate();
        self.progress.report(None);
    }

    fn hand_back(&mut self, message: Message) {
        // This is the only producer. Each pop has reserved a slot in this queue.
        if self.retire.push(message).is_err() {
            unreachable!("reserved retirement slot")
        }
    }

    fn apply_pending(&mut self) -> (Option<Fault>, u64) {
        let mut resets = 0;
        let emergency = self.progress.overflow.swap(0, Relaxed);
        let mut fault = (emergency != 0).then_some(Fault::Overflow);
        // Keep one spare retirement slot even if an emergency clear follows.
        for _ in 0..CAPACITY {
            if self.retire.slots() < 2 {
                break;
            }
            let Ok(mut message) = self.rx.pop() else {
                break;
            };
            match &mut message {
                Message::Graph(slot) => self.activate(slot),
                Message::Score(next, edit) => {
                    // Every score contains all controls. A superseded gain must never
                    // start a ramp, even if the next score also changes other controls.
                    if *edit == Edit::Gain && matches!(self.rx.peek(), Ok(Message::Score(..))) {
                        self.coalesced = self.coalesced.wrapping_add(1);
                    } else if let Some(graph) = &mut self.graph {
                        let active = graph.player.active();
                        if let Err(error) = graph.player.refresh(next) {
                            fault = Some(error);
                        }
                        // A MIDI group edit can end an audition before render
                        // samples the transport state for this block.
                        if active && !graph.player.active() {
                            self.feed.invalidate();
                        }
                    }
                }
                Message::Transport(action) => {
                    if action.clears_activity() {
                        if let Some(graph) = &self.graph {
                            graph.levels.clear_layers();
                        }
                        self.progress
                            .activity_resets
                            .fetch_add(1, std::sync::atomic::Ordering::Release);
                    }
                    if matches!(action, Action::ResetMeter) {
                        resets += 1;
                    }
                    if fault.is_none() {
                        self.transport(*action)
                    }
                    continue;
                }
            }
            self.hand_back(message);
        }
        if emergency & CLEAR != 0 {
            let retired = self.graph.take();
            self.hand_back(Message::Graph(retired));
            self.feed.invalidate();
        } else if emergency & STOP != 0 {
            self.transport(Action::Stop);
        }
        (fault, resets)
    }

    pub fn render(&mut self, out: &mut [Frame]) {
        let (mut failure, resets) = self.apply_pending();
        if let Some(graph) = &mut self.graph {
            let before = graph.levels.now();
            let active = graph.player.active();
            let playing = graph.player.playing;
            if failure.is_none() {
                let mut observer = graph.levels.observe(&mut self.feed);
                failure = graph.player.render(out, &mut observer).err();
            }
            if failure.is_some() {
                graph.player.pause();
                graph.levels.clear_layers();
                // The device discards the entire block, including any already observed prefix.
                graph.levels.reset_meter();
                graph.levels.reset_envelopes();
                out.fill([0.; 2]);
            }
            if playing && !graph.player.playing && failure.is_none() {
                graph.levels.finish_meter();
            }
            graph
                .levels
                .publish_meter(graph.player.playing, graph.player.programme_held);
            if !graph.player.active() {
                if active {
                    self.feed.invalidate()
                }
                let rendered = (graph.levels.now() - before) as usize;
                graph.levels.idle(out.len().saturating_sub(rendered));
            }
            self.progress
                .position
                .store(graph.player.position().to_bits(), Relaxed);
            self.progress.playing.store(graph.player.playing, Relaxed);
        } else {
            out.fill([0.; 2]);
            self.progress.position.store(0, Relaxed);
            self.progress.playing.store(false, Relaxed);
        }
        if resets != 0 {
            self.progress
                .meter_resets
                .fetch_add(resets, std::sync::atomic::Ordering::Release);
        }
        // A block is a single timestamp for all pointer events arriving before
        // the next callback. Count whole passes even when the cursor wraps.
        self.elapsed = self.elapsed.wrapping_add(out.len() as u64);
        let cursor = self
            .graph
            .as_ref()
            .filter(|g| g.player.playing)
            .map(|g| g.player.cursor);
        self.progress
            .capture
            .publish(self.capture_run, self.elapsed, cursor);
        self.progress.epoch.store(self.feed.epoch(), Relaxed);
        self.progress.skipped.store(self.feed.skipped(), Relaxed);
        if failure.is_some() {
            self.progress.report(failure)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Instrument, Layout, MasterReading,
        analysis::Levels,
        fixtures::reference,
        live::Controller,
        live_tests::no_heap,
        render::{Plan, Player},
        render_tests::plan,
    };
    use diva_domain::{LoopRange, Project, Time};

    fn looping(p: &mut Project) {
        p.loop_range = LoopRange {
            enabled: true,
            start: Time::ZERO,
            end: Time::new(1, 750),
        };
    }

    fn monitor(p: &Project, plan: Plan) -> Callback {
        let (_control, mut callback) = Controller::channel(48000).unwrap();
        callback.graph = Some(Box::new(Graph {
            player: Player::new(plan),
            levels: Levels::new(p, 48000),
        }));
        callback
    }

    fn reading(callback: &Callback) -> MasterReading {
        callback
            .graph
            .as_ref()
            .unwrap()
            .levels
            .published()
            .programme()
            .unwrap()
            .0
    }

    #[test]
    fn master_meter_closes_the_true_peak_interpolator_at_preview_entry_inside_a_loop() {
        let run = |halves: bool| {
            let (mut p, osc, _) = reference();
            looping(&mut p);
            let mut callback = monitor(&p, plan(&p));
            let mut block = [[0.; 2]; 128];
            no_heap(|| {
                callback.transport(Action::Play);
                callback.render(&mut block[..1]);
                callback.transport(Action::Audition(osc, 61, 100));
                if halves {
                    callback.render(&mut block[..64]);
                    callback.render(&mut block[64..]);
                } else {
                    callback.render(&mut block);
                }
                callback.transport(Action::Pause);
                callback.render(&mut block[..1]);
            });
            reading(&callback)
        };
        let single = run(false);
        let divided = run(true);
        assert_eq!(single.frames, 2);
        assert_eq!(single.true_peak_db, divided.true_peak_db);
        assert_eq!(single.true_peak_db[0], 0.);
    }

    #[test]
    fn master_meter_excludes_preview_delayed_past_a_limiter_loop_wrap() {
        let (mut p, osc, _) = reference();
        p.patterns[0].notes.clear();
        p.loop_range = LoopRange {
            enabled: true,
            start: Time::ZERO,
            end: Time::new(1, 96),
        };
        p.nodes[0].controls.insert(diva_domain::Param::Limiter, 1.);
        let mut callback = monitor(&p, plan(&p));
        let mut block = [[0.; 2]; 970];
        no_heap(|| {
            callback.transport(Action::Play);
            callback.render(&mut block);
            callback.transport(Action::Audition(osc, 61, 100));
            callback.render(&mut block[..315]);
        });
        assert!(block[..315].iter().any(|frame| frame[0] != 0.));
        let measured = reading(&callback);
        assert_eq!(measured.frames, 775);
        assert_eq!(measured.true_peak_db, [f32::NEG_INFINITY; 2]);
    }

    #[test]
    fn master_meter_separates_graph_changes_even_when_play_is_already_queued() {
        use diva_domain::{Effect, Node, NodeKind};
        let run = |render_pause: bool| {
            let (mut p, _, _) = reference();
            let mut callback = monitor(&p, plan(&p));
            p.patterns[0].notes[0].start = Time::new(1, 96000);
            p.nodes
                .push(Node::new(NodeKind::Effect(Effect::Eq), "EQ", 0., 0.));
            let mut next = monitor(&p, plan(&p)).graph.take();
            let mut block = [[0.; 2]; 1];
            no_heap(|| {
                callback.transport(Action::Play);
                callback.render(&mut block);
                assert_eq!(block[0], [1., -0.5]);
                callback.activate(&mut next);
                if render_pause {
                    callback.render(&mut block);
                    assert_eq!(block[0], [0., 0.]);
                }
                callback.transport(Action::Play);
                callback.render(&mut block);
                assert_eq!(block[0], [1., -0.5]);
                callback.transport(Action::Pause);
                callback.render(&mut block);
            });
            reading(&callback)
        };
        let immediate = run(false);
        let separate = run(true);
        assert_eq!(separate.frames, 2);
        assert_eq!(immediate.frames, separate.frames);
        assert_eq!(separate.true_peak_db[0], 0.);
        assert_eq!(immediate.true_peak_db, separate.true_peak_db);
    }

    struct FaultAfter(usize);
    impl Instrument for FaultAfter {
        fn layout(&self) -> Layout {
            Layout::Stereo
        }
        fn note_on(&mut self, _: u8, _: u8, _: f32, _: f32) {}
        fn note_off(&mut self, _: u8) {}
        fn active_voices(&self) -> u32 {
            1
        }
        fn reset(&mut self) {}
        fn render(&mut self, out: &mut [Frame]) {
            for frame in out {
                *frame = if self.0 > 0 {
                    self.0 -= 1;
                    [0.8; 2]
                } else {
                    [f32::NAN; 2]
                };
            }
        }
    }

    #[test]
    fn master_meter_invalidates_a_pass_if_a_late_failure_discards_the_whole_block() {
        let (mut p, _, _) = reference();
        looping(&mut p);
        let bad =
            Plan::with_factory(&p, 48000, None, |_| Ok(Some(Box::new(FaultAfter(128))))).unwrap();
        let mut callback = monitor(&p, bad);
        let mut block = [[0.; 2]; 128];
        callback.transport(Action::Play);
        no_heap(|| callback.render(&mut block[..64]));
        assert_eq!(reading(&callback).frames, 64);
        no_heap(|| callback.render(&mut block));
        assert_eq!(block, [[0.; 2]; 128]);
        assert_eq!(reading(&callback), MasterReading::default());
    }
}
