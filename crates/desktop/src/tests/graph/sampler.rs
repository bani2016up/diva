use crate::{Workspace, tests::click};
use diva_domain::Project;

#[test]
fn explicit_sampler_fit_borrows_a_short_canvas_and_restores_the_original_timeline() {
    use crate::tests::key;
    use diva_domain::{Node, NodeKind};
    use rune::{Env, Key, Mods};
    for (size, folded, temporary) in [
        ((960., 520.), false, true),
        ((960., 520.), true, false),
        ((1512., 982.), false, false),
    ] {
        let mut project = Project::new("Small screen");
        let node = Node::sampler("Sampler", 0., 0.);
        let sampler = node.id;
        let instrument = Node::new(NodeKind::Instrument, "SFZ", 700., 100.);
        let sfz = instrument.id;
        project.nodes.extend([node, instrument]);
        let mut ws = Workspace::for_project(project);
        ws.dock.folded = folded;
        let mut rt = crate::application_for(ws).headless_runtime(size, Env::new(true, 1.));
        rt.frame(0.);
        let before = rt.state.session.snapshot();
        let initial = rt.state.canvas.camera();
        let bounds = rt.presented("timeline").unwrap().0;
        click(&mut rt, &format!("fit-node-{sfz}"));
        assert_eq!(rt.presented("timeline").unwrap().0, bounds);
        click(&mut rt, "back-to-graph");
        for esc in [true, false] {
            click(&mut rt, &format!("fit-node-{sampler}"));
            let [_, _, width, height] = rt.presented(&format!("node-{sampler}")).unwrap().0;
            assert!(
                width > 410. && height > 350.,
                "Sampler shrunk to {width} x {height} at {size:?}"
            );
            assert_eq!(rt.find("lanes").is_none(), folded || temporary);
            assert_eq!(rt.state.dock.folded, folded);
            if esc {
                key(&mut rt, Key::Escape, Mods::NONE);
            } else {
                click(&mut rt, "back-to-graph");
            }
            assert_eq!(rt.state.canvas.camera(), initial);
            assert_eq!(rt.presented("timeline").unwrap().0, bounds);
            assert_eq!(rt.state.dock.folded, folded);
        }
        assert_eq!(rt.state.session.snapshot(), before);
        assert!(!rt.state.session.is_dirty());
    }
}

#[test]
fn reopening_the_timeline_while_fitting_a_sampler_keeps_it_accessible() {
    use diva_domain::Node;
    let mut project = Project::new("Manual layout");
    let node = Node::sampler("Sampler", 0., 0.);
    let id = node.id;
    project.nodes.push(node);
    let mut rt = crate::application_for(Workspace::for_project(project))
        .headless_runtime((960., 520.), rune::Env::new(true, 1.));
    rt.frame(0.);
    click(&mut rt, &format!("fit-node-{id}"));
    assert!(rt.find("lanes").is_none());
    click(&mut rt, "toggle-timeline");
    assert!(rt.find("lanes").is_some());
    assert!(!rt.state.dock.folded);
    assert!(!rt.state.session.is_dirty());
}

#[test]
fn sampler_fit_keeps_the_saved_dock_on_divider_click_and_horizontal_drag() {
    use crate::tests::{drag, key};
    use diva_domain::Node;
    use rune::{Env, Key, Mods};
    let mut project = Project::new("Compact");
    let node = Node::sampler("Sampler", 0., 0.);
    let id = node.id;
    project.nodes.push(node);
    let mut rt = crate::application_for(Workspace::for_project(project))
        .headless_runtime((960., 520.), Env::new(true, 1.));
    rt.frame(0.);
    drag(&mut rt, "resize-timeline", 0., 24., false);
    let before = rt.presented("timeline").unwrap().0;
    for sideways in [false, true] {
        click(&mut rt, &format!("fit-node-{id}"));
        let camera = rt.state.canvas.camera();
        assert_eq!(rt.presented("timeline").unwrap().0[3], 37.);
        if sideways {
            drag(&mut rt, "resize-timeline", 20., 0., false);
        } else {
            click(&mut rt, "resize-timeline");
        }
        assert_eq!(rt.state.canvas.camera(), camera);
        key(&mut rt, Key::Escape, Mods::NONE);
        assert_eq!(rt.presented("timeline").unwrap().0, before);
        assert!(!rt.state.dock.folded);
    }
    click(&mut rt, &format!("fit-node-{id}"));
    drag(&mut rt, "resize-timeline", 0., -120., false);
    assert_eq!(rt.presented("timeline").unwrap().0[3], 157.);
    assert!(rt.find("lanes").is_some());
    assert!(!rt.state.session.is_dirty());
}
