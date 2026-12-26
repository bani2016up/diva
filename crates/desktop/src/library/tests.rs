use super::*;
use crate::tests::{click, drag, key};
use diva_library::Library;
use rune::{Env, Mods, Runtime};

#[test]
fn each_supported_effect_has_one_entry_and_a_category_can_hold_distinct_nodes() {
    let registry = Registry::default();
    for fx in diva_domain::Effect::ALL {
        let count = registry
            .entries
            .iter()
            .filter(|entry| {
                entry.section == Section::AudioFx
                    && matches!(entry.action, Action::Node(kind) if kind == NodeKind::Effect(fx))
            })
            .count();
        assert_eq!(count, 1, "{fx:?}");
    }
    let time = Filter {
        section: Some(Section::AudioFx),
        category: Some("Time & Space".into()),
        ..Default::default()
    };
    let keys: Vec<_> = time
        .results(&registry, "", &[])
        .into_iter()
        .map(|idx| registry.entries[idx].key.as_str())
        .collect();
    assert!(keys.contains(&"add-delay") && keys.contains(&"add-reverb"));
    assert!(!keys.contains(&"add-eq"));
}

#[test]
fn short_commands_and_aliases_rank_the_intended_entries_first() {
    let registry = Registry::from(Library::bundled().unwrap());
    for (query, expected) in [
        ("EQ", "add-eq"),
        ("wav", "add-audio-player"),
        ("audio player", "add-audio-player"),
        ("arp", "add-arp"),
        ("lfo", "add-lfo"),
        ("nyl", "bank-nylon-guitar"),
        ("drive", "add-saturator"),
        ("guitar jazz", "bank-jazz-guitar"),
        ("guitar di", "bank-direct-electric-guitar"),
        ("shinyguitar", "bank-archtop-acoustic"),
        ("guitar amp", "add-guitar-amp"),
        ("guitar cabinet", "add-guitar-cabinet"),
        ("classical", "bank-nylon-guitar"),
        ("comp", "add-compressor"),
    ] {
        let rows = Filter::default().results(&registry, query, &[]);
        let keys: Vec<_> = rows
            .iter()
            .map(|&i| registry.entries[i].key.as_str())
            .collect();
        assert_eq!(keys.first(), Some(&expected), "{query}");
        if query == "EQ" {
            assert!(!keys.contains(&"add-osc"), "sequencer contains eq");
        }
    }
}

fn workspace(size: (f32, f32)) -> Runtime<Workspace> {
    let mut rt = crate::application_for(Workspace::demo("Blank canvas"))
        .headless_runtime(size, Env::new(true, 1.));
    rt.frame(0.);
    rt
}

fn show(rt: &mut Runtime<Workspace>) {
    key(rt, Key::Text("A".into()), Mods::SHIFT);
    assert!(rt.find(SEARCH).is_some());
}

fn section(rt: &mut Runtime<Workspace>, digit: char) {
    key(
        rt,
        Key::Command(digit),
        Mods {
            cmd: true,
            ..Mods::NONE
        },
    );
}

fn active(rt: &Runtime<Workspace>) -> &str {
    let b = rt.state.browser.as_ref().unwrap();
    &rt.state.files.registry.entries[b.active().unwrap()].key
}

