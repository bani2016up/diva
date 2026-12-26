use super::*;
use diva_domain::{Connection, Effect, Node, NodeKind, Port};
use rune::{Key, Mods};

fn oscillator_fixture() -> (Runtime<Workspace>, Id, Id, Id) {
    let mut p = Project::new("Connect");
    let osc = Node::new(NodeKind::Oscillator, "Phrases", 0., 40.);
    let inst = Node::new(NodeKind::Instrument, "Keys", 894., 104.);
    let ids = (osc.id, inst.id, p.master().id);
    p.nodes.extend([osc, inst]);
    (project_window(p), ids.0, ids.1, ids.2)
}

fn connect(rt: &mut Runtime<Workspace>, source: Id, port: Port, dest: Id, index: u8) {
    click(rt, &format!("out-{source}-{port:?}"));
    click(rt, &format!("in-{dest}-{index}"));
}

#[test]
fn a_half_cell_move_aligns_oscillator_and_instrument_ports() {
    let (mut rt, osc, inst, _) = oscillator_fixture();
    connect(&mut rt, osc, Port::Out, inst, 0);
    let output = format!("out-{osc}-Out");
    let input = format!("in-{inst}-0");
    let difference =
        |rt: &Runtime<Workspace>| rt.find(&input).unwrap().1 - rt.find(&output).unwrap().1;
    let delta = difference(&rt);
    assert!((delta - 12. * rt.state.canvas.camera().zoom).abs() < 0.05);
    drag(&mut rt, &format!("header-{inst}"), 0., -delta, false);
    assert!(difference(&rt).abs() < 0.05);
    click(&mut rt, "undo");
    assert_eq!(difference(&rt), delta);
    click(&mut rt, "redo");
    assert!(difference(&rt).abs() < 0.05);
}

#[test]
fn pending_ports_recover_from_a_type_mismatch_and_cancel_before_camera_escape() {
    let (mut rt, osc, inst, master) = oscillator_fixture();
    let source = format!("out-{osc}-Out");
    let size = rt.presented(&source).expect("extended MIDI target").0[2];
    assert!(size >= 20.);
    assert!(rt.find(&format!("out-{master}-Out")).is_none());
    connect(&mut rt, osc, Port::Out, master, 0);
    let error = rt.state.notice.clone().expect("invalid route");
    for term in ["Phrases", "Master", "Instrument"] {
        assert!(error.contains(term), "{error}");
    }
    assert!(rt.find("cancel-connection").is_some());
    assert!(rt.state.project().connections.is_empty());
    assert!(!rt.state.session.can_undo());
    click(&mut rt, &format!("in-{inst}-0"));
    assert_eq!(rt.state.project().connections.len(), 1);
    assert!(rt.find("cancel-connection").is_none());
    assert!(rt.state.notice.is_none());
    click(&mut rt, "zoom-in");
    click(&mut rt, &format!("out-{inst}-Out"));
    key_event_escape(&mut rt);
    assert!(rt.find("cancel-connection").is_none());
    assert!(rt.find("back-to-graph").is_some());
    key_event_escape(&mut rt);
    connect(&mut rt, inst, Port::Out, master, 0);
    assert_eq!(rt.state.project().connections.len(), 2);
}

#[test]
fn drag_across_different_world_coordinates_and_disconnect_in_the_inspector() {
    let (mut rt, osc, inst, _) = oscillator_fixture();
    let from = format!("out-{osc}-Out");
    let (x, y) = rt.find(&from).expect("output");
    let (u, v) = rt.find(&format!("in-{inst}-0")).unwrap();
    drag(&mut rt, &from, u - x, v - y, true);
    assert!(rt.state.project().connections.is_empty());
    drag(&mut rt, &from, u - x, v - y, false);
    let id = rt.state.project().connections[0].id;
    let (x, y) = rt.find(&from).unwrap();
    rt.pointer_down(x + 26., y);
    rt.pointer_up(x + 26., y);
    rt.frame(0.);
    assert!(
        rt.find("inspector").is_some(),
        "the entire path must respond"
    );
    key_event_escape(&mut rt);
    assert!(rt.find("inspector").is_none());
    click(&mut rt, &format!("wire-{id}"));
    click(&mut rt, "disconnect");
    assert!(rt.state.project().connections.is_empty());
    assert!(rt.find("inspector").is_none());
    click(&mut rt, "undo");
    assert_eq!(rt.state.project().connections[0].id, id);
}

