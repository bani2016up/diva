use super::*;
use diva_domain::{Node, NodeKind, Project};
use rune::{Key, Mods};

#[test]
fn name_search_filters_nodes_and_frames_the_chosen_hit() {
    let mut p = Project::new("Search");
    let keys = Node::new(NodeKind::Instrument, "Glass Keys", 0., 0.);
    let id = keys.id;
    p.nodes.push(keys);
    let mut rt = project_window(p);
    click(&mut rt, "search");
    let hit = format!("find-{id}");
    let other = format!("find-{}", rt.state.project().master().id);
    assert!(rt.find(&hit).is_some());
    assert!(rt.find(&other).is_some());
    key(&mut rt, Key::Text("glAss".into()), Mods::NONE);
    assert!(rt.find(&hit).is_some());
    assert!(rt.find(&other).is_none());
    key(&mut rt, Key::Enter, Mods::NONE);
    assert!(rt.find(&hit).is_none());
    let [x, _, w, _] = rt.presented(&format!("node-{id}")).unwrap().0;
    assert!(
        (x + w / 2. - 756.).abs() < 1. && w > 500.,
        "x={x}, w={w}, camera={:?}",
        rt.state.canvas.camera()
    );
}

#[test]
fn search_shortcut_text_editing_and_escape_leave_the_camera_untouched() {
    let mut rt = run_workspace();
    click(&mut rt, "zoom-in");
    let camera = rt.state.canvas.camera();
    key(
        &mut rt,
        Key::Command('f'),
        Mods {
            cmd: true,
            ..Mods::NONE
        },
    );
    assert!(rt.find("menu-filter").is_some());
    key(&mut rt, Key::Text("h".into()), Mods::NONE);
    assert!(!rt.state.canvas.pan_tool);
    assert!(rt.find("menu-empty").is_some());
    key(&mut rt, Key::Escape, Mods::NONE);
    assert!(rt.find("menu-filter").is_none());
    assert_eq!(rt.state.canvas.camera(), camera);
    key(&mut rt, Key::Escape, Mods::NONE);
    assert!(rt.state.canvas.manual.is_none());
}

#[test]
fn command_delete_cannot_return_to_a_different_node_after_accepting_search() {
    let (mut rt, id) = super::processors::processor(NodeKind::Instrument);
    click(&mut rt, &format!("header-{id}"));
    key(&mut rt, Key::Command('f'), Mods::CMD);
    let name = rt.state.project().master().name.clone();
    key(&mut rt, Key::Text(name), Mods::NONE);
    assert!(
        rt.find(&format!("find-{}", rt.state.project().master().id))
            .is_some()
    );
    key(&mut rt, Key::Enter, Mods::NONE);
    assert!(rt.find("menu-filter").is_none());
    assert!(rt.find("back-to-graph").is_some());
    rt.physical_key_input(
        rune::PhysicalInput::Key {
            key: rune::PhysicalKeyCode::Enter,
            mods: Mods::NONE,
            pressed: true,
            repeat: true,
            text: None,
            consumed_mods: Default::default(),
        },
        rune::KeyEvent {
            key: Key::Enter,
            mods: Mods::NONE,
        },
        None,
    );
    rt.frame(0.);
    key(&mut rt, Key::Backspace, Mods::CMD);
    assert!(
        rt.state.project().node(id).is_some(),
        "held Return selected the old node"
    );
    key(&mut rt, Key::Home, Mods::NONE);
    key(&mut rt, Key::Enter, Mods::NONE);
    key(&mut rt, Key::Backspace, Mods::CMD);
    assert!(rt.state.project().node(id).is_some());
}
