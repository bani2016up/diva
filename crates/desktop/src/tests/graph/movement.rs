use super::*;
use crate::canvas::Camera;
use diva_domain::{Pattern, Placement};
use rune::{Cursor, Mods};

fn oscillator_at(zoom: f32) -> (Runtime<Workspace>, Id) {
    let mut p = Project::new("Move");
    let osc = Node::new(NodeKind::Oscillator, "Chords", 0., 0.);
    let id = osc.id;
    let pattern = Pattern::new("Verse", Time::ONE);
    p.placements.push(Placement::new(id, &pattern, Time::ZERO));
    p.patterns.push(pattern);
    p.nodes.push(osc);
    let mut rt = project_window(p);
    rt.update(move |s, tx| {
        s.canvas.manual = Some(Camera {
            x: 180.,
            y: 40.,
            zoom,
        });
        tx.instant();
    });
    rt.frame(0.);
    (rt, id)
}

fn bounds(rt: &Runtime<Workspace>, id: Id) -> [f32; 4] {
    rt.presented(&format!("node-{id}")).unwrap().0
}

#[test]
fn only_a_deliberate_double_click_on_the_free_title_centers_a_node() {
    let (mut rt, id) = oscillator_at(0.65);
    let camera = rt.state.canvas.camera();
    let [x, y, w, h] = bounds(&rt, id);
    for (u, v) in [(x + w / 2., y + h + 1.), (x + 0.75 * w, y + 10.)] {
        rt.pointer_down(u, v);
        rt.pointer_up(u, v);
        rt.frame(0.);
        rt.pointer_down(u, v);
        rt.frame(0.);
        assert_eq!(rt.state.canvas.camera(), camera);
        rt.pointer_up(u, v);
        rt.frame(0.);
        if v > y + h {
            assert_eq!(rt.state.canvas.camera(), camera);
        }
    }
    assert!(rt.state.canvas.camera().zoom > camera.zoom);
    key_event_escape(&mut rt);
    assert_eq!(rt.state.canvas.camera(), camera);
    assert!(!rt.state.session.can_undo());
}

#[test]
fn a_shift_selection_cannot_start_a_double_click_to_frame() {
    let (mut rt, id) = oscillator_at(0.65);
    let title = format!("header-{id}");
    let camera = rt.state.canvas.camera();
    modifiers(&mut rt, Mods::SHIFT);
    click(&mut rt, &title);
    modifiers(&mut rt, Mods::NONE);
    click(&mut rt, &title);
    assert_eq!(rt.state.canvas.camera(), camera);
    assert!(!rt.state.session.can_undo());
    rt.frame(0.6);
    click(&mut rt, &title);
    click(&mut rt, &title);
    assert!(rt.state.canvas.camera().zoom > camera.zoom);
}

#[test]
fn dragging_or_cancelling_the_second_title_press_never_frames_the_node() {
    for delta in [(3., 0.), (2.5, 2.5), (42., 33.), (0., 0.)] {
        let (mut rt, id) = oscillator_at(0.5);
        let camera = rt.state.canvas.camera();
        let title = format!("header-{id}");
        click(&mut rt, &title);
        let (x, y) = rt.find(&title).unwrap();
        rt.pointer_down(x, y);
        rt.pointer_move(x + delta.0, y + delta.1);
        rt.frame(0.);
        if delta == (0., 0.) {
            key_event_escape(&mut rt);
        }
        rt.pointer_up(x + delta.0, y + delta.1);
        rt.frame(0.);
        assert_eq!(rt.state.canvas.camera(), camera, "{delta:?}");
        // At 50% the midpoint to the next position is three screen points.
        assert_eq!(rt.state.session.can_undo(), delta.0 >= 3.);
    }
}

#[test]
fn a_neighbors_outer_grip_does_not_cover_fit_on_a_tiny_node() {
    let mut p = Project::new("Compact");
    let left = Node::new(NodeKind::Effect(Effect::Delay), "Delay", 100., 100.);
    let right = Node::new(NodeKind::Effect(Effect::Reverb), "Reverb", 262., 100.);
    let id = left.id;
    p.nodes.extend([left, right]);
    let mut rt = project_window(p);
    for _ in 0..11 {
        click(&mut rt, "zoom-out");
    }
    let zoom = rt.state.canvas.camera().zoom;
    assert!(zoom < 0.1);
    click(&mut rt, &format!("fit-node-{id}"));
    assert!(rt.state.canvas.camera().zoom > zoom);
    assert!(!rt.state.session.can_undo());
}