#[test]
fn type_immediately_change_sections_broaden_the_search_and_confirm_only_once() {
    let mut rt = workspace((1512., 982.));
    show(&mut rt);
    for (digit, expected) in [
        ('1', "add-osc"),
        ('2', "add-arp"),
        ('3', "bank-upright-piano"),
        ('4', "add-eq"),
        ('5', "add-combiner"),
        ('0', "add-osc"),
    ] {
        section(&mut rt, digit);
        assert_eq!(active(&rt), expected);
    }
    for letter in ["e", "c", "h", "o"] {
        key(&mut rt, Key::Text(letter.into()), Mods::NONE);
    }
    assert_eq!(active(&rt), "add-delay");
    section(&mut rt, '3');
    assert_eq!(rt.state.input.text, "echo");
    key(&mut rt, Key::Enter, Mods::NONE);
    assert!(!rt.state.session.can_undo());
    click(&mut rt, "library-expand");
    assert_eq!(active(&rt), "add-delay");
    click(&mut rt, "library-clear");
    key(&mut rt, Key::Text("nonsense".into()), Mods::NONE);
    assert!(rt.find("library-expand").is_none());
    click(&mut rt, "library-reset");
    section(&mut rt, '4');
    click(&mut rt, "sounds-Time & Space");
    assert_eq!(active(&rt), "add-delay");
    let reverb = rt
        .state
        .browser
        .as_ref()
        .unwrap()
        .results
        .iter()
        .position(|&i| rt.state.files.registry.entries[i].key == "add-reverb")
        .unwrap();
    assert!(reverb > 0);
    for _ in 0..reverb {
        key(&mut rt, Key::Down, Mods::NONE);
    }
    assert_eq!(active(&rt), "add-reverb");
    for _ in 0..reverb {
        key(&mut rt, Key::Up, Mods::NONE);
    }
    assert_eq!(active(&rt), "add-delay");
    assert!(!rt.state.session.is_dirty());
    key(&mut rt, Key::Enter, Mods::NONE);
    assert!(rt.state.browser.is_none());
    assert_eq!(rt.state.project().nodes.len(), 2);
    assert_eq!(
        rt.state.project().nodes[1].kind,
        NodeKind::Effect(diva_domain::Effect::Delay)
    );
    show(&mut rt);
    assert_eq!(active(&rt), "add-osc");
    assert!(rt.state.input.text.is_empty());
    click(&mut rt, "sort-name");
    let b = rt.state.browser.as_ref().unwrap();
    assert!(
        b.results
            .iter()
            .map(|&i| rt.state.files.registry.entries[i].name.to_lowercase())
            .is_sorted()
    );
    click(&mut rt, "sort-recent");
    assert_eq!(active(&rt), "add-delay");
    click(&mut rt, "sort-default");
    assert_eq!(active(&rt), "add-osc");
    click(&mut rt, "recent-add-delay");
    assert_eq!(rt.state.project().nodes.len(), 3);
    assert_eq!(rt.state.library_history.recent, ["add-delay"]);
}

#[test]
fn unavailable_shortcuts_are_skipped_and_do_not_displace_current_results() {
    let mut rt = workspace((1512., 982.));
    rt.state.library_history = History {
        pins: vec![
            Pin::Entry("bank-removed".into()),
            Pin::Category(Section::Instruments, "Gone".into()),
        ],
        recent: vec!["bank-removed".into(), "bank-fm-piano".into()],
    };
    show(&mut rt);
    assert!(rt.find("pinned-bank-removed").is_none());
    assert!(rt.find("pinned-Instruments-Gone").is_none());
    assert!(rt.find("recent-bank-fm-piano").is_some());
    assert_eq!(active(&rt), "add-osc");
    click(&mut rt, "sort-recent");
    assert_eq!(active(&rt), "bank-fm-piano");
    key(&mut rt, Key::Escape, Mods::NONE);
    show(&mut rt);
    assert_eq!(active(&rt), "add-osc");
}

#[test]
fn stars_pin_actual_choices_and_families_independently_of_order_and_filter() {
    let mut rt = workspace((1512., 982.));
    show(&mut rt);
    click(&mut rt, "pin-add-eq");
    section(&mut rt, '3');
    click(&mut rt, "sounds-Guitar");
    click(&mut rt, "pin-category");
    click(&mut rt, "pin-bank-nylon-guitar");
    assert!(rt.find("pinned-bank-nylon-guitar").is_some());
    assert!(!rt.state.session.is_dirty());
    key(&mut rt, Key::Escape, Mods::NONE);
    show(&mut rt);
    key(&mut rt, Key::Text("arp".into()), Mods::NONE);
    click(&mut rt, "pinned-Instruments-Guitar");
    assert_eq!(active(&rt), "bank-nylon-guitar");
    assert!(rt.state.input.text.is_empty());
    click(&mut rt, "pin-category");
    assert!(rt.find("pinned-Instruments-Guitar").is_none());
    click(&mut rt, "pinned-add-eq");
    show(&mut rt);
    assert!(rt.find("recent-add-eq").is_none());
    click(&mut rt, "pin-add-eq");
    assert!(rt.find("recent-add-eq").is_some());
    assert_eq!(rt.state.session.revision(), 1);
}

