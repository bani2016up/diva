use super::*;
use crate::{
    application_for,
    tests::{click, key},
};
use diva_domain::{Effect, Group, Node, NodeKind};
use rune::{Env, Key, Mods};

fn effect(name: &str, kind: Effect, x: f64, y: f64) -> Node {
    Node::new(NodeKind::Effect(kind), name, x, y)
}

fn row() -> (Project, Id) {
    let mut p = Project::new("Spacing");
    let delay = effect("Delay", Effect::Delay, 240., 72.);
    let id = delay.id;
    p.nodes.extend([
        effect("EQ", Effect::Eq, 48., 48.),
        delay,
        effect("Reverb", Effect::Reverb, 528., 48.),
    ]);
    (p, id)
}

#[test]
fn the_magnetic_band_uses_screen_points_at_both_zooms() {
    let (p, id) = row();
    let mut movement = Movement::new(&p, id);
    for (zoom, band) in [(1., 3.), (2., 4.5)] {
        for (dx, expected) in [
            (42. - (band + 0.1) / zoom, 36.),
            (42. - (band - 0.1) / zoom, 48.),
            (54. + (band - 0.1) / zoom, 48.),
            (54. + (band + 0.1) / zoom, 60.),
        ] {
            let result = movement.resolve([dx, -24.], zoom, true);
            assert_eq!(result, [expected, -24.]);
            assert_eq!(
                movement
                    .guides
                    .iter()
                    .filter(|g| g.gap == Some(72.))
                    .count(),
                if result[0] == 48. { 2 } else { 0 }
            );
        }
    }
    assert_eq!(movement.resolve([24., -24.], 0.08, true), [24., -24.]);
}

#[test]
fn competing_cells_choose_the_closer_target_then_the_lower_id() {
    let mut p = Project::new("Competing targets");
    let node = effect("Moving", Effect::Eq, 0., 0.);
    let id = node.id;
    let left = effect("Left", Effect::Delay, 48., 336.);
    let right = effect("Right", Effect::Reverb, 60., 600.);
    let tie = if left.id < right.id { 48. } else { 60. };
    p.nodes.extend([node, right, left]);
    let mut movement = Movement::new(&p, id);
    for (dx, expected) in [(53., 48.), (54., tie), (55., 60.)] {
        assert_eq!(movement.resolve([dx, 0.], 1., true), [expected, 0.]);
        assert_eq!(movement.guides.len(), 1);
        assert_eq!(movement.guides[0].from[0], expected + 84.);
    }
}

#[test]
fn equal_gaps_that_require_a_half_step_do_not_attract_or_show_labels() {
    let (mut p, id) = row();
    p.nodes.last_mut().unwrap().x -= 12.;
    let mut movement = Movement::new(&p, id);
    for dx in [41., 43.] {
        assert_eq!(movement.resolve([dx, -24.], 1., true), [nearest(dx), -24.]);
        assert!(movement.guides.iter().all(|guide| guide.gap.is_none()));
    }
}

#[test]
fn odd_and_even_frame_sizes_share_a_center_using_a_half_cell_move() {
    let mut p = Project::new("Centers");
    let node = effect("Short", Effect::Eq, 0., 0.);
    let id = node.id;
    p.nodes
        .extend([node, Node::new(NodeKind::Instrument, "Tall", 0., 336.)]);
    let mut movement = Movement::new(&p, id);
    assert_eq!(movement.resolve([40., 0.], 1., true), [48., 0.]);
    assert!(
        movement
            .guides
            .iter()
            .any(|g| g.from[0] == 132. && g.to[0] == 132.)
    );
    // Compressor is eight cells wide, EQ is seven.
    p.nodes[2] = effect("Wide", Effect::Compressor, 0., 336.);
    let mut movement = Movement::new(&p, id);
    assert_eq!(movement.resolve([12., 0.], 1., true), [12., 0.]);
    assert!(
        movement
            .guides
            .iter()
            .any(|g| g.from[0] == 96. && g.to[0] == 96.)
    );
}

#[test]
fn a_group_extends_a_column_from_its_member_bounds_and_excludes_itself() {
    let mut p = Project::new("Group");
    let a = effect("A", Effect::Eq, 0., 432.);
    let b = effect("B", Effect::Delay, 240., 432.);
    let group = Group::new("Pair", 0, vec![a.id, b.id]);
    let id = group.id;
    p.groups.push(group);
    p.nodes.extend([
        a,
        b,
        effect("First", Effect::Delay, 0., 0.),
        effect("Second", Effect::Delay, 0., 240.),
    ]);
    let mut movement = Movement::new(&p, id);
    assert_eq!(movement.targets.len(), 3);
    assert_eq!(movement.resolve([0., 40.], 1., true), [0., 48.]);
    assert_eq!(
        movement
            .guides
            .iter()
            .filter(|g| g.gap == Some(72.))
            .count(),
        2
    );
    assert_eq!(movement.resolve([0., 40.], 1., false), [0., 36.]);
    assert!(movement.guides.is_empty());
}

#[test]
fn guides_track_live_control_release_undo_and_cancellation() {
    let (p, id) = row();
    let mut ws = Workspace::for_project(p);
    ws.canvas.manual = Some(Camera::default());
    let mut rt = application_for(ws).headless_runtime((960., 720.), Env::new(true, 2.));
    rt.frame(0.);
    let (x, y) = rt.find(&format!("header-{id}")).unwrap();
    let position = |s: &Workspace| {
        let n = s.project().node(id).unwrap();
        [n.x, n.y]
    };
    rt.pointer_down(x, y);
    rt.pointer_move(x + 40., y - 16.);
    rt.frame(0.);
    assert_eq!(position(&rt.state), [288., 48.]);
    assert!(rt.presented("node-guides").is_some());
    assert_eq!(rt.state.session.revision(), 0);
    let image = rt.capture_subtree_pixels("canvas").unwrap();
    let pixels = image.rgba();
    let stride = image.size().0 as usize;
    // Sample the center guide and the two gap markers at Retina scale.
    for (x, y) in [(252, 132), (252, 174), (492, 174)] {
        let i = (2 * y * stride + 2 * x) * 4;
        assert!(pixels[i] > 220 && pixels[i + 1] < 120, "{x}, {y}");
    }
    for mods in [Mods::CTRL, Mods::NONE] {
        rt.physical_key_input_with_modifier(rune::PhysicalInput::Modifiers(mods), None, None, None);
        rt.frame(0.04);
        rt.frame(0.04);
        assert_eq!(
            position(&rt.state),
            if mods.ctrl { [276., 60.] } else { [288., 48.] }
        );
        assert_eq!(rt.presented("node-guides").is_some(), !mods.ctrl);
    }
    rt.pointer_up(x + 40., y - 16.);
    rt.frame(0.);
    assert!(rt.presented("node-guides").is_none());
    assert_eq!(position(&rt.state), [288., 48.]);
    assert_eq!(rt.state.session.revision(), 1);
    click(&mut rt, "undo");
    assert_eq!(position(&rt.state), [240., 72.]);
    rt.pointer_down(x, y);
    rt.pointer_move(x + 40., y - 16.);
    rt.frame(0.);
    key(&mut rt, Key::Escape, Mods::NONE);
    rt.pointer_up(x + 40., y - 16.);
    rt.frame(0.);
    assert!(rt.presented("node-guides").is_none());
    assert!(rt.state.session.can_redo());
    click(&mut rt, "redo");
    assert_eq!(position(&rt.state), [288., 48.]);
}
