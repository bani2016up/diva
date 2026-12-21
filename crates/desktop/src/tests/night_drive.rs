use super::*;
use diva_domain::{NodeKind, Time};
use diva_library::Library;
use diva_storage::ProjectFiles;

#[test]
fn replacing_a_draft_with_night_drive_resets_history_and_binds_real_rows_to_the_graph() {
    let library = Library::bundled().unwrap();
    let mut files = ProjectFiles::scratch();
    let p = library.night_drive(&mut files).unwrap();
    let scheduled = diva_engine::midi_preview(&p).unwrap();
    let cursor = Time::new(17, 2);
    let mut rt = run_workspace();
    add_at(&mut rt, "osc", 350., 320.);
    click(&mut rt, "zoom-in");
    click(&mut rt, "toggle-timeline");
    rt.update(|s, tx| {
        s.replace_project(p, cursor);
        tx.instant();
    });
    rt.frame(0.);
    let p = rt.state.project();
    assert_eq!(p.name, "Night Drive");
    assert_eq!(rt.state.transport.cursor, cursor);
    assert!(!rt.state.session.is_dirty());
    assert!(!rt.state.session.can_undo());
    assert!(rt.state.selected.is_empty());
    assert!(!rt.state.dock.folded);
    assert!(rt.find("back-to-graph").is_none());
    for n in &p.nodes {
        let [x, y, w, h] = rt.presented(&format!("node-{}", n.id)).unwrap().0;
        assert!(
            x >= 0. && y >= 40. && x + w <= 1512. && y + h <= 683.,
            "{} outside canvas",
            n.name
        );
        if n.kind == NodeKind::Oscillator {
            assert!(!scheduled[&n.id].is_empty());
            assert!(rt.find(&format!("lane-{}", n.id)).is_some());
            if let Some(active) = p.active_placement(n.id, cursor) {
                assert_eq!(rt.state.roll(n.id).placement, Some(active.id));
            }
        }
    }
    for p in &p.placements {
        assert!(rt.find(&format!("clip-{}", p.id)).is_some());
    }
}
