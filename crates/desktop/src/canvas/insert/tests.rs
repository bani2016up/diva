use crate::{
    Workspace, application,
    tests::{click, key, modifiers, piano::keyboard, project_window, run_workspace},
};
use diva_domain::{Connection, Effect, Node, NodeKind, Port, Project, Time};
use rune::{Env, Key, KeyEvent, Mods, PointerButton, Runtime};

fn secondary_at(rt: &mut Runtime<Workspace>, x: f32, y: f32) {
    rt.pointer_move(x, y);
    rt.button_down(x, y, PointerButton::Secondary);
    rt.button_up(x, y, PointerButton::Secondary);
    rt.frame(0.);
}

fn shift_a(rt: &mut Runtime<Workspace>) {
    key(rt, Key::Text("A".into()), Mods::SHIFT);
}

fn assert_center(rt: &Runtime<Workspace>, x: f32, y: f32) {
    let node = rt.state.project().nodes.last().unwrap();
    let [l, t, w, h] = rt.presented(&format!("node-{}", node.id)).unwrap().0;
    let half_step = 6. * rt.state.canvas.camera().zoom;
    assert_eq!((node.x % 12., node.y % 12.), (0., 0.));
    assert!(
        (l + w / 2. - x).abs() <= half_step + 0.01,
        "left={l}, width={w}, target={x}"
    );
    assert!(
        (t + h / 2. - y).abs() <= half_step + 0.01,
        "top={t}, height={h}, target={y}"
    );
}

#[test]
fn secondary_click_places_an_oscillator_pattern_and_placement_in_one_edit() {
    let mut rt = run_workspace();
    let camera = rt.state.canvas.camera();
    secondary_at(&mut rt, 408., 290.);
    let [x, y, _, h] = rt.presented("menu").expect("Add node at click").0;
    assert_eq!((x, y), (408., (683. - 8. - h).min(290.)));
    assert!(rt.find("add-master").is_none());
    click(&mut rt, "add-osc");
    let p = rt.state.project();
    let osc = &p.nodes[1];
    assert_eq!(osc.kind, NodeKind::Oscillator);
    let placement = p.active_placement(osc.id, Time::ZERO).unwrap();
    let ids = (osc.id, p.patterns[0].id, placement.id);
    assert_eq!(placement.pattern, ids.1);
    assert_eq!(placement.duration, Time::ONE);
    assert_eq!(rt.state.canvas.camera(), camera);
    assert_center(&rt, 408., 290.);
    click(&mut rt, "undo");
    let p = rt.state.project();
    assert!(p.nodes.len() == 1 && p.patterns.is_empty() && p.placements.is_empty());
    assert!(!rt.state.session.can_undo());
    click(&mut rt, "redo");
    let p = rt.state.project();
    assert_eq!((p.nodes[1].id, p.patterns[0].id, p.placements[0].id), ids);
    assert_eq!(rt.state.canvas.camera(), camera);
    assert_center(&rt, 408., 290.);
}

#[test]
fn shift_a_captures_the_pointer_after_zoom_and_pan_not_the_menu_item_location() {
    let mut rt = run_workspace();
    click(&mut rt, "zoom-in");
    click(&mut rt, "pan-tool");
    let before_pan = rt.state.canvas.camera();
    rt.pointer_down(125., 240.);
    rt.pointer_move(193., 198.);
    rt.pointer_up(193., 198.);
    rt.frame(0.);
    click(&mut rt, "select-tool");
    let camera = rt.state.canvas.camera();
    assert!((camera.x - before_pan.x - 68.).abs() < 0.1);
    assert!((camera.y - before_pan.y + 42.).abs() < 0.1);
    rt.pointer_move(442., 256.);
    shift_a(&mut rt);
    let [x, y, _, h] = rt.presented("menu").expect("Shift+A opens Add node").0;
    assert_eq!((x, y), (442., (683. - 8. - h).min(256.)));
    key(&mut rt, Key::Text("Reverb".into()), Mods::NONE);
    let (u, v) = rt.find("add-reverb").unwrap();
    rt.pointer_move(u, v);
    click(&mut rt, "add-reverb");
    let p = rt.state.project();
    assert_eq!(p.nodes[1].kind, NodeKind::Effect(Effect::Reverb));
    assert!(p.patterns.is_empty() && p.placements.is_empty());
    let [wx, wy] = camera.world([442., 256. - crate::layout::TOOLBAR]);
    assert_eq!(p.nodes[1].x, f64::from(((wx - 84.) / 12.).round() * 12.));
    assert_eq!(p.nodes[1].y, f64::from(((wy - 84.) / 12.).round() * 12.));
    assert_eq!(rt.state.canvas.camera(), camera);
    assert_center(&rt, 442., 256.);
}