#[test]
fn the_scaled_right_and_bottom_margins_move_a_focused_oscillator() {
    let (mut rt, id) = oscillator_at(1.);
    click(&mut rt, &format!("fit-node-{id}"));
    let zoom = rt.state.canvas.camera().zoom;
    let [x, y, w, h] = bounds(&rt, id);
    for (u, v) in [
        (x + w - 1.5 * zoom, y + 0.3 * h),
        (x + w / 2., y + h - 1.5 * zoom),
    ] {
        rt.pointer_down(u, v);
        rt.pointer_move(u - 26., v - 18.);
        rt.pointer_up(u - 26., v - 18.);
        rt.frame(0.);
        assert!(
            (bounds(&rt, id)[0] - x + 12. * zoom).abs() < 0.05,
            "miss at {u},{v}"
        );
        click(&mut rt, "undo");
    }
}

#[test]
fn the_last_note_edge_resizes_in_a_compact_focused_editor() {
    let (mut rt, id) = oscillator_at(1.);
    rt.set_viewport((960., 520.), 2.);
    rt.frame(0.);
    click(&mut rt, &format!("fit-node-{id}"));
    let initial = bounds(&rt, id);
    let roll = format!("roll-{id}");
    at(
        &mut rt,
        &roll,
        (14.5 / 16., 0.5 / 12.),
        (1. / 16., 0.),
        false,
    );
    assert_eq!(
        rt.state.project().patterns[0].notes[0].duration,
        Time::new(2, 16)
    );
    let [x, y, w, h] = rt.presented(&roll).unwrap().0;
    let (u, v) = (x + w - 0.5, y + h / 24.);
    rt.pointer_down(u, v);
    rt.pointer_move(u - w / 16., v);
    rt.pointer_up(u - w / 16., v);
    rt.frame(0.);
    assert_eq!(
        rt.state.project().patterns[0].notes[0].duration,
        Time::new(1, 16)
    );
    assert_eq!(bounds(&rt, id), initial);
}

#[test]
fn drag_the_free_title_all_four_edges_and_corners_at_overview_and_working_scales() {
    let mut misses = Vec::new();
    for zoom in [0.35, 1., 1.8] {
        let (mut rt, id) = oscillator_at(zoom);
        let camera = rt.state.canvas.camera();
        let [x, y, w, h] = bounds(&rt, id);
        let right = x + w;
        let bottom = y + h;
        for (u, v) in [
            (x + 0.78 * w, y + 16. * zoom),
            (x + w / 2., y - 3.),
            (x + w / 2., bottom + 3.),
            (x - 3., y + 0.4 * h),
            (right + 3., y + 0.7 * h),
            (x + 1., y + 0.4 * h),
            (right - 1., y + 0.7 * h),
            (x + w / 2., bottom - 1.),
            (x - 2., y - 2.),
            (right + 2., y - 2.),
            (x - 2., bottom + 2.),
            (right + 2., bottom + 2.),
        ] {
            rt.pointer_move(u, v);
            rt.frame(0.);
            if rt.cursor() != Cursor::Grab {
                misses.push((zoom, u, v, rt.cursor()));
                continue;
            }
            rt.pointer_down(u, v);
            rt.frame(0.);
            assert_eq!(rt.state.canvas.camera(), camera);
            rt.pointer_move(u + 32., v - 21.);
            rt.frame(0.);
            let [a, b, _, _] = bounds(&rt, id);
            let dx = (32. / zoom / 12.).round() * 12.;
            let dy = (-21. / zoom / 12.).round() * 12.;
            assert!((a - x - dx * zoom).abs() < 0.05 && (b - y - dy * zoom).abs() < 0.05);
            assert_eq!(rt.state.session.project().node(id).unwrap().x, 0.);
            rt.pointer_up(u + 32., v - 21.);
            rt.frame(0.);
            assert_eq!(rt.state.canvas.camera(), camera);
            let node = rt.state.session.project().node(id).unwrap();
            assert_eq!(node.x, f64::from(dx));
            assert_eq!(node.y, f64::from(dy));
            click(&mut rt, "undo");
            assert!(!rt.state.session.can_undo());
            assert_eq!(bounds(&rt, id), [x, y, w, h]);
        }
    }
    assert!(misses.is_empty(), "unreachable frame points: {misses:?}");
}

