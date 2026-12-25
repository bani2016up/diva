use super::*;
use crate::tests::piano::keyboard;
use diva_domain::{Note, Time};

fn grooves(rt: &mut Runtime<Workspace>, osc: Id) {
    click(rt, &format!("note-menu-{osc}"));
    click(rt, "note-action-grooves");
    assert!(rt.find(SEARCH).is_some());
}

#[test]
fn grooves_search_pin_and_recall_templates_without_picking_nodes_or_instruments() {
    let hit = Note::new(60, Time::new(1, 8), Time::new(1, 32), 90);
    let (mut rt, osc, pattern) = keyboard(vec![hit], 1);
    let original = rt.state.project().clone();
    rt.state.library_history = History {
        pins: vec![Pin::Entry("add-osc".into())],
        recent: vec!["add-arp".into()],
    };
    grooves(&mut rt, osc);
    assert_eq!(active(&rt), "groove-swing");
    assert!(rt.find("pinned-add-osc").is_none());
    assert!(rt.find("recent-add-arp").is_none());
    assert!(rt.find("import-sfz").is_none());
    assert!(rt.find("library-scan-vst3").is_none());
    assert!(rt.find("section-6").is_some());
    for digit in ['0', '3', '4'] {
        section(&mut rt, digit);
        assert_eq!(active(&rt), "groove-swing");
    }
    click(&mut rt, "pin-groove-swing");
    key(&mut rt, Key::Text("push".into()), Mods::NONE);
    assert_eq!(active(&rt), "groove-push-pull");
    key(&mut rt, Key::Enter, Mods::NONE);
    assert!(rt.state.browser.is_none());
    assert_eq!(rt.state.session.project(), &original);
    assert_eq!(rt.state.project().nodes, original.nodes);
    let note = &rt.state.project().pattern(pattern).unwrap().notes[0];
    assert_eq!((note.start, note.velocity), (Time::new(13, 96), 84));
    key(&mut rt, Key::Escape, Mods::NONE);
    assert_eq!(rt.state.project(), &original);
    assert!(!rt.state.session.is_dirty());
    grooves(&mut rt, osc);
    click(&mut rt, "sort-recent");
    assert_eq!(active(&rt), "groove-push-pull");
    assert!(rt.find("recent-groove-push-pull").is_some());
    click(&mut rt, "pinned-groove-swing");
    let note = &rt.state.project().pattern(pattern).unwrap().notes[0];
    assert_eq!((note.start, note.velocity), (Time::new(1, 6), 80));
    key(&mut rt, Key::Escape, Mods::NONE);
    click(&mut rt, "back-to-graph");
    show(&mut rt);
    section(&mut rt, '6');
    assert_eq!(active(&rt), "add-osc");
    assert!(rt.find("section-6").is_none());
    assert!(rt.find("pinned-groove-swing").is_none());
    assert!(rt.find("recent-groove-push-pull").is_none());
    key(&mut rt, Key::Text("grooves".into()), Mods::NONE);
    assert!(rt.state.browser.as_ref().unwrap().results.is_empty());
    key(&mut rt, Key::Enter, Mods::NONE);
    assert_eq!(rt.state.project(), &original);
    assert!(!rt.state.session.can_undo());
}

#[test]
fn grooves_stay_out_of_instrument_search_and_shortcuts() {
    use diva_domain::{Node, Project};
    let mut p = Project::new("Instruments");
    let inst = Node::new(NodeKind::Instrument, "Instrument", 0., 0.);
    let id = inst.id;
    p.nodes.push(inst);
    let mut rt = crate::tests::project_window(p);
    rt.state.library_history = History {
        pins: vec![Pin::Entry("groove-swing".into())],
        recent: vec!["groove-push-pull".into()],
    };
    click(&mut rt, &format!("fit-node-{id}"));
    click(&mut rt, &format!("sound-{id}"));
    section(&mut rt, '6');
    assert!(rt.find("import-sfz").is_some());
    assert!(rt.find("section-6").is_none());
    assert!(rt.find("pinned-groove-swing").is_none());
    assert!(rt.find("recent-groove-push-pull").is_none());
    key(&mut rt, Key::Text("grooves".into()), Mods::NONE);
    assert!(rt.state.browser.as_ref().unwrap().results.is_empty());
    assert!(rt.state.project().node(id).unwrap().patch.is_none());
    assert!(!rt.state.session.can_undo());
}

#[test]
fn grooves_dismissal_returns_keyboard_edits_to_the_selected_notes() {
    let hit = Note::new(60, Time::new(1, 8), Time::new(1, 32), 90);
    let (mut rt, osc, pattern) = keyboard(vec![hit], 1);
    let clip = rt.state.project().placements[0].id;
    click(&mut rt, &format!("clip-{clip}"));
    click(&mut rt, &format!("note-select-{osc}"));
    key(&mut rt, Key::Command('a'), Mods::CMD);
    grooves(&mut rt, osc);
    key(&mut rt, Key::Escape, Mods::NONE);
    key(&mut rt, Key::Delete, Mods::NONE);
    assert!(rt.state.project().placement(clip).is_some());
    assert!(
        rt.state
            .project()
            .pattern(pattern)
            .unwrap()
            .notes
            .is_empty()
    );
}

fn preview(rt: &mut Runtime<Workspace>, osc: Id, template: &str) {
    grooves(rt, osc);
    click(rt, template);
    assert!(rt.find("note-preview").is_some());
}

fn notes(rt: &Runtime<Workspace>, pattern: Id) -> &[Note] {
    &rt.state.project().pattern(pattern).unwrap().notes
}