#[test]
fn shift_a_falls_back_to_the_canvas_center_without_a_current_canvas_pointer() {
    for outside in [None, Some((124., 846.))] {
        let mut rt = run_workspace();
        if let Some((x, y)) = outside {
            rt.pointer_move(215., 176.);
            rt.frame(0.);
            rt.pointer_move(x, y);
        }
        shift_a(&mut rt);
        click(&mut rt, "add-eq");
        assert_center(&rt, 756., 361.5);
    }
}

#[test]
fn the_canvas_advertises_the_shortcut_and_dismissal_keeps_the_camera_and_project() {
    let mut rt = run_workspace();
    assert!(rt.a11y_json().contains("Shift+A"));
    for key in ["add", "first", "next-instrument"] {
        assert!(rt.find(key).is_none());
    }
    assert!(rt.presented("blank-hint").is_some());
    click(&mut rt, "zoom-in");
    let camera = rt.state.canvas.camera();
    for escape in [true, false] {
        secondary_at(&mut rt, 230., 242.);
        assert!(rt.find("add-inst").is_some());
        if escape {
            key(&mut rt, Key::Escape, Mods::NONE);
        } else {
            rt.pointer_down(112., 102.);
            rt.pointer_up(112., 102.);
            rt.frame(0.);
        }
        assert!(rt.find("menu").is_none());
        assert_eq!(rt.state.canvas.camera(), camera);
        assert!(!rt.state.session.can_undo());
    }
    shift_a(&mut rt);
    click(&mut rt, "add-inst");
    assert_eq!(rt.state.canvas.camera(), camera);
    assert_eq!(rt.state.project().nodes[1].kind, NodeKind::Instrument);
}

#[test]
fn compact_canvas_keeps_the_chooser_and_new_node_above_transport() {
    let mut rt = application().headless_runtime(
        (960., 520.),
        Env {
            system_dark: true,
            scale: 2.,
        },
    );
    rt.frame(0.);
    let [_, top, width, height] = rt.presented("canvas").unwrap().0;
    secondary_at(&mut rt, width - 3., top + height - 8.);
    let [x, y, w, h] = rt.presented("menu").expect("menu near bottom corner").0;
    assert_eq!(x + w, width - 8.);
    assert!(x >= 0. && y >= top && y + h <= top + height);
    key(&mut rt, Key::Text("EQ".into()), Mods::NONE);
    click(&mut rt, "add-eq");
    let id = rt.state.project().nodes[1].id;
    let [x, y, w, h] = rt.presented(&format!("node-{id}")).unwrap().0;
    assert!(x > width / 2. && y >= top && x + w <= width && y + h <= top + height);
}

#[test]
fn keyboard_only_add_reveals_the_selected_result_and_keeps_search_focus() {
    let mut rt = application().headless_runtime((960., 520.), Env::new(true, 2.));
    rt.frame(0.);
    key(&mut rt, Key::Text("a".into()), Mods::SHIFT);
    let index = rt
        .state
        .files
        .registry
        .builtin_keys()
        .position(|k| k == "add-blender")
        .unwrap();
    for _ in 0..index {
        key(&mut rt, Key::Down, Mods::NONE);
        assert!(rt.find("menu").is_some());
        assert!(!rt.state.session.can_undo());
    }
    for _ in 0..10 {
        rt.frame(0.03);
    }
    let item = rt
        .elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some("add-blender"))
        .unwrap();
    assert!(item.visible[3] >= 24., "{:?}", item.visible);
    assert!(
        rt.elements()
            .iter()
            .any(|e| e.focused && e.key.as_deref() == Some("library-search"))
    );
    key(&mut rt, Key::Enter, Mods::NONE);
    assert_eq!(rt.state.project().nodes.len(), 2);
    assert_eq!(rt.state.project().nodes[1].kind, NodeKind::Blender);
}

