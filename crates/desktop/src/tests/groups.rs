use super::*;
use diva_domain::{Connection, Effect, Group, Node, NodeKind, Port};
use rune::{Key, Mods};

fn group_fixture(grouped: bool) -> (Runtime<Workspace>, Id, Id, Id) {
    let mut p = Project::new("Routes");
    let source = Node::new(NodeKind::Instrument, "Keys", 1020., 175.);
    let fx = Node::new(NodeKind::Effect(Effect::Delay), "Echo", 1440., 205.);
    let a = source.id;
    let b = fx.id;
    let group = Group::new("Room", 4, vec![a, b]);
    let frame = group.id;
    if grouped {
        p.groups.push(group);
    }
    p.connections
        .push(Connection::new(&source, Port::Out, &fx, 0));
    p.nodes.push(source);
    p.nodes.push(fx);
    (project_window(p), a, b, frame)
}

#[test]
fn shift_toggles_group_membership_without_changing_the_camera() {
    let (mut rt, a, b, _) = group_fixture(false);
    let initial = rt.state.canvas.camera();
    modifiers(
        &mut rt,
        Mods {
            shift: true,
            ..Mods::NONE
        },
    );
    for id in [a, b, a, a] {
        click(&mut rt, &format!("header-{id}"));
    }
    modifiers(&mut rt, Mods::NONE);
    assert_eq!(rt.state.canvas.camera(), initial);
    assert!(rt.find("group-selection").is_some());
    key(
        &mut rt,
        Key::Command('g'),
        Mods {
            cmd: true,
            ..Mods::NONE
        },
    );
    assert_eq!(rt.state.project().groups.len(), 1);
    let g = &rt.state.project().groups[0];
    assert!(g.members.contains(&a) && g.members.contains(&b));
    assert!(rt.find("palette").is_some());
    key_event_escape(&mut rt);
    click(&mut rt, "undo");
    assert!(rt.state.project().groups.is_empty());
    assert_eq!(rt.state.project().connections.len(), 1);
}

#[test]
fn move_resize_rename_and_ungroup_keep_routing_and_relative_positions() {
    let (mut rt, a, b, id) = group_fixture(true);
    let header = format!("group-title-{id}");
    let handle = format!("resize-group-{id}");
    let menu = format!("group-menu-{id}");
    let zoom = rt.state.canvas.camera().zoom;
    drag(&mut rt, &header, 32., -21., true);
    assert_eq!(rt.state.project().node(a).unwrap().x, 1020.);
    drag(&mut rt, &header, 32., -21., false);
    let p = rt.state.project();
    let x = p.node(a).unwrap().x;
    assert_eq!(x, 1020. + f64::from((32. / zoom / 12.).round() * 12.));
    assert_eq!(p.node(b).unwrap().x - x, 420.);
    assert_eq!(p.node(b).unwrap().y - p.node(a).unwrap().y, 24.);
    assert_eq!(rt.state.session.revision(), 1);
    drag(&mut rt, &handle, 65., 25., false);
    let g = rt.state.project().group(id).unwrap();
    assert!((g.right - f64::from(65. / zoom)).abs() < 0.01);
    assert!((g.bottom - f64::from(25. / zoom)).abs() < 0.01);
    click(&mut rt, &menu);
    click(&mut rt, "rename-group");
    enter(&mut rt, "Room & Air");
    assert_eq!(rt.state.project().group(id).unwrap().name, "Room & Air");
    click(&mut rt, &menu);
    click(&mut rt, "color-31");
    assert_eq!(rt.state.project().group(id).unwrap().color, 31);
    assert_ne!(rt.state.project().node(a).unwrap().color, 31);
    click(&mut rt, &menu);
    click(&mut rt, "ungroup");
    let p = rt.state.project();
    assert!(p.groups.is_empty());
    assert_eq!(p.node(a).unwrap().x, x);
    assert_eq!(p.connections.len(), 1);
    click(&mut rt, "undo");
    assert_eq!(rt.state.project().group(id).unwrap().name, "Room & Air");
}