#[test]
fn insertion_preserves_the_original_combiner_input_and_undo_restores_the_route() {
    let mut p = Project::new("Arpeggios");
    let a = Node::new(NodeKind::Oscillator, "Chords", 0., 0.);
    let b = Node::new(NodeKind::MidiCombiner, "Merge", 890., 80.);
    let c = Connection::new(&a, Port::Out, &b, 1);
    let edge = c.id;
    let dest = b.id;
    p.nodes.extend([a, b]);
    p.connections.push(c);
    let mut rt = project_window(p);
    click(&mut rt, &format!("wire-{edge}"));
    click(&mut rt, "insert-arp");
    let p = rt.state.project();
    let arp = p
        .nodes
        .iter()
        .find(|n| n.kind == NodeKind::Arpeggiator)
        .unwrap();
    assert_eq!(p.connections.len(), 2);
    assert!(
        p.connections
            .iter()
            .any(|e| e.from == arp.id && e.to == dest && e.input == 1)
    );
    click(&mut rt, "undo");
    assert_eq!(rt.state.project().connections.len(), 1);
    assert_eq!(rt.state.project().connections[0].id, edge);
}

#[test]
fn master_ports_and_rows_follow_source_height_through_a_drag_and_undo() {
    let mut p = Project::new("Master order");
    let master = p.master().id;
    let top = Node::new(
        NodeKind::Effect(Effect::Compressor),
        "Compressor",
        1200.,
        120.,
    );
    let mid = Node::new(
        NodeKind::Effect(Effect::Saturator),
        "Saturator",
        1200.,
        360.,
    );
    let low = Node::new(NodeKind::Effect(Effect::Eq), "EQ 2", 900., 600.);
    let moving = mid.id;
    let [a, b, c] = [&top, &mid, &low].map(|n| Connection::new(n, Port::Out, p.master(), 0));
    let [first, second, third] = [a.id, b.id, c.id];
    p.nodes.extend([top, mid, low]);
    p.connections.extend([a, c, b]);
    let original = p.connections.clone();
    let mut rt = project_window(p);
    let rows = |rt: &Runtime<Workspace>, order: [Id; 3]| {
        let [y1, y2, y3] = order.map(|id| rt.find(&format!("master-input-{id}")).unwrap().1);
        assert!(y1 < y2 && y2 < y3, "{y1}, {y2}, {y3}");
        assert_eq!(rt.state.project().connections, original);
    };
    let check_port = |rt: &mut Runtime<Workspace>, slot: usize, id: Id| {
        click(rt, &format!("in-{master}-{slot}"));
        assert!(rt.find(&format!("inspector-{id}-Send")).is_some());
        click(rt, "close-inspector");
    };
    rows(&rt, [first, second, third]);
    check_port(&mut rt, 1, second);
    check_port(&mut rt, 2, third);
    let (x, y) = rt.find(&format!("header-{moving}")).unwrap();
    let dy = 288. * rt.state.canvas.camera().zoom;
    rt.pointer_down(x, y);
    rt.pointer_move(x, y + dy);
    rt.frame(0.);
    rows(&rt, [first, third, second]);
    assert_eq!(rt.state.session.revision(), 0);
    rt.pointer_up(x, y + dy);
    rt.frame(0.);
    rows(&rt, [first, third, second]);
    check_port(&mut rt, 1, third);
    click(&mut rt, "undo");
    rows(&rt, [first, second, third]);
    check_port(&mut rt, 1, second);
}

#[test]
fn blender_sorts_by_actual_splitter_outputs_and_keeps_equal_heights_stable() {
    let mut p = Project::new("Splitter order");
    let split = Node::new(NodeKind::Splitter, "Pair", 480., 0.);
    let eq = Node::new(NodeKind::Effect(Effect::Eq), "EQ", 0., 24.);
    let inst = Node::new(NodeKind::Instrument, "Keys", 192., 12.);
    let mixer = Node::new(NodeKind::Blender, "Mix", 960., 0.);
    let id = mixer.id;
    let a = Connection::new(&split, Port::A, &mixer, 0);
    let b = Connection::new(&split, Port::B, &mixer, 0);
    let eq_edge = Connection::new(&eq, Port::Out, &mixer, 0);
    let inst_edge = Connection::new(&inst, Port::Out, &mixer, 0);
    // Both middle outputs are at y = 108 despite their different top edges.
    let expected = [a.id, eq_edge.id, inst_edge.id, b.id];
    p.nodes.extend([split, eq, inst, mixer]);
    p.connections.extend([b, eq_edge, inst_edge, a]);
    let mut rt = project_window(p);
    let mut previous = 0.;
    for (slot, cable) in expected.into_iter().enumerate() {
        let y = rt.find(&format!("blender-channel-{cable}")).unwrap().1;
        assert!(y > previous);
        previous = y;
        click(&mut rt, &format!("in-{id}-{slot}"));
        assert!(rt.find(&format!("inspector-{cable}-Send")).is_some());
        click(&mut rt, "close-inspector");
    }
}

