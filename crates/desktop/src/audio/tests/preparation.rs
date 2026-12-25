//! Exercise worker messages using the real offline plan builder without a device.
use super::*;
use crate::tests::key;
use diva_domain::{AudioPlacement, Connection, Node, NodeKind, Port};
use diva_engine::Offline;
use diva_storage::ProjectFiles;
use rune::{Key, Mods};
use std::fs;
use std::time::{Duration, Instant};
use tempfile::tempdir;

fn wav(value: i16) -> Vec<u8> {
    let mut bytes = b"RIFF".to_vec();
    bytes.extend(38_u32.to_le_bytes());
    bytes.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
    bytes.extend(48_000_u32.to_le_bytes());
    bytes.extend(96_000_u32.to_le_bytes());
    bytes.extend(b"\x02\0\x10\0data\x02\0\0\0");
    bytes.extend(value.to_le_bytes());
    bytes
}

fn wait_until_ready(rt: &mut rune::Runtime<Workspace>) {
    rt.frame(0.);
    let deadline = Instant::now() + Duration::from_secs(10);
    while rt.state.files.active_modal() {
        assert!(Instant::now() < deadline, "{:?}", rt.state.notice);
        std::thread::sleep(Duration::from_millis(5));
        rt.update(|s, tx| {
            s.poll_files(tx);
        });
    }
    assert!(rt.state.files.ready());
    rt.frame(0.);
}

#[test]
fn audio_player_cannot_start_a_stale_plan_after_an_unplaced_recording_is_replaced_on_disk() {
    let dir = tempdir().unwrap();
    let (mut files, mut project) = ProjectFiles::create(dir.path(), "Voice").unwrap();
    let path = dir.path().join("take.wav");
    let [a, b] = [8192, -8192].map(|value| {
        fs::write(&path, wav(value)).unwrap();
        files.collect_recording(&path).unwrap()
    });
    let mut node = Node::new(NodeKind::AudioPlayer, "Voice", 0., 0.);
    node.recordings = vec![a.id, b.id];
    let placed = AudioPlacement::new(node.id, a.id, Time::ZERO, Time::ONE);
    project
        .connections
        .push(Connection::new(&node, Port::Out, project.master(), 0));
    project.nodes.push(node);
    project.assets.extend([a, b.clone()]);
    project.audio_placements.push(placed.clone());
    files.save(&project).unwrap();

    let mut rt = run_workspace();
    key(
        &mut rt,
        Key::Command('o'),
        Mods {
            cmd: true,
            ..Mods::NONE
        },
    );
    rt.resolve_file_dialog(Some(files.root().unwrap().into()))
        .unwrap();
    wait_until_ready(&mut rt);
    rt.state.audio = Some(Bridge::default());
    rt.state.refresh_audio();
    let prepare = |s: &Workspace| {
        let request = pending(s)
            .into_iter()
            .find(|r| matches!(r, Request::Update(..)))
            .unwrap();
        let Request::Update(p, resources) = request else {
            unreachable!()
        };
        Offline::with_instruments(
            &p,
            &resources.paths,
            &resources.instruments,
            48_000,
            Time::ZERO,
            Time::ONE,
            0.,
        )
    };
    let mut first = prepare(&rt.state).unwrap();
    let mut frame = [[0.; 2]; 1];
    first.read(&mut frame).unwrap();
    assert_eq!(frame, [[0.25; 2]; 1]);

    let published = rt.state.files.dependencies.recordings[&b.id].clone();
    fs::write(&published, wav(8192)).unwrap();
    assert!(rt.state.apply(Command::ReplaceRecording(placed.id, b.id)));
    assert!(rt.state.files.ready());
    let failure = prepare(&rt.state).err().unwrap();
    let mail = rt.state.audio.as_ref().unwrap().mail.clone();
    mail.lock().unwrap().prepared(Err(failure));
    assert!(rt.state.read_audio());
    assert!(rt.state.notice.as_deref().unwrap().contains("checksum"));
    rt.frame(0.);
    click(&mut rt, "play");
    assert!(
        !rt.state.status.playing,
        "the UI started the previous recording"
    );
    assert!(!rt.state.audio_attached());
    key(&mut rt, Key::Text(" ".into()), Mods::SHIFT);
    assert!(!rt.state.status.playing);
    assert!(
        !pending(&rt.state)
            .iter()
            .any(|r| matches!(r, Request::PlayFrom(_) | Request::Play))
    );

    fs::write(published, wav(-8192)).unwrap();
    click(&mut rt, "project");
    click(&mut rt, "project-dependencies");
    click(&mut rt, "file-recheck");
    wait_until_ready(&mut rt);
    assert!(
        !rt.state.audio_attached(),
        "Recheck alone cannot clear a failed plan"
    );
    let mut second = prepare(&rt.state).unwrap();
    second.read(&mut frame).unwrap();
    assert_eq!(frame, [[-0.25; 2]; 1]);
    mail.lock().unwrap().prepared(Ok(()));
    assert!(rt.state.read_audio());
    assert_eq!(
        rt.state.notice.as_deref(),
        Some("All project resources are available")
    );
    assert!(rt.state.audio_attached());
    assert!(!rt.state.status.playing);
    click(&mut rt, "play");
    assert!(matches!(
        pending(&rt.state).as_slice(),
        [Request::PlayFrom(Time::ZERO)]
    ));
}

