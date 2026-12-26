use super::*;
use diva_domain::{Effect, NodeKind, Param, Target};
use rune::{Key, Mods};

fn open(kind: NodeKind) -> (Runtime<Workspace>, Id) {
    let (mut rt, node) = processors::processor(kind);
    click(&mut rt, &format!("eq-open-{node}"));
    assert!(rt.find("eq-plot").is_some());
    (rt, node)
}

fn add(rt: &mut Runtime<Workspace>, x: f32, y: f32) {
    rt.frame(1.);
    for _ in 0..2 {
        at(rt, "eq-plot", (x, y), (0., 0.), false);
    }
}

#[test]
fn both_hosts_offer_direct_manipulation_entry_and_reversible_deletion() {
    for kind in [NodeKind::Effect(Effect::Eq), NodeKind::Splitter] {
        let (mut rt, id) = open(kind);
        add(&mut rt, 0.58, 0.4);
        let band = rt.state.project().node(id).unwrap().bands[0].id;
        let frequency = Target::Band(id, band, Param::Frequency);
        let gain = Target::Band(id, band, Param::Gain);
        let before = rt.state.project().clone();
        assert!(rt.state.value(gain) > 0.);
        drag(&mut rt, &format!("eq-band-{band}"), 70., 45., true);
        assert_eq!(rt.state.project(), &before);
        drag(&mut rt, &format!("eq-band-{band}"), 70., 45., false);
        assert!(rt.state.value(frequency) > before.base(frequency).unwrap());
        assert!(rt.state.value(gain) < before.base(gain).unwrap());
        click(&mut rt, "undo");
        assert_eq!(rt.state.project(), &before);
        click(&mut rt, "eq-entry-Frequency");
        enter(&mut rt, "3141.59");
        assert_eq!(rt.state.value(frequency), 3141.59);
        secondary(&mut rt, "eq-entry-Gain");
        let curve = rt.state.project().curve(gain).unwrap().id;
        click(&mut rt, "eq-band-bypass");
        assert_eq!(rt.state.value(Target::Band(id, band, Param::Bypass)), 1.);
        click(&mut rt, "eq-delete");
        assert!(rt.state.project().curve(gain).is_none());
        click(&mut rt, "undo");
        assert_eq!(rt.state.project().curve(gain).unwrap().id, curve);
        key(&mut rt, Key::Escape, Mods::NONE);
        assert!(rt.find("eq-plot").is_none());
    }
}

#[test]
fn pulling_the_response_and_moving_a_selection_each_cost_one_undo() {
    let (mut rt, node) = open(NodeKind::Effect(Effect::Eq));
    let before = rt.state.project().clone();
    at(&mut rt, "eq-plot", (0.5, 0.5), (0., 0.18), false);
    let first = rt.state.project().node(node).unwrap().bands[0].id;
    let gain = Target::Band(node, first, Param::Gain);
    assert!(rt.state.value(gain) < 0.);
    click(&mut rt, "undo");
    assert_eq!(rt.state.project(), &before);
    click(&mut rt, "redo");
    add(&mut rt, 0.75, 0.45);
    let second = rt.state.project().node(node).unwrap().bands[1].id;
    let before = rt.state.project().clone();
    modifiers(&mut rt, Mods::SHIFT);
    click(&mut rt, &format!("eq-band-{first}"));
    modifiers(&mut rt, Mods::NONE);
    drag(&mut rt, &format!("eq-band-{second}"), -50., -10., false);
    for id in [first, second] {
        let frequency = Target::Band(node, id, Param::Frequency);
        assert!(rt.state.value(frequency) < before.base(frequency).unwrap());
    }
    click(&mut rt, "undo");
    assert_eq!(rt.state.project(), &before);
}