#[test]
fn combiner_sorts_both_cables_without_reassigning_their_logical_inputs() {
    let mut p = Project::new("MIDI order");
    let high = Node::new(NodeKind::Oscillator, "Chords", 0., 0.);
    let low = Node::new(NodeKind::Oscillator, "Bass", 0., 360.);
    let mix = Node::new(NodeKind::MidiCombiner, "Merge", 780., 180.);
    let id = mix.id;
    let upper = Connection::new(&high, Port::Out, &mix, 1);
    let lower = Connection::new(&low, Port::Out, &mix, 0);
    p.nodes.extend([high, low, mix]);
    p.connections.extend([lower, upper.clone()]);
    let mut rt = project_window(p);
    click(&mut rt, &format!("in-{id}-1"));
    click(&mut rt, "disconnect");
    assert_eq!(rt.state.project().connections, [upper]);
    // The remaining cable is still on logical input 1.
    click(&mut rt, &format!("in-{id}-1"));
    assert!(rt.find("inspector").is_some());
}

#[test]
fn fan_in_contacts_remain_distinct_and_cycles_preserve_the_old_graph() {
    let mut p = Project::new("Parallel");
    let a = Node::new(NodeKind::Splitter, "Split", 500., 0.);
    let b = Node::new(NodeKind::Blender, "Mix", 930., 0.);
    let c = Node::new(NodeKind::Effect(Effect::Eq), "EQ", 1270., 0.);
    let (x, y, z) = (a.id, b.id, c.id);
    p.nodes.extend([a, b, c]);
    let mut rt = project_window(p);
    connect(&mut rt, x, Port::A, y, 0);
    connect(&mut rt, x, Port::B, y, 0);
    let lower = rt.find(&format!("in-{y}-1")).expect("second contact").1;
    assert!(lower > rt.find(&format!("in-{y}-0")).unwrap().1);
    connect(&mut rt, y, Port::Out, z, 0);
    let prior = rt.state.project().clone();
    connect(&mut rt, z, Port::Out, x, 0);
    assert_eq!(rt.state.project(), &prior);
    assert!(
        rt.state
            .notice
            .as_deref()
            .is_some_and(|s| s.contains("cycle"))
    );
    key(&mut rt, Key::Escape, Mods::NONE);
    assert!(rt.find("cancel-connection").is_none());
}

fn instrument_route() -> (Runtime<Workspace>, Id, Id) {
    let (mut rt, osc, instrument, master) = oscillator_fixture();
    connect(&mut rt, osc, Port::Out, instrument, 0);
    connect(&mut rt, instrument, Port::Out, master, 0);
    (rt, osc, instrument)
}

#[test]
fn undo_during_a_header_drag_preserves_the_prior_revision_and_its_redo_branch() {
    let (mut rt, _, instrument) = instrument_route();
    let (x, y) = rt.find(&format!("header-{instrument}")).unwrap();
    let before = rt.state.project().node(instrument).unwrap().clone();
    rt.pointer_down(x, y);
    rt.pointer_move(x + 90., y + 35.);
    rt.frame(0.);
    key(
        &mut rt,
        Key::Command('z'),
        Mods {
            cmd: true,
            ..Mods::NONE
        },
    );
    rt.pointer_up(x + 90., y + 35.);
    rt.frame(0.);
    assert_eq!(rt.state.project().node(instrument), Some(&before));
    assert_eq!(rt.state.project().connections.len(), 1);
    assert!(rt.state.session.can_redo());
}

#[test]
fn keyboard_commands_during_captured_drags_never_replay_against_changed_projects() {
    let (mut rt, _, instrument) = instrument_route();
    let (x, y) = rt.find(&format!("header-{instrument}")).unwrap();
    let before = rt.state.project().node(instrument).unwrap().clone();
    rt.pointer_down(x, y);
    key(&mut rt, Key::Text("l".into()), Mods::NONE);
    rt.pointer_move(x + 90., y + 35.);
    rt.pointer_up(x + 90., y + 35.);
    rt.frame(0.);
    assert_eq!(rt.state.project().node(instrument), Some(&before));
    assert!(rt.state.project().loop_range.enabled);
}