#[test]
fn a_tall_timeline_still_exposes_all_sections_and_the_last_instrument_family() {
    let mut rt = workspace((960., 520.));
    drag(&mut rt, "resize-timeline", 0., -180., false);
    show(&mut rt);
    for digit in [5, 4, 3] {
        click(&mut rt, &format!("section-{digit}"));
        assert_eq!(
            rt.state.browser.as_ref().unwrap().filter.section,
            Some(Section::ALL[digit - 1])
        );
    }
    click(&mut rt, "sounds-Drums");
    assert_eq!(
        rt.state
            .browser
            .as_ref()
            .unwrap()
            .filter
            .category
            .as_deref(),
        Some("Drums")
    );
    let [_, y, _, h] = rt.presented("menu").unwrap().0;
    assert!(y + h <= rt.presented("transport").unwrap().0[1]);
    assert!(rt.find(active(&rt)).is_some());
}

#[test]
fn wheel_and_arrow_navigation_scroll_the_results_without_moving_the_canvas() {
    let mut rt = workspace((1512., 982.));
    let before = rt.state.canvas.camera();
    show(&mut rt);
    section(&mut rt, '3');
    let (x, y) = rt.find(RESULTS).unwrap();
    rt.pointer_move(x, y);
    let last_sound = rt
        .state
        .browser
        .as_ref()
        .unwrap()
        .results
        .iter()
        .rev()
        .map(|&i| &rt.state.files.registry.entries[i])
        .find(|entry| entry.sound().is_some())
        .unwrap()
        .key
        .clone();
    let count = rt.state.browser.as_ref().unwrap().results.len();
    let mut e = rune::WheelEvent::new(0., -40. * count as f32);
    e.x = x;
    e.y = y;
    rt.wheel_event(e);
    for _ in 0..15 {
        rt.frame(0.03);
    }
    let visible = |rt: &Runtime<Workspace>, name: &str| {
        rt.elements()
            .iter()
            .any(|e| e.key.as_deref() == Some(name) && e.visible[3] > 15.)
    };
    assert!(visible(&rt, &last_sound));
    assert!(!visible(&rt, "bank-upright-piano"));
    click(&mut rt, &format!("pin-{last_sound}"));
    assert!(rt.find(&format!("pinned-{last_sound}")).is_some());
    key(&mut rt, Key::Text("piano".into()), Mods::NONE);
    assert!(visible(&rt, "bank-upright-piano"));
    click(&mut rt, "library-clear");
    let index = rt
        .state
        .browser
        .as_ref()
        .unwrap()
        .results
        .iter()
        .position(|&i| rt.state.files.registry.entries[i].key == last_sound)
        .unwrap();
    for _ in 0..index {
        key(&mut rt, Key::Down, Mods::NONE);
    }
    let last = active(&rt).to_owned();
    assert_eq!(last, last_sound);
    for _ in 0..15 {
        rt.frame(0.03);
    }
    assert!(visible(&rt, &last), "{last}");
    key(&mut rt, Key::Escape, Mods::NONE);
    show(&mut rt);
    assert!(visible(&rt, "add-osc"));
    assert_eq!(rt.state.canvas.camera(), before);
    assert!(!rt.state.session.is_dirty());
}

#[test]
fn overflow_categories_are_reachable_by_mouse_and_pinned_shortcuts() {
    let mut rt = workspace((1512., 982.));
    let template = Library::bundled().unwrap().sounds.remove(0);
    let mut catalog = Library { sounds: vec![] };
    for n in 1..=16 {
        let mut sound = template.clone();
        sound.id = format!("custom-{n}");
        sound.name = format!("Instrument {n}");
        sound.category = format!("Family {n}");
        catalog.sounds.push(sound);
    }
    rt.state.files.registry = catalog.into();
    show(&mut rt);
    section(&mut rt, '3');
    click(&mut rt, "next-categories");
    click(&mut rt, "sounds-Family 16");
    assert_eq!(active(&rt), "bank-custom-16");
    click(&mut rt, "pin-category");
    click(&mut rt, "previous-categories");
    click(&mut rt, "library-all-categories");
    assert_eq!(active(&rt), "bank-custom-1");
    key(&mut rt, Key::Escape, Mods::NONE);
    show(&mut rt);
    click(&mut rt, "pinned-Instruments-Family 16");
    assert_eq!(active(&rt), "bank-custom-16");
    for _ in 0..15 {
        rt.frame(0.03);
    }
    assert!(
        rt.elements()
            .iter()
            .any(|e| e.key.as_deref() == Some("sounds-Family 16") && e.visible[3] > 15.)
    );
}