#[test]
fn a_nearby_node_uses_the_nearest_free_edge_instead_of_covering_master() {
    let mut rt = run_workspace();
    let master = rt.state.project().master().id;
    let [x, y, _, h] = rt.presented(&format!("node-{master}")).unwrap().0;
    secondary_at(&mut rt, x - 30., y + h / 2.);
    click(&mut rt, "add-inst");
    let id = rt.state.project().nodes[1].id;
    let [u, v, w, k] = rt.presented(&format!("node-{id}")).unwrap().0;
    assert!((x - (u + w) - 12. * rt.state.canvas.camera().zoom).abs() < 0.05);
    assert!((v + k / 2. - y - h / 2.).abs() < 1.);
}

#[test]
fn an_oversized_oscillator_keeps_its_header_reachable_without_a_camera_jump() {
    let mut rt = run_workspace();
    for _ in 0..6 {
        click(&mut rt, "zoom-in");
    }
    let camera = rt.state.canvas.camera();
    secondary_at(&mut rt, 250., 520.);
    click(&mut rt, "add-osc");
    let id = rt.state.project().nodes[1].id;
    let [x, y, w, h] = rt.presented(&format!("node-{id}")).unwrap().0;
    assert!(w > 1512. && h > 643.);
    let step = 12. * camera.zoom;
    assert!((8.0..8. + step).contains(&x) && (48.0..48. + step).contains(&y));
    assert_eq!(rt.state.canvas.camera(), camera);
}

#[test]
fn only_the_background_accepts_secondary_clicks_even_over_a_cable_segment() {
    let mut p = Project::new("Routes");
    let a = Node::new(NodeKind::Oscillator, "Phrases", 0., 40.);
    let b = Node::new(NodeKind::Instrument, "Keys", 894., 104.);
    let cable = Connection::new(&a, Port::Out, &b, 0);
    let source = format!("out-{}-Out", a.id);
    let wire = format!("wire-{}", cable.id);
    let node = format!("node-{}", a.id);
    p.nodes.extend([a, b]);
    p.connections.push(cable);
    let mut rt = project_window(p);
    for target in [&source, &wire, &node] {
        let (x, y) = rt.find(target).unwrap();
        secondary_at(&mut rt, x, y);
        assert!(rt.find("add-osc").is_none(), "{target}");
    }
    let (x, y) = rt.find(&source).unwrap();
    secondary_at(&mut rt, x + 26., y);
    assert!(rt.find("add-osc").is_none());
    click(&mut rt, &source);
    shift_a(&mut rt);
    secondary_at(&mut rt, 155., 108.);
    assert!(rt.find("add-osc").is_none());
    assert!(rt.find("cancel-connection").is_some());
    key(&mut rt, Key::Escape, Mods::NONE);
    secondary_at(&mut rt, 155., 108.);
    assert!(rt.find("add-osc").is_some());
}

#[test]
fn held_drags_editors_and_other_shortcuts_keep_their_own_input() {
    let mut rt = run_workspace();
    for mods in [
        Mods::NONE,
        Mods::SHIFT | Mods::ALT,
        Mods::SHIFT | Mods::CTRL,
    ] {
        key(&mut rt, Key::Text("A".into()), mods);
        assert!(rt.find("menu").is_none());
    }
    click(&mut rt, "bpm");
    shift_a(&mut rt);
    assert_eq!(rt.state.input.text, "A");
    secondary_at(&mut rt, 100., 104.);
    assert!(rt.find("menu").is_none());
    key(&mut rt, Key::Escape, Mods::NONE);
    click(&mut rt, "search");
    shift_a(&mut rt);
    assert!(rt.find("menu-filter").is_some());
    assert_eq!(rt.state.input.text, "A");
    key(&mut rt, Key::Escape, Mods::NONE);
    click(&mut rt, "pan-tool");
    rt.pointer_down(110., 143.);
    rt.pointer_move(156., 175.);
    rt.frame(0.);
    assert!(rt.pointer_captured(), "primary pan still held");
    shift_a(&mut rt);
    assert!(rt.find("menu").is_none(), "Shift+A during pan");
    secondary_at(&mut rt, 156., 175.);
    assert!(rt.find("menu").is_none(), "secondary during pan");
    rt.pointer_up(156., 175.);
    rt.frame(0.);
    assert!(!rt.state.session.can_undo());
    shift_a(&mut rt);
    assert!(rt.find("add-osc").is_some());
}

