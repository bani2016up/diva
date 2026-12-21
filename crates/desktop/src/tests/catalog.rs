use super::*;
use diva_domain::{Node, NodeKind, Note, Pattern, Placement, Time};

pub(super) fn arrangement() -> (Runtime<Workspace>, Id, Id, Id, Id) {
    let mut p = Project::new("Library");
    let osc = Node::new(NodeKind::Oscillator, "Phrases", 0., 40.);
    let id = osc.id;
    let mut a = Pattern::new("Verse", Time::bars(2));
    a.notes.push(Note::new(64, Time::ZERO, Time::new(1, 8), 85));
    let b = Pattern::new("Bridge", Time::bars(6));
    let verse = Placement::new(id, &a, Time::ZERO);
    let repeat = Placement::new(id, &a, Time::bars(2));
    let mut bridge = Placement::new(id, &b, Time::bars(6));
    bridge.offset = Time::ONE;
    bridge.duration = Time::bars(2);
    bridge.rate = Time::bars(2);
    let ids = (id, verse.id, a.id, b.id);
    p.nodes.push(osc);
    p.patterns.extend([a, b]);
    p.placements.extend([verse, repeat, bridge]);
    let mut rt = project_window(p);
    click(&mut rt, &format!("fit-node-{id}"));
    (rt, ids.0, ids.1, ids.2, ids.3)
}

#[test]
fn shared_rename_and_independent_copy_preserve_source_notes_and_history() {
    let (mut rt, id, verse, a, _) = arrangement();
    let trigger = format!("pattern-{id}");
    click(&mut rt, &trigger);
    click(&mut rt, "rename-pattern");
    enter(&mut rt, "Opening");
    let p = rt.state.project();
    assert_eq!(p.pattern(a).unwrap().name, "Opening");
    assert_eq!(p.uses(a), 2);
    click(&mut rt, &trigger);
    click(&mut rt, "independent");
    let p = rt.state.project();
    let copy = p.pattern(p.placement(verse).unwrap().pattern).unwrap();
    assert_ne!(copy.id, a);
    assert_eq!(copy.length, Time::bars(2));
    assert_ne!(copy.notes[0].id, p.pattern(a).unwrap().notes[0].id);
    assert_eq!(copy.notes[0].velocity, 85);
    assert_eq!(p.uses(a), 1);
    click(&mut rt, "undo");
    assert_eq!(rt.state.project().uses(a), 2);
    click(&mut rt, "undo");
    assert_eq!(rt.state.project().pattern(a).unwrap().name, "Verse");
}

#[test]
fn replacing_or_creating_a_pattern_only_changes_the_targeted_use() {
    let (mut rt, id, verse, a, b) = arrangement();
    let trigger = format!("pattern-{id}");
    click(&mut rt, &trigger);
    click(&mut rt, &format!("choose-{b}"));
    assert_eq!(rt.state.project().placement(verse).unwrap().pattern, b);
    assert_eq!(rt.state.project().uses(a), 1);
    click(&mut rt, &trigger);
    click(&mut rt, "new-pattern");
    enter(&mut rt, "4");
    let p = rt.state.project();
    let new = p.pattern(p.placement(verse).unwrap().pattern).unwrap();
    assert_eq!(new.length, Time::bars(4));
    assert!(new.name.starts_with("MIDI "));
    assert!(new.notes.is_empty());
    assert_eq!(p.placement(verse).unwrap().duration, Time::bars(2));
    click(&mut rt, "undo");
    assert_eq!(rt.state.project().patterns.len(), 2);
    assert_eq!(rt.state.project().placement(verse).unwrap().pattern, b);
    click(&mut rt, &trigger);
    click(&mut rt, "new-pattern");
    enter(&mut rt, "-1");
    assert!(rt.state.notice.is_some());
    assert_eq!(rt.state.project().patterns.len(), 2);
}