#[test]
fn shape_menu_draw_and_temporary_solo_use_the_same_band_editor() {
    use diva_domain::EqShape;
    let (mut rt, node) = open(NodeKind::Effect(Effect::Eq));
    secondary(&mut rt, "eq-plot");
    click(&mut rt, "eq-create-LowCut");
    let low_cut = rt.state.project().node(node).unwrap().bands[0].id;
    let slope = Target::Band(node, low_cut, Param::EqSlope);
    click(&mut rt, "eq-slope");
    click(&mut rt, "eq-slope-3");
    assert_eq!(rt.state.value(slope), 3.);
    let before = rt.state.project().clone();
    let (x, y) = rt.find("eq-solo").unwrap();
    rt.pointer_down(x, y);
    rt.frame(0.);
    assert_eq!(rt.state.effect_listen.unwrap().band, Some(low_cut));
    rt.pointer_move(x + 65., y);
    rt.frame(0.);
    assert_ne!(rt.state.project(), &before);
    rt.cancel_pointer();
    rt.frame(0.);
    assert_eq!(rt.state.effect_listen, None);
    assert_eq!(rt.state.project(), &before);

    rt.state.status.playing = true;
    rt.pointer_down(x, y);
    rt.pointer_move(x + 65., y);
    rt.frame(0.);
    assert_ne!(rt.state.project(), &before);
    key(&mut rt, Key::Text(" ".into()), Mods::NONE);
    assert!(!rt.state.status.playing);
    assert_eq!(rt.state.effect_listen, None);
    assert_eq!(rt.state.project(), &before);

    click(&mut rt, "eq-shape");
    click(&mut rt, "eq-shape-Notch");
    assert_eq!(
        rt.state.value(Target::Band(node, low_cut, Param::EqShape)),
        EqShape::Notch as u8 as f64
    );

    let before_draw = rt.state.project().clone();
    click(&mut rt, "eq-mode-draw");
    let [x, y, w, h] = rt.presented("eq-plot").unwrap().0;
    rt.pointer_down(x + w * 0.18, y + h * 0.50);
    for [at, level] in [
        [0.3, 0.3],
        [0.42, 0.2],
        [0.55, 0.5],
        [0.7, 0.75],
        [0.84, 0.5],
    ] {
        rt.pointer_move(x + w * at, y + h * level);
        rt.frame(0.);
    }
    rt.pointer_up(x + w * 0.84, y + h * 0.5);
    rt.frame(0.);
    assert_eq!(rt.state.project().node(node).unwrap().bands.len(), 3);
    click(&mut rt, "undo");
    assert_eq!(rt.state.project(), &before_draw);
}

#[test]
fn peak_mode_creates_a_narrow_band_at_the_measured_input_frequency() {
    let (mut rt, node) = open(NodeKind::Effect(Effect::Eq));
    rt.state.status.equalizer = Some(diva_engine::EqReading {
        node,
        input_db: vec![-28.; 64],
        output_db: vec![-37.; 64],
        peaks: vec![diva_engine::SpectrumPeak {
            hz: 1357.25,
            db: -16.,
        }],
        movement_db: Default::default(),
    });
    rt.frame(0.);
    click(&mut rt, "eq-mode-peak");
    let fraction = (1357.25_f32 / 20.).log10() / 3.;
    at(&mut rt, "eq-plot", (fraction, 0.3), (0., 0.), false);
    let band = &rt.state.project().node(node).unwrap().bands[0];
    assert_eq!(band.controls[&Param::Frequency], 1357.25);
    assert_eq!(band.controls[&Param::EqQ], 12.);
}

#[cfg(feature = "registry-fixtures")]
#[test]
fn individual_eq_bands_keep_their_modulation_and_automation_targets() {
    use diva_domain::{Connection, EqBand, EqShape, ModulationRange, Node, Port};
    let mut project = Project::new("Modulated equalizer");
    let source = Node::new(
        NodeKind::ModulationFixture {
            audio: false,
            bipolar: false,
        },
        "Motion",
        0.,
        0.,
    );
    let mut node = Node::new(NodeKind::Effect(Effect::Eq), "Filter", 540., 0.);
    node.controls.insert(Param::EqCutBypass, 1.);
    node.controls.insert(Param::EqShelfBypass, 1.);
    let a = EqBand::new(EqShape::Bell, 880., 0.);
    let mut b = EqBand::new(EqShape::Bell, 600., -8.);
    b.controls.insert(Param::EqQ, 14.);
    let (first, selected, eq) = (a.id, b.id, node.id);
    node.bands.extend([a, b]);
    project.nodes[0].x = 984.;
    project.nodes[0].y = 24.;
    project
        .connections
        .push(Connection::new(&node, Port::Out, project.master(), 0));
    let expected = Target::Band(eq, selected, Param::Frequency);
    let output = format!("out-{}-Out", source.id);
    project.nodes.extend([source, node]);
    let mut rt = project_window(project);

    click(&mut rt, "toggle-timeline");
    click(&mut rt, &output);
    assert!(rt.find(&format!("mod-in-{eq}-{first}-Frequency")).is_some());
    rt.try_click(&format!("mod-in-{eq}-{selected}-Frequency"))
        .unwrap();
    let cable = rt.state.project().connections.last().unwrap();
    let id = cable.id;
    assert_eq!(cable.target, Some(expected));
    if rt.find("inspector").is_some() {
        click(&mut rt, "close-inspector");
    }
    click(&mut rt, &format!("eq-open-{eq}"));
    click(&mut rt, &format!("eq-band-{selected}"));
    secondary(&mut rt, "eq-entry-Frequency");
    let linked = rt.state.project().curve(expected).unwrap().id;
    assert!(
        rt.state
            .project()
            .curve(Target::Band(eq, first, Param::Frequency))
            .is_none()
    );

    rt.update(|s, tx| {
        s.status.playing = true;
        s.status.modulation.insert(
            id,
            diva_engine::ModulationReading {
                source: 1.,
                range: ModulationRange::Unipolar,
                depth: 0.08,
                base: 600.,
                value: 2200.,
            },
        );
        tx.instant();
    });
    rt.frame(0.);
    let response = rt.state.eq_response(eq);
    assert!((response.gain_db(2200.) + 8.).abs() < 0.01);
    assert!(response.gain_db(600.).abs() < 0.02);
    assert_eq!(rt.state.project().curve(expected).unwrap().id, linked);
}