#[test]
fn a_focused_piano_roll_keeps_keyboard_ownership_until_focus_leaves() {
    let (mut rt, id, _) = keyboard(vec![], 1);
    let roll = format!("roll-{id}");
    click(&mut rt, &roll);
    shift_a(&mut rt);
    assert!(rt.find("menu").is_none());
    let (x, y) = rt.find(&roll).unwrap();
    secondary_at(&mut rt, x, y);
    assert!(rt.find("menu").is_none());
    click(&mut rt, "select-tool");
    shift_a(&mut rt);
    assert!(rt.find("add-osc").is_some());
}

#[test]
fn a_held_node_or_control_does_not_open_add_before_drag_motion_or_during_a_shift_drag() {
    let mut rt = run_workspace();
    let master = rt.state.project().master().id;
    for target in [
        format!("header-{master}"),
        "resize-timeline".into(),
        "select-tool".into(),
    ] {
        let (x, y) = rt.find(&target).unwrap();
        rt.pointer_move(x, y);
        rt.pointer_down(x, y);
        rt.frame(0.);
        shift_a(&mut rt);
        assert!(rt.find("menu").is_none(), "{target} held before movement");
        rt.pointer_move(x - 24., y - 10.);
        rt.frame(0.);
        shift_a(&mut rt);
        assert!(rt.find("menu").is_none(), "{target} moving");
        rt.cancel_pointer();
        rt.frame(0.);
        assert!(!rt.state.session.can_undo());
        shift_a(&mut rt);
        assert!(rt.find("add-osc").is_some(), "{target} cancelled");
        key(&mut rt, Key::Escape, Mods::NONE);
    }
}

#[test]
fn a_pending_secondary_press_owns_the_pointer_until_release() {
    let mut rt = run_workspace();
    rt.pointer_move(208., 210.);
    rt.secondary_down(208., 210.);
    rt.frame(0.);
    shift_a(&mut rt);
    assert!(rt.find("menu").is_none());
    rt.secondary_up(208., 210.);
    rt.frame(0.);
    assert!(rt.find("add-osc").is_some());
    key(&mut rt, Key::Escape, Mods::NONE);
    shift_a(&mut rt);
    assert!(rt.find("add-osc").is_some());
}

#[test]
fn resizing_while_the_menu_is_open_clamps_placement_to_the_current_canvas() {
    let mut rt = run_workspace();
    click(&mut rt, "zoom-in");
    secondary_at(&mut rt, 1450., 615.);
    rt.set_viewport((960., 520.), 2.);
    rt.frame(0.);
    key(&mut rt, Key::Text("EQ".into()), Mods::NONE);
    click(&mut rt, "add-eq");
    let id = rt.state.project().nodes[1].id;
    let [x, y, w, _] = rt.presented(&format!("node-{id}")).unwrap().0;
    let [_, top, width, height] = rt.presented("canvas").unwrap().0;
    assert!(x > width / 2. && x + w <= width && y >= top && y < top + height);
}

fn shifted_physical_a(rt: &mut Runtime<Workspace>, letter: &str) {
    rt.physical_key_input_with_modifier(
        rune::PhysicalInput::Key {
            key: rune::PhysicalKeyCode::KeyA,
            mods: Mods::SHIFT,
            pressed: true,
            repeat: false,
            text: Some(letter.into()),
            consumed_mods: Mods::SHIFT,
        },
        Some(KeyEvent {
            key: Key::Text(letter.into()),
            mods: Mods::SHIFT,
        }),
        letter.to_lowercase().chars().next(),
        None,
    );
    rt.frame(0.);
}

