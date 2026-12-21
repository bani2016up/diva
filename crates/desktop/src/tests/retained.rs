use super::*;
use diva_domain::{Command, Note, Time};
use std::cell::Cell;

thread_local! {
    pub(crate) static GRID:Cell<usize>=const{Cell::new(0)};
    pub(crate) static CLIP:Cell<usize>=const{Cell::new(0)};
    pub(crate) static MAPPINGS:Cell<usize>=const{Cell::new(0)};
}

#[test]
fn transport_ticks_and_camera_pan_reuse_the_static_dots_and_timeline_note_geometry() {
    let (mut rt, _, _, _, _) = super::catalog::arrangement();
    GRID.set(0);
    CLIP.set(0);
    for step in 0..10 {
        rt.update(move |s, tx| {
            s.status.playing = true;
            s.seek(Time::new(step, 16));
            let mut camera = s.canvas.camera();
            camera.x += 1.;
            s.canvas.manual = Some(camera);
            tx.instant()
        });
        rt.frame(1. / 30.);
    }
    assert_eq!((GRID.get(), CLIP.get()), (0, 0));
    click(&mut rt, "zoom-out");
    assert_eq!(GRID.get(), 1);
    assert_eq!(CLIP.get(), 0);
}

#[test]
fn editing_a_shared_verse_rebuilds_its_two_previews_and_keeps_bridge_cached() {
    let (mut rt, _, _, verse, _) = super::catalog::arrangement();
    CLIP.set(0);
    let add = Command::AddNote(verse, Note::new(64, Time::ONE, Time::new(1, 8), 90));
    rt.update(move |s, tx| {
        assert!(s.apply(add));
        tx.instant()
    });
    rt.frame(0.);
    assert_eq!(CLIP.get(), 2);
    CLIP.set(0);
    click(&mut rt, "undo");
    assert_eq!(CLIP.get(), 2);
}
