use super::sources::Sources;
use super::{
    Action, AudioStatus, CAPACITY, CLEAR, Callback, Edit, FLUSH, Graph, Message, Progress, STOP,
};
use crate::{
    EngineError, Fault, PatchPaths,
    analysis::{Feed, Levels, Published, SpectrumReader},
    dsp::convolution::STAGING_BUDGET,
    render::{MidiScreen, Plan, PlanAssets, Player, Recordings, Score, Slots},
};
use diva_domain::Project;
use rtrb::{Consumer, Producer, RingBuffer};
use std::sync::{Arc, atomic::Ordering::Relaxed};

struct Revision {
    project: Project,
    patches: PatchPaths,
    instruments: diva_vst3::Instruments,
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
    requested_resets: u64,
    requested_activity_resets: u64,
    clearing_meter: bool,
    convolution_memory: usize,
    latency_error: Option<String>,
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
                requested_resets: 0,
                requested_activity_resets: 0,
                clearing_meter: false,
                convolution_memory: 0,
                latency_error: None,
                rate,
            },
            callback,
        ))
    }

    #[cfg(test)]
    pub(crate) fn convolution_memory(&self) -> usize {
        self.convolution_memory
    }

    fn retire(&mut self) {
        while let Ok(message) = self.retired.pop() {
            if let Message::Graph(Some(graph)) = &message {
                self.convolution_memory -= graph.player.convolution_memory();
            }
            drop(message);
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
        if matches!(
            action,
            Action::Play | Action::PlayFrom(_) | Action::Audition(..)
        ) && let Some(current) = &self.current
            && current
                .slots
                .values()
                .any(crate::render::Slot::latency_changed)
        {
            // Recover from the saved instance state on the control worker.
            // Rebuilding the graph recalculates both the plugin and route delays.
            let (project, patches, installed) = (
                current.project.clone(),
                current.patches.clone(),
                current.instruments.clone(),
            );
            if let Err(error) = self.update_with_instruments(&project, &patches, &installed) {
                self.latency_error = Some(format!(
                    "Could not rebuild VST3 latency compensation. {error}"
                ));
                return;
            }
        }
        // An overflow is reported in the next status, including for infallible UI actions.
        if self.send(Message::Transport(action)).is_err() {
            return;
        }
        if action.clears_activity() {
            self.requested_activity_resets = self.requested_activity_resets.wrapping_add(1);
        }
        if matches!(action, Action::ResetMeter) {
            self.requested_resets = self.requested_resets.wrapping_add(1);
            self.clearing_meter = true;
        }
    }

    #[cfg(test)]
    pub fn update(&mut self, project: &Project, patches: &PatchPaths) -> Result<Edit, EngineError> {
        self.update_with_instruments(project, patches, &diva_vst3::Instruments::new())
    }

    pub fn update_with_instruments(
        &mut self,
        project: &Project,
        patches: &PatchPaths,
        instruments: &diva_vst3::Instruments,
    ) -> Result<Edit, EngineError> {
        project.validate()?;
        let sources = Sources::inspect(
            project,
            patches,
            self.current
                .as_ref()
                .map(|old| (&old.sources, &old.project)),
        )?;
        let edit = self.current.as_ref().map_or(Edit::Plan, |old| {
            if old.sources != sources
                || old.instruments != *instruments
                || old.slots.values().any(crate::render::Slot::latency_changed)
            {
                Edit::Plan
            } else {
                Edit::classify(
                    &old.project,
                    project,
                    &old.patches,
                    patches,
                    Some(self.rate),
                )
            }
        });
        if edit == Edit::Visual {
            return Ok(edit);
        }
        let recordings = Recordings::prepare(project, patches, |id| {
            self.current
                .as_ref()
                .filter(|old| old.project.id == project.id && sources.unchanged(id, &old.sources))
                .map(|old| &old.recordings)
        })?;
        let (levels, midi, slots) = match edit {
            Edit::Visual => unreachable!(),
            Edit::Plan => {
                self.retire();
                let reusable = self
                    .current
                    .as_ref()
                    .map(|old| {
                        let mut slots =
                            sources.compatible(project, &old.sources, &old.project, &old.slots);
                        slots.retain(|id, _| old.instruments.get(id) == instruments.get(id));
                        slots
                    })
                    .unwrap_or_default();
                let plan = Plan::prepare(
                    project,
                    instruments,
                    self.rate,
                    None,
                    &reusable,
                    PlanAssets {
                        patches,
                        recordings: &recordings,
                        staging_bytes: STAGING_BUDGET - self.convolution_memory,
                    },
                )?;
                let convolution_memory = plan.owned_convolution_memory();
                let slots = Arc::new(plan.slots());
                let player = Player::new(plan);
                let levels = Levels::new(project, self.rate);
                let published = levels.published();
                let midi = player.midi();
                self.send(Message::Graph(Some(Box::new(Graph { player, levels }))))?;
                self.convolution_memory += convolution_memory;
                self.latency_error = None;
                (published, midi, slots)
            }
            Edit::Gain | Edit::Score => {
                let previous = &self.current.as_ref().expect("score revision").project;
                let score = Box::new(Score::revision(previous, project, self.rate, &recordings)?);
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
            instruments: instruments.clone(),
            levels,
            midi,
            slots,
            sources,
            recordings,
        });
        Ok(edit)
    }

    pub fn clear(&mut self) {
        self.latency_error = None;
        let _ = self.send(Message::Graph(None));
        self.current = None;
    }

    pub fn poll(&mut self, status: &mut AudioStatus) {
        self.retire();
        let progress = &self.progress;
        status.capture_clock = Some(super::CaptureClock::new(Arc::clone(progress), self.rate));
        status.position = f64::from_bits(progress.position.load(Relaxed));
        status.playing = progress.playing.load(Relaxed);
        status.skipped_analysis = progress.skipped.load(Relaxed);
        status.error = self
            .latency_error
            .clone()
            .or_else(|| progress.failure().map(|fault| fault.to_string()));
        status.master = Default::default();
        status.signals.clear();
        status.equalizer = None;
        status.compressor_reduction.clear();
        status.gates.clear();
        status.modulation.clear();
        status.envelopes.clear();
        status.lfo_phases.clear();
        status.saturators.clear();
        status.multiband.clear();
        status.vocoders.clear();
        status.auto_filters.clear();
        status.midi.clear();
        status.voices.clear();
        status.triggered_layers.clear();
        let Some(current) = &self.current else {
            status.programme = crate::MasterReading::default();
            status.programme_held = false;
            return;
        };
        let levels = &current.levels;
        // A control poll can run before the first callback after Reset, or during
        // publication. Never show a pre-reset reading while waiting for either.
        if self.clearing_meter {
            status.programme = crate::MasterReading::default();
        }
        if (!self.clearing_meter
            || progress
                .meter_resets
                .load(std::sync::atomic::Ordering::Acquire)
                == self.requested_resets)
            && let Some((meter, held)) = levels.programme()
        {
            self.clearing_meter = false;
            status.programme = meter;
            status.programme_held = held;
        }
        status.master = levels.master();
        status.modulation.extend(levels.modulation());
        status.envelopes.extend(levels.envelopes());
        status.lfo_phases.extend(levels.lfo_phases());
        status.saturators.extend(levels.saturators());
        status.gates.extend(levels.gates());
        status.multiband.extend(levels.multiband());
        status.vocoders.extend(levels.vocoders());
        status.auto_filters.extend(levels.auto_filters());
        status
            .signals
            .extend(levels.signals().map(|id| (id, levels.signal(id))));
        status
            .voices
            .extend(levels.instruments().map(|id| (id, levels.voices(id))));
        status
            .compressor_reduction
            .extend(levels.compressor_reduction());
        // Suppress stale hits between queueing a transport change and
        // applying it. Do not consume fresh starts until the reset lands.
        if progress
            .activity_resets
            .load(std::sync::atomic::Ordering::Acquire)
            == self.requested_activity_resets
        {
            for (id, mut mask) in levels.take_layer_activity().filter(|(_, mask)| *mask != 0) {
                let layers = current.project.node(id).unwrap().layers();
                while mask != 0 {
                    status
                        .triggered_layers
                        .insert(layers[mask.trailing_zeros() as usize].id);
                    mask &= mask - 1;
                }
            }
        }
        status.midi = current.midi.snapshot();
        let epoch = progress.epoch.load(Relaxed);
        status.equalizer = self.reader.equalizer(epoch);
        for (source, plot) in self.reader.snapshot(epoch) {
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

#[test]
fn audio_player_rejects_changed_files_and_accepts_identical_replacements() {
    let dir = tempfile::tempdir().unwrap();
    let (project, paths) = crate::audio_player_tests::song(dir.path());
    let a = project.audio_placements[0].recording;
    let b = project.audio_placements[1].recording;
    let (mut control, mut callback) = Controller::channel(48_000).unwrap();
    control.update(&project, &paths).unwrap();
    let mut out = [[0.; 2]; 16];
    callback.render(&mut out);
    let buffers = |ui: &Controller| {
        [a, b].map(|id| ui.current.as_ref().unwrap().recordings.buffer(id).unwrap())
    };
    let [first_a, first_b] = buffers(&control);
    let changed = dir.path().join("changed.wav");
    let original = std::fs::read(&paths[&b]).unwrap();
    let mut same_size = original.clone();
    same_size[44..48].copy_from_slice(&[0x01, 0, 0xff, 0xff]);
    let mut gain = project.clone();
    gain.nodes[1]
        .controls
        .insert(diva_domain::Param::Volume, -6.);
    for invalid in [std::fs::read(&paths[&a]).unwrap(), same_size] {
        std::fs::write(&changed, invalid).unwrap();
        std::fs::rename(&changed, &paths[&b]).unwrap();
        assert!(
            control.update(&gain, &paths).is_err(),
            "another recording was accepted under B's asset ID"
        );
        assert_eq!(buffers(&control), [first_a, first_b]);
        control.action(Action::PlayFrom(project.audio_placements[1].start));
        crate::live_tests::no_heap(|| callback.render(&mut out));
        assert_eq!(out[0], [-2. / 32768., 2. / 32768.]);
    }
    std::fs::write(&changed, original).unwrap();
    std::fs::rename(&changed, &paths[&b]).unwrap();
    assert_eq!(control.update(&project, &paths).unwrap(), Edit::Plan);
    let [second_a, second_b] = buffers(&control);
    assert_eq!(
        first_a, second_a,
        "the other recording must remain resident"
    );
    assert_ne!(
        first_b, second_b,
        "a new inode at the same path must replace the old buffer"
    );
    control.action(Action::PlayFrom(project.audio_placements[1].start));
    crate::live_tests::no_heap(|| callback.render(&mut out));
    assert_eq!(out[0], [-2. / 32768., 2. / 32768.]);
}

#[test]
fn audio_player_rejects_an_unplaced_replacement_before_a_gain_edit_without_loading_its_pcm() {
    use crate::live_tests::no_heap;
    use diva_domain::Param;
    use std::fs;

    let dir = tempfile::tempdir().unwrap();
    let (mut project, paths) = crate::audio_player_tests::song(dir.path());
    let a = project.audio_placements[0].recording;
    let b = project.audio_placements[1].recording;
    project.audio_placements.truncate(1);
    let (mut control, mut callback) = Controller::channel(48_000).unwrap();
    control.update(&project, &paths).unwrap();
    let buffers =
        |ui: &Controller| [a, b].map(|id| ui.current.as_ref().unwrap().recordings.buffer(id));
    let resident = buffers(&control);
    assert!(resident[0].is_some());
    assert!(resident[1].is_none());
    control.action(Action::Play);
    let mut out = [[0.; 2]; 16];
    no_heap(|| callback.render(&mut out));
    assert_eq!(out[0], [1. / 32768., -1. / 32768.]);

    let original = fs::read(&paths[&b]).unwrap();
    let mut other = original.clone();
    other[44..48].copy_from_slice(&[0x01, 0, 0xff, 0xff]);
    let replace = |bytes: &[u8]| {
        let temp = dir.path().join("candidate.wav");
        fs::write(&temp, bytes).unwrap();
        fs::rename(&temp, &paths[&b]).unwrap();
    };
    replace(&other);
    let mut gain = project.clone();
    gain.nodes[1].controls.insert(Param::Volume, -6.);
    for _ in 0..2 {
        let error = control.update(&gain, &paths).unwrap_err();
        assert!(error.to_string().contains("checksum"), "{error}");
        assert_eq!(control.current.as_ref().unwrap().project, project);
        assert_eq!(buffers(&control), resident);
    }
    no_heap(|| callback.render(&mut out));
    assert_eq!(out[0], [9. / 32768., -9. / 32768.]);
    let mut status = AudioStatus::default();
    control.poll(&mut status);
    assert!(status.playing);
    control.action(Action::Pause);
    no_heap(|| callback.render(&mut out));
    control.poll(&mut status);
    assert!(!status.playing);

    replace(&original);
    control.update(&gain, &paths).unwrap();
    assert_eq!(buffers(&control), resident);
    no_heap(|| callback.render(&mut out));
    control.poll(&mut status);
    assert!(!status.playing);
}

#[test]
fn audio_player_requires_every_unplaced_recording_path_before_publishing_a_live_plan() {
    let dir = tempfile::tempdir().unwrap();
    let (mut project, paths) = crate::audio_player_tests::song(dir.path());
    let b = project.audio_placements[1].recording;
    project.audio_placements.truncate(1);
    let mut incomplete = paths.clone();
    incomplete.remove(&b).unwrap();
    let mut mismatched = project.clone();
    mismatched
        .assets
        .iter_mut()
        .find(|a| a.id == b)
        .unwrap()
        .checksum = "0".repeat(64);

    let (mut control, _callback) = Controller::channel(48_000).unwrap();
    let missing = |result| {
        assert!(
            matches!(result, Err(EngineError::Dependency(name)) if name == format!("Recording {b}"))
        );
    };
    missing(control.update(&mismatched, &incomplete));
    missing(control.update(&project, &incomplete));
    assert!(control.current.is_none());
    control.update(&project, &paths).unwrap();
    missing(control.update(&project, &incomplete));
    missing(control.update(&mismatched, &incomplete));
    let current = control.current.as_ref().unwrap();
    assert_eq!(current.project, project);
    assert_eq!(current.patches, paths);
    assert!(current.recordings.buffer(b).is_none());
    assert_eq!(control.update(&project, &paths).unwrap(), Edit::Visual);
}

#[test]
fn audio_player_checks_unplaced_bytes_on_first_use_and_when_the_manifest_changes() {
    let dir = tempfile::tempdir().unwrap();
    let (mut project, paths) = crate::audio_player_tests::song(dir.path());
    let b = project.audio_placements[1].recording;
    project.audio_placements.truncate(1);
    let mut mismatched = project.clone();
    let asset = mismatched
        .assets
        .iter_mut()
        .find(|asset| asset.id == b)
        .unwrap();
    asset.checksum = "0".repeat(64);

    let (mut control, _callback) = Controller::channel(48_000).unwrap();
    assert!(control.update(&mismatched, &paths).is_err());
    assert!(control.current.is_none());
    control.update(&project, &paths).unwrap();
    assert!(control.update(&mismatched, &paths).is_err());
    assert_eq!(control.current.as_ref().unwrap().project, project);
    assert_eq!(control.update(&project, &paths).unwrap(), Edit::Visual);
}