#[test]
fn new_banks_and_families_are_discovered_without_mounting_the_full_catalog() {
    let mut rt = workspace((1512., 982.));
    let template = Library::bundled().unwrap().sounds.remove(0);
    let mut catalog = Library { sounds: Vec::new() };
    for n in 0..5000 {
        let mut sound = template.clone();
        sound.id = format!("custom-{n}");
        sound.name = format!("Test {n}");
        sound.aliases = vec![format!("alias{n}")];
        sound.category = "Brass".into();
        catalog.sounds.push(sound);
    }
    rt.state.files.registry = catalog.into();
    show(&mut rt);
    section(&mut rt, '3');
    click(&mut rt, "sounds-Brass");
    assert_eq!(rt.state.browser.as_ref().unwrap().results.len(), 5000);
    assert_eq!(active(&rt), "bank-custom-0");
    let mounted = rt
        .elements()
        .iter()
        .filter(|e| {
            e.key
                .as_deref()
                .is_some_and(|k| k.starts_with("bank-custom-"))
        })
        .count();
    assert!((1..100).contains(&mounted), "{mounted} mounted results");
    key(&mut rt, Key::Text("alias4999".into()), Mods::NONE);
    assert_eq!(active(&rt), "bank-custom-4999");
    assert!(rt.find("bank-custom-4999").is_some());
    key(&mut rt, Key::Escape, Mods::NONE);
    assert!(!rt.state.session.is_dirty());
}

mod grooves;

#[test]
fn sampler_is_a_distinct_instrument_with_midi_input_and_no_recording_lane() {
    let mut rt = workspace((980., 670.));
    show(&mut rt);
    section(&mut rt, '3');
    key(&mut rt, Key::Text("multisample".into()), Mods::NONE);
    assert_eq!(active(&rt), "add-sampler");
    assert_eq!(
        rt.state.files.registry.get("add-sampler").unwrap().detail(),
        "MIDI → Audio"
    );
    key(&mut rt, Key::Enter, Mods::NONE);
    let node = rt.state.project().nodes.last().unwrap();
    let id = node.id;
    assert_eq!(node.kind, NodeKind::Instrument);
    assert!(node.sampler.is_some() && node.layers().is_empty());
    assert!(rt.find(&format!("in-{id}-0")).is_some());
    assert!(rt.find(&format!("out-{id}-Out")).is_some());
    assert!(rt.find(&format!("lane-{id}")).is_none());
    assert_eq!(rt.state.library_history.recent, ["add-sampler"]);
    show(&mut rt);
    key(&mut rt, Key::Text("sampler".into()), Mods::NONE);
    assert_eq!(active(&rt), "add-sampler");
    key(&mut rt, Key::Enter, Mods::NONE);
    assert_eq!(rt.state.project().nodes.last().unwrap().name, "Sampler 2");
    for scope in [Scope::Sounds, Scope::Grooves] {
        let filter = Filter {
            scope,
            ..Default::default()
        };
        assert!(
            filter
                .results(&rt.state.files.registry, "multisample", &[])
                .is_empty()
        );
    }
}

#[test]
fn explicit_vst_scan_is_available_without_leaving_the_library() {
    for size in [(1512., 982.), (960., 640.)] {
        let mut rt = workspace(size);
        show(&mut rt);
        assert!(rt.find("library-scan-vst3").is_some());
        assert!(rt.find("library-close").is_some());
        section(&mut rt, '3');
        assert!(rt.find("library-scan-vst3").is_some());
    }
}

