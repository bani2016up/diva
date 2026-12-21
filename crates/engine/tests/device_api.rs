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

fn require_recording_path_without_output(placed: bool) {
    use diva_domain::{Asset, AssetKind, AudioPlacement, Connection, Node, NodeKind, Port};
    use diva_engine::{EngineError, asset_digest};
    use std::path::Path;

    let mut engine = AudioEngine::new(DeviceSettings {
        id: Some(format!("absent-{}", Id::new())),
        ..Default::default()
    });
    engine
        .update(&Project::new("Previous"), &PatchPaths::new())
        .unwrap();
    engine.seek(Time::new(1, 2));
    assert!(engine.poll().device.is_none());

    let source = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../assets/sounds/studio-kit/samples/ClosedHiHat01-01.wav");
    let (bytes, checksum) = asset_digest(&source).unwrap();
    let mut project = Project::new("Takes");
    let mut player = Node::new(NodeKind::AudioPlayer, "Voice", 32., 48.);
    let id = Id::new();
    project.assets.push(Asset {
        id,
        kind: AssetKind::Recording,
        path: format!("Assets/{id}/voice.wav"),
        bytes,
        checksum,
        patches: vec![],
    });
    player.recordings.push(id);
    if placed {
        project
            .audio_placements
            .push(AudioPlacement::new(player.id, id, Time::ZERO, Time::ONE));
    }
    let player_id = player.id;
    project
        .connections
        .push(Connection::new(&player, Port::Out, project.master(), 0));
    project.nodes.push(player);
    project.validate().unwrap();

    for paths in [
        PatchPaths::new(),
        PatchPaths::from([(player_id, source.clone())]),
        PatchPaths::from([(id, Default::default())]),
    ] {
        let result = engine.update(&project, &paths);
        assert!(
            matches!(&result, Err(EngineError::Dependency(name)) if name == &format!("Recording {id}")),
            "paths {paths:?} gave {result:?}"
        );
        assert_eq!(engine.poll().position, 0.5);
    }
    engine
        .update(&project, &PatchPaths::from([(id, source)]))
        .unwrap();
    assert_eq!(engine.poll().position, 0.);
    assert!(engine.poll().device.is_none());
}

#[test]
fn audio_player_requires_a_placed_recording_path_without_output() {
    require_recording_path_without_output(true);
}

#[test]
fn audio_player_requires_an_unplaced_recording_path_without_output() {
    require_recording_path_without_output(false);
}
