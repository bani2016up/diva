use super::sources::Sources;
use super::{
    Action, AudioStatus, CAPACITY, CLEAR, Callback, Edit, FLUSH, Graph, Message, Progress, STOP,
};
use crate::{
    EngineError, Fault, PatchPaths,
    analysis::{Feed, Levels, Published, SpectrumReader},
    render::{MidiScreen, Plan, Player, Recordings, Score, Slots},
};
use diva_domain::Project;
use rtrb::{Consumer, Producer, RingBuffer};
use std::sync::{Arc, atomic::Ordering::Relaxed};

struct Revision {
    project: Project,
    patches: PatchPaths,
    levels: Arc<Published>,
    midi: Arc<MidiScreen>,
    slots: Arc<Slots>,
    sources: Sources,
    recordings: Recordings,
}

pub(crate) struct Controller {
    tx: Producer<Message>,
    retired: Consumer<Message>,
    progress: Arc<Progress>,
    reader: SpectrumReader,
    current: Option<Revision>,
    rate: u32,
}

impl Controller {
    pub fn channel(rate: u32) -> Result<(Self, Callback), EngineError> {
        let (tx, rx) = RingBuffer::new(CAPACITY);
        let (retire, retired) = RingBuffer::new(2 * CAPACITY + 1);
        let (feed, packets) = Feed::channel(2048);
        let reader =
            SpectrumReader::start(rate, packets).map_err(|e| EngineError::Device(e.to_string()))?;
        let progress = Arc::new(Progress::default());
        let callback = Callback::new(rx, retire, Arc::clone(&progress), feed);
        Ok((
            Self {
                tx,
                retired,
                progress,
                reader,
                current: None,
                rate,
            },
            callback,
        ))
    }

    fn retire(&mut self) {
        while let Ok(message) = self.retired.pop() {
            drop(message)
        }
    }

    fn send(&mut self, message: Message) -> Result<(), EngineError> {
        self.retire();
        let fallback = match &message {
            Message::Graph(None) => CLEAR,
            Message::Transport(Action::Stop) => STOP,
            _ => FLUSH,
        };
        if self.tx.push(message).is_err() {
            self.progress.overflow.fetch_or(fallback, Relaxed);
            return Err(Fault::Overflow.into());
        }
        Ok(())
    }

    pub fn action(&mut self, action: Action) {
        // An overflow is reported in the next status, including for infallible UI actions.
        let _ = self.send(Message::Transport(action));
    }

    pub fn update(&mut self, project: &Project, patches: &PatchPaths) -> Result<Edit, EngineError> {
        project.validate()?;
        let sources = Sources::inspect(
            project,
            patches,
            self.current.as_ref().map(|old| &old.sources),
        )?;
        let edit = self.current.as_ref().map_or(Edit::Plan, |old| {
            if old.sources != sources {
                Edit::Plan
            } else {
                Edit::classify(&old.project, project, &old.patches, patches)
            }
        });
        if edit == Edit::Visual {
            return Ok(edit);
        }
        let previous = self
            .current
            .as_ref()
            .filter(|old| old.sources == sources && old.project.id == project.id)
            .map(|old| &old.recordings);
        let recordings = Recordings::prepare(project, patches, previous)?;
        let (levels, midi, slots) = match edit {
            Edit::Visual => unreachable!(),
            Edit::Plan => {
                let reusable = self
                    .current
                    .as_ref()
                    .map(|old| sources.compatible(project, &old.sources, &old.project, &old.slots))
                    .unwrap_or_default();
                let plan =
                    Plan::prepare(project, patches, self.rate, None, &reusable, &recordings)?;
                let slots = Arc::new(plan.slots());
                let player = Player::new(plan);
                let levels = Levels::new(project, self.rate);
                let published = levels.published();
                let midi = player.midi();
                self.send(Message::Graph(Some(Box::new(Graph { player, levels }))))?;
                (published, midi, slots)
            }
            Edit::Gain | Edit::Score => {
                let score = Box::new(Score::with_audio(project, self.rate, None, &recordings)?);
                let midi = score.midi();
                self.send(Message::Score(score, edit))?;
                let published = Arc::clone(&self.current.as_ref().unwrap().levels);
                (
                    published,
                    midi,
                    Arc::clone(&self.current.as_ref().unwrap().slots),
                )
            }
        };
        self.current = Some(Revision {
            project: project.clone(),
            patches: patches.clone(),
            levels,
            midi,
            slots,
            sources,
            recordings,
        });
        Ok(edit)
    }

    pub fn clear(&mut self) {
        let _ = self.send(Message::Graph(None));
        self.current = None;
    }

    pub fn poll(&mut self, status: &mut AudioStatus) {
        self.retire();
        let progress = &self.progress;
        status.position = f64::from_bits(progress.position.load(Relaxed));
        status.playing = progress.playing.load(Relaxed);
        status.skipped_analysis = progress.skipped.load(Relaxed);
        status.error = progress.failure().map(|fault| fault.to_string());
        status.master = Default::default();
        status.signals.clear();
        status.midi.clear();
        status.voices.clear();
        let Some(current) = &self.current else { return };
        let levels = &current.levels;
        status.master = levels.master();
        status
            .signals
            .extend(levels.signals().map(|id| (id, levels.signal(id))));
        status
            .voices
            .extend(levels.instruments().map(|id| (id, levels.voices(id))));
        status.midi = current.midi.snapshot();
        for (source, plot) in self.reader.snapshot(progress.epoch.load(Relaxed)) {
            let reading = match source {
                None => &mut status.master,
                Some(id) => {
                    if let Some(reading) = status.signals.get_mut(&id) {
                        reading
                    } else {
                        continue;
                    }
                }
            };
            reading.spectrum_db = plot.spectrum_db;
            reading.waveform = plot.waveform;
        }
    }
}