#[test]
fn palette_arrow_preview_updates_the_branch_before_commit_and_escape_restores_it() {
    let (mut rt, a, b, id) = group_fixture(true);
    let swatch = format!("swatch-{a}");
    click(&mut rt, &swatch);
    for index in 0..32 {
        assert!(rt.find(&format!("color-{index}")).is_some());
    }
    key(&mut rt, Key::Right, Mods::NONE);
    key(&mut rt, Key::Down, Mods::NONE);
    assert_eq!(rt.state.project().branch_color(b), Some(9));
    assert_eq!(rt.state.session.project().branch_color(b), Some(0));
    key_event_escape(&mut rt);
    assert_eq!(rt.state.project().branch_color(b), Some(0));
    assert!(!rt.state.session.can_undo());
    click(&mut rt, &swatch);
    key(&mut rt, Key::Down, Mods::NONE);
    key(&mut rt, Key::Enter, Mods::NONE);
    assert_eq!(rt.state.session.project().branch_color(b), Some(8));
    assert_eq!(rt.state.project().group(id).unwrap().color, 4);
    click(&mut rt, "undo");
    assert_eq!(rt.state.project().branch_color(b), Some(0));
}

#[test]
fn foreground_lift_preserves_bright_green_and_brightens_deep_violet() {
    assert_eq!(crate::ui::foreground(0x18f58a), 0x18f58a);
    let muted = crate::ui::foreground(0x9853d4);
    for shift in [0, 8, 16] {
        assert!((muted >> shift) & 255 > (0x9853d4 >> shift) & 255);
    }
}

#[test]
fn command_delete_removes_selected_nodes_in_one_edit_and_preserves_master() {
    let (mut rt, a, b, _) = group_fixture(true);
    let master = rt.state.project().master().id;
    let before = rt.state.project().clone();
    click(&mut rt, &format!("header-{a}"));
    modifiers(&mut rt, Mods::SHIFT);
    for id in [b, master] {
        click(&mut rt, &format!("header-{id}"));
    }
    modifiers(&mut rt, Mods::NONE);
    key(&mut rt, Key::Backspace, Mods::CMD);
    let p = rt.state.project();
    assert_eq!(p.nodes.len(), 1);
    assert_eq!(p.master().id, master);
    assert!(p.groups.is_empty() && p.connections.is_empty());
    assert_eq!(rt.state.session.revision(), 1);
    key(&mut rt, Key::Delete, Mods::CMD);
    assert_eq!(rt.state.session.revision(), 1);
    click(&mut rt, "undo");
    assert_eq!(rt.state.project(), &before);
    click(&mut rt, "redo");
    assert_eq!(rt.state.project().nodes.len(), 1);
    click(&mut rt, &format!("header-{master}"));
    key(&mut rt, Key::Delete, Mods::CMD);
    assert_eq!(rt.state.project().master().id, master);
    assert!(rt.state.notice.is_none());
}

#[test]
fn command_delete_cannot_act_on_a_former_member_after_group_creation() {
    let (mut rt, a, b, _) = group_fixture(false);
    modifiers(&mut rt, Mods::SHIFT);
    for id in [a, b] {
        click(&mut rt, &format!("header-{id}"));
    }
    modifiers(&mut rt, Mods::NONE);
    key(&mut rt, Key::Command('g'), Mods::CMD);
    assert_eq!(rt.state.project().groups.len(), 1);
    assert!(rt.find("palette").is_some());
    key(&mut rt, Key::Tab, Mods::NONE);
    key_event_escape(&mut rt);
    assert!(rt.find("palette").is_none());
    let grouped = rt.state.project().clone();
    key(&mut rt, Key::Home, Mods::NONE);
    key(&mut rt, Key::Backspace, Mods::CMD);
    assert_eq!(rt.state.project(), &grouped);
}