fn instrument_scan() -> diva_vst3::Scan {
    use diva_vst3::{Bus, Class, Direction, Installed, Media, Scan};
    let mut buses = vec![Bus {
        media: Media::Event,
        direction: Direction::Input,
        index: 0,
        name: "Notes".into(),
        channels: 16,
        auxiliary: false,
        default_active: true,
        control_voltage: false,
        arrangement: None,
    }];
    for (index, name) in ["Kick", "Snare", "Overheads"].into_iter().enumerate() {
        buses.push(Bus {
            media: Media::Audio,
            direction: Direction::Output,
            index: index as u32,
            name: name.into(),
            channels: 2,
            auxiliary: index > 0,
            default_active: index == 0,
            control_voltage: false,
            arrangement: Some(3),
        });
    }
    let class = Class {
        id: "44495641565354335445535400000002".into(),
        name: "Drums".into(),
        vendor: "Studio Tests".into(),
        version: "1".into(),
        subcategories: vec!["Instrument".into()],
        sample32: true,
        buses,
    };
    let mut effect = class.clone();
    effect.id = "44495641565354335445535400000003".into();
    effect.name = "Reverb Test".into();
    effect.subcategories = vec!["Fx".into()];
    Scan {
        classes: [class, effect]
            .map(|class| Installed {
                module: "/missing/Kit.vst3".into(),
                class,
            })
            .to_vec(),
        failures: vec![],
    }
}

#[test]
fn scan_refreshes_unique_library_entries_and_explicit_replacement_choices_by_cid() {
    let mut registry = Registry::from(Library::bundled().unwrap());
    let scan = instrument_scan();
    let key = "vst3-44495641565354335445535400000002";
    for _ in 0..2 {
        assert_eq!(registry.set_vst_plugins(&scan), 1);
        assert!(
            registry
                .categories(Section::Instruments)
                .iter()
                .any(|name| name == "VST3")
        );
        let keys = Filter::default().results(&registry, "studio tests vst3", &[]);
        assert_eq!(keys.len(), 1);
        assert_eq!(registry.entries[keys[0]].key, key);
        assert!(registry.get(key).unwrap().description.contains("3 outputs"));
        assert!(
            registry
                .get("vst3-44495641565354335445535400000003")
                .is_none()
        );
        let filter = Mode::Replace(Id::new()).initial_filter();
        assert_eq!(filter.results(&registry, "vst3", &[]), keys);
        assert!(registry.sound("studio-kit").is_some());
    }
    let mut duplicate = instrument_scan();
    duplicate.classes.push(duplicate.classes[0].clone());
    assert_eq!(registry.set_vst_plugins(&duplicate), 0);
    assert!(registry.get(key).is_none());
    registry.set_vst_plugins(&scan);
    registry.set_vst_plugins(&Default::default());
    assert!(registry.get(key).is_none());
    assert!(
        !registry
            .categories(Section::Instruments)
            .iter()
            .any(|name| name == "VST3")
    );
    assert!(registry.sound("studio-kit").is_some());
}

#[test]
fn a_failed_vst_selection_keeps_the_graph_history_and_recents_unchanged() {
    let mut rt = workspace((1100., 760.));
    rt.update(|s, _| {
        s.files.registry.set_vst_plugins(&instrument_scan());
    });
    let before = rt.state.session.snapshot();
    show(&mut rt);
    key(&mut rt, Key::Text("vst3".into()), Mods::NONE);
    click(&mut rt, "vst3-44495641565354335445535400000002");
    assert_eq!(rt.state.session.snapshot(), before);
    assert!(!rt.state.session.can_undo());
    assert!(rt.state.library_history.recent.is_empty());
    assert!(
        rt.state
            .notice
            .as_deref()
            .is_some_and(|s| s.contains("not installed"))
    );
}

