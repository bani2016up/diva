use super::*;
use rune::{Env, Runtime};

pub fn run_workspace() -> Runtime<Workspace> {
    let mut rt = application().headless_runtime(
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

fn click_menu_item(rt: &mut Runtime<Workspace>, key: &str) {
    let [x, y, width, height] = rt.presented("menu-items").unwrap().0;
    let (_, position) = rt.find(key).unwrap_or_else(|| panic!("missing {key}"));
    if !(y..y + height).contains(&position) {
        let mut wheel = rune::WheelEvent::new(0., y + height / 2. - position);
        wheel.x = x + width / 2.;
        wheel.y = y + height / 2.;
        rt.wheel_event(wheel);
        for _ in 0..15 {
            rt.frame(0.03);
        }
    }
    click(rt, key);
}

pub fn add_at(rt: &mut Runtime<Workspace>, kind: &str, x: f32, y: f32) -> Id {
    let before = rt.state.project().nodes.len();
    rt.pointer_move(x, y);
    key(rt, rune::Key::Text("A".into()), rune::Mods::SHIFT);
    assert!(rt.find("add-master").is_none());
    let id = format!("add-{kind}");
    let name = rt.state.files.registry.get(&id).unwrap().name.clone();
    key(rt, rune::Key::Text(name), rune::Mods::NONE);
    click(rt, &id);
    let nodes = &rt.state.project().nodes;
    assert_eq!(nodes.len(), before + 1);
    nodes[before].id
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

#[test]
fn canvas_tools_return_from_zoom_without_resizing_the_timeline() {
    let mut rt = run_workspace();
    for tool in ["pan-tool", "select-tool", "zoom-in", "zoom-in"] {
        click(&mut rt, tool);
    }
    assert!(rt.find("back-to-graph").is_some());
    click(&mut rt, "back-to-graph");
    assert!(rt.find("back-to-graph").is_none());
    click(&mut rt, "zoom-out");
    click(&mut rt, "fit-canvas");
    assert_eq!(rt.presented("timeline").unwrap().0[3], 255.);
}

#[test]
fn wheel_zoom_and_trackpad_pinch_work_inside_the_canvas_only() {
    let mut rt = run_workspace();
    let mut zoom = rune::WheelEvent::new(0., 48.);
    zoom.mods.cmd = true;
    zoom.x = 322.;
    zoom.y = 760.;
    zoom.phase = rune::GesturePhase::Ended;
    rt.wheel_event(zoom);
    rt.frame(0.);
    assert!(rt.find("back-to-graph").is_none());
    rt.frame(0.35);
    zoom.y = 200.;
    zoom.phase = rune::GesturePhase::Moved;
    rt.pointer_move(zoom.x, zoom.y);
    rt.wheel_event(zoom);
    rt.frame(0.);
    assert!(
        rt.find("back-to-graph").is_some(),
        "manual camera {:?}",
        rt.state.canvas.manual
    );
    click(&mut rt, "fit-canvas");
    let mut pinch = rune::MagnifyEvent::new(0.5);
    pinch.x = 500.;
    pinch.y = 450.;
    rt.magnify_event(pinch);
    rt.frame(0.);
    assert!(rt.find("back-to-graph").is_some());
}

pub fn key(rt: &mut Runtime<Workspace>, key: rune::Key, mods: rune::Mods) {
    rt.key(rune::KeyEvent { key, mods });
    rt.frame(0.);
}

#[test]
fn hotkeys_pan_and_restore_the_exact_anchor() {
    use rune::{Key, Mods};
    let mut rt = run_workspace();
    key(&mut rt, Key::Text("h".into()), Mods::NONE);
    assert!(rt.state.canvas.pan_tool);
    let initial = rt.state.canvas.camera();
    let at = (220., 205.);
    rt.pointer_down(at.0, at.1);
    rt.pointer_move(245., 211.);
    rt.pointer_up(245., 211.);
    rt.frame(0.);
    let camera = rt.state.canvas.manual.unwrap();
    assert_eq!((camera.x - initial.x, camera.y - initial.y), (25., 6.));
    key(&mut rt, Key::Text("v".into()), Mods::NONE);
    assert!(!rt.state.canvas.pan_tool);
    let mut zoom = rune::WheelEvent::new(0., 48.);
    zoom.mods.cmd = true;
    zoom.x = at.0;
    zoom.y = at.1;
    rt.wheel_event(zoom);
    rt.frame(0.);
    let after = rt.state.canvas.manual.unwrap();
    assert!(after.zoom > camera.zoom);
    let pointer = [at.0, at.1 - 40.];
    let point = after.screen(camera.world(pointer));
    assert!((point[0] - pointer[0]).abs() < 0.001 && (point[1] - pointer[1]).abs() < 0.001);
    key(&mut rt, Key::Escape, Mods::NONE);
    assert_eq!(rt.state.canvas.manual, Some(camera));
    key(&mut rt, Key::Text("f".into()), Mods::NONE);
    assert!(rt.state.canvas.manual.is_none());
}

pub(crate) fn project_window(project: diva_domain::Project) -> Runtime<Workspace> {
    let mut rt = application_for(Workspace::for_project(project)).headless_runtime(
        (1512., 982.),
        Env {
            system_dark: true,
            scale: 2.,
        },
    );
    rt.frame(0.);
    rt
}

#[test]
fn empty_graph_has_one_master_and_leaves_space_for_writing() {
    let rt = run_workspace();
    let master = rt.state.project().master().id;
    let [x, _, w, h] = rt.presented(&format!("node-{master}")).unwrap().0;
    assert!(x > 755. && x + w < 1512.);
    assert!((w - 192. * 1.3).abs() < 1.);
    assert!((h - 288. * 1.3).abs() < 1.);
}

#[test]
fn fit_frames_negative_coordinates_and_group_bounds_including_padding() {
    use diva_domain::*;
    let mut p = Project::new("Geometry");
    p.nodes
        .push(Node::new(NodeKind::Oscillator, "Chords", -90., -150.));
    p.nodes
        .push(Node::new(NodeKind::Instrument, "Keys", 530., -100.));
    let mut group = Group::new("Keys", 0, vec![p.nodes[1].id, p.nodes[2].id]);
    group.bottom = 900.;
    let gid = group.id;
    p.groups.push(group);
    let rt = project_window(p);
    for id in rt
        .state
        .project()
        .nodes
        .iter()
        .map(|n| format!("node-{}", n.id))
        .chain([format!("group-{gid}")])
    {
        let [x, y, w, h] = rt.presented(&id).unwrap().0;
        assert!(
            x >= 20. && y >= 55. && x + w <= 1492. && y + h <= 678.,
            "{id}: {x} {y} {w} {h}"
        );
    }
}

#[test]
fn a_small_node_body_and_explicit_fit_center_it_but_its_title_only_selects() {
    use diva_domain::*;
    let mut p = Project::new("Camera");
    let keys = Node::new(NodeKind::Instrument, "Keys", 0., 0.);
    let key = format!("node-{}", keys.id);
    let header = format!("header-{}", keys.id);
    let fit = format!("fit-node-{}", keys.id);
    let master = format!("header-{}", p.master().id);
    p.nodes.push(keys);
    let mut rt = project_window(p);
    let initial = rt.presented(&key).unwrap().0;
    assert!(initial[2] < 260.);
    click(&mut rt, &key);
    let [x, _, w, _] = rt.presented(&key).unwrap().0;
    assert!((x + w / 2. - 756.).abs() < 1. && w > 500.);
    assert!(rt.find("back-to-graph").is_some());
    key_event_escape(&mut rt);
    assert_eq!(rt.presented(&key).unwrap().0, initial);
    click(&mut rt, &header);
    assert_eq!(rt.presented(&key).unwrap().0, initial);
    modifiers(
        &mut rt,
        rune::Mods {
            shift: true,
            ..rune::Mods::NONE
        },
    );
    click(&mut rt, &master);
    modifiers(&mut rt, rune::Mods::NONE);
    assert!(rt.find("group-selection").is_some());
    click(&mut rt, &header);
    assert!(rt.find("group-selection").is_none());
    assert_eq!(rt.presented(&key).unwrap().0, initial);
    assert!(!rt.state.session.can_undo());
    click(&mut rt, &fit);
    assert!(rt.presented(&key).unwrap().0[2] > 500.);
    key_event_escape(&mut rt);
    assert_eq!(rt.presented(&key).unwrap().0, initial);
}

fn key_event_escape(rt: &mut Runtime<Workspace>) {
    key(rt, rune::Key::Escape, rune::Mods::NONE);
}

#[test]
fn splitter_focus_includes_a_direct_blender_pair() {
    use diva_domain::*;
    let mut p = Project::new("Pair");
    let split = Node::new(NodeKind::Splitter, "Splitter", 0., 0.);
    let blend = Node::new(NodeKind::Blender, "Blender", 468., 0.);
    let key = format!("fit-node-{}", split.id);
    let target = format!("node-{}", blend.id);
    p.connections
        .extend([Port::A, Port::B].map(|port| Connection::new(&split, port, &blend, 0)));
    p.nodes.extend([split, blend]);
    let mut rt = project_window(p);
    click(&mut rt, &key);
    let [x, _, w, _] = rt.presented(&target).unwrap().0;
    assert!(x + w < 1512. && w > 290.);
}

#[test]
fn the_group_fit_action_sits_to_the_right_of_its_title() {
    use diva_domain::*;
    let mut p = Project::new("Group");
    p.nodes
        .push(Node::new(NodeKind::Effect(Effect::Delay), "Echo", 0., 0.));
    p.nodes.push(Node::new(
        NodeKind::Effect(Effect::Reverb),
        "Room",
        240.,
        0.,
    ));
    let g = Group::new("Air & Space", 0, vec![p.nodes[1].id, p.nodes[2].id]);
    let group = format!("group-{}", g.id);
    let fit = format!("fit-group-{}", g.id);
    p.groups.push(g);
    let mut rt = project_window(p);
    let [x, _, w, _] = rt.presented(&group).unwrap().0;
    assert!(rt.find(&fit).unwrap().0 > x + w * 0.7);
    click(&mut rt, &fit);
    assert!(rt.presented(&group).unwrap().0[2] > w * 2.);
}

mod search;

mod transport;

mod graph;

fn secondary(rt: &mut Runtime<Workspace>, id: &str) {
    let (x, y) = rt.find(id).unwrap_or_else(|| panic!("missing {id}"));
    rt.secondary_down(x, y);
    rt.secondary_up(x, y);
    rt.frame(0.);
}

pub fn drag(rt: &mut Runtime<Workspace>, id: &str, dx: f32, dy: f32, cancel: bool) {
    let (x, y) = rt.find(id).unwrap_or_else(|| panic!("missing {id}"));
    rt.pointer_down(x, y);
    rt.pointer_move(x + dx, y + dy);
    rt.frame(0.);
    if cancel {
        rt.cancel_pointer();
    } else {
        rt.pointer_up(x + dx, y + dy);
    }
    rt.frame(0.);
}

pub(crate) fn enter(rt: &mut Runtime<Workspace>, value: &str) {
    key(rt, rune::Key::Text(value.into()), rune::Mods::NONE);
    key(rt, rune::Key::Enter, rune::Mods::NONE);
}

mod groups;

pub(crate) fn modifiers(rt: &mut Runtime<Workspace>, mods: rune::Mods) {
    rt.physical_key_input_with_modifier(rune::PhysicalInput::Modifiers(mods), None, None, None);
    rt.frame(0.);
}

mod routing;

mod catalog;
pub(crate) mod piano;
mod timeline;

pub(crate) fn at(
    rt: &mut Runtime<Workspace>,
    id: &str,
    from: (f32, f32),
    delta: (f32, f32),
    cancel: bool,
) {
    let [x, y, w, h] = rt.presented(id).unwrap_or_else(|| panic!("missing {id}")).0;
    let left = x + w * from.0;
    let top = y + h * from.1;
    rt.pointer_down(left, top);
    if delta != (0., 0.) {
        rt.pointer_move(left + w * delta.0, top + h * delta.1);
    }
    rt.frame(0.);
    if cancel {
        key_event_escape(rt);
    }
    rt.pointer_up(left + w * delta.0, top + h * delta.1);
    rt.frame(0.);
}
mod auto_filter;
mod automation;
mod chorus;
mod flanger;
mod frequency_shifter;
mod gate;
mod multiband;
mod night_drive;
mod phaser;
mod playback;
mod processors;
pub(crate) mod retained;
mod rhythm;
mod session;
mod sounds;
mod splitter;

#[test]
fn the_native_window_controls_cannot_cover_project_or_fit() {
    for size in [(1512., 982.), (960., 520.)] {
        let mut rt = application().headless_runtime(
            size,
            Env {
                system_dark: true,
                scale: 2.,
            },
        );
        rt.frame(0.);
        let inset = rt.chrome_insets();
        let [left, _, _, _] = rt.presented("project").unwrap().0;
        let [right, _, w, _] = rt.presented("fit-canvas").unwrap().0;
        assert!(
            left >= inset.leading,
            "Project at {left} lies under native window controls ending at {}",
            inset.leading
        );
        assert!(right + w <= size.0 - inset.trailing);
        click(&mut rt, "project");
        assert!(rt.find("project-open").is_some());
    }
}
mod graphical_eq;

mod master_limiter;
mod pitch_shifter;
mod utility;