#[test]
fn dedicated_fit_targets_work_at_the_right_edge_of_instrument_and_oscillator_headers() {
    let (mut rt, osc, instrument) = instrument_route();
    for id in [osc, instrument] {
        let header = format!("header-{id}");
        click(&mut rt, &format!("fit-node-{id}"));
        click(&mut rt, "zoom-out");
        let zoom = rt.state.canvas.camera().zoom;
        let [x, _, w, _] = rt.presented(&format!("node-{id}")).unwrap().0;
        let (_, cy) = rt.find(&header).unwrap();
        let pointer = x + w - 18. * zoom;
        rt.pointer_down(pointer, cy);
        rt.pointer_up(pointer, cy);
        rt.frame(0.);
        assert!(rt.state.canvas.camera().zoom > zoom + 0.001);
        click(&mut rt, "fit-canvas");
    }
}

#[test]
fn maximum_timeline_height_keeps_the_complete_inspector_inside_the_smallest_window() {
    let (rt, _, _) = instrument_route();
    let cable = rt.state.project().connections[1].id;
    let mut rt = application()
        .with_state(Workspace::for_project(rt.state.project().clone()))
        .headless_runtime(
            (960., 520.),
            Env {
                system_dark: true,
                scale: 2.,
            },
        );
    rt.frame(0.);
    click(&mut rt, &format!("wire-{cable}"));
    drag(&mut rt, "resize-timeline", 0., -180., false);
    let [_, top, _, h] = rt.presented("canvas").unwrap().0;
    let [_, y, _, ih] = rt.presented("inspector").unwrap().0;
    assert!(y + ih <= top + h, "{y}+{ih}>{top}+{h}");
}

#[test]
fn pause_and_seek_preserve_clips_while_stop_clears_all_latches_without_waiting_for_audio() {
    let (mut rt, _, _) = instrument_route();
    let wire = rt.state.project().connections[1].id;
    click(&mut rt, "play");
    rt.update(move |s, tx| {
        s.status.master.clip = [true, false];
        s.status.signals.entry(wire).or_default().clip = [true, true];
        tx.instant()
    });
    rt.frame(0.);
    click(&mut rt, "pause");
    click(&mut rt, "home");
    assert_eq!(rt.state.status.master.clip, [true, false]);
    assert_eq!(rt.state.status.signals[&wire].clip, [true, true]);
    click(&mut rt, "stop");
    assert_eq!(rt.state.status.master.clip, [false, false]);
    assert_eq!(rt.state.status.signals[&wire].clip, [false, false]);
}

#[test]
fn a_stacked_splitter_and_blender_have_two_accessible_return_wires() {
    use NodeKind as K;
    let mut p = Project::new("Stacked returns");
    let splitter = Node::new(K::Splitter, "Splitter", 1284., 84.);
    let blender = Node::new(K::Blender, "Blender", 1284., 336.);
    let (split, blend) = (splitter.id, blender.id);
    p.nodes.extend([
        Node::new(K::Oscillator, "Chords", 0., 36.),
        Node::new(K::Instrument, "Keys", 900., 96.),
        Node::new(K::Oscillator, "Fill", 0., 384.),
        Node::new(K::MidiCombiner, "Join", 600., 108.),
        splitter,
        blender,
    ]);
    let mut rt = project_window(p);
    for port in [Port::A, Port::B] {
        connect(&mut rt, split, port, blend, 0);
    }
    let wires: Vec<_> = rt
        .state
        .project()
        .connections
        .iter()
        .map(|e| e.id)
        .collect();
    assert_eq!(wires.len(), 2);
    for id in wires {
        let key = format!("wire-{id}");
        let (x, y) = rt.find(&key).unwrap();
        for n in &rt.state.project().nodes {
            let [u, v, w, h] = rt.presented(&format!("node-{}", n.id)).unwrap().0;
            assert!(
                x < u || x > u + w || y < v || y > v + h,
                "cable target {x},{y} is behind {}",
                n.name
            );
        }
        click(&mut rt, &key);
        assert!(rt.find(&format!("inspector-{id}-Send")).is_some());
        click(&mut rt, "close-inspector");
    }
}

