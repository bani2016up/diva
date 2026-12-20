use super::*;
use rune::{Env, Runtime};

pub fn run_workspace() -> Runtime<Workspace> {
    let mut rt = Runtime::new(
        Workspace::default(),
        view,
        (1512., 982.),
        Env {
            system_dark: true,
            scale: 2.,
        },
    );
    rt.frame(0.);
    rt
}

pub fn click(rt: &mut Runtime<Workspace>, key: &str) {
    let (x, y) = rt.find(key).unwrap_or_else(|| panic!("missing {key}"));
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(0.);
}

#[test]
fn native_window_exposes_workspace_canvas_and_transport() {
    let rt = run_workspace();
    for surface in ["canvas", "toolbar", "transport", "timeline"] {
        assert!(rt.find(surface).is_some(), "{surface} is not mounted");
    }
    assert_eq!(rt.presented("toolbar").unwrap().0, [0., 0., 1512., 40.]);
    assert_eq!(rt.presented("canvas").unwrap().0, [0., 40., 1512., 643.]);
    assert_eq!(rt.presented("transport").unwrap().0, [0., 683., 1512., 44.]);
    assert_eq!(rt.presented("timeline").unwrap().0, [0., 727., 1512., 255.]);
}

#[test]
fn resizing_and_folding_the_timeline_preserves_its_height() {
    let mut rt = run_workspace();
    let (x, y) = rt.find("resize-timeline").unwrap();
    rt.pointer_down(x, y);
    rt.pointer_move(x, y - 64.);
    rt.pointer_up(x, y - 64.);
    rt.frame(0.);
    let height = rt.presented("timeline").unwrap().0[3];
    assert_eq!(height, 319.);
    click(&mut rt, "toggle-timeline");
    assert_eq!(rt.presented("timeline").unwrap().0[3], 37.);
    assert!(rt.find("transport").is_some());
    click(&mut rt, "toggle-timeline");
    assert_eq!(rt.presented("timeline").unwrap().0[3], height);
}

#[test]
fn canceling_a_resize_from_compact_mode_keeps_the_expanded_height() {
    let mut rt = run_workspace();
    click(&mut rt, "toggle-timeline");
    let (x, y) = rt.find("resize-timeline").unwrap();
    rt.pointer_down(x, y);
    rt.pointer_move(x, y - 100.);
    rt.frame(0.);
    rt.cancel_pointer();
    rt.frame(0.);
    assert_eq!(rt.presented("timeline").unwrap().0[3], 37.);
    click(&mut rt, "toggle-timeline");
    assert_eq!(rt.presented("timeline").unwrap().0[3], 255.);
}
