use super::{Bridge, Mailbox, Request};
use diva_engine::{AudioEngine, DeviceSettings};
use std::sync::{Arc, Mutex, Weak};
use std::thread;
use std::time::{Duration, Instant};

impl Bridge {
    pub(super) fn start(settings: DeviceSettings) -> std::io::Result<Self> {
        let mut bridge = Self::default();
        let weak = Arc::downgrade(&bridge.mail);
        let task = thread::Builder::new()
            .name("Diva audio control".into())
            .spawn(move || run(weak, settings))?;
        bridge.thread = Some(task.thread().clone());
        Ok(bridge)
    }
}

fn run(shared: Weak<Mutex<Mailbox>>, settings: DeviceSettings) {
    let mut engine = AudioEngine::new(settings);
    let mut next = Instant::now();
    let mut block = Duration::from_millis(20);
    while let Some(mail) = shared.upgrade() {
        let (generation, commands) = mail.lock().expect("audio mailbox").take();
        let mut changed_transport = false;
        for request in commands {
            // A start may have been queued before a previous Update in this
            // batch failed. Never send that start to the retained plan.
            if !mail.lock().expect("audio mailbox").permits(&request) {
                continue;
            }
            changed_transport |= matches!(
                request,
                Request::Play
                    | Request::PlayFrom(_)
                    | Request::Stop
                    | Request::Pause
                    | Request::Seek(_)
                    | Request::Clear
            );
            match request {
                Request::Update(project, resources) => {
                    #[cfg(test)]
                    let start = Instant::now();
                    let result = engine.update_with_instruments(
                        &project,
                        &resources.paths,
                        &resources.instruments,
                    );
                    mail.lock().expect("audio mailbox").prepared(result);
                    #[cfg(test)]
                    mail.lock()
                        .expect("audio mailbox")
                        .updates
                        .push((start, Instant::now()));
                }
                Request::Clear => engine.clear(),
                Request::Play => engine.play(),
                Request::PlayFrom(at) => engine.play_from(at),
                Request::Pause => engine.pause(),
                Request::Stop => engine.stop(),
                Request::Seek(at) => engine.seek(at),
                Request::ResetClip => engine.reset_clip(),
                Request::ResetMeter => engine.reset_meter(),
                Request::Audition(id, pitch, velocity) => engine.audition(id, pitch, velocity),
                Request::AuditionImpulse(id) => engine.audition_impulse(id),
                Request::ListenEffect(target) => engine.listen_effect(target),
                Request::Release => engine.release(),
                Request::ListDevices => {
                    let devices = diva_engine::list_devices().map_err(|error| error.to_string());
                    mail.lock().expect("audio mailbox").devices = Some(devices);
                }
                Request::SelectDevice(settings) => {
                    let result = engine
                        .select_device(settings.clone())
                        .map(|()| settings)
                        .map_err(|error| error.to_string());
                    mail.lock().expect("audio mailbox").configured = Some(result);
                }
                Request::Persist(path, saved) => {
                    if let Err(error) = saved.store(&path) {
                        mail.lock().expect("audio mailbox").error =
                            Some(format!("Could not save audio settings. {error}"));
                    }
                }
                #[cfg(test)]
                Request::Analysis(mode) => engine.set_analysis(mode),
            }
        }
        // Give the callback one hardware block to apply transport actions before reporting its position.
        if changed_transport {
            next = Instant::now() + block
        }
        if Instant::now() >= next {
            let status = engine.poll();
            if let Some(device) = &status.device {
                block = Duration::from_secs_f64(
                    (1.5 * f64::from(device.buffer) / f64::from(device.rate.max(1)))
                        .clamp(0.012, 0.2),
                );
            }
            mail.lock()
                .expect("audio mailbox")
                .publish(generation, status.clone());
            #[cfg(test)]
            mail.lock()
                .expect("audio mailbox")
                .timings
                .extend(engine.take_timings());
            next = Instant::now() + Duration::from_millis(30);
        }
        drop(mail);
        thread::park_timeout(next.saturating_duration_since(Instant::now()));
    }
}