#[cfg(feature = "registry-fixtures")]
#[test]
fn registry_fixture_flanger_family_search_pin_and_recall_select_the_exact_implementation() {
    use diva_domain::Effect;
    let mut rt = workspace((1512., 982.));
    show(&mut rt);
    section(&mut rt, '4');
    // The test family can move below the first two rows as Audio FX grows.
    let family_visible = |rt: &Runtime<Workspace>| {
        rt.elements()
            .iter()
            .any(|e| e.key.as_deref() == Some("sounds-Flanger") && e.visible[3] > 15.)
    };
    if !family_visible(&rt) {
        click(&mut rt, "next-categories");
    }
    assert!(family_visible(&rt));
    click(&mut rt, "sounds-Flanger");
    assert_eq!(active(&rt), "add-hollow");
    key(&mut rt, Key::Down, Mods::NONE);
    assert_eq!(active(&rt), "add-jet");
    click(&mut rt, "pin-add-jet");
    key(&mut rt, Key::Enter, Mods::NONE);
    assert_eq!(
        rt.state.project().nodes.last().unwrap().kind,
        NodeKind::Effect(Effect::Jet)
    );
    show(&mut rt);
    key(&mut rt, Key::Text("hollow".into()), Mods::NONE);
    assert_eq!(active(&rt), "add-hollow");
    key(&mut rt, Key::Enter, Mods::NONE);
    assert_eq!(
        rt.state.project().nodes.last().unwrap().kind,
        NodeKind::Effect(Effect::Hollow)
    );
    click(&mut rt, "undo");
    rt.state.files.registry =
        Registry::with_effects(Library { sounds: vec![] }, Effect::ALL.into_iter().rev());
    show(&mut rt);
    click(&mut rt, "recent-add-hollow");
    assert_eq!(
        rt.state.project().nodes.last().unwrap().kind,
        NodeKind::Effect(Effect::Hollow)
    );
    show(&mut rt);
    click(&mut rt, "pinned-add-jet");
    assert_eq!(
        rt.state.project().nodes.last().unwrap().kind,
        NodeKind::Effect(Effect::Jet)
    );
}

#[cfg(feature = "registry-fixtures")]
#[test]
fn registry_fixture_each_choice_reopens_in_its_original_slot_after_library_sorting() {
    use diva_domain::{Command, Effect, Node, Param, Project, Session, Target, Time};
    use diva_storage::ProjectFiles;
    let dir = tempfile::tempdir().unwrap();
    let mut files = ProjectFiles::scratch();
    let mut s = Session::new(Project::new("Variants")).unwrap();
    let splitter = Node::new(NodeKind::Splitter, "Pair", 0., 0.);
    let choice = Target::Node(splitter.id, Param::Effect);
    s.execute(Command::AddNode(splitter)).unwrap();
    let registry = Registry::default();
    let mut keys = vec![];
    for (name, depth) in [("jet", 31.), ("hollow", 72.)] {
        let Action::Node(kind @ NodeKind::Effect(fx)) =
            registry.get(&format!("add-{name}")).unwrap().action
        else {
            panic!()
        };
        let node = Node::new(kind, "Same display name", 0., 0.);
        let target = Target::Node(node.id, fx.params()[0]);
        s.execute(Command::AddNode(node)).unwrap();
        s.execute(Command::AddCurve(target)).unwrap();
        s.execute(Command::SetPoint(target, Time::ONE, depth))
            .unwrap();
        keys.push((target, kind, depth));
    }
    s.execute(Command::AddCurve(choice)).unwrap();
    s.execute(Command::SetPoint(
        choice,
        Time::ZERO,
        Effect::Jet.selector().unwrap() as f64,
    ))
    .unwrap();
    s.execute(Command::SetPoint(
        choice,
        Time::ONE,
        Effect::Hollow.selector().unwrap() as f64,
    ))
    .unwrap();
    files.save_as(s.project(), dir.path(), "Variants").unwrap();
    let registry =
        Registry::with_effects(Library { sounds: vec![] }, Effect::ALL.into_iter().rev());
    for (sort, first) in [
        (Sort::Default, "add-jet"),
        (Sort::Name, "add-hollow"),
        (Sort::Recent, "add-jet"),
    ] {
        let filter = Filter {
            category: Some("Flanger".into()),
            sort,
            ..Default::default()
        };
        let rows = filter.results(&registry, "flanger", &["add-jet".into()]);
        assert_eq!(registry.entries[rows[0]].key, first);
        let reopened = ProjectFiles::open(files.root().unwrap()).unwrap().1;
        for &(target, kind, depth) in &keys {
            assert_eq!(reopened.node(target.owner()).unwrap().kind, kind);
            assert_eq!(reopened.value(target, Time::ONE), Some(depth));
        }
        for (t, fx) in [(Time::ZERO, Effect::Jet), (Time::ONE, Effect::Hollow)] {
            assert_eq!(
                Effect::from_selector(reopened.value(choice, t).unwrap() as usize),
                Some(fx)
            );
        }
    }
}

