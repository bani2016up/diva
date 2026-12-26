use super::processors::processor;
use super::*;
use diva_domain::{Command, Connection, Effect, Node, NodeKind, Param, Port, Target, Time};

fn add(rt: &mut Runtime<Workspace>, id: Id, key: Param) -> Id {
    click(rt, "add-parameter");
    click_menu_item(rt, &format!("parameter-owner-{id}"));
    click_menu_item(rt, &format!("add-{id}-{key:?}"));
    rt.state
        .project()
        .curves
        .iter()
        .find(|c| c.target.owner() == id && c.target.param() == key)
        .unwrap_or_else(|| panic!("missing curve after clicking {key:?} on {id}"))
        .id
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
    assert!(
        rt.state
            .apply(Command::SetValue(target, Param::Decay.spec().default))
    );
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
    assert!(
        rt.elements()
            .iter()
            .any(|e| e.key.as_deref() == Some("resume-all")
                && e.label.as_deref() == Some("Re-enable automation · 1 override"))
    );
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
    let middle = (Param::Effect.spec().max * 0.5).round();
    assert_eq!(p.value(Time::bars(8)), middle);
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

#[test]
fn right_clicking_mute_or_solo_adds_one_row_without_latching_the_switch() {
    for (kind, scope) in [
        (NodeKind::Instrument, "node"),
        (NodeKind::Oscillator, "node"),
        (NodeKind::Oscillator, "lane"),
    ] {
        for parameter in [Param::Mute, Param::Solo] {
            let (mut rt, id) = processor(kind);
            let key = format!("{scope}-{parameter:?}-{id}");
            let target = Target::Node(id, parameter);
            secondary(&mut rt, &key);
            assert_eq!(rt.state.value(target), 0.);
            let row = rt
                .state
                .project()
                .curve(target)
                .expect("automation switch")
                .id;
            assert!(rt.find(&format!("curve-row-{row}")).is_some());
            assert!(rt.find(&format!("linked-{id}-{parameter:?}")).is_some());
            secondary(&mut rt, &key);
            assert_eq!(rt.state.project().curves.len(), 1);
            click(&mut rt, "undo");
            assert!(rt.state.project().curves.is_empty());
        }
    }
}

#[test]
fn linked_algorithm_and_bypass_controls_show_their_curve_status() {
    let (mut rt, id) = processor(NodeKind::Splitter);
    for (key, param) in [("split-effect", Param::Effect), ("bypass", Param::Bypass)] {
        secondary(&mut rt, &format!("{key}-{id}"));
        let target = Target::Node(id, param);
        assert!(rt.state.project().curve(target).is_some());
        assert!(rt.find(&format!("linked-{id}-{param:?}")).is_some());
    }
}

#[test]
fn linked_tap_and_blender_gain_have_individual_curve_markers() {
    let mut p = Project::new("One cable");
    let source = Node::new(NodeKind::Instrument, "Keys", 630., 230.);
    let blend = Node::new(NodeKind::Blender, "Mix", 1010., 230.);
    let edge = Connection::new(&source, Port::Out, &blend, 0);
    let id = edge.id;
    p.nodes.extend([source, blend]);
    p.connections.push(edge);
    let mut rt = project_window(p);
    click(&mut rt, &format!("wire-{id}"));
    secondary(&mut rt, "tap-point");
    click(&mut rt, "automate-send");
    assert!(rt.find(&format!("linked-{id}-Tap")).is_some());
    click(&mut rt, "close-inspector");
    assert!(rt.find(&format!("linked-{id}-Send")).is_some());
}

#[test]
fn the_parameter_menu_can_link_every_registered_node_and_audio_connection_target() {
    let mut p = Project::new("Complete registry");
    let kinds = [
        NodeKind::Oscillator,
        NodeKind::MidiCombiner,
        NodeKind::Arpeggiator,
        NodeKind::Instrument,
        NodeKind::Splitter,
        NodeKind::Blender,
    ];
    for (i, kind) in kinds
        .into_iter()
        .chain(Effect::ALL.map(NodeKind::Effect))
        .enumerate()
    {
        p.nodes.push(Node::new(
            kind,
            format!("{kind:?}"),
            420. * (i as f64 % 4.),
            350. * (i / 4) as f64,
        ));
    }
    let from = |kind| p.nodes.iter().find(|n| n.kind == kind).unwrap();
    let blend = from(NodeKind::Blender);
    p.connections.extend([
        Connection::new(from(NodeKind::Instrument), Port::Out, blend, 0),
        Connection::new(blend, Port::Out, p.master(), 0),
    ]);
    let targets: Vec<_> = p
        .nodes
        .iter()
        .flat_map(|node| {
            node.controls
                .keys()
                .map(move |key| Target::Node(node.id, *key))
        })
        .chain(p.connections.iter().flat_map(|edge| {
            edge.controls
                .keys()
                .map(move |key| Target::Connection(edge.id, *key))
        }))
        .collect();
    let mut rt = project_window(p);
    for target in &targets {
        let base = rt.state.project().base(*target).unwrap();
        let id = add(&mut rt, target.owner(), target.param());
        let curve = rt.state.project().curve(*target).unwrap();
        assert_eq!(curve.id, id);
        assert_eq!(curve.base, base);
        assert_eq!(curve.points[0].value, base);
        assert!(curve.visible);
    }
    assert_eq!(rt.state.project().curves.len(), targets.len());
}

#[test]
fn night_drive_exact_readings_and_live_volume_override_preserve_the_score_and_cables() {
    let mut rt = application()
        .with_state(Workspace::demo("Night Drive"))
        .headless_runtime(
            (1512., 982.),
            Env {
                system_dark: true,
                scale: 2.,
            },
        );
    rt.frame(0.);
    let p = rt.state.project().clone();
    let id = p.nodes.iter().find(|n| n.name == "Glass Keys").unwrap().id;
    let target = Target::Node(id, Param::Volume);
    let curve = p.curve(target).unwrap();
    for (position, expected) in [("11", -8.), ("9.1.2", -15.75)] {
        super::transport::set_field(&mut rt, "position", position, rune::Key::Enter);
        assert_eq!(rt.state.value(target), expected);
    }
    click(&mut rt, &format!("fit-node-{id}"));
    click(&mut rt, "play");
    let fader = format!("node-{id}-Volume");
    at(&mut rt, &fader, (0.5, 0.5), (0.5, 0.), false);
    assert_eq!(rt.state.value(target), 6.);
    assert!(rt.state.status.playing);
    assert!(rt.find(&format!("inactive-{}", curve.id)).is_some());
    click(&mut rt, &format!("curve-menu-{}", curve.id));
    click(&mut rt, "hide-curve");
    click(&mut rt, "resume-all");
    assert_eq!(rt.state.value(target), -15.75);
    assert!(rt.state.status.playing);
    let now = rt.state.project();
    assert_eq!(now.curve(target).unwrap().points, curve.points);
    assert_eq!(now.patterns, p.patterns);
    assert_eq!(now.placements, p.placements);
    assert_eq!(now.connections, p.connections);
}

#[test]
fn effect_controls_and_parameter_menu_describe_the_same_registered_law() {
    let (mut rt, id) = processor(NodeKind::Splitter);
    let law = "20 Hz to 500 Hz · Default 90 Hz · Step 1 Hz · Linear";
    assert!(rt.a11y_json().contains(law));
    click(&mut rt, "add-parameter");
    click(&mut rt, &format!("parameter-owner-{id}"));
    let menu = rt.a11y_json();
    assert!(menu.contains(law));
    assert!(menu.contains("20 Hz to 10000 Hz · Default 5000 Hz · Step 1 Hz · Linear"));
    assert!(menu.contains("Default EQ · Stepped"));
}

#[test]
fn tempo_sync_automation_rows_follow_their_own_mode_when_overridden_and_resumed() {
    let (mut rt, id) = processor(NodeKind::Instrument);
    let target = Target::Node(id, Param::Attack);
    let node_button = format!("node-timing-{id}-Attack");
    let row_button = format!("curve-timing-{id}-Attack");
    let cid = add(&mut rt, id, Param::Attack);
    let plot = format!("curve-{cid}");
    at(&mut rt, &plot, (0.25, 0.3), (0., 0.), false);
    let curve = rt.state.project().curve(target).unwrap();
    assert!(curve.synced && curve.stepped());
    assert_eq!(curve.points[1].value, 0.25);
    assert_eq!(curve.value(Time::bars(7)), curve.base);
    assert_eq!(curve.value(Time::bars(8)), 0.25);
    let before = curve.points.clone();
    click(&mut rt, &row_button);
    click(&mut rt, "timing-free");
    assert!(!rt.state.project().synced(target));
    assert_eq!(rt.state.project().curve(target).unwrap().points, before);
    let point = format!("point-{}", before[1].id);
    let height = rt.presented(&plot).unwrap().0[3];
    drag(&mut rt, &point, 0., -0.15 * height, false);
    let edited = rt.state.project().curve(target).unwrap();
    assert_eq!(edited.points[1].value, 0.5);
    assert!(!edited.override_synced);
    click(&mut rt, "resume-all");
    assert!(rt.state.project().synced(target));
    click(&mut rt, &node_button);
    click(&mut rt, "division-1-12");
    let curve = rt.state.project().curve(target).unwrap();
    assert!(curve.override_synced);
    assert_eq!(curve.override_value, Some(1. / 12.));
    assert_eq!(curve.points[1].value, 0.5);
    click(&mut rt, "undo");
    assert!(
        rt.state
            .project()
            .curve(target)
            .unwrap()
            .override_value
            .is_none()
    );
}

#[test]
fn vertical_jump_draws_and_edits_each_side_at_one_snapped_time() {
    let (mut rt, id) = processor(NodeKind::Effect(Effect::Saturator));
    let target = Target::Node(id, Param::SaturatorMix);
    let cid = add(&mut rt, id, Param::SaturatorMix);
    let plot = format!("curve-{cid}");
    at(&mut rt, &plot, (1. / 32., 0.5), (0., 0.), false);
    let incoming = rt.state.project().curve(target).unwrap().points[1].id;
    at(&mut rt, &plot, (1. / 32., 0.95), (0., 0.), false);
    let curve = rt.state.project().curve(target).unwrap();
    assert_eq!(curve.points.len(), 3);
    assert_eq!(curve.points[1].time, Time::ONE);
    assert_eq!(curve.points[2].time, Time::ONE);
    let outgoing = curve.points[2].id;
    let before = rt.state.project().clone();
    let first = format!("point-{incoming}");
    let second = format!("point-{outgoing}");
    drag(&mut rt, &first, 0., 18., true);
    assert_eq!(rt.state.project(), &before);
    drag(&mut rt, &first, 0., 18., false);
    let curve = rt.state.project().curve(target).unwrap();
    assert!(curve.points[1].value < 15.);
    assert_eq!(curve.points[2], before.curves[0].points[2]);
    // Close values must still offer two independent hit targets.
    let a = rt.find(&first).unwrap();
    let b = rt.find(&second).unwrap();
    assert!((a.0 - b.0).abs() >= 12.);
    secondary(&mut rt, &first);
    assert!(rt.find(&first).is_none());
    assert!(rt.find(&second).is_some());
    click(&mut rt, "undo");
    secondary(&mut rt, &second);
    assert!(rt.find(&first).is_some());
    assert!(rt.find(&second).is_none());
}

#[test]
fn vertical_jump_option_drag_preserves_the_first_endpoint_and_rejects_a_third() {
    let (mut rt, id) = processor(NodeKind::Effect(Effect::Saturator));
    let target = Target::Node(id, Param::SaturatorMix);
    add(&mut rt, id, Param::SaturatorMix);
    let initial = rt.state.project().curves[0].points[0].clone();
    let first = format!("point-{}", initial.id);
    modifiers(&mut rt, rune::Mods::ALT);
    drag(&mut rt, &first, 0., 4., false);
    let before = rt.state.project().clone();
    let points = &before.curve(target).unwrap().points;
    assert_eq!(points.len(), 2);
    assert_eq!(points[0], initial);
    assert_eq!(points[1].time, initial.time);
    assert!(points[1].value < initial.value);
    let last = format!("point-{}", points[1].id);
    drag(&mut rt, &last, 0., -12., false);
    assert_eq!(rt.state.project(), &before);
    assert!(rt.state.notice.is_some());
    modifiers(&mut rt, rune::Mods::NONE);
    secondary(&mut rt, &first);
    assert_eq!(rt.state.project().curves[0].points, [points[1].clone()]);
}

#[test]
fn vertical_jump_keeps_close_endpoints_editable_beside_an_ordinary_point() {
    use diva_domain::{Curve, Point, Project};
    let mut p = Project::new("Close points");
    let fx = Node::new(NodeKind::Effect(Effect::Saturator), "Mix", 120., 0.);
    let target = Target::Node(fx.id, Param::SaturatorMix);
    p.nodes.push(fx);
    let mut lane = Curve::new(target, Param::SaturatorMix.spec().default);
    lane.points.extend([
        Point::new(Time::ONE, 50.),
        Point::new(Time::ONE, 40.),
        Point::new(Time::new(5, 4), 40.),
    ]);
    let ids: Vec<_> = lane.points.iter().map(|p| p.id).collect();
    p.curves.push(lane);
    let mut rt = crate::application_for(Workspace::for_project(p)).headless_runtime(
        (964., 670.),
        Env {
            system_dark: true,
            scale: 1.,
        },
    );
    rt.frame(0.);
    for id in &ids[1..] {
        let handle = format!("point-{id}");
        secondary(&mut rt, &handle);
        let actual: Vec<_> = rt.state.project().curves[0]
            .points
            .iter()
            .map(|p| p.id)
            .collect();
        assert_eq!(
            actual,
            ids.iter().copied().filter(|x| x != id).collect::<Vec<_>>(),
            "handle {id} hit the wrong neighbor"
        );
        click(&mut rt, "undo");
    }
}

#[test]
fn vertical_jump_prefers_a_free_column_in_a_crowded_first_bar() {
    use diva_domain::{Curve, Point};
    let mut p = Project::new("Dense first bar");
    let fx = Node::new(NodeKind::Effect(Effect::Saturator), "Mix", 120., 0.);
    let target = Target::Node(fx.id, Param::SaturatorMix);
    p.nodes.push(fx);
    let mut lane = Curve::new(target, Param::SaturatorMix.spec().default);
    lane.points[0].value = 100.;
    lane.points.extend(
        [
            (1, 60.),
            (1, 50.),
            (2, 60.),
            (3, 80.),
            (5, 20.),
            (11, 80.),
            (13, 20.),
        ]
        .map(|(i, v)| Point::new(Time::new(i, 8), v)),
    );
    let ids: Vec<_> = lane.points.iter().map(|p| p.id).collect();
    p.curves.push(lane);
    let mut rt = crate::application_for(Workspace::for_project(p)).headless_runtime(
        (964., 670.),
        Env {
            system_dark: true,
            scale: 1.,
        },
    );
    rt.frame(0.);
    for id in &ids[1..3] {
        secondary(&mut rt, &format!("point-{id}"));
        let actual: Vec<_> = rt.state.project().curves[0]
            .points
            .iter()
            .map(|p| p.id)
            .collect();
        assert_eq!(
            actual,
            ids.iter().copied().filter(|x| x != id).collect::<Vec<_>>(),
            "hit the wrong point"
        );
        click(&mut rt, "undo");
    }
}

#[test]
fn vertical_jump_lets_the_user_choose_an_endpoint_when_the_whole_lane_is_full() {
    use diva_domain::{Curve, Point};
    let mut p = Project::new("Packed lane");
    let fx = Node::new(NodeKind::Effect(Effect::Saturator), "Mix", 120., 0.);
    let target = Target::Node(fx.id, Param::SaturatorMix);
    p.nodes.push(fx);
    let mut lane = Curve::new(target, Param::SaturatorMix.spec().default);
    for i in 1..=192 {
        let t = Time::new(i, 32);
        lane.points.extend([Point::new(t, 60.), Point::new(t, 50.)]);
    }
    let menu = format!("curve-menu-{}", lane.id);
    let first = lane.points[1].id;
    let second = lane.points[2].id;
    p.curves.push(lane);
    let mut rt = project_window(p);
    click(&mut rt, &menu);
    click(&mut rt, "jump-endpoints");
    click(&mut rt, &format!("endpoint-{first}"));
    click(&mut rt, "set-endpoint");
    enter(&mut rt, "42");
    let points = &rt.state.project().curves[0].points;
    assert_eq!((points[1].value, points[2].value), (42., 50.));
    click(&mut rt, &menu);
    click(&mut rt, "jump-endpoints");
    click(&mut rt, &format!("endpoint-{second}"));
    click(&mut rt, "remove-endpoint");
    let points = &rt.state.project().curves[0].points;
    assert_eq!(points[1].id, first);
    assert!(points.iter().all(|p| p.id != second));
    click(&mut rt, "undo");
    assert_eq!(rt.state.project().curves[0].points[2].id, second);
}

#[test]
fn vertical_jump_horizontal_drag_keeps_exact_values_inside_and_beyond_a_snap_cell() {
    let (mut rt, id) = processor(NodeKind::Effect(Effect::Saturator));
    let target = Target::Node(id, Param::SaturatorMix);
    let cid = add(&mut rt, id, Param::SaturatorMix);
    rt.update(|s, tx| {
        assert!(s.apply(Command::Compound(vec![
            Command::SetPoint(target, Time::ONE, 50.),
            Command::InsertPoint(target, Time::ONE, 0.)
        ])));
        tx.instant();
    });
    rt.frame(0.);
    let first = rt.state.project().curves[0].points[1].id;
    let handle = format!("point-{first}");
    click(&mut rt, &format!("curve-menu-{cid}"));
    click(&mut rt, "jump-endpoints");
    click(&mut rt, &format!("endpoint-{first}"));
    click(&mut rt, "set-endpoint");
    enter(&mut rt, "50.4");
    let revision = rt.state.session.revision();
    drag(&mut rt, &handle, 4., 0., false);
    assert_eq!(rt.state.project().curves[0].points[1].value, 50.4);
    assert_eq!(rt.state.session.revision(), revision);
    drag(&mut rt, &handle, -10., 0., false);
    let moved = &rt.state.project().curves[0].points[1];
    assert_eq!(moved.time, Time::new(3, 4));
    assert_eq!(moved.value, 50.4);
}

#[test]
fn vertical_jump_never_hides_an_existing_point_in_a_full_neighborhood() {
    use diva_domain::{Curve, Point};
    let mut p = Project::new("Full neighborhood");
    let fx = Node::new(NodeKind::Effect(Effect::Saturator), "Mix", 120., 0.);
    let target = Target::Node(fx.id, Param::SaturatorMix);
    p.nodes.push(fx);
    let mut lane = Curve::new(target, Param::SaturatorMix.spec().default);
    lane.points[0].value = 88.;
    let mut points = vec![(1, 12.), (2, 50.), (4, 50.), (4, 40.)];
    for k in [8, 16, 24, 32] {
        points.extend([(k - 1, 88.), (k, 50.), (k + 1, 12.)]);
    }
    lane.points.extend(
        points
            .into_iter()
            .map(|(i, v)| Point::new(Time::new(i, 8), v)),
    );
    let ordinary = lane.points[2].id;
    let incoming = lane.points[3].id;
    p.curves.push(lane);
    let mut rt = crate::application_for(Workspace::for_project(p)).headless_runtime(
        (964., 670.),
        Env {
            system_dark: true,
            scale: 1.,
        },
    );
    rt.frame(0.);
    secondary(&mut rt, &format!("point-{ordinary}"));
    let points = &rt.state.project().curves[0].points;
    assert!(!points.iter().any(|p| p.id == ordinary));
    assert!(points.iter().any(|p| p.id == incoming));
}

#[test]
fn dragging_a_jump_at_a_fine_position_rejects_an_unrepresentable_time_atomically() {
    let (mut rt, id) = processor(NodeKind::Effect(Effect::Saturator));
    let target = Target::Node(id, Param::SaturatorMix);
    let cid = add(&mut rt, id, Param::SaturatorMix);
    let start = Time::new(i64::MAX - 1, i64::MAX);
    rt.update(|s, _| {
        assert!(s.apply(Command::InsertPoint(target, start, 85.)));
        assert!(s.apply(Command::InsertPoint(target, start, 5.)));
    });
    rt.frame(0.);
    let before = rt.state.project().clone();
    let unit = rt.presented(&format!("curve-{cid}")).unwrap().0[2] / 32.;
    for endpoint in &before.curves[0].points[1..] {
        let name = format!("point-{}", endpoint.id);
        drag(&mut rt, &name, unit / 4., 0., false);
        assert_eq!(rt.state.project(), &before);
        assert!(rt.state.preview.is_none() && rt.state.notice.is_some());
        click(&mut rt, "dismiss-notice");
    }
}

#[test]
fn tempo_sync_option_drag_moves_the_original_sync_handle_during_a_free_override() {
    let (mut rt, id) = processor(NodeKind::Instrument);
    let target = Target::Node(id, Param::Attack);
    let cid = add(&mut rt, id, Param::Attack);
    let plot = format!("curve-{cid}");
    at(&mut rt, &plot, (0.25, 0.3), (0., 0.), false);
    click(&mut rt, &format!("curve-timing-{id}-Attack"));
    click(&mut rt, "timing-free");
    let before = rt.state.project().clone();
    let point = &before.curve(target).unwrap().points[1];
    let handle = format!("point-{}", point.id);
    let bounds = rt.presented(&plot).unwrap().0;
    modifiers(&mut rt, rune::Mods::ALT);
    drag(&mut rt, &handle, bounds[2] / 32., -0.15 * bounds[3], false);
    modifiers(&mut rt, rune::Mods::NONE);
    let curve = rt.state.project().curve(target).unwrap();
    assert_eq!(curve.points.len(), 2);
    assert_eq!(curve.points[1].id, point.id);
    assert_eq!(curve.points[1].time, point.time + Time::ONE);
    assert_eq!(curve.points[1].value, 0.5);
    assert_eq!(
        curve.override_value,
        before.curve(target).unwrap().override_value
    );
    click(&mut rt, "undo");
    assert_eq!(rt.state.project(), &before);
}

#[test]
fn tempo_sync_option_drag_keeps_a_free_jump_editable_during_a_sync_override() {
    let (mut rt, id) = processor(NodeKind::Instrument);
    let target = Target::Node(id, Param::Attack);
    assert!(rt.state.apply(Command::SetValue(target, 2250.125)));
    let cid = add(&mut rt, id, Param::Attack);
    click(&mut rt, &format!("curve-timing-{id}-Attack"));
    click(&mut rt, "division-1-8");
    let initial = rt.state.project().curve(target).unwrap().points[0].clone();
    modifiers(&mut rt, rune::Mods::ALT);
    drag(&mut rt, &format!("point-{}", initial.id), 0., 12., false);
    modifiers(&mut rt, rune::Mods::NONE);
    let curve = rt.state.project().curve(target).unwrap();
    assert_eq!(curve.points.len(), 2);
    assert_eq!(curve.points[0], initial);
    assert_eq!(curve.points[1].time, initial.time);
    let outgoing = curve.points[1].id;
    click(&mut rt, &format!("curve-menu-{cid}"));
    click(&mut rt, "jump-endpoints");
    click(&mut rt, &format!("endpoint-{outgoing}"));
    click(&mut rt, "set-endpoint");
    enter(&mut rt, "1500.125");
    assert!(rt.state.project().synced(target));
    click(&mut rt, "resume-all");
    assert_eq!(rt.state.value(target), 1500.125);
    assert_eq!(rt.state.project().curve(target).unwrap().points[0], initial);
}

#[test]
fn tempo_sync_free_menu_freezes_a_running_free_curve_until_resumed() {
    // At 128 BPM the midpoint is an exact frame. At 124 BPM the bar
    // spans an odd number of frames, so the first frame after halfway wins.
    for (bpm, held) in [(128., 450.), (124., 300. + 300. * (46_452. / 92_903.))] {
        let (mut rt, id) = processor(NodeKind::Effect(Effect::Delay));
        let target = Target::Node(id, Param::Time);
        rt.update(|s, tx| {
            assert!(s.apply(Command::Compound(vec![
                Command::SetTempo(bpm),
                Command::SetValue(target, 300.),
                Command::AddCurve(target),
                Command::SetPoint(target, Time::ONE, 600.),
            ])));
            tx.instant();
        });
        rt.frame(0.);
        click(&mut rt, "play");
        let before = rt.state.project().clone();
        click(&mut rt, &format!("curve-timing-{id}-Time"));
        let advance = |rt: &mut Runtime<Workspace>, at| {
            rt.update(|s, tx| {
                s.transport.cursor = at;
                tx.instant();
            });
            rt.frame(0.);
        };
        advance(&mut rt, Time::new(1, 2));
        assert_eq!(rt.state.value(target), held);
        click(&mut rt, "timing-free");
        advance(&mut rt, Time::ONE);
        assert_eq!(rt.state.value(target), held);
        assert!(rt.state.status.playing);
        let curve = rt.state.project().curve(target).unwrap();
        assert_eq!(curve.override_value, Some(held));
        assert!(!curve.override_synced);
        assert_eq!(curve.points, before.curve(target).unwrap().points);
        click(&mut rt, "undo");
        assert_eq!(rt.state.project(), &before);
        click(&mut rt, "redo");
        assert_eq!(rt.state.value(target), held);
        click(&mut rt, "resume-all");
        assert_eq!(rt.state.value(target), 600.);
        assert_eq!(rt.state.project(), &before);
    }
}

fn bend_fixture() -> (Runtime<Workspace>, Target, String) {
    use diva_domain::{Curve, Point};
    let mut p = Project::new("Rise and fall");
    let fx = Node::new(NodeKind::Effect(Effect::Reverb), "Room", 0., 0.);
    let target = Target::Node(fx.id, Param::ReverbMix);
    p.nodes.push(fx);
    let mut lane = Curve::new(target, p.base(target).unwrap());
    lane.points = vec![
        Point::new(Time::ZERO, 10.),
        Point::new(Time::bars(16), 90.),
        Point::new(Time::bars(16), 70.),
        Point::new(Time::bars(32), 10.),
    ];
    let plot = format!("curve-{}", lane.id);
    p.curves.push(lane);
    (project_window(p), target, plot)
}
fn control_bend(rt: &mut Runtime<Workspace>) {
    modifiers(
        rt,
        rune::Mods {
            ctrl: true,
            ..rune::Mods::NONE
        },
    );
}

#[test]
fn bend_segment_mac_primary_modifiers_target_the_plot_without_deleting_handles() {
    let (mut rt, _, plot) = bend_fixture();
    let [x, y, w, h] = rt.presented(&plot).unwrap().0;
    assert!(
        rt.core()
            .control_click_presses_at(x + w * 0.25, y + h * 0.5)
    );
    let before = rt.state.project().clone();
    control_bend(&mut rt);
    at(&mut rt, &plot, (0.25, 0.92), (0., -0.4), false);
    assert_eq!(rt.state.project(), &before);
    modifiers(&mut rt, rune::Mods::NONE);
    secondary(&mut rt, &format!("point-{}", before.curves[0].points[0].id));
    assert_eq!(rt.state.project().curves[0].points.len(), 3);
}

#[test]
fn bend_segment_control_drag_previews_both_slopes_cancels_and_commits_one_undo() {
    let (mut rt, t, plot) = bend_fixture();
    let before = rt.state.project().clone();
    let [x, y, w, h] = rt.presented(&plot).unwrap().0;
    let left = x + w * 0.25;
    control_bend(&mut rt);
    rt.pointer_down(left, y + h * 0.5);
    for m in [0.45, 0.35, 0.25] {
        rt.pointer_move(left, y + h * m);
        rt.frame(0.);
        assert_eq!(rt.state.session.project(), &before);
        assert!(rt.state.project().value(t, Time::bars(8)).unwrap() > 50.);
    }
    rt.pointer_up(left, y + h * 0.25);
    rt.frame(0.);
    let bent = rt.state.project().clone();
    assert_eq!(bent.curves[0].points.len(), 4);
    for (a, b) in bent.curves[0].points.iter().zip(&before.curves[0].points) {
        assert_eq!((a.id, a.time, a.value), (b.id, b.time, b.value));
    }
    assert_eq!(bent.value(t, Time::bars(16)), Some(70.));
    assert!(bent.curves[0].points[0].bend > 0.);
    at(&mut rt, &plot, (0.75, 0.6), (0., -0.2), true);
    assert_eq!(rt.state.project(), &bent);
    assert!(rt.state.preview.is_none());
    rt.update(|s, _| s.history(false));
    rt.frame(0.);
    assert_eq!(rt.state.project(), &before);
    assert!(!rt.state.session.can_undo());
    control_bend(&mut rt);
    at(&mut rt, &plot, (0.75, 0.6), (0., -0.25), false);
    let midpoint = rt.state.project().value(t, Time::bars(24)).unwrap();
    assert!(midpoint > 50.);
    assert!(rt.state.project().curves[0].points[2].bend < 0.);
    at(
        &mut rt,
        &plot,
        (0.75, 1. - midpoint as f32 / 100.),
        (0., 0.),
        false,
    );
    assert_eq!(rt.state.project(), &before);
}

#[test]
fn bend_segment_cannot_insert_a_step_or_curve_a_vertical_jump() {
    let (mut rt, _, plot) = bend_fixture();
    control_bend(&mut rt);
    at(&mut rt, &plot, (0.5, 0.5), (0., -0.2), false);
    assert!(!rt.state.session.can_undo());
    let (mut rt, id) = processor(NodeKind::Effect(Effect::Delay));
    for param in [Param::Time, Param::Bypass] {
        let cid = add(&mut rt, id, param);
        let before = rt.state.project().clone();
        assert!(before.curves.last().unwrap().stepped());
        control_bend(&mut rt);
        at(
            &mut rt,
            &format!("curve-{cid}"),
            (0.35, 0.45),
            (0., 0.3),
            false,
        );
        assert_eq!(rt.state.project(), &before);
        modifiers(&mut rt, rune::Mods::NONE);
    }
}

#[test]
fn bend_segment_control_drag_inside_tightly_spaced_handles_never_moves_endpoints() {
    use diva_domain::Point;
    let (rt, _, plot) = bend_fixture();
    let mut before = rt.state.project().clone();
    before.curves[0].points = vec![
        Point::new(Time::bars(8), 40.),
        Point::new(Time::new(33, 4), 60.),
    ];
    let mut rt = project_window(before.clone());
    control_bend(&mut rt);
    at(&mut rt, &plot, (8.125 / 32., 0.5), (0., -0.25), false);
    let next = &rt.state.project().curves[0].points;
    for (a, b) in next.iter().zip(&before.curves[0].points) {
        assert_eq!((a.id, a.time, a.value), (b.id, b.time, b.value));
    }
    assert!(next[0].bend > 0.);
}

#[test]
fn bend_segment_keeps_its_pressed_target_when_the_window_resizes() {
    for cancel in [true, false] {
        let (mut rt, _, plot) = bend_fixture();
        let before = rt.state.project().clone();
        let [x, y, w, h] = rt.presented(&plot).unwrap().0;
        control_bend(&mut rt);
        rt.pointer_down(x + w * 0.25, y + h * 0.5);
        rt.pointer_move(x + w * 0.25, y + h * 0.25);
        rt.frame(0.);
        let bent = rt.state.project().clone();
        assert_ne!(before, bent);
        rt.set_viewport((960., 982.), 2.);
        rt.frame(0.);
        if cancel {
            key_event_escape(&mut rt);
        }
        rt.pointer_up(x + w * 0.25, y + h * 0.25);
        rt.frame(0.);
        assert!(rt.state.preview.is_none());
        assert_eq!(rt.state.project(), if cancel { &before } else { &bent });
        assert_eq!(rt.state.session.can_undo(), !cancel);
    }
}

#[test]
fn bend_segment_steep_center_hits_the_drawn_stroke() {
    use diva_domain::Point;
    let (rt, _, plot) = bend_fixture();
    let mut p = rt.state.project().clone();
    p.curves[0].points = vec![
        Point::new(Time::bars(8), 0.),
        Point::new(Time::new(65, 8), 100.),
    ];
    p.curves[0].points[0].bend = 1.;
    let mut rt = project_window(p);
    rt.set_viewport((960., 982.), 2.);
    rt.frame(0.);
    let [_, _, w, _] = rt.presented(&plot).unwrap().0;
    control_bend(&mut rt);
    at(&mut rt, &plot, ((w * 0.25 + 0.5) / w, 0.5), (0., 0.), false);
    assert_eq!(rt.state.project().curves[0].points[0].bend, 0.);
}

#[test]
fn bend_segment_control_miss_and_cancel_do_not_clear_a_placement() {
    use diva_domain::{Pattern, Placement};
    let (rt, _, plot) = bend_fixture();
    let mut p = rt.state.project().clone();
    let osc = Node::new(NodeKind::Oscillator, "Line", 0., 0.);
    let pattern = Pattern::new("Take", Time::ONE);
    let clip = Placement::new(osc.id, &pattern, Time::ZERO);
    let id = clip.id;
    p.nodes.push(osc);
    p.patterns.push(pattern);
    p.placements.push(clip);
    let mut rt = project_window(p);
    rt.state.selected.push(id);
    rt.frame(0.);
    control_bend(&mut rt);
    at(&mut rt, &plot, (0.25, 0.96), (0., 0.), false);
    assert_eq!(rt.state.selected, [id]);
    at(&mut rt, &plot, (0.25, 0.5), (0., 0.4), true);
    assert_eq!(rt.state.selected, [id]);
}

#[test]
fn bend_segment_accepts_the_visible_pixel_at_the_first_column() {
    use diva_domain::Point;
    for bars in [32, 256] {
        let (rt, _, plot) = bend_fixture();
        let mut p = rt.state.project().clone();
        p.length = Time::bars(bars);
        p.curves[0].points = vec![
            Point::new(Time::bars(bars / 4), 0.),
            Point::new(Time::new(2 * bars + 1, 8), 100.),
        ];
        p.curves[0].points[0].bend = 1.;
        let mut rt = project_window(p);
        rt.set_viewport((960., 982.), 2.);
        rt.frame(0.);
        control_bend(&mut rt);
        at(&mut rt, &plot, (0.25, 0.5), (0., 0.), false);
        assert_eq!(
            rt.state.project().curves[0].points[0].bend,
            0.,
            "{bars} bars"
        );
    }
}

#[test]
fn bend_segment_outer_holds_are_not_part_of_the_adjacent_slope() {
    use diva_domain::Point;
    for (bar, offset, value) in [(8., -5., 0.8), (16., 5., 0.2)] {
        let (rt, _, plot) = bend_fixture();
        let mut p = rt.state.project().clone();
        p.curves[0].points = vec![
            Point::new(Time::bars(8), 20.),
            Point::new(Time::bars(16), 80.),
        ];
        p.curves[0].points[0].bend = 0.5;
        let mut rt = project_window(p.clone());
        let [_, _, w, _] = rt.presented(&plot).unwrap().0;
        control_bend(&mut rt);
        at(
            &mut rt,
            &plot,
            (bar / 32. + offset / w, value),
            (0., 0.),
            false,
        );
        assert_eq!(rt.state.project().curves[0].points, p.curves[0].points);
        assert!(!rt.state.session.can_undo());
    }
}

#[test]
fn midi_splitter_marks_all_dormant_audio_curves_unused_and_restores_them() {
    for key in [Param::Effect, Param::Bypass, Param::LowCut] {
        let (mut rt, id) = processor(NodeKind::Splitter);
        let curve = add(&mut rt, id, key);
        let label = format!("unused-{curve}");
        assert!(rt.find(&label).is_none());
        for midi in [true, false] {
            rt.update(|s, _| assert!(s.apply(Command::SetSplitMidi(id, midi))));
            rt.frame(0.);
            assert_eq!(rt.find(&label).is_some(), midi, "{key:?}");
        }
    }
}

fn select_passage(rt: &mut Runtime<Workspace>, plot: &str, a: f32, b: f32) {
    modifiers(rt, rune::Mods::SHIFT);
    at(rt, plot, (a / 32., 0.62), ((b - a) / 32., 0.), false);
    modifiers(rt, rune::Mods::NONE);
}

#[test]
fn automation_passage_duplicate_is_a_single_undo_with_both_sides_of_the_jump() {
    use rune::{Key, Mods};
    let (mut rt, t, plot) = bend_fixture();
    let point = rt.state.project().curves[0].points[0].id;
    rt.update(|s, _| {
        assert!(s.apply(Command::BendSegment(t, point, 0.67)));
    });
    rt.frame(0.);
    let before = rt.state.project().clone();
    select_passage(&mut rt, &plot, 18., 14.);
    assert_eq!(rt.state.project(), &before);
    assert!(rt.find("passage-range").is_some());
    key(&mut rt, Key::Command('d'), Mods::CMD);
    let next = rt.state.project();
    for i in 0..400 {
        let t1 = Time::new(1400 + i, 100);
        let t2 = Time::new(1800 + i, 100);
        assert!((next.value(t, t2).unwrap() - before.value(t, t1).unwrap()).abs() < 1e-8);
    }
    assert_eq!(
        next.curves[0]
            .points
            .iter()
            .filter(|p| p.time == Time::bars(20))
            .map(|p| p.value)
            .collect::<Vec<_>>(),
        vec![90., 70.]
    );
    key(&mut rt, Key::Command('z'), Mods::CMD);
    assert_eq!(rt.state.project(), &before);
}

#[test]
fn automation_passage_paste_previews_the_new_boundaries_until_return_or_escape() {
    use rune::{Key, Mods};
    let (mut rt, t, plot) = bend_fixture();
    let before = rt.state.project().clone();
    select_passage(&mut rt, &plot, 14., 18.);
    key(&mut rt, Key::Command('c'), Mods::CMD);
    select_passage(&mut rt, &plot, 24., 24.);
    for confirm in [false, true] {
        key(&mut rt, Key::Command('v'), Mods::CMD);
        assert!(rt.find("passage-preview").is_some());
        assert_eq!(rt.state.project(), &before);
        assert!(!rt.state.session.can_undo());
        key(
            &mut rt,
            if confirm { Key::Enter } else { Key::Escape },
            Mods::NONE,
        );
        assert!(rt.find("passage-preview").is_none());
        if !confirm {
            assert_eq!(rt.state.project(), &before);
        }
    }
    let next = rt.state.project();
    assert_eq!(next.value(t, Time::bars(26)), Some(70.));
    assert_eq!(
        next.value(t, Time::bars(28)),
        before.value(t, Time::bars(28))
    );
    key(&mut rt, Key::Command('z'), Mods::CMD);
    assert_eq!(rt.state.project(), &before);
    assert!(!rt.state.session.can_undo());
}

#[test]
fn automation_passage_drag_cancel_move_delete_and_preview_past_the_end() {
    use rune::{Key, Mods};
    let (mut rt, t, plot) = bend_fixture();
    let before = rt.state.project().clone();
    select_passage(&mut rt, &plot, 14., 18.);
    key(&mut rt, Key::Command('c'), Mods::CMD);
    at(&mut rt, &plot, (15. / 32., 0.62), (6. / 32., 0.), true);
    assert_eq!(rt.state.project(), &before);
    select_passage(&mut rt, &plot, 14., 18.);
    at(&mut rt, &plot, (15. / 32., 0.62), (6. / 32., 0.), false);
    assert_eq!(rt.state.project().value(t, Time::bars(22)), Some(70.));
    assert_ne!(rt.state.project().value(t, Time::bars(16)), Some(70.));
    let moved = rt.state.project().clone();
    key(&mut rt, Key::Backspace, Mods::NONE);
    assert_ne!(rt.state.project().value(t, Time::bars(22)), Some(70.));
    key(&mut rt, Key::Command('z'), Mods::CMD);
    assert_eq!(rt.state.project(), &moved);
    key(&mut rt, Key::Command('z'), Mods::CMD);
    assert_eq!(rt.state.project(), &before);
    select_passage(&mut rt, &plot, 30., 30.);
    key(&mut rt, Key::Command('v'), Mods::CMD);
    assert!(rt.find("passage-preview").is_some());
    assert_eq!(rt.state.project(), &before);
    key(&mut rt, Key::Escape, Mods::NONE);
    assert_eq!(rt.state.project(), &before);
    key(&mut rt, Key::Command('v'), Mods::CMD);
    key(&mut rt, Key::Enter, Mods::NONE);
    assert_eq!(rt.state.project().length, Time::bars(34));
    key(&mut rt, Key::Command('z'), Mods::CMD);
    assert_eq!(rt.state.project(), &before);
}

#[test]
fn automation_passage_snaps_each_edge_from_its_own_pointer_position() {
    use rune::{Key, Mods};
    let (mut rt, t, plot) = bend_fixture();
    // Two bars either side of the jump, each edge just inside its snap cell.
    select_passage(&mut rt, &plot, 14.11, 17.89);
    key(&mut rt, Key::Command('d'), Mods::CMD);
    assert_eq!(rt.state.project().value(t, Time::bars(20)), Some(70.));
    key(&mut rt, Key::Right, Mods::NONE);
    assert_eq!(rt.state.project().value(t, Time::new(81, 4)), Some(70.));
    key(&mut rt, Key::Left, Mods::NONE);
    assert_eq!(rt.state.project().value(t, Time::bars(20)), Some(70.));
}

#[test]
fn automation_passage_blur_dismisses_preview_and_cannot_paste_into_another_lane() {
    use rune::{Key, Mods};
    let (rt, _, plot) = bend_fixture();
    let mut before = rt.state.project().clone();
    let target = Target::Node(before.master().id, Param::Volume);
    let next = diva_domain::Curve::new(target, before.base(target).unwrap());
    let other = format!("curve-{}", next.id);
    before.curves.push(next);
    let mut rt = project_window(before.clone());
    select_passage(&mut rt, &plot, 14., 18.);
    key(&mut rt, Key::Command('c'), Mods::CMD);
    select_passage(&mut rt, &plot, 24., 24.);
    key(&mut rt, Key::Command('v'), Mods::CMD);
    assert!(rt.find("passage-preview").is_some());
    select_passage(&mut rt, &other, 8., 8.);
    assert!(rt.find("passage-preview").is_none());
    key(&mut rt, Key::Command('v'), Mods::CMD);
    assert!(
        rt.state
            .notice
            .as_deref()
            .is_some_and(|s| s.contains("original automation lane"))
    );
    assert_eq!(rt.state.project(), &before);
    assert!(!rt.state.session.can_undo());
}

#[test]
fn automation_passage_duplicate_grows_the_final_range_and_undo_restores_the_song_end() {
    use rune::{Key, Mods};
    let (mut rt, _, plot) = bend_fixture();
    let old = rt.state.project().clone();
    select_passage(&mut rt, &plot, 28., 31.9999);
    key(&mut rt, Key::Command('d'), Mods::CMD);
    assert_eq!(rt.state.project().length, Time::bars(36));
    key(&mut rt, Key::Command('z'), Mods::CMD);
    assert_eq!(rt.state.project(), &old);
}

fn touch_clock(rt: &mut Runtime<Workspace>, frame: u64) {
    rt.update(|s, tx| {
        s.status.playing = true;
        s.set_capture_stamp(diva_engine::CaptureStamp {
            frame,
            elapsed: frame,
            rate: 48000,
            run: 1,
        });
        s.transport.cursor = Time::new(frame as i64, 96000);
        tx.instant();
    });
    rt.frame(0.);
}

#[test]
fn automation_write_node_then_lane_share_an_editable_curve_and_touch_release() {
    let (mut rt, id) = processor(NodeKind::Effect(Effect::Reverb));
    let target = Target::Node(id, Param::ReverbMix);
    rt.update(|s, _| {
        s.apply(Command::SetTempo(120.));
    });
    rt.frame(0.);
    let before = rt.state.project().clone();
    let base = before.base(target).unwrap();
    click(&mut rt, "automation-write");
    touch_clock(&mut rt, 12000);
    let [x, y, w, h] = rt.presented(&format!("node-{id}-ReverbMix")).unwrap().0;
    rt.pointer_down(x + w / 2., y + h / 2.);
    touch_clock(&mut rt, 13200);
    rt.pointer_move(x + w / 2., y + h / 2. - 20.);
    rt.frame(0.);
    assert_eq!(rt.state.session.project(), &before);
    assert!(rt.state.value(target) > base);
    touch_clock(&mut rt, 14400);
    rt.pointer_up(x + w / 2., y + h / 2. - 20.);
    rt.frame(0.);
    let edited = rt.state.project().clone();
    let lane = edited
        .curve(target)
        .expect("a new lane for the first touch");
    assert!(lane.override_value.is_none());
    assert!(lane.value(Time::new(14100, 96000)) > base);
    assert_eq!(lane.value(Time::new(14400, 96000)), base);
    assert_eq!(lane.value(Time::new(11999, 96000)), base);
    touch_clock(&mut rt, 24000);
    let [x, y, w, h] = rt.presented(&format!("curve-{id}-ReverbMix")).unwrap().0;
    rt.pointer_down(x + w * 0.7, y + h / 2.);
    touch_clock(&mut rt, 25200);
    rt.pointer_move(x + w * 0.95, y + h / 2.);
    rt.frame(0.);
    touch_clock(&mut rt, 28800);
    rt.pointer_up(x + w * 0.95, y + h / 2.);
    rt.frame(0.);
    let recorded = rt.state.project().clone();
    assert_eq!(recorded.curves.len(), 1);
    let result = recorded.curve(target).unwrap();
    assert_eq!(lane.id, result.id);
    assert!(result.value(Time::new(27000, 96000)) > 90.);
    assert_eq!(result.value(Time::new(28800, 96000)), base);
    rt.update(|s, _| s.history(false));
    assert_eq!(rt.state.project(), &edited);
    rt.update(|s, _| s.history(false));
    assert_eq!(rt.state.project(), &before);
    rt.update(|s, _| {
        s.history(true);
        s.history(true);
    });
    assert_eq!(rt.state.project(), &recorded);
}

#[test]
fn automation_write_escape_or_interrupt_discards_the_take_and_disarm_restores_override() {
    let (mut rt, id) = processor(NodeKind::Effect(Effect::Reverb));
    let target = Target::Node(id, Param::ReverbMix);
    rt.update(|s, _| {
        s.apply(Command::SetTempo(120.));
        s.apply(Command::AddCurve(target));
    });
    rt.frame(0.);
    let before = rt.state.project().clone();
    let fader = format!("curve-{id}-ReverbMix");
    click(&mut rt, "automation-write");
    touch_clock(&mut rt, 12000);
    at(&mut rt, &fader, (0.2, 0.5), (0.55, 0.), true);
    assert_eq!(rt.state.project(), &before);
    assert!(rt.state.preview.is_none());
    let [x, y, w, h] = rt.presented(&fader).unwrap().0;
    rt.pointer_down(x + w * 0.7, y + h / 2.);
    rt.frame(0.);
    rt.update(|s, _| s.pause());
    assert!(
        rt.state.preview.is_none(),
        "pausing must immediately end monitoring"
    );
    rt.pointer_up(x + w * 0.7, y + h / 2.);
    rt.frame(0.);
    assert_eq!(rt.state.project(), &before);
    assert!(rt.state.preview.is_none());
    click(&mut rt, "automation-write");
    touch_clock(&mut rt, 14400);
    at(&mut rt, &fader, (0.4, 0.5), (0.3, 0.), false);
    let result = rt.state.project().curve(target).unwrap();
    assert_eq!(result.points, before.curve(target).unwrap().points);
    assert!(result.override_value.is_some());
}

#[test]
fn automation_write_uses_the_rendered_dial_value_when_the_display_has_stalled() {
    let (mut rt, id) = processor(NodeKind::Effect(Effect::Reverb));
    let target = Target::Node(id, Param::ReverbMix);
    rt.update(|s, _| {
        s.apply(Command::Compound(vec![
            Command::SetTempo(120.),
            Command::AddCurve(target),
            Command::SetPoint(target, Time::ZERO, 0.),
            Command::SetPoint(target, Time::ONE, 100.),
        ]));
    });
    rt.frame(0.);
    click(&mut rt, "automation-write");
    touch_clock(&mut rt, 48000);
    rt.update(|s, _| {
        s.transport.cursor = Time::ZERO;
    });
    rt.frame(0.);
    let [x, y, w, h] = rt.presented(&format!("node-{id}-ReverbMix")).unwrap().0;
    assert_eq!(rt.state.value(target), 0.);
    rt.pointer_down(x + w / 2., y + h / 2.);
    rt.frame(0.);
    rt.update(|s, _| {
        s.set_capture_stamp(diva_engine::CaptureStamp {
            frame: 49200,
            elapsed: 49200,
            rate: 48000,
            run: 1,
        })
    });
    rt.pointer_move(x + w / 2., y + h / 2. - 20.);
    rt.frame(0.);
    assert!(rt.state.value(target) > 60.);
    touch_clock(&mut rt, 50400);
    rt.pointer_up(x + w / 2., y + h / 2. - 20.);
    rt.frame(0.);
    let lane = rt.state.project().curve(target).unwrap();
    assert_eq!(lane.value(Time::new(1, 2)), 50.);
    assert!(lane.value(Time::new(50000, 96000)) > 60.);
    assert!((lane.value(Time::new(50400, 96000)) - 52.5).abs() < 1e-8);
}

#[test]
fn automation_write_stopped_edit_stays_manual_and_a_seek_cancels_the_entire_drag() {
    let (mut rt, id) = processor(NodeKind::Effect(Effect::Reverb));
    let target = Target::Node(id, Param::ReverbMix);
    rt.update(|s, _| {
        s.apply(Command::SetTempo(120.));
        s.apply(Command::AddCurve(target));
    });
    rt.frame(0.);
    click(&mut rt, "automation-write");
    let fader = format!("curve-{id}-ReverbMix");
    let old = rt.state.project().curve(target).unwrap().points.clone();
    at(&mut rt, &fader, (0.2, 0.5), (0.5, 0.), false);
    let before = rt.state.project().clone();
    assert!(before.curve(target).unwrap().override_value.is_some());
    assert_eq!(before.curve(target).unwrap().points, old);
    touch_clock(&mut rt, 12000);
    let [x, y, w, h] = rt.presented(&fader).unwrap().0;
    rt.pointer_down(x + w * 0.25, y + h / 2.);
    rt.frame(0.);
    assert!(rt.state.preview.is_some());
    rt.update(|s, _| s.seek(Time::ONE));
    assert!(rt.state.preview.is_none());
    rt.pointer_move(x + w * 0.9, y + h / 2.);
    rt.pointer_up(x + w * 0.9, y + h / 2.);
    rt.frame(0.);
    assert_eq!(rt.state.project(), &before);
}

#[test]
fn automation_write_monitors_a_held_dial_but_a_click_without_a_drag_leaves_no_take() {
    let (mut rt, id) = processor(NodeKind::Effect(Effect::Reverb));
    let target = Target::Node(id, Param::ReverbMix);
    rt.update(|s, _| {
        s.apply(Command::Compound(vec![
            Command::SetTempo(120.),
            Command::AddCurve(target),
            Command::SetPoint(target, Time::ZERO, 0.),
            Command::SetPoint(target, Time::ONE, 100.),
        ]));
    });
    rt.frame(0.);
    let before = rt.state.project().clone();
    let revision = rt.state.session.revision();
    click(&mut rt, "automation-write");
    touch_clock(&mut rt, 24000);
    let [x, y, w, h] = rt.presented(&format!("node-{id}-ReverbMix")).unwrap().0;
    rt.pointer_down(x + w / 2., y + h / 2.);
    rt.frame(0.);
    touch_clock(&mut rt, 48000);
    assert_eq!(rt.state.value(target), 25.);
    assert_eq!(rt.state.session.project(), &before);
    rt.pointer_up(x + w / 2., y + h / 2.);
    rt.frame(0.);
    assert_eq!(rt.state.value(target), 50.);
    assert_eq!(rt.state.project(), &before);
    assert_eq!(rt.state.session.revision(), revision);
    assert!(rt.state.preview.is_none());
}
