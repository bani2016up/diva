use diva_domain::{Id, Project, Time};
use diva_engine::{Analysis, AudioEngine, DeviceSettings, PatchPaths, list_devices};

#[test]
fn explicit_missing_device_leaves_an_editable_project_and_never_uses_default_speakers() {
    let absent = DeviceSettings {
        id: Some(format!("absent-{}", Id::new())),
        ..Default::default()
    };
    let devices = list_devices().unwrap_or_default();
    assert!(
        devices
            .iter()
            .all(|d| d.channels >= 2 && !d.name.is_empty() && d.rate > 0)
    );
    let mut engine = AudioEngine::new(absent.clone());
    let mut p = Project::new("Off-device work");
    engine.update(&p, &PatchPaths::new()).unwrap();
    engine.seek(Time::new(1, 2));
    engine.play();
    engine.set_analysis(Analysis::All);
    engine.audition(Id::new(), 60, 100);
    let status = engine.poll();
    assert_eq!(status.position, 0.5);
    assert!(!status.playing);
    assert!(status.device.is_none());
    assert!(status.error.is_some());
    engine.play_from(Time::new(3, 4));
    let status = engine.poll();
    assert_eq!(status.position, 0.75);
    assert!(!status.playing && status.device.is_none());
    engine.release();
    engine.pause();
    engine.reset_clip();
    p.bpm = 147.;
    engine.update(&p, &PatchPaths::new()).unwrap();
    assert!(engine.select_device(absent).is_err());
    engine.stop();
    assert_eq!(engine.poll().position, 0.);
    engine.clear();
    assert!(engine.take_timings().is_empty());
}