#[test]
fn the_smallest_workspace_handles_an_eight_input_shared_return_at_fit_and_zoom_out() {
    let mut p = Project::new("One return");
    let fx = Node::new(NodeKind::Effect(Effect::Reverb), "Reverb", 640., 260.);
    p.connections
        .push(Connection::new(&fx, Port::Out, p.master(), 0));
    for n in 0..8 {
        let inst = Node::new(
            NodeKind::Instrument,
            format!("Layer {n}"),
            160.,
            240. * n as f64,
        );
        p.connections
            .push(Connection::new(&inst, Port::Out, &fx, 0));
        p.nodes.push(inst);
    }
    let id = fx.id;
    p.nodes.push(fx);
    p.validate().unwrap();
    let mut rt = application()
        .with_state(Workspace::for_project(p))
        .headless_runtime(
            (960., 520.),
            Env {
                system_dark: true,
                scale: 2.,
            },
        );
    rt.frame(0.);
    for _ in 0..2 {
        click(&mut rt, "zoom-out");
        for slot in 0..8 {
            assert!(rt.find(&format!("in-{id}-{slot}")).is_some());
        }
    }
    let zoom = rt.state.canvas.camera().zoom;
    click(&mut rt, &format!("header-{id}"));
    assert_eq!(rt.state.canvas.camera().zoom, zoom);
    assert!(rt.find("cancel-connection").is_none());
    click(&mut rt, &format!("fit-node-{id}"));
    assert!(
        rt.state.canvas.camera().zoom > zoom,
        "tiny Fit button intercepted near {:?}, output {:?}, pending {:?}",
        rt.find(&format!("fit-node-{id}")),
        rt.find(&format!("out-{id}-Out")),
        rt.find("cancel-connection")
    );
    click(&mut rt, &format!("in-{id}-6"));
    assert!(rt.find("inspector").is_some());
}

#[test]
fn distant_single_ports_leave_the_title_and_fit_available_for_navigation() {
    let (mut rt, osc, instrument, master) = oscillator_fixture();
    for _ in 0..12 {
        click(&mut rt, "zoom-out");
    }
    let zoom = rt.state.canvas.camera().zoom;
    assert!(zoom < 0.1);
    connect(&mut rt, osc, Port::Out, instrument, 0);
    connect(&mut rt, instrument, Port::Out, master, 0);
    assert_eq!(rt.state.project().connections.len(), 2);
    let [x, y, _, h] = rt.presented(&format!("header-{instrument}")).unwrap().0;
    rt.pointer_down(x + 1., y + h / 2.);
    rt.pointer_up(x + 1., y + h / 2.);
    rt.frame(0.);
    assert!(
        rt.find("inspector").is_none(),
        "input covers the tiny title"
    );
    click(&mut rt, &format!("fit-node-{instrument}"));
    assert!(rt.state.canvas.camera().zoom > zoom);
    assert!(rt.find("cancel-connection").is_none());
}

#[test]
fn horizontal_return_controls_clear_both_expanded_splitter_sockets_at_fit() {
    for size in [(960., 520.), (1512., 982.)] {
        let mut p = Project::new("Backward pair");
        let split = Node::new(NodeKind::Splitter, "Source", 670., 260.);
        let blend = Node::new(NodeKind::Blender, "Mix", 160., 260.);
        let mut wires = Vec::new();
        for port in [Port::A, Port::B] {
            let edge = Connection::new(&split, port, &blend, 0);
            wires.push(edge.id);
            p.connections.push(edge);
        }
        p.nodes.extend([split, blend]);
        let mut rt = application()
            .with_state(Workspace::for_project(p))
            .headless_runtime(
                size,
                Env {
                    system_dark: true,
                    scale: 2.,
                },
            );
        rt.frame(0.);
        for id in wires {
            let wire = format!("wire-{id}");
            click(&mut rt, &wire);
            assert!(
                rt.find(&format!("inspector-{id}-Send")).is_some(),
                "{size:?} at {:?}, pending {:?}",
                rt.find(&wire),
                rt.find("cancel-connection")
            );
            click(&mut rt, "close-inspector");
        }
    }
}

#[test]
fn command_delete_cannot_act_on_stale_focus_after_cancelling_a_route() {
    let (mut rt, osc, inst, _) = oscillator_fixture();
    click(&mut rt, &format!("out-{osc}-Out"));
    click(&mut rt, &format!("header-{inst}"));
    key(&mut rt, Key::Escape, Mods::NONE);
    key(&mut rt, Key::Backspace, Mods::CMD);
    assert!(rt.state.project().node(inst).is_some());
    assert!(!rt.state.session.can_undo());
}