#[test]
fn explicit_seeks_reveal_trimmed_and_accelerated_pages_then_keep_the_last_page_in_a_gap() {
    let (mut rt, id, _, a, b) = arrangement();
    click(&mut rt, &format!("next-page-{id}"));
    assert_eq!(rt.state.roll(id).page, 1);
    rt.state.seek(Time::bars(7));
    let roll = rt.state.roll(id);
    assert_eq!(roll.pattern, Some(b));
    assert_eq!(roll.page, 3);
    rt.state.seek(Time::bars(5));
    assert_eq!(rt.state.roll(id).pattern, Some(b));
    assert_eq!(rt.state.roll(id).page, 3);
    rt.state.seek(Time::bars(2));
    assert_eq!(rt.state.roll(id).pattern, Some(a));
    assert_eq!(rt.state.roll(id).page, 0);
}

#[test]
fn in_progress_note_edits_stay_with_their_original_pattern_when_the_cursor_moves() {
    let (mut rt, id, _, a, b) = arrangement();
    let [x, y, w, h] = rt.presented(&format!("roll-{id}")).unwrap().0;
    rt.pointer_down(x + w / 4., y + h * 0.95);
    rt.frame(0.);
    rt.state.seek(Time::bars(7));
    assert_eq!(rt.state.roll(id).pattern, Some(a));
    rt.pointer_move(x + w / 2., y + h * 0.95);
    rt.pointer_up(x + w / 2., y + h * 0.95);
    rt.frame(0.);
    let p = rt.state.project();
    assert_eq!(p.pattern(a).unwrap().notes.len(), 2);
    assert!(p.pattern(b).unwrap().notes.is_empty());
    assert_eq!(rt.state.roll(id).pattern, Some(b));
    assert_eq!(rt.state.roll(id).page, 3);
}

fn displayed_text(rt: &Runtime<Workspace>, key: &str) -> Vec<String> {
    let path = format!("/{key}/");
    rt.elements()
        .into_iter()
        .filter(|item| item.path.contains(&path) && !item.exiting)
        .filter_map(|item| item.text)
        .collect()
}

#[test]
fn the_pattern_button_and_menu_agree_on_zero_one_and_multiple_uses() {
    let (rt, id, _, source, _) = arrangement();
    let mut project = rt.state.project().clone();
    project.placements.retain(|p| p.pattern == source);
    let mut rt = project_window(project);
    click(&mut rt, &format!("fit-node-{id}"));
    let trigger = format!("pattern-{id}");
    for expected in ["2 uses", "1 use", "0 uses"] {
        let labels = displayed_text(&rt, &trigger);
        assert!(
            labels.iter().any(|text| text == expected),
            "{expected} missing from {labels:?}"
        );
        click(&mut rt, &trigger);
        let menu = displayed_text(&rt, "menu");
        assert!(
            menu.iter()
                .any(|label| label.starts_with("Project patterns · ") && label.ends_with(expected)),
            "{menu:?}"
        );
        key_event_escape(&mut rt);
        if let Some(placement) = rt.state.project().placements.last().map(|p| p.id) {
            click(&mut rt, &format!("clip-{placement}"));
            key(&mut rt, rune::Key::Delete, rune::Mods::NONE);
        }
    }
}

#[test]
fn the_placement_range_and_pattern_list_agree_on_bar_units() {
    let mut project = Project::new("Length labels");
    let osc = Node::new(NodeKind::Oscillator, "Phrases", 0., 40.);
    let lane = format!("lane-{}", osc.id);
    project.nodes.push(osc);
    let lengths = [
        (Time::new(1, 2), "0.5 bars"),
        (Time::new(5, 4), "1.25 bars"),
        (Time::bars(2), "2 bars"),
        (Time::ONE, "1 bar"),
    ];
    for (length, _) in lengths {
        project
            .patterns
            .push(Pattern::new(format!("Phrase {}", length.as_f64()), length));
    }
    let mut rt = project_window(project);
    for (length, expected) in lengths {
        at(
            &mut rt,
            &lane,
            (10. / 32., 0.5),
            (length.as_f64() as f32 / 32., 0.),
            false,
        );
        let text = displayed_text(&rt, "menu");
        for prefix in ["Place at ", &format!("Phrase {} ", length.as_f64())] {
            assert!(
                text.iter()
                    .any(|label| label.starts_with(prefix) && label.ends_with(expected)),
                "{prefix} … {expected} missing from {text:?}"
            );
        }
        key_event_escape(&mut rt);
    }
}