#[test]
fn audio_player_failed_hot_update_preserves_playback_until_pause_and_blocks_new_starts() {
    let mut rt = run_workspace();
    rt.state.audio = Some(Bridge::default());
    click(&mut rt, "play");
    let mail = rt.state.audio.as_ref().unwrap().mail.clone();
    {
        let mut m = mail.lock().unwrap();
        let (generation, requests) = m.take();
        assert!(matches!(requests.front(), Some(Request::PlayFrom(_))));
        m.prepared(Err(diva_engine::EngineError::Dependency("voice".into())));
        m.publish(
            generation,
            AudioStatus {
                playing: true,
                position: 0.75,
                ..Default::default()
            },
        );
    }
    assert!(rt.state.read_audio());
    assert!(rt.state.status.playing);
    assert_eq!(rt.state.transport.cursor, Time::new(3, 4));
    assert!(pending(&rt.state).is_empty());
    click(&mut rt, "pause");
    assert!(matches!(pending(&rt.state).as_slice(), [Request::Pause]));
    rt.state.audition(rt.state.project().master().id, 60, 90);
    key(&mut rt, Key::Text(" ".into()), Mods::SHIFT);
    assert!(!rt.state.status.playing, "Shift+Space resumed the old plan");
    click(&mut rt, "play");
    assert!(!rt.state.status.playing);
    assert!(pending(&rt.state).is_empty());
    assert!(rt.state.notice.as_deref().unwrap().contains("voice"));

    rt.state.seek(Time::bars(2));
    rt.state.refresh_audio();
    assert!(
        matches!(pending(&rt.state).as_slice(), [Request::Seek(t), Request::Update(..)] if *t == Time::bars(2))
    );
    assert!(!rt.state.audio_attached());
    mail.lock().unwrap().prepared(Ok(()));
    assert!(rt.state.read_audio());
    assert!(rt.state.notice.is_none());
    assert!(!rt.state.status.playing);
    key(&mut rt, Key::Text(" ".into()), Mods::SHIFT);
    assert_eq!(rt.state.transport.cursor, Time::bars(2));
    assert!(matches!(pending(&rt.state).as_slice(), [Request::Play]));
}

#[test]
fn audio_player_preparation_rejects_starts_queued_before_failure_and_accepts_recovery() {
    let mut m = Mailbox::default();
    let id = Project::new("Playback").master().id;
    m.push(Request::PlayFrom(Time::ONE));
    m.push(Request::Play);
    m.push(Request::Audition(id, 60, 90));
    m.push(Request::Release);
    m.push(Request::Pause);
    m.push(Request::Stop);
    m.push(Request::Seek(Time::ZERO));
    let (_, commands) = m.take();
    m.prepared(Err(diva_engine::EngineError::Dependency("voice".into())));
    let allowed: Vec<_> = commands.iter().filter(|r| m.permits(r)).collect();
    assert!(matches!(
        allowed.as_slice(),
        [
            Request::Release,
            Request::Pause,
            Request::Stop,
            Request::Seek(_)
        ]
    ));
    m.prepared(Ok(()));
    m.error = Some("Could not save audio settings.".into());
    assert!(commands.iter().all(|r| m.permits(r)));
}
