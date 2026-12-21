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
        let Some(graph) = &mut self.graph else { return };
        let player = &mut graph.player;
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
            Action::Release => player.release(),
            Action::ResetClip => graph.levels.reset_clip(),
            Action::Analysis(_) => unreachable!(),
        }
        if matches!(
            action,
            Action::Stop | Action::Pause | Action::Seek(_) | Action::PlayFrom(_)
        ) || !player.active()
        {
            self.feed.invalidate();
        }
    }

    fn activate(&mut self, slot: &mut Option<Box<Graph>>) {
        if let (Some(active), Some(next)) = (&mut self.graph, &mut *slot) {
            if active.player.same_project(&next.player) {
                next.levels.adopt(&mut active.levels);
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

    fn apply_pending(&mut self) -> Option<Fault> {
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
                    } else if let Some(graph) = &mut self.graph
                        && let Err(error) = graph.player.refresh(next)
                    {
                        fault = Some(error);
                    }
                }
                Message::Transport(action) => {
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
        fault
    }

    pub fn render(&mut self, out: &mut [Frame]) {
        let mut failure = self.apply_pending();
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
        self.progress.epoch.store(self.feed.epoch(), Relaxed);
        self.progress.skipped.store(self.feed.skipped(), Relaxed);
        if failure.is_some() {
            self.progress.report(failure)
        }
    }
}