#[test]
fn master_meter_notice_keeps_the_complete_panel_readable_on_a_short_canvas() {
    let mut rt = application()
        .with_state(Workspace::for_project(Project::new("Results")))
        .headless_runtime(
            (960., 520.),
            Env {
                system_dark: true,
                scale: 2.,
            },
        );
    rt.frame(0.);
    drag(&mut rt, "resize-timeline", 0., -180., false);
    let result = "Exported 22050000 frames · Master peak -20.00 dBFS · WAV -20.0 LUFS · -0.75 dBTP · -1.00 dBFS (normalized)";
    rt.update(|s, tx| {
        s.notice = Some(result.into());
        tx.instant();
    });
    rt.frame(0.);
    click(&mut rt, "signals");
    click(&mut rt, "signals-master-meter");
    let [x, y, w, h] = rt.presented("master-meter").unwrap().0;
    let [nx, ny, nw, nh] = rt.presented("notice").unwrap().0;
    assert!(
        nx + nw <= x || x + w <= nx || ny + nh <= y || y + h <= ny,
        "panel {x} {y} {w} {h} under notice {nx} {ny} {nw} {nh}"
    );
    let [_, top, _, height] = rt.presented("canvas").unwrap().0;
    assert!(nx >= 0. && nx + nw <= 960. && ny >= top && ny + nh <= top + height);
    for line in result.split(" · ") {
        assert!(
            rt.elements()
                .iter()
                .any(|e| e.text.as_deref() == Some(line) && !e.text_cut),
            "{line}"
        );
    }
    click(&mut rt, "dismiss-notice");
    assert!(rt.state.notice.is_none());
    assert!(rt.find("master-meter").is_some());
}

#[test]
fn master_meter_notice_shows_the_normalization_flag_without_hovering() {
    let result = "Exported 22050000 frames · Master peak -20.00 dBFS · WAV -20.0 LUFS · -0.75 dBTP · -1.00 dBFS (normalized)";
    let mut rt = application()
        .with_state(Workspace::for_project(Project::new("Results")))
        .headless_runtime(
            (1200., 800.),
            Env {
                system_dark: true,
                scale: 2.,
            },
        );
    rt.frame(0.);
    rt.update(|s, tx| {
        s.notice = Some(result.into());
        tx.instant();
    });
    rt.frame(0.);
    let elements = rt.elements();
    let line = elements
        .iter()
        .find(|e| e.text.as_deref() == Some(result))
        .unwrap();
    assert!(!line.text_cut, "{:?}", line.text);
}

fn vst_kit() -> (Runtime<Workspace>, Id, Id, Vec<diva_domain::VstBus>) {
    use diva_domain::{Command, Requirement, VstBus, VstInstrument};
    let mut project = Project::new("Studio");
    let drums = Node::new(NodeKind::Instrument, "Drums", 960., 140.);
    let blend = Node::new(NodeKind::Blender, "Mix", 1512., 120.);
    let (source, mixer) = (drums.id, blend.id);
    project.nodes.extend([drums, blend]);
    let outputs = ["Kick", "Snare", "Overheads"]
        .into_iter()
        .enumerate()
        .map(|(i, name)| VstBus {
            id: Id::new(),
            index: i as u32,
            name: name.into(),
            channels: 2,
            arrangement: 3,
        })
        .collect::<Vec<_>>();
    let mut editor = Session::new(project).unwrap();
    editor
        .execute(Command::BindVstInstrument(
            source,
            VstInstrument {
                outputs: outputs.clone(),
            },
            Box::new(Requirement {
                kind: "VST3".into(),
                name: "Drums".into(),
                vendor: "Diva".into(),
                version: "1".into(),
                product_id: "11223344556677889900112233445566".into(),
                state: Some("opaque".into()),
                nodes: vec![source],
            }),
        ))
        .unwrap();
    editor.execute(Command::SetDisabled(source, true)).unwrap();
    (
        project_window(editor.project().clone()),
        source,
        mixer,
        outputs,
    )
}

#[test]
fn vst_kit_has_independent_named_sockets_routes_and_undo() {
    let (mut rt, source, mixer, outputs) = vst_kit();
    assert!(rt.find(&format!("out-{source}-Out")).is_none());
    assert!(rt.find(&format!("vst-disabled-{source}")).is_some());
    let mut previous = None;
    for output in &outputs {
        let port = Port::VstBus(output.id);
        let socket = format!("out-{source}-{port:?}");
        let y = rt.find(&socket).unwrap().1;
        if let Some(top) = previous {
            assert!(y > top + 12.);
        }
        let label = rt.find(&format!("vst-bus-{}", output.id)).unwrap();
        assert!((y - label.1).abs() < 2.);
        previous = Some(y);
        connect(&mut rt, source, port, mixer, 0);
        let cable = rt.state.project().connections.last().unwrap();
        assert_eq!(cable.port, port);
        assert!(rt.state.route_title(cable.id).contains(&output.name));
    }
    assert_eq!(rt.state.project().connections.len(), 3);
    click(&mut rt, "undo");
    assert_eq!(rt.state.project().connections.len(), 2);
    click(&mut rt, "redo");
    assert_eq!(rt.state.project().connections.len(), 3);
}

