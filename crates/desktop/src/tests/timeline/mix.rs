use super::*;
use diva_domain::{Curve, Node, NodeKind};

fn sources() -> (Project, [Id; 3]) {
    let mut project = Project::new("Mix");
    let a = Node::new(NodeKind::Oscillator, "Chords", 0., 0.);
    let b = Node::new(NodeKind::Oscillator, "Bass", 0., 360.);
    let keys = Node::new(NodeKind::Instrument, "Keys", 624., 60.);
    let ids = [a.id, b.id, keys.id];
    project.nodes.extend([a, b, keys]);
    (project, ids)
}

#[test]
fn solo_replaces_the_selection_and_command_toggles_one_member() {
    let (project, ids @ [a, b, keys]) = sources();
    let mut rt = project_window(project);
    let solos =
        |rt: &Runtime<Workspace>| ids.map(|id| rt.state.value(Target::Node(id, Param::Solo)));
    click(&mut rt, &format!("lane-Solo-{a}"));
    assert_eq!(solos(&rt), [1., 0., 0.]);
    assert!(!rt.state.project().audible(b, Time::ZERO));
    click(&mut rt, &format!("node-Solo-{b}"));
    assert_eq!(solos(&rt), [0., 1., 0.]);
    click(&mut rt, "undo");
    assert_eq!(solos(&rt), [1., 0., 0.]);
    click(&mut rt, "redo");
    modifiers(&mut rt, Mods::CMD);
    click(&mut rt, &format!("lane-Solo-{a}"));
    assert_eq!(solos(&rt), [1., 1., 0.]);
    click(&mut rt, &format!("node-Solo-{b}"));
    assert_eq!(solos(&rt), [1., 0., 0.]);
    click(&mut rt, &format!("node-Solo-{b}"));
    modifiers(&mut rt, Mods::NONE);
    click(&mut rt, &format!("fit-node-{keys}"));
    click(&mut rt, &format!("node-Solo-{keys}"));
    assert_eq!(solos(&rt), [0., 0., 1.]);
    click(&mut rt, "undo");
    assert_eq!(solos(&rt), [1., 1., 0.]);
    click(&mut rt, &format!("lane-Solo-{b}"));
    assert_eq!(solos(&rt), [0., 1., 0.]);
    click(&mut rt, &format!("lane-Solo-{b}"));
    assert_eq!(solos(&rt), [0., 0., 0.]);
}

#[test]
fn solo_uses_command_at_pointer_down_even_if_released_before_mouse_up() {
    let (project, [a, b, _]) = sources();
    let mut rt = project_window(project);
    click(&mut rt, &format!("lane-Solo-{a}"));
    modifiers(&mut rt, Mods::CMD);
    let (x, y) = rt.find(&format!("node-Solo-{b}")).unwrap();
    rt.pointer_down(x, y);
    rt.frame(0.);
    modifiers(&mut rt, Mods::NONE);
    rt.pointer_up(x, y);
    rt.frame(0.);
    for id in [a, b] {
        assert_eq!(rt.state.value(Target::Node(id, Param::Solo)), 1.);
    }
}

#[test]
fn narrowing_solo_only_overrides_the_automation_that_changes() {
    let (mut project, [a, b, _]) = sources();
    let [first, second] = [a, b].map(|id| Target::Node(id, Param::Solo));
    for target in [first, second] {
        let mut curve = Curve::new(target, 0.);
        curve.points[0].value = 1.;
        project.curves.push(curve);
    }
    let mut rt = project_window(project);
    let before = rt.state.project().clone();
    click(&mut rt, &format!("lane-Solo-{a}"));
    let project = rt.state.project();
    assert_eq!(project.curve(first), before.curve(first));
    assert_eq!(project.curve(second).unwrap().override_value, Some(0.));
    click(&mut rt, "undo");
    assert_eq!(rt.state.project(), &before);
}

#[test]
fn timeline_unmutes_every_source_in_one_edit_without_changing_solo() {
    let (project, ids @ [a, b, keys]) = sources();
    let mut rt = project_window(project);
    let mutes =
        |rt: &Runtime<Workspace>| ids.map(|id| rt.state.value(Target::Node(id, Param::Mute)));
    let disabled = |rt: &Runtime<Workspace>| {
        rt.elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some("unmute-all"))
            .unwrap()
            .disabled
    };
    assert!(disabled(&rt));
    click(&mut rt, &format!("lane-Mute-{a}"));
    modifiers(&mut rt, Mods::CMD);
    click(&mut rt, &format!("node-Mute-{b}"));
    modifiers(&mut rt, Mods::NONE);
    click(&mut rt, &format!("fit-node-{keys}"));
    click(&mut rt, &format!("node-Mute-{keys}"));
    click(&mut rt, &format!("lane-Solo-{a}"));
    assert_eq!(mutes(&rt), [1., 1., 1.]);
    assert!(!rt.state.project().audible(a, Time::ZERO));
    assert!(!disabled(&rt));
    let before = rt.state.project().clone();
    click(&mut rt, "unmute-all");
    assert_eq!(mutes(&rt), [0., 0., 0.]);
    assert!(disabled(&rt));
    assert!(rt.state.project().audible(a, Time::ZERO));
    assert!(!rt.state.project().audible(b, Time::ZERO));
    click(&mut rt, "undo");
    assert_eq!(rt.state.project(), &before);
    click(&mut rt, "redo");
    assert_eq!(mutes(&rt), [0., 0., 0.]);
    click(&mut rt, "toggle-timeline");
    assert!(rt.find("unmute-all").is_none());
}

#[test]
fn unmute_all_respects_the_playhead_and_leaves_inactive_mute_automation_alone() {
    let (mut project, [a, b, _]) = sources();
    let [first, second] = [a, b].map(|id| Target::Node(id, Param::Mute));
    let mut mute = Curve::new(first, 0.);
    mute.visible = false;
    mute.points.push(diva_domain::Point::new(Time::ONE, 1.));
    project.curves.extend([mute, Curve::new(second, 0.)]);
    let mut rt = project_window(project);
    rt.update(|s, _| s.seek(Time::ONE));
    rt.frame(0.);
    rt.set_viewport((960., 520.), 2.);
    rt.frame(0.);
    let before = rt.state.project().clone();
    click(&mut rt, "unmute-all");
    let project = rt.state.project();
    assert_eq!(project.curve(first).unwrap().override_value, Some(0.));
    assert_eq!(project.curve(second), before.curve(second));
    assert_eq!(rt.state.transport.cursor, Time::ONE);
    click(&mut rt, "undo");
    assert_eq!(rt.state.project(), &before);
}
