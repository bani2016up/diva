//! Rune exchanges bounded requests and the newest status with a control worker.
//! The audio callback is owned entirely by diva-engine. It never uses this mailbox.

mod output;
#[cfg(test)]
mod tests;
mod worker;
pub(crate) use output::Output;

use crate::Workspace;
use diva_domain::{Project, Time};
use diva_engine::{AudioStatus, DeviceSettings, PatchPaths};
use rune::Tx;
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

const QUEUE_FULL: &str = "Playback paused. The audio control queue was full.";

pub(crate) enum Request {
    Update(Arc<Project>, PatchPaths),
    Clear,
    Play,
    Pause,
    Stop,
    Seek(Time),
    ResetClip,
    Audition(diva_domain::Id, u8, u8),
    Release,
    ListDevices,
    SelectDevice(DeviceSettings),
    Persist(std::path::PathBuf, output::Preferences),
    #[cfg(test)]
    Analysis(diva_engine::Analysis),
}

#[derive(Default)]
struct Mailbox {
    commands: VecDeque<Request>,
    generation: u64,
    status: Option<AudioStatus>,
    error: Option<String>,
    overflow: bool,
    devices: Option<Result<Vec<diva_engine::DeviceInfo>, String>>,
    configured: Option<Result<DeviceSettings, String>>,
    #[cfg(test)]
    timings: Vec<diva_engine::CallbackTiming>,
    #[cfg(test)]
    updates: Vec<(std::time::Instant, std::time::Instant)>,
}

impl Mailbox {
    fn push(&mut self, request: Request) {
        if self.overflow {
            return;
        }
        if !matches!(request, Request::Update(..)) {
            self.generation = self.generation.wrapping_add(1);
            self.status = None;
        }
        if matches!(
            (self.commands.back(), &request),
            (Some(Request::Update(..)), Request::Update(..))
                | (Some(Request::Seek(_)), Request::Seek(_))
        ) {
            self.commands.pop_back();
        }
        if self.commands.len() == 64 {
            self.commands.clear();
            self.commands.push_back(Request::Pause);
            self.overflow = true;
        } else {
            self.commands.push_back(request);
        }
    }

    fn take(&mut self) -> (u64, VecDeque<Request>) {
        self.overflow = false;
        (self.generation, std::mem::take(&mut self.commands))
    }

    fn publish(&mut self, generation: u64, status: AudioStatus) {
        if self.generation == generation {
            self.status = Some(status);
        }
    }
}

#[derive(Default)]
pub(crate) struct Bridge {
    mail: Arc<Mutex<Mailbox>>,
    thread: Option<std::thread::Thread>,
    detached: bool,
    pending: bool,
}

impl Workspace {
    pub fn connect_audio(&mut self, settings: DeviceSettings) {
        match Bridge::start(settings) {
            Ok(bridge) => {
                self.audio = Some(bridge);
                self.refresh_audio();
                self.send_audio(Request::Seek(self.transport.cursor));
            }
            Err(error) => self.notice = Some(error.to_string()),
        }
    }

    pub(crate) fn send_audio(&mut self, request: Request) {
        let Some(bridge) = self.audio.as_mut() else {
            return;
        };
        let mut mail = bridge.mail.lock().expect("audio mailbox");
        mail.push(request);
        if mail.overflow {
            self.output.reject_if_applying(QUEUE_FULL);
            self.notice = Some(QUEUE_FULL.into());
            self.status.playing = false;
            bridge.detached = true;
        }
        bridge.pending = true;
        if let Some(thread) = &bridge.thread {
            thread.unpark()
        }
    }

    pub fn audio_attached(&self) -> bool {
        self.audio.as_ref().is_none_or(|bridge| !bridge.detached)
    }

    /// The overflow path keeps only Pause. Reinstall the current document and cursor
    /// on the next explicit playback or audition request, never resume on a timer.
    pub fn recover_audio(&mut self) -> bool {
        if !self.audio_attached() {
            self.refresh_audio();
        }
        let ready = self.audio_attached();
        if ready && self.notice.as_deref() == Some(QUEUE_FULL) {
            self.notice = None;
        }
        ready
    }