#[test]
fn vst_kit_meters_ignore_sampler_voice_counts_from_a_previous_plan() {
    use diva_engine::MeterReading;
    let (mut rt, source, mixer, outputs) = vst_kit();
    for bus in &outputs {
        connect(&mut rt, source, Port::VstBus(bus.id), mixer, 0);
    }
    let kick = rt.state.project().connections[0].id;
    let overheads = rt.state.project().connections[2].id;
    rt.update(|s, tx| {
        // The previous sampler can report a count for the same node ID
        // while the new plan is being installed.
        s.status.voices.insert(source, 2);
        s.status.signals.insert(
            kick,
            MeterReading {
                peak_db: [-6.; 2],
                ..Default::default()
            },
        );
        s.status.signals.insert(overheads, MeterReading::default());
        tx.instant();
    });
    rt.frame(0.);
    for (id, key_name, text) in [
        (overheads, "analysis-silent", "Silence"),
        (kick, "analysis-ready", "Signal"),
    ] {
        key(&mut rt, Key::Escape, Mods::NONE);
        click(&mut rt, &format!("wire-{id}"));
        assert!(rt.find(key_name).is_some(), "{text}");
        assert!(
            rt.elements()
                .iter()
                .any(|e| e.text.as_deref() == Some(text))
        );
        assert!(!rt.elements().iter().any(|e| {
            e.text
                .as_deref()
                .is_some_and(|s| s.contains("active voice"))
        }));
    }
}

#[cfg(feature = "registry-fixtures")]
#[test]
fn modulation_contacts_and_inspector_keep_each_parameter_separate_from_audio() {
    use diva_domain::{Param, Target};
    let mut p = Project::new("Movement");
    let a = Node::new(
        NodeKind::ModulationFixture {
            audio: false,
            bipolar: true,
        },
        "Motion",
        0.,
        0.,
    );
    let b = Node::new(
        NodeKind::ModulationFixture {
            audio: true,
            bipolar: false,
        },
        "Pulse",
        0.,
        264.,
    );
    let filter = Node::new(NodeKind::Effect(Effect::Eq), "Filter", 540., 0.);
    let mut rt = {
        p.nodes[0].x = 984.;
        p.nodes[0].y = 24.;
        p.nodes.extend([a.clone(), b.clone(), filter.clone()]);
        p.connections
            .push(Connection::new(&filter, Port::Out, p.master(), 0));
        project_window(p)
    };
    let cutoff = Target::Node(filter.id, Param::LowCut);
    let mut rows = vec![];
    for (source, key) in [
        (&a, Param::LowCut),
        (&a, Param::HighShelf),
        (&b, Param::LowCut),
    ] {
        let output = format!("out-{}-Out", source.id);
        let input = format!("mod-in-{}-{key:?}", filter.id);
        click(&mut rt, &output);
        assert!(rt.find(&format!("mod-in-{}-Bypass", filter.id)).is_none());
        if source.id == b.id {
            let (x, y) = rt.find(&output).unwrap();
            let (to_x, to_y) = rt.find(&input).unwrap();
            click(&mut rt, &output);
            drag(&mut rt, &output, to_x - x, to_y - y, false);
        } else {
            click(&mut rt, &input);
        }
        let cable = rt.state.project().connections.last().unwrap();
        assert_eq!(cable.target, Some(Target::Node(filter.id, key)));
        assert_eq!(cable.from, source.id);
        let id = cable.id;
        let title = rt.state.route_title(id);
        assert!(
            title.contains(&source.name) && title.contains(key.spec().name),
            "{title}"
        );
        rows.push(id);
        assert!(rt.find(&format!("wire-{id}")).is_some());
        if rt.find("inspector").is_some() {
            click(&mut rt, "close-inspector");
        }
    }
    let mut centers = vec![];
    for id in rows {
        let row = format!("mod-cable-{id}");
        let y = rt.find(&row).unwrap().1;
        assert!(centers.iter().all(|other: &f32| (other - y).abs() > 10.));
        centers.push(y);
        click(&mut rt, &row);
        assert!(rt.find("modulation-range").is_some());
        assert!(rt.find("modulation-value").is_some());
        assert!(rt.find("inspection-spectrum").is_none());
        rt.update(|s, tx| {
            s.status.playing = true;
            s.status.modulation.insert(
                id,
                diva_engine::ModulationReading {
                    source: 0.75,
                    range: diva_domain::ModulationRange::Unipolar,
                    depth: 0.25,
                    base: 100.,
                    value: 123.,
                },
            );
            tx.instant();
        });
        rt.frame(0.);
        assert!(
            rt.elements()
                .iter()
                .any(|e| e.text.as_deref() == Some("Source  +75%"))
        );
        rt.update(|s, tx| {
            s.status.playing = false;
            tx.instant();
        });
        rt.frame(0.);
        assert!(
            rt.elements()
                .iter()
                .any(|e| e.text.as_deref() == Some("Source  —"))
        );
        at(
            &mut rt,
            &format!("inspector-{id}-Depth"),
            (0.5, 0.5),
            (-0.3, 0.),
            false,
        );
        assert!(rt.state.project().connection(id).unwrap().controls[&Param::Depth] < 0.);
        click(&mut rt, "disconnect");
        assert!(rt.state.project().connection(id).is_none());
        click(&mut rt, "undo");
        assert!(rt.state.project().connection(id).unwrap().controls[&Param::Depth] < 0.);
    }
    assert!(rt.find(&format!("in-{}-1", filter.id)).is_none());
    assert_eq!(
        rt.state.project().base(cutoff),
        Some(Param::LowCut.spec().default)
    );
}

