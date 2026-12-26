//! A replaceable output backend. Device negotiation and recovery run on the
//! control thread and never affect project history or the offline renderer.
mod format;
mod output;
#[cfg(test)]
mod tests;

use crate::{
    Analysis, AudioStatus, DeviceSettings, EngineError, PatchPaths,
    live::{Action, Controller, require_recording_paths},
};
#[cfg(test)]
use cpal::{ErrorKind, SampleFormat};
use diva_domain::{Project, Time};
use diva_vst3::Instruments;
use format::{Endpoint, Format, Selection};
pub use output::CallbackTiming;
use output::{CHANGED, Events, LOST, Output};
use rtrb::Consumer;
use std::sync::{Arc, atomic::Ordering::Relaxed};
use std::time::{Duration, Instant};

trait Backend {
    type Stream;
    fn resolve(&mut self, choice: Option<&str>) -> Result<Endpoint, EngineError>;
    fn open(
        &mut self,
        settings: &DeviceSettings,
        selected: &Selection,
        output: Output,
    ) -> Result<Self::Stream, EngineError>;
    fn start(&mut self, _stream: &mut Self::Stream) -> Result<(), EngineError> {
        Ok(())
    }
}

fn missing(id: Option<&str>) -> EngineError {
    EngineError::Device(format!(
        "{} is unavailable. Reconnect it or select another output.",
        id.unwrap_or("System Default")
    ))
}

struct Active<S> {
    stream: S,
    control: Controller,
    events: Arc<Events>,
    timings: Consumer<CallbackTiming>,
}

struct Host<B: Backend> {
    backend: B,
    active: Option<Active<B::Stream>>,
    settings: DeviceSettings,
    analysis: Analysis,
    current: Option<(Project, PatchPaths, Instruments)>,
    status: AudioStatus,
    next_probe: Instant,
}

impl<B: Backend> Host<B> {
    fn new(backend: B, settings: DeviceSettings) -> Self {
        let mut host = Self {
            backend,
            active: None,
            settings,
            analysis: Analysis::default(),
            current: None,
            status: AudioStatus::default(),
            next_probe: Instant::now(),
        };
        host.reopen();
        host
    }

    fn reopen(&mut self) {
        if let Err(error) = self.select(self.settings.clone()) {
            self.offline(error)
        }
    }

    fn offline(&mut self, error: EngineError) {
        self.active = None;
        self.status = AudioStatus {
            position: self.status.position,
            error: Some(error.to_string()),
            ..Default::default()
        };
        self.next_probe = Instant::now() + Duration::from_secs(1);
    }

    fn select(&mut self, settings: DeviceSettings) -> Result<(), EngineError> {
        let endpoint = self.backend.resolve(settings.id.as_deref())?;
        let selected = endpoint.select(&settings)?;
        let (mut control, callback) = Controller::channel(selected.info.rate)?;
        if let Some((project, paths, instruments)) = &self.current {
            control.update_with_instruments(project, paths, instruments)?;
        }
        control.action(Action::Analysis(self.analysis));
        if let Some(active) = &mut self.active {
            active.control.poll(&mut self.status)
        }
        if self.status.position > 0. {
            let time = Time::new((self.status.position * 1e9).round() as i64, 1_000_000_000);
            control.action(Action::Seek(time));
        }
        let (output, timings) = Output::new(&selected.info, callback);
        let events = Arc::clone(&output.events);
        let stream = self.backend.open(&settings, &selected, output)?;
        let mut next = Active {
            stream,
            events,
            control,
            timings,
        };
        self.backend.start(&mut next.stream)?;
        self.active = Some(next);
        self.settings = settings;
        self.status = AudioStatus {
            position: self.status.position,
            device: Some(selected.info),
            ..Default::default()
        };
        Ok(())
    }

    fn update(&mut self, project: &Project, patches: &PatchPaths) -> Result<(), EngineError> {
        self.update_with_instruments(project, patches, &Instruments::new())
    }

    fn update_with_instruments(
        &mut self,
        project: &Project,
        patches: &PatchPaths,
        instruments: &Instruments,
    ) -> Result<(), EngineError> {
        if let Some(active) = &mut self.active {
            active
                .control
                .update_with_instruments(project, patches, instruments)?;
        } else {
            project.validate()?;
            crate::render::check_instruments(project, instruments, diva_vst3::Mode::Live)?;
            require_recording_paths(project, patches)?;
            for node in &project.nodes {
                if let Some(patch) = &node.patch
                    && !patches.contains_key(&node.id)
                {
                    return Err(EngineError::Dependency(patch.bank.clone()));
                }
            }
        }
        if self
            .current
            .as_ref()
            .is_none_or(|(p, ..)| p.id != project.id)
        {
            self.status.position = 0.
        }
        self.current = Some((project.clone(), patches.clone(), instruments.clone()));
        Ok(())
    }

