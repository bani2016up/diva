use super::*;
use diva_domain::{Connection, Node, NodeKind, Note, Pattern, Placement, Port, Time};
use diva_library::Library;
use std::time::{Duration, Instant};

fn setup(with_notes: bool) -> (Runtime<Workspace>, Id, Id) {
    let mut p = Project::new("Patch selector");
    let osc = Node::new(NodeKind::Oscillator, "Phrases", 0., 40.);
    let arp = Node::new(NodeKind::Arpeggiator, "Step", 620., 120.);
    let inst = Node::new(NodeKind::Instrument, "Lead", 980., 100.);
    let id = osc.id;
    let instrument = inst.id;
    p.connections.extend([
        Connection::new(&osc, Port::Out, &arp, 0),
        Connection::new(&arp, Port::Out, &inst, 0),
    ]);
    let mut pattern = Pattern::new("Phrase", Time::ONE);
    if with_notes {
        pattern
            .notes
            .push(Note::new(72, Time::ZERO, Time::new(1, 8), 99));
    }
    p.placements.push(Placement::new(id, &pattern, Time::ZERO));
    p.patterns.push(pattern);
    p.nodes.extend([osc, arp, inst]);
    let mut rt = project_window(p);
    rt.update(|s, tx| {
        s.files.registry = Library::bundled().unwrap().into();
        tx.instant()
    });
    rt.frame(0.);
    click(&mut rt, &format!("fit-node-{instrument}"));
    (rt, id, instrument)
}

fn assign(rt: &mut Runtime<Workspace>, instrument: Id, category: &str, sound: &str) {
    click(rt, &format!("sound-{instrument}"));
    click(rt, &format!("sounds-{category}"));
    click(rt, &format!("bank-{sound}"));
    let deadline = Instant::now() + Duration::from_secs(8);
    while rt.state.project().node(instrument).unwrap().patch.is_none() && Instant::now() < deadline
    {
        std::thread::sleep(Duration::from_millis(40));
        rt.frame(0.04);
    }
    assert!(rt.state.notice.is_none(), "{:?}", rt.state.notice);
    assert!(rt.state.files.ready());
    assert!(rt.state.files.dependencies.paths.contains_key(&instrument));
}

#[test]
fn the_instrument_picker_covers_all_families_filters_and_imports_sfz() {
    let (mut rt, _, instrument) = setup(false);
    click(&mut rt, &format!("sound-{instrument}"));
    for category in [
        "Keys", "Guitar", "Bass", "Mallets", "Synth", "Pads", "Winds", "Drums",
    ] {
        assert!(rt.find(&format!("sounds-{category}")).is_some());
    }
    assert!(rt.find("import-sfz").is_some());
    click(&mut rt, "library-all-categories");
    key(&mut rt, rune::Key::Text("Sax".into()), rune::Mods::NONE);
    assert!(rt.find("bank-tenor-sax").is_some());
    assert!(rt.find("bank-fm-piano").is_none());
    key(&mut rt, rune::Key::Escape, rune::Mods::NONE);
    assert!(!rt.state.session.is_dirty());
}

#[test]
fn a_bass_bank_selects_a_playable_octave_for_an_empty_upstream_source() {
    let (mut rt, id, instrument) = setup(false);
    assign(&mut rt, instrument, "Bass", "finger-bass");
    let patch = rt
        .state
        .project()
        .node(instrument)
        .unwrap()
        .patch
        .as_ref()
        .unwrap();
    assert_eq!(patch.bank, "Finger Bass");
    assert_eq!(rt.state.roll(id).octave, 2);
    assert!(rt.state.project().patterns[0].notes.is_empty());
    assert!(rt.find(&format!("range-{instrument}")).is_some());
    click(&mut rt, "undo");
    assert!(rt.state.project().node(instrument).unwrap().patch.is_none());
}

#[test]
fn existing_notes_keep_their_octave_when_replacing_the_instrument() {
    let (mut rt, id, instrument) = setup(true);
    assign(&mut rt, instrument, "Bass", "finger-bass");
    assert_eq!(rt.state.roll(id).octave, 5);
    assert_eq!(rt.state.project().patterns[0].notes[0].pitch, 72);
}

#[test]
fn drum_keys_show_real_hit_names_and_out_of_range_keys_stay_editable() {
    let (mut rt, id, instrument) = setup(false);
    assign(&mut rt, instrument, "Drums", "studio-kit");
    let sound = rt.state.files.registry.sound("studio-kit").unwrap();
    let (&pitch, hit) = sound.hits.iter().next().unwrap();
    {
        let hint = rt.state.pitch_hints(id);
        assert!(hint(pitch).contains(hit));
        assert!(hint(0).contains("unmapped"));
    }
    rt.update(move |s, tx| {
        s.focus_node(id);
        tx.instant()
    });
    rt.frame(0.);
    click(&mut rt, &format!("octave-{id}"));
    click(&mut rt, "octave--1");
    assert_eq!(rt.state.roll(id).octave, -1);
    at(&mut rt, &format!("roll-{id}"), (0.1, 0.96), (0., 0.), false);
    assert_eq!(rt.state.project().patterns[0].notes[0].pitch, 0);
}

#[test]
fn the_keyboard_resolves_its_instrument_graph_once_per_octave_draw() {
    let (mut rt, source, _) = setup(true);
    super::retained::MAPPINGS.set(0);
    rt.update(|s, tx| {
        s.focus_node(source);
        tx.instant()
    });
    rt.frame(0.);
    assert_eq!(super::retained::MAPPINGS.get(), 1);
}

#[test]
fn phrase_editing_cut_repositions_the_keyboard_cursor_when_the_empty_pattern_changes_octave() {
    use rune::{Key, Mods};
    let (mut rt, id, instrument) = setup(true);
    assign(&mut rt, instrument, "Bass", "finger-bass");
    rt.update(|s, tx| {
        s.focus_node(id);
        tx.instant()
    });
    rt.frame(0.);
    modifiers(&mut rt, Mods::SHIFT);
    at(
        &mut rt,
        &format!("roll-{id}"),
        (0.03, 0.96),
        (0., 0.),
        false,
    );
    modifiers(&mut rt, Mods::NONE);
    key(&mut rt, Key::Command('x'), Mods::CMD);
    assert!(rt.state.project().patterns[0].notes.is_empty());
    assert_eq!(rt.state.roll(id).octave, 2);
    key(&mut rt, Key::Right, Mods::NONE);
    key(&mut rt, Key::Enter, Mods::NONE);
    let note = &rt.state.project().patterns[0].notes[0];
    assert_eq!((note.pitch, note.start), (36, Time::new(1, 16)));
    assert_eq!(rt.state.roll(id).octave, 2);
}