#[test]
fn one_class_can_appear_under_vst3_instruments_and_audio_fx() {
    use diva_vst3::{Bus, Direction, Media};
    let mut scan = instrument_scan();
    scan.classes.truncate(1);
    let class = &mut scan.classes[0].class;
    class.subcategories.push("Fx".into());
    class.buses.retain(|bus| !bus.auxiliary);
    class.buses.push(Bus {
        media: Media::Audio,
        direction: Direction::Input,
        index: 0,
        name: "Main input".into(),
        channels: 2,
        auxiliary: false,
        default_active: true,
        control_voltage: false,
        arrangement: Some(3),
    });
    let mut registry = Registry::from(Library::bundled().unwrap());
    assert_eq!(registry.set_vst_plugins(&scan), 2);
    let instrument = registry
        .get("vst3-44495641565354335445535400000002")
        .unwrap();
    let effect = registry
        .get("vst3-effect-44495641565354335445535400000002")
        .unwrap();
    assert_eq!(instrument.section, Section::Instruments);
    assert_eq!(instrument.detail(), "MIDI → Audio");
    assert_eq!(effect.section, Section::AudioFx);
    assert_eq!(effect.detail(), "Audio → Audio");
    assert_eq!(effect.category.as_deref(), Some("VST3"));
    let effects = Filter {
        section: Some(Section::AudioFx),
        category: Some("VST3".into()),
        ..Default::default()
    }
    .results(&registry, "studio tests", &[]);
    assert_eq!(effects.len(), 1);
    assert_eq!(registry.entries[effects[0]].key, effect.key);
    let filter = Mode::Replace(Id::new()).initial_filter();
    let sounds = filter.results(&registry, "studio tests", &[]);
    assert_eq!(sounds.len(), 1);
    assert_eq!(registry.entries[sounds[0]].key, instrument.key);
}

#[test]
fn midi_splitter_appears_in_both_routing_filters_with_only_one_history_key() {
    let registry = Registry::default();
    for category in [None, Some("MIDI routing"), Some("Audio routing")] {
        let filter = Filter {
            section: Some(Section::Routing),
            category: category.map(str::to_string),
            ..Default::default()
        };
        let keys: Vec<_> = filter
            .results(&registry, "midi split", &[])
            .into_iter()
            .map(|i| registry.entries[i].key.as_str())
            .collect();
        assert_eq!(keys, ["add-splitter"], "{category:?}");
    }
}

#[test]
fn factory_synths_use_the_existing_library_and_sound_picker() {
    use crate::controls::control_id;
    use diva_domain::{Param, SynthPreset, Target};

    let mut rt = crate::tests::project_window(diva_domain::Project::new("Synths"));
    show(&mut rt);
    section(&mut rt, '3');
    key(&mut rt, Key::Text("drift pad".into()), Mods::NONE);
    assert_eq!(active(&rt), "synth-drift-pad");
    key(&mut rt, Key::Enter, Mods::NONE);
    let node = rt
        .state
        .project()
        .nodes
        .iter()
        .find(|node| node.synth.is_some())
        .unwrap();
    let id = node.id;
    assert_eq!(node.synth, Some(SynthPreset::DriftPad));
    assert!(node.patch.is_none());
    click(&mut rt, &format!("fit-node-{id}"));
    assert!(
        rt.find(&control_id("node", Target::Node(id, Param::SynthCutoff)))
            .is_some()
    );
    click(&mut rt, &format!("sound-{id}"));
    assert_eq!(
        rt.state.browser.as_ref().unwrap().current.as_deref(),
        Some("synth-drift-pad")
    );
    key(&mut rt, Key::Text("pulse lead".into()), Mods::NONE);
    assert_eq!(active(&rt), "synth-pulse-lead");
    key(&mut rt, Key::Enter, Mods::NONE);
    assert_eq!(
        rt.state.project().node(id).unwrap().synth,
        Some(SynthPreset::PulseLead)
    );
    assert!(rt.state.project().assets.is_empty());
}

#[test]
fn gate_library_lists_both_dynamics_processors_under_distinct_identities() {
    let registry = Registry::default();
    let dynamics = Filter {
        section: Some(Section::AudioFx),
        category: Some("Dynamics".into()),
        ..Default::default()
    };
    let results = dynamics.results(&registry, "gate", &[]);
    let keys: Vec<_> = results
        .iter()
        .map(|&i| registry.entries[i].key.as_str())
        .collect();
    assert_eq!(keys.first(), Some(&"add-gate"));
    assert!(keys.contains(&"add-drum-gate"));
}
