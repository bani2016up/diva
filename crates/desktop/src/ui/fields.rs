use crate::{
    Workspace, application,
    tests::{click, key},
};
use rune::{Env, Key, Mods, Runtime};

fn workspace(scale: f32) -> Runtime<Workspace> {
    let mut rt = application().headless_runtime((1200., 800.), Env::new(true, scale));
    rt.frame(0.);
    rt
}

fn project_dialog(rt: &mut Runtime<Workspace>, action: &str) {
    click(rt, "project");
    click(rt, action);
    rt.resolve_file_dialog(Some("/Music/Diva".into())).unwrap();
    rt.frame(0.);
}

#[test]
fn single_line_fields_center_the_caret_at_both_display_scales() {
    let mut offsets = vec![];
    for scale in [1., 2.] {
        let mut rt = workspace(scale);
        let mut check = |rt: &mut Runtime<Workspace>, id| {
            let [_, y, _, h] = rt.presented(id).unwrap().0;
            let [_, top, _, line] = rt.input_caret(id).unwrap();
            offsets.push((scale, id, top + line / 2. - (y + h / 2.)));
            key(rt, Key::Escape, Mods::NONE);
        };
        for action in ["project-new", "project-save-as"] {
            project_dialog(&mut rt, action);
            check(&mut rt, "file-name");
        }
        click(&mut rt, "project");
        click(&mut rt, "project-rename");
        check(&mut rt, "prompt-field");
        click(&mut rt, "search");
        check(&mut rt, "menu-filter");
        click(&mut rt, "bpm");
        check(&mut rt, "transport-input");
        click(&mut rt, "project");
        click(&mut rt, "project-export");
        click(&mut rt, "wave-start");
        check(&mut rt, "wave-start");
    }
    assert!(
        offsets.iter().all(|(_, _, dy)| dy.abs() <= 0.75),
        "{offsets:?}"
    );
}

fn assert_centered_ink(rt: &mut Runtime<Workspace>, id: &str, scale: f32) {
    let image = rt.capture_subtree_pixels(id).unwrap();
    let (w, h) = image.size();
    let pixels = image.rgba();
    let (rgba, _) = pixels.as_chunks::<4>();
    // Exclude the field edges and empty caret. Include selection fill and text.
    let mut rows = rgba
        .chunks_exact(w as usize)
        .enumerate()
        .filter(|(_, row)| {
            row.iter()
                .skip((10. * scale) as usize)
                .take((120. * scale) as usize)
                .any(|pixel| pixel[2] > 35)
        })
        .map(|(row, _)| row);
    let above = rows.next().expect("visible field content");
    let below = h as usize - 1 - rows.next_back().unwrap();
    assert!(
        above.abs_diff(below) as f32 <= 3. * scale,
        "{id} at {scale}x: {above}px above, {below}px below"
    );
}

#[test]
fn new_project_text_selection_and_search_placeholder_have_balanced_ink() {
    for scale in [1., 2.] {
        let mut rt = workspace(scale);
        project_dialog(&mut rt, "project-new");
        assert_eq!(rt.state.input.selected(), "Untitled");
        assert_centered_ink(&mut rt, "file-name", scale);
        key(&mut rt, Key::Text("First one".into()), Mods::NONE);
        assert_centered_ink(&mut rt, "file-name", scale);
        key(&mut rt, Key::Escape, Mods::NONE);
        click(&mut rt, "search");
        assert_centered_ink(&mut rt, "menu-filter", scale);
    }
}

#[test]
fn pasting_a_multiline_name_replaces_the_selection_and_return_submits_one_edit() {
    let mut rt = workspace(1.);
    click(&mut rt, "project");
    click(&mut rt, "project-rename");
    rt.paste("Écho \r\n雪");
    rt.frame(0.);
    assert_eq!(rt.state.input.text, "Écho 雪");
    key(&mut rt, Key::Enter, Mods::NONE);
    assert_eq!(rt.state.project().name, "Écho 雪");
    click(&mut rt, "undo");
    assert_eq!(rt.state.project().name, "Untitled");
    click(&mut rt, "redo");
    assert_eq!(rt.state.project().name, "Écho 雪");
}

#[test]
fn a_long_unicode_name_scrolls_horizontally_and_hit_tests_the_visible_text() {
    let mut rt = workspace(2.);
    project_dialog(&mut rt, "project-new");
    let name = "Écho 雪 ".repeat(20);
    key(&mut rt, Key::Text(name.clone()), Mods::NONE);
    assert_eq!(rt.state.input.text, name);
    assert_eq!(rt.input_visual_line("file-name"), Some((0, 1)));
    let [x, y, width, height] = rt.presented("file-name").unwrap().0;
    let [caret, ..] = rt.input_caret("file-name").unwrap();
    assert!((x + width - 15. ..x + width).contains(&caret));
    let mid = x + width / 2.;
    let hit = rt
        .text_offset_at("file-name", mid, y + height / 2.)
        .unwrap();
    assert!(hit > name.len() / 2 && hit < name.len() && name.is_char_boundary(hit));
    rt.pointer_down(mid, y + height - 2.);
    rt.pointer_up(mid, y + height - 2.);
    rt.frame(0.);
    assert_eq!(rt.state.input.focus, hit);
    key(&mut rt, Key::Escape, Mods::NONE);
    assert!(rt.find("file-folder").is_none());
    assert_eq!(rt.state.project().name, "Untitled");
}