#[test]
fn a_three_point_threshold_uses_window_distance_independently_of_canvas_zoom() {
    for zoom in [0.35, 1., 1.8] {
        let (mut rt, id) = oscillator_at(zoom);
        let [x, y, w, h] = bounds(&rt, id);
        let (u, v) = (x + w / 2., y + h - 1.);
        let camera = rt.state.canvas.camera();
        rt.pointer_down(u, v);
        rt.pointer_move(u + 2., v + 2.);
        rt.frame(0.);
        assert!(rt.state.preview.is_none());
        rt.pointer_up(u + 2., v + 2.);
        rt.frame(0.);
        assert_eq!(rt.state.canvas.camera(), camera);
        assert_eq!(rt.state.session.revision(), 0);
        rt.pointer_down(u, v);
        rt.pointer_move(u + 3., v);
        rt.frame(0.);
        assert!(rt.state.preview.is_some());
        rt.pointer_up(u + 3., v);
        rt.frame(0.);
        let moved = 3. / zoom >= 6.;
        assert_eq!(rt.state.session.revision(), u64::from(moved));
        assert_eq!(rt.state.canvas.camera(), camera);
        let dx = if moved { 12. * zoom } else { 0. };
        assert!((bounds(&rt, id)[0] - x - dx).abs() < 0.05);
    }
}

#[test]
fn a_grouped_node_edge_moves_only_that_node_and_pan_still_takes_precedence() {
    use diva_domain::{Connection, Group, Port};
    let mut p = Project::new("Group");
    let osc = Node::new(NodeKind::Oscillator, "Chords", 0., 0.);
    let inst = Node::new(NodeKind::Instrument, "Keys", 600., 45.);
    let id = osc.id;
    let other = inst.id;
    p.connections
        .push(Connection::new(&osc, Port::Out, &inst, 0));
    p.groups.push(Group::new("Theme", 3, vec![id, other]));
    p.nodes.extend([osc, inst]);
    let mut rt = project_window(p);
    let p = rt.state.project().clone();
    let camera = rt.state.canvas.camera();
    let [x, y, _, h] = bounds(&rt, id);
    let (u, v) = (x - 2., y + h / 2.);
    rt.pointer_down(u, v);
    rt.pointer_move(u + 48., v);
    rt.pointer_up(u + 48., v);
    rt.frame(0.);
    assert_eq!(rt.state.canvas.camera(), camera);
    let after = rt.state.project();
    assert_eq!(
        after.node(id).unwrap().x,
        f64::from((48. / camera.zoom / 12.).round() * 12.)
    );
    assert_eq!(after.node(other), p.node(other));
    assert_eq!(after.groups, p.groups);
    assert_eq!(after.connections, p.connections);
    click(&mut rt, "undo");
    assert_eq!(rt.state.project(), &p);
    click(&mut rt, "pan-tool");
    rt.pointer_down(u, v);
    rt.pointer_move(u + 48., v);
    rt.pointer_up(u + 48., v);
    rt.frame(0.);
    assert_eq!(rt.state.canvas.camera().x, camera.x + 48.);
    assert_eq!(rt.state.project(), &p);
    assert!(rt.state.session.can_redo());
}

#[test]
fn right_clicking_the_frame_opens_the_node_menu() {
    let (mut rt, id) = oscillator_at(1.);
    let [x, y, w, h] = bounds(&rt, id);
    rt.secondary_down(x + w * 0.75, y + h + 2.);
    rt.secondary_up(x + w * 0.75, y + h + 2.);
    rt.frame(0.);
    assert!(rt.find("rename-node").is_some());
    assert!(rt.find("add-osc").is_none());
    assert!(!rt.state.session.can_undo());
}

