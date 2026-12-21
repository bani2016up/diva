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