#[test]
fn legacy_frequency_fields_fit_their_labels_and_full_values_at_minimum_width() {
    use diva_domain::Node;

    let mut project = Project::new("Compact EQ");
    let mut node = Node::new(NodeKind::Effect(Effect::Eq), "EQ", 0., 0.);
    let id = node.id;
    node.controls.insert(Param::LowCut, 500.);
    node.controls.insert(Param::ShelfFrequency, 10000.);
    project.nodes.push(node);
    let mut rt = application_for(Workspace::for_project(project)).headless_runtime(
        (960., 520.),
        Env {
            system_dark: true,
            scale: 1.,
        },
    );
    rt.frame(0.);
    rt.update(|s, tx| s.open_eq(id, tx));
    rt.frame(0.);

    for (param, label, reading, required_width) in [
        (Param::LowCut, "Low cut", "500 Hz", 45.),
        (Param::ShelfFrequency, "Shelf Hz", "10000 Hz", 60.),
    ] {
        let key = format!("eq-entry-{param:?}");
        let [left, top, width, height] = rt.presented(&key).expect("frequency field").0;
        let elements = rt.elements();
        let bounds = |text| {
            elements
                .iter()
                .find(|element| {
                    let [x, y, _, _] = element.rect;
                    element.text.as_deref() == Some(text)
                        && (left..left + width).contains(&x)
                        && (top..top + height).contains(&y)
                })
                .unwrap_or_else(|| panic!("missing {text:?} in {key}"))
                .rect
        };
        let [label_x, _, label_width, _] = bounds(label);
        let [reading_x, _, reading_width, _] = bounds(reading);
        assert!(
            label_x + label_width + 4. <= reading_x,
            "{key}: label collides with value"
        );
        assert!(
            reading_width >= required_width,
            "{key}: the full value needs room"
        );
        assert!(
            reading_x + reading_width + 4. <= left + width,
            "{key}: value runs into the field edge"
        );
        assert!(left + width <= 960., "{key}: field runs past the window");
    }
}

#[test]
fn analyzer_ticks_leave_the_frequency_axis_clear_at_minimum_width() {
    use diva_domain::Node;

    let mut project = Project::new("Compact spectrum");
    let eq = Node::new(NodeKind::Effect(Effect::Eq), "EQ", 0., 0.);
    let node = eq.id;
    project.nodes.push(eq);
    let mut rt = application_for(Workspace::for_project(project)).headless_runtime(
        (960., 520.),
        Env {
            system_dark: true,
            scale: 1.,
        },
    );
    rt.frame(0.);
    rt.update(|s, tx| {
        s.open_eq(node, tx);
        s.status.equalizer = Some(diva_engine::EqReading {
            node,
            input_db: vec![-28.; 64],
            output_db: vec![-37.; 64],
            peaks: vec![],
            movement_db: Default::default(),
        });
    });
    rt.frame(0.);

    let [x, y, w, h] = rt.presented("eq-plot").unwrap().0;
    let elements = rt.elements();
    let tick = |label| {
        elements
            .iter()
            .find(|element| {
                let [left, top, _, _] = element.rect;
                element.text.as_deref() == Some(label)
                    && (x..x + w).contains(&left)
                    && (y..y + h).contains(&top)
            })
            .map(|element| element.rect)
    };
    let [_, frequency_y, _, _] = tick("20k").expect("rightmost frequency tick");
    assert!(tick("-30").is_some());
    assert!(tick("-60").is_some());
    for db in ["-30", "-60", "-90"] {
        if let Some([_, top, _, height]) = tick(db) {
            assert!(
                top + height <= frequency_y,
                "{db} overlaps the frequency ticks"
            );
        }
    }
}