#[test]
fn a_header_drag_stays_captured_across_controls_and_commits_one_reversible_move() {
    let (mut rt, id) = oscillator_at(0.65);
    let (x, y) = rt.find(&format!("header-{id}")).unwrap();
    let camera = rt.state.canvas.camera();
    let [a, b, _, _] = bounds(&rt, id);
    rt.pointer_down(x, y);
    rt.frame(0.);
    assert_eq!(rt.cursor(), Cursor::Grabbing);
    rt.pointer_move(420., 240.);
    rt.frame(0.);
    rt.pointer_move(850., 720.);
    rt.frame(0.);
    assert_eq!(rt.cursor(), Cursor::Grabbing);
    assert_eq!(rt.state.session.revision(), 0);
    rt.pointer_up(930., 520.);
    rt.frame(0.);
    let moved = bounds(&rt, id);
    let step = 12. * camera.zoom;
    assert!((moved[0] - a - ((930. - x) / step).round() * step).abs() < 0.05);
    assert!((moved[1] - b - ((520. - y) / step).round() * step).abs() < 0.05);
    assert_eq!(rt.state.session.revision(), 1);
    assert_ne!(rt.cursor(), Cursor::Grabbing);
    assert_eq!(rt.state.canvas.camera(), camera);
    click(&mut rt, "undo");
    assert_eq!(rt.state.project().node(id).unwrap().x, 0.);
    click(&mut rt, "redo");
    assert_eq!(bounds(&rt, id), moved);
    assert_eq!(rt.state.canvas.camera(), camera);
}

#[test]
fn frame_clicks_support_shift_selection_without_zoom_or_history() {
    let mut rt = run_workspace();
    add_at(&mut rt, "osc", 350., 320.);
    let id = rt.state.project().nodes[1].id;
    let master = rt.state.project().master().id;
    let camera = rt.state.canvas.camera();
    let revision = rt.state.session.revision();
    let [x, y, w, h] = bounds(&rt, id);
    rt.pointer_down(x + w * 0.5, y + h - 1.);
    rt.pointer_up(x + w * 0.5, y + h - 1.);
    rt.frame(0.);
    assert_eq!(rt.state.canvas.camera(), camera);
    let [x, y, w, h] = bounds(&rt, master);
    modifiers(
        &mut rt,
        Mods {
            shift: true,
            ..Mods::NONE
        },
    );
    rt.pointer_down(x + w + 2., y + h / 2.);
    rt.pointer_up(x + w + 2., y + h / 2.);
    rt.frame(0.);
    modifiers(&mut rt, Mods::NONE);
    assert!(rt.find("group-selection").is_some());
    assert_eq!(rt.state.canvas.camera(), camera);
    assert_eq!(rt.state.session.revision(), revision);
}

#[test]
fn distant_body_drag_moves_the_dormant_editor_even_when_it_returns_near_the_press() {
    let (mut rt, id) = oscillator_at(0.45);
    let (x, y) = rt.find(&format!("roll-{id}")).unwrap();
    let camera = rt.state.canvas.camera();
    rt.pointer_down(x, y);
    rt.pointer_move(x + 54., y + 12.);
    rt.frame(0.);
    assert!(rt.state.preview.is_some());
    assert_eq!(rt.state.canvas.camera(), camera);
    rt.pointer_move(x + 1., y);
    rt.pointer_up(x + 1., y);
    rt.frame(0.);
    assert_eq!(rt.state.canvas.camera(), camera);
    assert_eq!(rt.state.session.revision(), 0);
    assert_eq!(rt.state.project().node(id).unwrap().x, 0.);
    assert!(rt.state.project().patterns[0].notes.is_empty());
}

#[test]
fn escape_and_capture_loss_discard_edge_previews_and_keep_the_redo_branch() {
    let (mut rt, id) = oscillator_at(0.55);
    let camera = rt.state.canvas.camera();
    let [x, y, w, h] = bounds(&rt, id);
    drag(&mut rt, &format!("header-{id}"), 23., 13., false);
    click(&mut rt, "undo");
    for escape in [true, false] {
        rt.pointer_down(x + w * 0.75, y + h);
        rt.pointer_move(x + w * 0.75 - 18., y + h + 130.);
        rt.frame(0.);
        assert!(rt.state.preview.is_some());
        if escape {
            key_event_escape(&mut rt);
        } else {
            rt.cancel_pointer();
        }
        rt.pointer_up(x + w * 0.75, y + h);
        rt.frame(0.);
        assert!(rt.state.preview.is_none());
        assert_eq!(rt.state.canvas.camera(), camera);
        assert_eq!(bounds(&rt, id), [x, y, w, h]);
        assert_ne!(rt.cursor(), Cursor::Grabbing);
        assert!(rt.state.session.can_redo());
        assert!(!rt.state.session.can_undo());
    }
}
