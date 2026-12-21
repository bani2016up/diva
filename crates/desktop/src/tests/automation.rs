use super::processors::processor;
use super::*;
use diva_domain::{Command, Connection, Effect, Node, NodeKind, Param, Port, Target, Time};

fn add(rt: &mut Runtime<Workspace>, id: Id, key: Param) -> Id {
    click(rt, "add-parameter");
    click(rt, &format!("parameter-owner-{id}"));
    click(rt, &format!("add-{id}-{key:?}"));
    rt.state
        .project()
        .curves
        .iter()
        .find(|c| c.target.owner() == id && c.target.param() == key)
        .expect("curve")
        .id
}

#[test]
fn parameter_menu_includes_all_registered_nodes_effect_variants_and_cables() {
    let mut p = Project::new("Registry");
    let inst = Node::new(NodeKind::Instrument, "Keys", 200., 50.);
    let split = Node::new(NodeKind::Splitter, "Split", 640., 50.);
    let send = Connection::new(&inst, Port::Out, &split, 0);
    let params: Vec<_> = [&inst, &split, p.master()]
        .into_iter()
        .map(|n| (n.id, n.controls.keys().copied().collect::<Vec<_>>()))
        .chain([(send.id, send.controls.keys().copied().collect())])
        .collect();
    p.nodes.extend([inst, split]);
    p.connections.push(send);
    let mut rt = project_window(p);
    for (id, controls) in params {
        click(&mut rt, "add-parameter");
        click(&mut rt, &format!("parameter-owner-{id}"));
        for key in controls {
            assert!(
                rt.find(&format!("add-{id}-{key:?}")).is_some(),
                "missing {key:?}"
            );
        }
        key_event_escape(&mut rt);
    }
}

#[test]
fn adding_moving_and_removing_curve_points_preserves_interpolation_and_undo() {
    let (mut rt, id) = processor(NodeKind::Instrument);
    let target = Target::Node(id, Param::Volume);
    let cid = add(&mut rt, id, Param::Volume);
    let plot = format!("curve-{cid}");
    let initial = rt.state.project().curve(target).unwrap().points[0].id;
    at(&mut rt, &plot, (0.25, 0.5), (0., 0.), false);
    let p = rt.state.project().curve(target).unwrap();
    assert_eq!(p.points.len(), 2);
    assert_eq!(p.points[1].time, Time::bars(8));
    assert!((p.points[1].value + 12.).abs() < 0.1);
    let second = p.points[1].id;
    let key = format!("point-{second}");
    let [_, _, width, h] = rt.presented(&plot).unwrap().0;
    drag(&mut rt, &key, width / 8., -h / 4., true);
    assert_eq!(
        rt.state.project().curve(target).unwrap().points[1].time,
        Time::bars(8)
    );
    drag(&mut rt, &key, width / 8., -h / 4., false);
    let p = rt.state.project().curve(target).unwrap();
    assert_eq!(p.points[1].time, Time::bars(12));
    assert!((p.points[1].value + 3.).abs() < 0.1);
    assert!((p.value(Time::bars(6)) + 1.5).abs() < 0.1);
    click(&mut rt, "undo");
    secondary(&mut rt, &key);
    assert_eq!(rt.state.project().curve(target).unwrap().points.len(), 1);
    secondary(&mut rt, &format!("point-{initial}"));
    assert!(rt.find("hide-curve").is_some());
    click(&mut rt, "remove-curve");
    assert!(rt.state.project().curve(target).is_none());
    click(&mut rt, "undo");
    assert_eq!(
        rt.state.project().curve(target).unwrap().points[0].id,
        initial
    );
}