    pub fn loop_error(&self, project: &Project) -> Option<String> {
        if !project.loop_range.enabled {
            return None;
        }
        let rate = self
            .status
            .device
            .as_ref()
            .map(|d| d.rate)
            .filter(|r| *r != 0)
            .unwrap_or(48_000);
        diva_engine::validate_loop(project, rate)
            .err()
            .map(|e| e.to_string())
    }

    pub fn check_live_loop(&mut self) -> bool {
        if let Some(error) = self.loop_error(self.project()) {
            self.notice = Some(error);
            return false;
        }
        true
    }

    pub fn refresh_audio(&mut self) {
        if !self.files.ready() || !self.check_live_loop() {
            if let Some(bridge) = &mut self.audio {
                bridge.detached = true;
            }
            self.status.playing = false;
            self.flush_activity();
            self.send_audio(Request::Clear);
            return;
        }
        let Some(bridge) = &mut self.audio else {
            return;
        };
        let needs_position = std::mem::take(&mut bridge.detached);
        let project = self
            .preview
            .as_ref()
            .map(|p| p.snapshot())
            .unwrap_or_else(|| self.session.snapshot());
        self.send_audio(Request::Update(
            project,
            self.files.dependencies.paths.clone(),
        ));
        if needs_position {
            self.send_audio(Request::Seek(self.transport.cursor))
        }
    }

    fn read_audio(&mut self) -> bool {
        let Some(bridge) = &self.audio else {
            return false;
        };
        let (devices, configured) = {
            let mut mail = bridge.mail.lock().expect("audio mailbox");
            (mail.devices.take(), mail.configured.take())
        };
        let changed = devices.is_some() || configured.is_some();
        if let Some(reply) = devices {
            self.got_devices(reply);
        }
        if let Some(reply) = configured {
            self.configured(reply);
        }
        self.read_status() || changed
    }

    fn read_status(&mut self) -> bool {
        let Some(bridge) = &mut self.audio else {
            return false;
        };
        let (error, next) = {
            let mut mail = bridge.mail.lock().expect("audio mailbox");
            (mail.error.take(), mail.status.take())
        };
        let warning = error.is_some();
        if warning {
            self.notice = error;
        }
        let Some(status) = next else { return warning };
        bridge.pending = false;
        let old = &self.status;
        let changed = warning
            || old.playing
            || status.playing
            || old.device != status.device
            || old.error != status.error
            || old.master.clip != status.master.clip
            || old.master.peak_db != status.master.peak_db
            || old.xruns != status.xruns
            || !old.midi.is_empty()
            || !status.midi.is_empty()
            || old.voices != status.voices;
        if old.error != status.error && (status.error.is_some() || self.notice == old.error) {
            self.notice = status.error.clone();
        }
        if (old.playing || status.playing) && self.files.ready() {
            let time = Time::new((status.position * 1e9).round() as i64, 1_000_000_000);
            self.transport.cursor = time.clamp(Time::ZERO, self.session.project().length);
            if self.transport.follow {
                self.piano
                    .reveal(self.session.project(), self.transport.cursor);
            }
        }
        let output_changed =
            old.device.as_ref().map(|d| d.rate) != status.device.as_ref().map(|d| d.rate);
        let old_loop_error = output_changed
            .then(|| self.loop_error(self.project()))
            .flatten();
        self.status = status;
        if output_changed && (old_loop_error.is_some() || self.loop_error(self.project()).is_some())
        {
            if self.notice == old_loop_error {
                self.notice = None;
            }
            self.refresh_audio();
        }
        changed
    }

    pub fn poll_audio(&mut self, tx: &mut Tx) -> bool {
        let changed = self.read_audio();
        if let Some(bridge) = &self.audio {
            let active = bridge.pending
                || self.status.playing
                || !self.status.midi.is_empty()
                || self.status.voices.values().any(|count| *count != 0);
            tx.wake_at(tx.clock() + if active { 1. / 30. } else { 0.15 });
        }
        if changed {
            tx.instant()
        }
        changed
    }
}

#[cfg(test)]
mod trial;
