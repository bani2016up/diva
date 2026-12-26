//! Rune exchanges bounded requests and the newest status with a control worker.
//! The audio callback is owned entirely by diva-engine. It never uses this mailbox.

mod output;
mod preflight;
pub(crate) use preflight::Preflight;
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

pub(crate) struct Resources {
    paths: PatchPaths,
    instruments: diva_vst3::Instruments,
}

pub(crate) enum Request {
    Update(Arc<Project>, Resources),
    Clear,
    Play,
    PlayFrom(Time),
    Pause,
    Stop,
    Seek(Time),
    ResetClip,
    ResetMeter,
    Audition(diva_domain::Id, u8, u8),
    AuditionImpulse(diva_domain::Id),
    ListenEffect(Option<diva_engine::EffectListen>),
    Release,
    ListDevices,
    SelectDevice(DeviceSettings),
    Persist(std::path::PathBuf, output::Preferences),
    Analysis(diva_engine::Analysis),
}

#[derive(Default)]
struct Mailbox {
    commands: VecDeque<Request>,
    generation: u64,
    status: Option<AudioStatus>,
    error: Option<String>,
    // A failed update leaves the last valid plan running. Keep the error
    // until a successful update, even after the UI has shown the notice.
    preparation_error: Option<String>,
    overflow: bool,
    devices: Option<Result<Vec<diva_engine::DeviceInfo>, String>>,
    configured: Option<Result<DeviceSettings, String>>,
    #[cfg(test)]
    timings: Vec<diva_engine::CallbackTiming>,
    #[cfg(test)]
    updates: Vec<(std::time::Instant, std::time::Instant)>,
}

impl Mailbox {
    fn prepared(&mut self, result: Result<(), diva_engine::EngineError>) {
        self.preparation_error = result.err().map(|error| error.to_string());
    }

    fn permits(&self, request: &Request) -> bool {
        self.preparation_error.is_none()
            || !matches!(
                request,
                Request::Play
                    | Request::PlayFrom(_)
                    | Request::Audition(..)
                    | Request::AuditionImpulse(_)
                    | Request::ListenEffect(Some(_))
            )
    }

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

    fn publish(&mut self, generation: u64, mut status: AudioStatus) {
        if self.generation == generation {
            // Rune may draw less often than the audio worker polls. Carry
            // unread layer hits only within this transport generation.
            if let Some(previous) = self.status.take() {
                status.triggered_layers.extend(previous.triggered_layers);
            }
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
    reported_preparation_error: Option<String>,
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

    /// A hold gesture owns one temporary tap. Never publish it to project history.
    pub(crate) fn listen_effect(&mut self, target: Option<diva_engine::EffectListen>) {
        if self.effect_listen != target {
            self.effect_listen = target;
            self.send_audio(Request::ListenEffect(target));
        }
    }

    pub(crate) fn send_audio(&mut self, request: Request) {
        if matches!(
            request,
            Request::Pause
                | Request::Stop
                | Request::Clear
                | Request::Seek(_)
                | Request::PlayFrom(_)
        ) {
            self.effect_listen = None;
        }
        let Some(bridge) = self.audio.as_mut() else {
            return;
        };
        // Seeks still apply to a running plan after a failed hot update.
        // Detached documents get their cursor back on the next refresh.
        if bridge.detached && matches!(request, Request::Seek(_)) {
            return;
        }
        let mut mail = bridge.mail.lock().expect("audio mailbox");
        mail.push(request);
        if mail.overflow {
            self.effect_listen = None;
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
        self.audio.as_ref().is_none_or(|bridge| {
            !bridge.detached
                && bridge
                    .mail
                    .lock()
                    .expect("audio mailbox")
                    .preparation_error
                    .is_none()
        })
    }

    /// The overflow path keeps only Pause. Reinstall the current document and cursor
    /// on the next explicit playback or audition request, never resume on a timer.
    pub fn recover_audio(&mut self) -> bool {
        if self.audio.as_ref().is_some_and(|bridge| bridge.detached) {
            self.refresh_audio();
        }
        if !self.audio_attached() {
            if let Some(bridge) = &self.audio
                && let Some(error) = &bridge.mail.lock().expect("audio mailbox").preparation_error
            {
                self.notice = Some(error.clone());
            }
            return false;
        }
        if self.notice.as_deref() == Some(QUEUE_FULL) {
            self.notice = None;
        }
        true
    }

    pub fn refresh_audio(&mut self) {
        if let Some(target) = self.effect_listen
            && (self.project().node(target.node).is_none_or(|node| {
                target.effect != diva_domain::Effect::MultibandDynamics
                    && target
                        .band
                        .is_some_and(|id| !node.bands.iter().any(|b| b.id == id))
            }) || (target.effect == diva_domain::Effect::Utility
                && !self.utility_listen_enabled(target.node))
                || (target.effect.is_gate()
                    && !self.gate_listen_enabled(target.node, target.effect))
                || (target.effect == diva_domain::Effect::MultibandDynamics
                    && !self.multiband_listen_enabled(target.node)))
        {
            self.listen_effect(None);
        }
        if !self.files.ready() || !self.check_live_schedule() {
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
        self.send_audio(Request::Update(
            self.active_snapshot(),
            Resources {
                paths: self.files.dependencies.render_paths(),
                instruments: self.files.dependencies.instruments.clone(),
            },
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
        let (error, next, preparation_changed) = {
            let mut mail = bridge.mail.lock().expect("audio mailbox");
            let changed = bridge.reported_preparation_error != mail.preparation_error;
            if changed {
                if mail.preparation_error.is_some()
                    || self.notice == bridge.reported_preparation_error
                {
                    self.notice.clone_from(&mail.preparation_error);
                }
                bridge
                    .reported_preparation_error
                    .clone_from(&mail.preparation_error);
            }
            (mail.error.take(), mail.status.take(), changed)
        };
        let warning = error.is_some() || preparation_changed;
        if error.is_some() {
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
            || old.programme != status.programme
            || old.programme_held != status.programme_held
            || old.master.clip != status.master.clip
            || old.master.peak_db != status.master.peak_db
            || old.saturators != status.saturators
            || old.multiband != status.multiband
            || old.vocoders != status.vocoders
            || old.auto_filters != status.auto_filters
            || old.xruns != status.xruns
            || !old.midi.is_empty()
            || !status.midi.is_empty()
            || old.triggered_layers != status.triggered_layers
            || old.voices != status.voices
            || old.equalizer != status.equalizer
            || old.compressor_reduction != status.compressor_reduction
            || old.gates != status.gates;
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
        let clear_dry_monitor = old.playing
            && !status.playing
            && self
                .effect_listen
                .is_some_and(|target| target.effect == diva_domain::Effect::Vocoder);
        let old_error = output_changed
            .then(|| self.active_schedule_error())
            .flatten();
        self.status = status;
        if clear_dry_monitor {
            self.listen_effect(None);
        }
        if !self.status.playing || self.status.error.is_some() || output_changed {
            self.cancel_write();
        }
        self.reconcile_eq();
        if output_changed && (old_error.is_some() || self.active_schedule_error().is_some()) {
            if self.notice == old_error {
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
                || !self.status.triggered_layers.is_empty()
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