#[test]
fn row_fader_overrides_without_writing_points_and_global_resume_includes_hidden_rows() {
    let (mut rt, id) = processor(NodeKind::Effect(Effect::Reverb));
    let target = Target::Node(id, Param::Decay);
    let cid = add(&mut rt, id, Param::Decay);
    let name = format!("curve-row-{cid}");
    let menu = format!("curve-menu-{cid}");
    let fader = format!("curve-{id}-Decay");
    let plot = format!("curve-{cid}");
    at(&mut rt, &plot, (0.25, 0.5), (0., 0.), false);
    rt.update(|s, tx| {
        s.seek(Time::bars(4));
        tx.instant();
    });
    rt.frame(0.);
    let old = rt.state.value(target);
    let points = rt.state.project().curve(target).unwrap().points.clone();
    at(&mut rt, &fader, (0.5, 0.5), (0.5, 0.), false);
    assert_eq!(rt.state.value(target), 8.);
    let p = rt.state.project().curve(target).unwrap();
    assert_eq!(p.points, points);
    assert_eq!(p.override_value, Some(8.));
    assert!(rt.find(&format!("inactive-{cid}")).is_some());
    click(&mut rt, &menu);
    click(&mut rt, "hide-curve");
    assert!(rt.find(&name).is_none());
    click(&mut rt, "resume-all");
    assert!((rt.state.value(target) - old).abs() < 1e-8);
    assert_eq!(rt.state.project().curve(target).unwrap().points, points);
    assert_eq!(add(&mut rt, id, Param::Decay), cid);
    at(&mut rt, &fader, (0.12, 0.5), (0., 0.), false);
    click(&mut rt, &menu);
    click(&mut rt, "resume-curve");
    assert!((rt.state.value(target) - old).abs() < 1e-8);
    click(&mut rt, &menu);
    click(&mut rt, "remove-curve");
    assert_eq!(rt.state.value(target), Param::Decay.spec().default);
}

#[test]
fn stepped_points_switch_at_the_boundary_and_deselected_splitter_settings_show_unused() {
    let (mut rt, id) = processor(NodeKind::Splitter);
    let effect = Target::Node(id, Param::Effect);
    let low = add(&mut rt, id, Param::LowCut);
    let cid = add(&mut rt, id, Param::Effect);
    let plot = format!("curve-{cid}");
    at(&mut rt, &plot, (0.25, 0.5), (0., 0.), false);
    let p = rt.state.project().curve(effect).unwrap();
    assert_eq!(p.value(Time::new(127, 16)), 0.);
    assert_eq!(p.value(Time::bars(8)), 2.);
    rt.update(|s, tx| {
        s.seek(Time::bars(8));
        tx.instant();
    });
    rt.frame(0.);
    assert!(rt.find(&format!("unused-{low}")).is_some());
    rt.update(|s, tx| {
        s.apply(Command::SetValue(effect, 0.));
        tx.instant();
    });
    rt.frame(0.);
    assert!(rt.find(&format!("unused-{low}")).is_none());
}

#[test]
fn a_linked_node_control_and_the_timeline_share_a_single_target() {
    let (mut rt, id) = processor(NodeKind::Instrument);
    let cid = add(&mut rt, id, Param::Attack);
    let plot = format!("curve-{cid}");
    at(&mut rt, &plot, (0.25, 0.5), (0., 0.), false);
    let key = format!("node-{id}-Attack");
    at(&mut rt, &key, (0.85, 0.5), (0., 0.), false);
    let target = Target::Node(id, Param::Attack);
    assert!(
        rt.state
            .project()
            .curve(target)
            .unwrap()
            .override_value
            .is_some()
    );
    at(&mut rt, &plot, (0.5, 0.9), (0., 0.), false);
    let p = rt.state.project().curve(target).unwrap();
    assert!(p.override_value.is_some());
    assert_eq!(p.points.len(), 3);
    click(&mut rt, "resume-all");
    click(&mut rt, "toggle-timeline");
    secondary(&mut rt, &key);
    assert!(!rt.state.dock.folded);
    assert_eq!(rt.state.project().curves.len(), 1);
}