#[test]
fn compressor_routes_sidechain_at_a_separate_socket_and_undo_restores_it() {
    let mut p = Project::new("Ducking");
    let bass = Node::new(NodeKind::AudioPlayer, "Bass", 0., 0.);
    let kick = Node::new(NodeKind::AudioPlayer, "Kick", 0., 440.);
    let compressor = Node::new(
        NodeKind::Effect(Effect::Compressor),
        "Compressor",
        612.,
        201.,
    );
    let (bass_id, kick_id, comp_id) = (bass.id, kick.id, compressor.id);
    p.nodes.extend([bass, kick, compressor]);
    let mut rt = project_window(p);
    connect(&mut rt, bass_id, Port::Out, comp_id, 0);
    connect(&mut rt, kick_id, Port::Out, comp_id, 1);
    let edges = &rt.state.project().connections;
    assert_eq!((edges[0].from, edges[0].input), (bass_id, 0));
    assert_eq!((edges[1].from, edges[1].input), (kick_id, 1));
    let sidechain = edges[1].id;
    assert!(rt.state.route_title(sidechain).contains("Sidechain"));
    click(&mut rt, "undo");
    assert_eq!(rt.state.project().connections.len(), 1);
    click(&mut rt, "redo");
    assert_eq!(rt.state.project().connections[1].id, sidechain);
}

#[test]
fn vocoder_labeled_routes_source_names_and_dry_listen_survive_undo() {
    let mut project = Project::new("Vocoder patch");
    let carrier = Node::new(NodeKind::AudioPlayer, "Chord source", 0., 0.);
    let modulator = Node::new(NodeKind::AudioPlayer, "Voice source", 0., 360.);
    let vocoder = Node::new(NodeKind::Effect(Effect::Vocoder), "Vocoder", 612., 190.);
    let (chord, voice, id) = (carrier.id, modulator.id, vocoder.id);
    project.nodes.extend([carrier, modulator, vocoder]);
    let mut rt = project_window(project);
    assert!(rt.a11y_json().contains("Vocoder audio Carrier"));
    assert!(rt.a11y_json().contains("Vocoder audio Modulator"));
    connect(&mut rt, chord, Port::Out, id, 0);
    connect(&mut rt, voice, Port::Out, id, 1);
    let edges = &rt.state.project().connections;
    assert!(
        rt.state
            .route_title(edges[0].id)
            .ends_with("Vocoder · Carrier")
    );
    assert!(
        rt.state
            .route_title(edges[1].id)
            .ends_with("Vocoder · Modulator")
    );
    click(&mut rt, &format!("fit-node-{id}"));
    for (name, value) in [("Carrier", "Chord source"), ("Modulator", "Voice source")] {
        assert!(rt.a11y_json().contains(&format!("{name} · {value}")));
    }
    assert!(rt.find(&format!("vocoder-bands-{id}")).is_some());
    let project = rt.state.project().clone();
    let listen = format!("vocoder-dry-{id}");
    click(&mut rt, &listen);
    assert_eq!(rt.state.effect_listen.unwrap().effect, Effect::Vocoder);
    click(&mut rt, &listen);
    assert_eq!(rt.state.effect_listen, None);
    assert_eq!(rt.state.project(), &project);
    click(&mut rt, "undo");
    assert!(rt.a11y_json().contains("Modulator · No source"));
    click(&mut rt, "redo");
    assert_eq!(rt.state.project(), &project);
}
