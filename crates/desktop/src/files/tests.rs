use super::*;
use crate::tests::run_workspace;
use diva_domain::{Command, Time};
use rune::Runtime;
use std::time::{Duration, Instant};

pub(super) fn drain(rt: &mut Runtime<Workspace>) {
    // Rune queues a native file dialog answer for the next frame.
    rt.frame(0.);
    let deadline = Instant::now() + Duration::from_secs(30);
    while rt.state.files.worker.is_some() {
        assert!(Instant::now() < deadline, "file worker stalled");
        std::thread::sleep(Duration::from_millis(6));
        rt.update(|s, tx| {
            s.poll_files(tx);
        });
    }
    rt.frame(0.);
}

#[test]
fn headless_startup_keeps_the_three_collected_banks_alive() {
    let s = Workspace::demo("Night Drive");
    assert_eq!(s.project().name, "Night Drive");
    assert_eq!(s.transport.cursor, Time::new(17, 2));
    assert!(s.files.project.root().is_none());
    assert_eq!(s.files.dependencies.paths.len(), 3);
    assert!(s.files.dependencies.paths.values().all(|p| p.is_file()));
    for bank in Library::bundled().unwrap().sounds {
        assert_eq!(s.files.registry.sound(&bank.id).unwrap().sfz, bank.sfz);
    }
    assert!(!s.session.is_dirty());
}

#[test]
fn interactive_startup_loads_asynchronously_and_rejects_late_answers() {
    let mut rt = run_workspace();
    rt.update(|s, _| *s = Workspace::startup_interactive());
    assert!(rt.state.files.worker.is_some());
    assert_eq!(rt.state.project().name, "Untitled");
    rt.update(|s, tx| {
        assert_eq!(close_request(s, tx), rune::CloseResponse::Defer);
        s.apply(Command::RenameProject("Keep this draft".into()));
    });
    drain(&mut rt);
    assert_eq!(rt.state.project().name, "Keep this draft");
    assert!(rt.state.session.is_dirty());
    rt.update(|s, _| *s = Workspace::startup_interactive());
    drain(&mut rt);
    assert_eq!(rt.state.project().name, "Night Drive");
    assert_eq!(rt.state.files.dependencies.paths.len(), 3);
    assert!(
        rt.state
            .files
            .dependencies
            .paths
            .values()
            .all(|p| p.is_file())
    );
    assert!(rt.state.notice.is_none());
}

#[test]
fn interactive_startup_wakes_rune_without_pointer_or_keyboard_input() {
    let mut rt = crate::application()
        .with_state(Workspace::startup_interactive())
        .headless_runtime(
            (960., 520.),
            rune::Env {
                system_dark: true,
                scale: 1.,
            },
        );
    rt.frame(0.);
    let deadline = Instant::now() + Duration::from_secs(8);
    while rt.state.files.worker.is_some() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(45));
        rt.frame(0.045);
    }
    assert_eq!(rt.state.project().name, "Night Drive");
    assert_eq!(rt.state.files.dependencies.paths.len(), 3);
}

mod audio_player;
mod autosave;
mod dependencies;
mod export;
mod humanize;
mod lifecycle;

mod quantize;
mod recovery;
mod sampler;

mod convolution;