    fn action(&mut self, action: Action) {
        if let Action::Analysis(mode) = action {
            self.analysis = mode
        }
        if let Some(active) = &mut self.active {
            active.control.action(action)
        } else {
            match action {
                Action::Seek(time) | Action::PlayFrom(time) => {
                    if let Some((p, ..)) = &self.current {
                        self.status.position = time.clamp(Time::ZERO, p.length).as_f64();
                    }
                }
                Action::Stop => self.status.position = 0.,
                _ => (),
            }
        }
    }

    fn clear(&mut self) {
        if let Some(active) = &mut self.active {
            active.control.clear()
        }
        self.current = None;
        self.status.position = 0.;
        self.status.playing = false;
    }

    fn poll(&mut self) -> &AudioStatus {
        if let Some(active) = &mut self.active {
            active.control.poll(&mut self.status);
            self.status.xruns = active.events.xruns.load(Relaxed);
            let count = active.events.frames.load(Relaxed);
            if let Some(device) = &mut self.status.device
                && count != 0
            {
                device.buffer = count
            }
            match active.events.route.swap(0, Relaxed) {
                CHANGED if self.settings.id.is_none() => {
                    let resume = self.status.playing;
                    self.reopen();
                    if resume && self.active.is_some() {
                        self.action(Action::Play)
                    }
                }
                0 | CHANGED => (),
                LOST => self.offline(missing(self.settings.id.as_deref())),
                _ => self.offline(EngineError::Device("The stream needs to reopen.".into())),
            }
        } else if Instant::now() >= self.next_probe {
            self.reopen()
        }
        &self.status
    }

    fn timings(&mut self) -> Vec<CallbackTiming> {
        let mut samples = Vec::new();
        if let Some(active) = &mut self.active {
            while let Ok(sample) = active.timings.pop() {
                samples.push(sample)
            }
        }
        samples
    }
}

mod core_audio;
use core_audio::CoreAudio;
pub use core_audio::list_devices;
use diva_domain::Id;

/// Real-time audio adapter. Opening an unavailable route leaves editing and
/// offline rendering intact. Read the actual route and recoverable errors via poll.
pub struct AudioEngine {
    host: Host<CoreAudio>,
}

impl AudioEngine {
    pub fn new(settings: DeviceSettings) -> Self {
        Self {
            host: Host::new(CoreAudio, settings),
        }
    }
    pub fn select_device(&mut self, settings: DeviceSettings) -> Result<(), EngineError> {
        self.host.select(settings)
    }
    pub fn update(&mut self, project: &Project, patches: &PatchPaths) -> Result<(), EngineError> {
        self.host.update(project, patches)
    }
    /// Supply trusted module locations separately from portable project state.
    pub fn update_with_instruments(
        &mut self,
        project: &Project,
        patches: &PatchPaths,
        instruments: &Instruments,
    ) -> Result<(), EngineError> {
        self.host
            .update_with_instruments(project, patches, instruments)
    }
    pub fn clear(&mut self) {
        self.host.clear()
    }
    /// Resume at the current render position.
    pub fn play(&mut self) {
        self.host.action(Action::Play)
    }
    /// Seek and start in one callback command, even when the status display lags.
    pub fn play_from(&mut self, at: Time) {
        self.host.action(Action::PlayFrom(at))
    }
    pub fn pause(&mut self) {
        self.host.action(Action::Pause)
    }
    pub fn stop(&mut self) {
        self.host.action(Action::Stop)
    }
    pub fn seek(&mut self, at: Time) {
        self.host.action(Action::Seek(at))
    }
    pub fn audition(&mut self, source: Id, pitch: u8, velocity: u8) {
        self.host.action(Action::Audition(source, pitch, velocity))
    }
    /// Audition a response while playback is stopped, without advancing the timeline.
    pub fn audition_impulse(&mut self, node: Id) {
        self.host.action(Action::AuditionImpulse(node))
    }
    /// Temporarily monitor an effect while held. Release with None.
    pub fn listen_effect(&mut self, target: Option<crate::EffectListen>) {
        self.host.action(Action::ListenEffect(target))
    }
    pub fn release(&mut self) {
        self.host.action(Action::Release)
    }
    pub fn set_analysis(&mut self, mode: Analysis) {
        self.host.action(Action::Analysis(mode))
    }
    pub fn reset_meter(&mut self) {
        self.host.action(Action::ResetMeter)
    }
    pub fn reset_clip(&mut self) {
        self.host.action(Action::ResetClip)
    }
    pub fn poll(&mut self) -> &AudioStatus {
        self.host.poll()
    }
    /// Drain up to 16,384 callback timing records without stalling playback.
    pub fn take_timings(&mut self) -> Vec<CallbackTiming> {
        self.host.timings()
    }
}