fn strength(rt: &mut Runtime<Workspace>, fraction: f32) {
    let [x, y, w, h] = rt.presented("groove-amount").unwrap().0;
    rt.pointer_down(x + w * 0.5, y + h * 0.5);
    rt.pointer_move(x + w * fraction, y + h * 0.5);
    rt.pointer_up(x + w * fraction, y + h * 0.5);
    rt.frame(0.);
}

fn select_hit(rt: &mut Runtime<Workspace>, osc: Id, hit: &Note) {
    click(rt, &format!("note-select-{osc}"));
    click(rt, &format!("note-{osc}-{}", hit.id));
    assert!(rt.find(&format!("selected-{osc}-{}", hit.id)).is_some());
}

#[test]
fn grooves_compare_from_straight_and_apply_only_selected_notes_once() {
    let a = Note::new(60, Time::new(1, 8), Time::new(1, 32), 90);
    let b = Note::new(62, Time::new(3, 8), Time::new(1, 32), 90);
    let source = vec![a.clone(), b.clone()];
    let (mut rt, osc, pattern) = keyboard(source.clone(), 1);
    select_hit(&mut rt, osc, &a);
    preview(&mut rt, osc, "groove-swing");
    assert_eq!(
        (
            notes(&rt, pattern)[0].start,
            notes(&rt, pattern)[0].velocity
        ),
        (Time::new(1, 6), 80)
    );
    strength(&mut rt, 0.);
    assert_eq!(notes(&rt, pattern), source);
    strength(&mut rt, 0.5);
    assert_eq!(
        (
            notes(&rt, pattern)[0].start,
            notes(&rt, pattern)[0].velocity
        ),
        (Time::new(7, 48), 85)
    );
    click(&mut rt, "groove-template-push-pull");
    assert_eq!(
        (
            notes(&rt, pattern)[0].start,
            notes(&rt, pattern)[0].velocity
        ),
        (Time::new(25, 192), 87)
    );
    assert_eq!(notes(&rt, pattern)[1], b);
    click(&mut rt, "note-preview-original");
    assert_eq!(notes(&rt, pattern), source);
    assert!(!rt.state.session.can_undo());
    click(&mut rt, "note-preview-result");
    let result = notes(&rt, pattern).to_vec();
    click(&mut rt, "note-preview-apply");
    assert!(rt.find("note-preview").is_none());
    assert_eq!(notes(&rt, pattern), result);
    assert_eq!(rt.state.session.revision(), 1);
    click(&mut rt, "undo");
    assert_eq!(notes(&rt, pattern), source);
    assert!(!rt.state.session.can_undo());
    click(&mut rt, "redo");
    assert_eq!(notes(&rt, pattern), result);
}

#[test]
fn grooves_report_a_selected_note_collision_and_cancel_without_an_edit() {
    let a = Note::new(60, Time::new(1, 8), Time::new(1, 32), 90);
    let b = Note::new(60, Time::new(11, 64), Time::new(1, 32), 90);
    let source = vec![a.clone(), b];
    let (mut rt, osc, pattern) = keyboard(source.clone(), 1);
    select_hit(&mut rt, osc, &a);
    preview(&mut rt, osc, "groove-swing");
    assert!(rt.find("note-preview-error").is_some());
    assert_eq!(notes(&rt, pattern), source);
    click(&mut rt, "groove-template-push-pull");
    assert!(rt.find("note-preview-error").is_none());
    assert_ne!(notes(&rt, pattern), source);
    click(&mut rt, "note-preview-cancel");
    assert_eq!(notes(&rt, pattern), source);
    assert!(!rt.state.session.can_undo());
}

#[test]
fn grooves_use_the_whole_phrase_and_only_edit_the_current_pattern() {
    use diva_domain::{Command, Placement};

    let source = [1, 3].map(|i| Note::new(60, Time::new(i, 8), Time::new(1, 32), 90));
    let (mut rt, osc, shared) = keyboard(source.to_vec(), 1);
    let clip = rt.state.project().placements[0].id;
    let second = Placement::new(osc, rt.state.project().pattern(shared).unwrap(), Time::ONE);
    let other = second.id;
    rt.update(|s, _| assert!(s.apply(Command::AddPlacement(second))));
    rt.frame(0.);
    click(&mut rt, &format!("clip-{clip}"));

    preview(&mut rt, osc, "groove-swing");
    click(&mut rt, "note-preview-apply");
    assert_eq!(rt.state.project().uses(shared), 2);
    assert_eq!(rt.state.project().placement(other).unwrap().pattern, shared);
    assert_eq!(
        [notes(&rt, shared)[0].start, notes(&rt, shared)[1].start],
        [Time::new(1, 6), Time::new(5, 12)]
    );
    click(&mut rt, "undo");
    assert_eq!(notes(&rt, shared), source);

    click(&mut rt, &format!("pattern-{osc}"));
    click(&mut rt, "independent");
    let independent = rt.state.project().placement(clip).unwrap().pattern;
    assert_ne!(independent, shared);
    preview(&mut rt, osc, "groove-push-pull");
    click(&mut rt, "note-preview-apply");
    assert_eq!(notes(&rt, shared), source);
    assert_eq!(
        [
            notes(&rt, independent)[0].start,
            notes(&rt, independent)[1].start
        ],
        [Time::new(13, 96), Time::new(37, 96)]
    );
    assert_eq!(rt.state.project().placement(other).unwrap().pattern, shared);
}