#[test]
fn physical_shift_a_works_across_layouts_and_only_types_in_a_name_field() {
    for letter in ["A", "Ф"] {
        let mut rt = run_workspace();
        click(&mut rt, "project");
        click(&mut rt, "project-rename");
        shifted_physical_a(&mut rt, letter);
        assert_eq!(rt.state.input.text, letter);
        assert!(rt.find("add-osc").is_none());
        key(&mut rt, Key::Escape, Mods::NONE);
        let mut rt = run_workspace();
        click(&mut rt, "zoom-in");
        let camera = rt.state.canvas.camera();
        rt.pointer_move(460., 350.);
        shifted_physical_a(&mut rt, letter);
        assert!(rt.find("add-osc").is_some(), "{letter}");
        key(&mut rt, Key::Enter, Mods::NONE);
        assert_eq!(rt.state.project().nodes[1].kind, NodeKind::Oscillator);
        assert_eq!(rt.state.canvas.camera(), camera);
        assert_center(&rt, 460., 350.);
    }
}

#[test]
fn shift_a_waits_for_a_secondary_button_held_on_other_controls() {
    let mut rt = run_workspace();
    let (x, y) = rt.find("select-tool").unwrap();
    rt.pointer_move(x, y);
    rt.secondary_down(x, y);
    rt.frame(0.);
    shift_a(&mut rt);
    assert!(rt.find("menu").is_none());
    rt.secondary_up(x, y);
    rt.frame(0.);
    shift_a(&mut rt);
    assert!(rt.find("add-osc").is_some());
}

#[test]
fn cancel_or_window_blur_releases_the_shortcut_after_a_held_control() {
    for cancel in [true, false] {
        for button in [PointerButton::Primary, PointerButton::Secondary] {
            let mut rt = run_workspace();
            let (x, y) = rt.find("select-tool").unwrap();
            rt.pointer_move(x, y);
            rt.button_down(x, y, button);
            rt.frame(0.);
            if cancel {
                rt.cancel_pointer();
            } else {
                rt.window_focus(false);
                rt.window_focus(true);
            }
            rt.frame(0.);
            shift_a(&mut rt);
            assert!(rt.find("add-osc").is_some(), "{button:?} cancel={cancel}");
        }
    }
}
#[test]
fn accepting_a_canvas_pick_does_not_restore_an_unrelated_zoom_control() {
    let mut rt = run_workspace();
    click(&mut rt, "zoom-in");
    let camera = rt.state.canvas.camera();
    rt.pointer_move(420., 350.);
    shift_a(&mut rt);
    key(&mut rt, Key::Enter, Mods::NONE);
    let node = format!("node-{}", rt.state.project().nodes[1].id);
    assert!(
        rt.elements()
            .iter()
            .any(|e| e.focused && e.key.as_deref() == Some(&node))
    );
    key(&mut rt, Key::Enter, Mods::NONE);
    assert!(rt.find("menu").is_none());
    assert_eq!(rt.state.canvas.camera(), camera);
    assert_eq!(rt.state.project().nodes.len(), 2);
}

#[test]
fn keyboard_selection_marks_the_first_middle_and_last_builtin_rows() {
    for scale in [1., 2.] {
        let mut rt = application().headless_runtime((960., 520.), Env::new(true, scale));
        rt.frame(0.);
        shift_a(&mut rt);
        let keys: Vec<_> = rt
            .state
            .files
            .registry
            .builtin_keys()
            .map(String::from)
            .collect();
        let mut current = 0;
        for index in [0, keys.len() / 2, keys.len() - 1] {
            let key_name = &keys[index];
            for _ in current..index {
                key(&mut rt, Key::Down, Mods::NONE);
            }
            current = index;
            for _ in 0..12 {
                rt.frame(0.03);
            }
            let image = rt.capture_subtree_pixels(key_name).unwrap();
            let (w, h) = image.size();
            let bytes = image.rgba();
            let (pixels, _) = bytes.as_chunks::<4>();
            let contrast = |x, y| {
                let rgb = pixels[(y * w + x) as usize];
                rgb[..3].iter().max().unwrap() - rgb[..3].iter().min().unwrap() > 45
            };
            assert!(
                contrast(scale as u32, h / 2),
                "missing selection stripe for {key_name} in {w}×{h}"
            );
        }
    }
}

