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