#[test]
fn shift_selection_and_project_replacement_preserve_pointer_ownership() {
    let mut rt = project_window(Project::new("First"));
    for title in ["First", "Second"] {
        if title == "Second" {
            rt.update(|s, tx| {
                s.replace_project(Project::new("Second"), Time::ZERO);
                tx.instant();
            });
            rt.frame(0.);
        }
        let master = rt.state.project().master().id;
        let (x, y) = rt.find(&format!("header-{master}")).unwrap();
        rt.pointer_move(x, y);
        modifiers(&mut rt, Mods::SHIFT);
        rt.pointer_down(x, y);
        rt.frame(0.);
        shift_a(&mut rt);
        assert!(rt.find("menu").is_none(), "{title}");
        rt.pointer_up(x, y);
        rt.frame(0.);
        modifiers(&mut rt, Mods::NONE);
        assert_eq!(rt.state.canvas.members, [master]);
        shift_a(&mut rt);
        assert!(rt.find("add-osc").is_some());
        key(&mut rt, Key::Escape, Mods::NONE);
    }
}

#[test]
fn compact_insertion_uses_the_nearest_space_below_one_node_and_left_of_another() {
    let mut rt = application().headless_runtime((960., 1077.), Env::new(true, 2.));
    rt.frame(0.);
    click(&mut rt, "zoom-out");
    click(&mut rt, "zoom-out");
    let camera = rt.state.canvas.camera();
    secondary_at(&mut rt, 95., 77.);
    click(&mut rt, "add-osc");
    let before = rt.state.project().clone();
    let bounds = |rt: &Runtime<Workspace>, index: usize| {
        let id = rt.state.project().nodes[index].id;
        rt.presented(&format!("node-{id}")).unwrap().0
    };
    let [master_x, ..] = bounds(&rt, 0);
    let [_, first_y, _, first_h] = bounds(&rt, 1);
    rt.pointer_move(370., 399.);
    shift_a(&mut rt);
    key(&mut rt, Key::Enter, Mods::NONE);
    let [x, y, w, h] = bounds(&rt, 2);
    let gap = crate::canvas::geometry::STEP * camera.zoom;
    assert!((master_x - (x + w) - gap).abs() < 0.1, "x={x}");
    assert!((y - (first_y + first_h) - gap).abs() < 0.1, "y={y}");
    let [_, top, _, height] = rt.presented("canvas").unwrap().0;
    assert!(x >= 8. && y + h <= top + height - 8.);
    let after = rt.state.project().clone();
    assert_eq!(after.placements.len(), 2);
    click(&mut rt, "undo");
    assert_eq!(rt.state.project(), &before);
    click(&mut rt, "redo");
    assert_eq!(rt.state.project(), &after);
    assert_eq!(rt.state.canvas.camera(), camera);
}

#[test]
fn an_extreme_zoom_in_a_short_window_keeps_a_grabbable_title_for_fit() {
    for steps in [15, 16, 17, 18] {
        let mut rt = application().headless_runtime((960., 520.), Env::new(true, 2.));
        rt.frame(0.);
        let overview = rt.state.canvas.camera();
        for _ in 0..steps {
            click(&mut rt, "zoom-in");
        }
        let camera = rt.state.canvas.camera();
        rt.pointer_move(100., 100.);
        shift_a(&mut rt);
        key(&mut rt, Key::Enter, Mods::NONE);
        assert_eq!(rt.state.canvas.camera(), camera);
        let osc = &rt.state.project().nodes[1];
        assert_eq!(osc.y.rem_euclid(12.), 0.);
        let title = format!("header-{}", osc.id);
        let [x, y, w, h] = rt
            .elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some(&title))
            .unwrap()
            .visible;
        assert!(h >= 24. && w >= 48., "{steps} zoom steps: {w}×{h} visible");
        let (u, v) = (x + 40., y + h / 2.);
        rt.pointer_move(u, v);
        rt.frame(0.);
        assert_eq!(rt.cursor(), rune::Cursor::Grab);
        for _ in 0..2 {
            rt.pointer_down(u, v);
            rt.pointer_up(u, v);
            rt.frame(0.);
        }
        assert!(rt.state.canvas.camera().zoom < camera.zoom);
        key(&mut rt, Key::Escape, Mods::NONE);
        assert_eq!(rt.state.canvas.camera(), overview);
    }
}
