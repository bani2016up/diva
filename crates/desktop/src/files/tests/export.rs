use super::*;
use crate::tests::{click, key};
use diva_domain::{LoopRange, Node, NodeKind, Pattern, Placement, Requirement};
use rune::{FileDialogKind, Key, Mods};
use std::fs;
use std::path::Path;
use tempfile::tempdir;

fn shortcut(rt: &mut Runtime<Workspace>, key_name: char) {
    key(
        rt,
        Key::Command(key_name),
        Mods {
            cmd: true,
            ..Mods::NONE
        },
    );
}

fn enter(rt: &mut Runtime<Workspace>, name: &str, value: &str) {
    click(rt, name);
    shortcut(rt, 'a');
    key(rt, Key::Text(value.into()), Mods::NONE);
}

fn silent_project(root: &Path) -> Runtime<Workspace> {
    let (files, mut p) = ProjectFiles::create(root, "Demo").unwrap();
    p.bpm = 120.;
    p.loop_range = LoopRange {
        enabled: false,
        start: Time::ONE,
        end: Time::bars(3),
    };
    let row = Node::new(NodeKind::Oscillator, "Line", 0., 0.);
    let pattern = Pattern::new("Take", Time::ONE);
    p.placements
        .extend([Time::ONE, Time::bars(4)].map(|at| Placement::new(row.id, &pattern, at)));
    p.nodes.push(row);
    p.patterns.push(pattern);
    files.save(&p).unwrap();
    let mut rt = run_workspace();
    rt.update(|s, _| {
        s.install_project(Loaded::new(files, p, Time::ZERO));
        s.selected = s.project().placements.iter().map(|p| p.id).collect();
    });
    rt.frame(0.);
    rt
}

#[test]
fn the_toolbar_matches_the_documented_project_menu_and_exports_the_selection_span() {
    let dir = tempdir().unwrap();
    let mut rt = silent_project(dir.path());
    let before = rt.state.session.snapshot();
    click(&mut rt, "project");
    let menu = rt.a11y_json();
    assert!(
        menu.contains("Dependencies…"),
        "Missing Dependencies command"
    );
    click(&mut rt, "project-export");
    assert!(rt.find("file-export").is_some());
    assert!(rt.find("wave-start").is_some());
    assert!(rt.find("wave-end").is_some());
    click(&mut rt, "wave-render");
    drain(&mut rt);
    let wave = dir.path().join("Demo/Exports/Demo.wav");
    assert!(!wave.exists());
    assert!(rt.find("wave-warning").is_some());
    click(&mut rt, "wave-continue");
    drain(&mut rt);
    let bytes = fs::read(&wave).unwrap();
    assert_eq!(&bytes[..4], b"RIFF");
    assert_eq!(
        u32::from_le_bytes(bytes[24..28].try_into().unwrap()),
        48_000
    );
    assert_eq!(u16::from_le_bytes(bytes[34..36].try_into().unwrap()), 24);
    assert_eq!(bytes.len(), 44 + 384_000 * 6);
    assert_eq!(rt.state.session.snapshot(), before);
    assert!(!rt.state.session.is_dirty());
    let notice = rt.state.notice.as_ref().unwrap();
    assert!(notice.contains("dBFS"));
    assert!(
        notice.contains("WAV") && notice.contains("dBTP") && notice.contains("LUFS"),
        "{notice}"
    );
}

#[test]
fn custom_fractional_bars_and_tail_reject_invalid_values_then_write_float_and_confirm_before_replacement()
 {
    let dir = tempdir().unwrap();
    let mut rt = silent_project(dir.path());
    let path = dir.path().join("Alternate.wav");
    fs::write(&path, "previous").unwrap();
    shortcut(&mut rt, 'e');
    click(&mut rt, "wave-loop");
    click(&mut rt, "wave-custom");
    click(&mut rt, "wave-44100");
    click(&mut rt, "wave-32");
    click(&mut rt, "wave-normalize");
    enter(&mut rt, "wave-start", "1.5");
    enter(&mut rt, "wave-end", "1");
    assert!(rt.find("wave-invalid").is_some());
    enter(&mut rt, "wave-end", "5/2");
    enter(&mut rt, "wave-tail", "31");
    assert!(rt.find("wave-invalid").is_some());
    enter(&mut rt, "wave-tail", "0.5");
    assert!(rt.find("wave-invalid").is_none());
    click(&mut rt, "wave-choose");
    let (kind, options) = rt.file_dialog().unwrap();
    assert_eq!(kind, FileDialogKind::Save);
    assert_eq!(options.file_name.as_deref(), Some("Demo.wav"));
    rt.resolve_file_dialog(Some(path.clone())).unwrap();
    rt.frame(0.);
    click(&mut rt, "wave-render");
    drain(&mut rt);
    assert!(rt.find("wave-warning").is_some());
    assert_eq!(fs::read(&path).unwrap(), b"previous");
    click(&mut rt, "wave-continue");
    drain(&mut rt);
    assert!(rt.find("wave-warning").is_some());
    assert_eq!(fs::read(&path).unwrap(), b"previous");
    click(&mut rt, "wave-continue");
    drain(&mut rt);
    let bytes = fs::read(path).unwrap();
    assert_eq!(u16::from_le_bytes(bytes[20..22].try_into().unwrap()), 3);
    assert_eq!(
        u32::from_le_bytes(bytes[24..28].try_into().unwrap()),
        44_100
    );
    assert_eq!(bytes.len(), 58 + 110_250 * 8);
}

#[test]
fn disabled_loop_range_still_exports_and_existing_destination_survives_cancel() {
    let dir = tempdir().unwrap();
    let mut rt = silent_project(dir.path());
    shortcut(&mut rt, 'e');
    click(&mut rt, "wave-loop");
    click(&mut rt, "wave-16");
    click(&mut rt, "wave-render");
    drain(&mut rt);
    click(&mut rt, "wave-continue");
    drain(&mut rt);
    let path = dir.path().join("Demo/Exports/Demo.wav");
    assert_eq!(fs::metadata(&path).unwrap().len(), 44 + 192_000 * 4);
    shortcut(&mut rt, 'e');
    click(&mut rt, "wave-full");
    click(&mut rt, "wave-render");
    drain(&mut rt);
    click(&mut rt, "file-cancel");
    assert_eq!(fs::metadata(&path).unwrap().len(), 44 + 192_000 * 4);
}

#[test]
fn export_shortcut_and_menu_both_show_the_unresolved_dependencies() {
    let mut rt = run_workspace();
    let mut project = Project::new("Broken");
    project.requirements.push(Requirement {
        kind: "VST3".into(),
        product_id: "test".into(),
        name: "Absent".into(),
        vendor: "Example".into(),
        version: "3".into(),
        nodes: vec![project.master().id],
        state: None,
    });
    rt.update(|s, _| s.install_project(Loaded::new(ProjectFiles::scratch(), project, Time::ZERO)));
    rt.frame(0.);
    click(&mut rt, "file-close");
    shortcut(&mut rt, 'e');
    assert!(rt.find("file-dependencies").is_some());
    click(&mut rt, "file-close");
    click(&mut rt, "project");
    click(&mut rt, "project-export");
    assert!(rt.find("file-dependencies").is_some());
    assert!(rt.find("file-export").is_none());
}

#[test]
fn cancelling_a_running_export_discards_the_incomplete_wave() {
    let dir = tempdir().unwrap();
    let mut rt = silent_project(dir.path());
    shortcut(&mut rt, 'e');
    click(&mut rt, "wave-full");
    click(&mut rt, "wave-render");
    assert!(rt.find("wave-progress").is_some());
    click(&mut rt, "file-cancel");
    drain(&mut rt);
    assert!(!dir.path().join("Demo/Exports/Demo.wav").exists());
    assert!(rt.state.notice.as_ref().unwrap().contains("cancel"));
}

#[test]
fn portable_examples_open_from_disk_and_render_the_complete_stereo_master() {
    let source = std::env::var_os("DIVA_TEST_PORTABLE_EXAMPLES").map(std::path::PathBuf::from);
    let temp = tempdir().unwrap();
    let mut rt = run_workspace();
    for (name, tail, frames, instruments) in [
        ("First Light", "1.5", 3_912_000u64, 7),
        ("Night Drive", "2", 3_068_903u64, 3),
    ] {
        let root = if let Some(source) = &source {
            source.join(name)
        } else {
            let mut s = Workspace::demo(name);
            s.files
                .project
                .save_as(s.session.project(), temp.path(), name)
                .unwrap();
            temp.path().join(name)
        };
        shortcut(&mut rt, 'o');
        rt.resolve_file_dialog(Some(root.join(diva_storage::MANIFEST)))
            .unwrap();
        drain(&mut rt);
        assert!(
            rt.state.files.ready(),
            "{:?}",
            rt.state.files.dependencies.issues
        );
        assert_eq!(rt.state.files.dependencies.paths.len(), instruments);
        assert_eq!(rt.state.project().name, name);
        assert_eq!(rt.state.transport.cursor, Time::ZERO);
        assert!(!rt.state.session.is_dirty());
        let target = temp.path().join(format!("{name}.wav"));
        shortcut(&mut rt, 'e');
        enter(&mut rt, "wave-tail", tail);
        click(&mut rt, "wave-normalize");
        click(&mut rt, "wave-choose");
        rt.resolve_file_dialog(Some(target.clone())).unwrap();
        rt.frame(0.);
        click(&mut rt, "wave-render");
        drain(&mut rt);
        assert_eq!(fs::metadata(&target).unwrap().len(), 44 + frames * 6);
        assert!(!rt.state.session.is_dirty() && !rt.state.session.can_undo());
        let notice = rt.state.notice.as_ref().unwrap();
        assert!(notice.contains("-1.00 dBFS"));
        assert!(
            notice.contains("WAV")
                && notice.contains("dBTP")
                && notice.contains("LUFS")
                && notice.contains("normalized"),
            "{notice}"
        );
        let rendered = fs::read(&target).unwrap();
        let body = &rendered[44..];
        let word = |x: &[u8; 3]| i32::from_le_bytes([0, x[0], x[1], x[2]]) >> 8;
        let peak = |bytes: &[u8]| {
            let peak = bytes
                .as_chunks::<3>()
                .0
                .iter()
                .map(|sample| word(sample).unsigned_abs())
                .max()
                .unwrap();
            20. * (f64::from(peak) / 8_388_608.0).log10()
        };
        assert!((peak(body) + 1.).abs() < 0.00001);
        assert!(peak(&body[body.len() - 4800 * 6..]) < -62.);
        if let Some(source) = &source {
            let original = fs::read(source.join(format!("{name}.wav"))).unwrap();
            assert_eq!(original.len(), rendered.len());
            assert_eq!(original[..44], rendered[..44]);
            // Hang selects randomized takes. Compare the dynamics of each four-bar phrase.
            let main = frames as usize - (48_000. * tail.parse::<f64>().unwrap()) as usize;
            let rms = |bytes: &[u8]| {
                let samples = bytes.as_chunks::<3>().0;
                let energy = samples
                    .iter()
                    .map(|sample| f64::from(word(sample)).powi(2))
                    .sum::<f64>();
                10. * (energy / samples.len() as f64 / 8_388_608.0f64.powi(2)).log10()
            };
            for i in 0..8 {
                let bars = (i * main / 8) * 6..((i + 1) * main / 8) * 6;
                let expected = rms(&original[44..][bars.clone()]);
                let actual = rms(&body[bars]);
                assert!(
                    (expected - actual).abs() < 2.,
                    "{name} phrase {i} expected {expected:.2} dBFS, got {actual:.2}"
                );
            }
        }
    }
}

#[test]
fn failed_wav_picker_is_reported_in_the_dialog_and_retry_clears_the_error() {
    let dir = tempdir().unwrap();
    let mut rt = silent_project(dir.path());
    shortcut(&mut rt, 'e');
    click(&mut rt, "wave-choose");
    rt.refuse_file_dialog("No picker");
    rt.frame(0.);
    assert!(rt.find("file-error").is_some());
    assert!(rt.find("file-export").is_some());
    click(&mut rt, "wave-choose");
    rt.resolve_file_dialog(Some(dir.path().join("Take.wav")))
        .unwrap();
    rt.frame(0.);
    assert!(rt.find("file-error").is_none());
    assert!(rt.find("file-export").is_some());
}

#[test]
fn enter_cannot_bypass_the_frame_count_validation() {
    let dir = tempdir().unwrap();
    let mut rt = silent_project(dir.path());
    shortcut(&mut rt, 'e');
    click(&mut rt, "wave-full");
    enter(&mut rt, "wave-end", "1.00000001");
    assert!(rt.find("wave-invalid").is_some());
    key(&mut rt, Key::Enter, Mods::NONE);
    assert!(rt.state.files.worker.is_none());
    assert!(rt.find("file-export").is_some());
    assert!(rt.find("wave-invalid").is_some());
}

#[test]
fn an_unsaved_project_always_prompts_for_a_target_and_for_clipping_before_publication() {
    use diva_domain::{Connection, Note, Param, Port};
    let mut files = ProjectFiles::scratch();
    let library = Library::bundled().unwrap();
    let sound = library.sound("studio-kit").unwrap();
    let (patch, assets) = files
        .collect(&sound.sfz, &sound.name, &sound.version)
        .unwrap();
    let mut project = Project::new("Rhythm");
    project.length = Time::ONE;
    project.loop_range.end = Time::ONE;
    project.nodes[0].controls.insert(Param::Volume, 6.);
    let source = Node::new(NodeKind::Oscillator, "Hit", 0., 0.);
    let mut kit = Node::new(NodeKind::Instrument, "Drums", 160., 0.);
    kit.patch = Some(patch);
    kit.sync.remove(&Param::Attack);
    kit.controls.insert(Param::Attack, 0.);
    kit.controls.insert(Param::Volume, 6.);
    kit.controls.insert(Param::Pan, -100.);
    let mut pattern = Pattern::new("Hat", Time::ONE);
    pattern
        .notes
        .push(Note::new(52, Time::ZERO, Time::new(1, 8), 127));
    project
        .placements
        .push(Placement::new(source.id, &pattern, Time::ZERO));
    project.patterns.push(pattern);
    project
        .connections
        .push(Connection::new(&source, Port::Out, &kit, 0));
    let mut send = Connection::new(&kit, Port::Out, project.master(), 0);
    send.controls.insert(Param::Send, 12.);
    project.connections.push(send);
    project.nodes.extend([source, kit]);
    project.assets = assets;
    let mut rt = run_workspace();
    rt.update(|s, _| s.install_project(Loaded::new(files, project, Time::ZERO)));
    rt.frame(0.);
    let dir = tempdir().unwrap();
    let path = dir.path().join("Rhythm.wav");
    shortcut(&mut rt, 'e');
    click(&mut rt, "wave-render");
    let (kind, options) = rt.file_dialog().unwrap();
    assert_eq!(kind, FileDialogKind::Save);
    assert_eq!(options.file_name.as_deref(), Some("Rhythm.wav"));
    rt.resolve_file_dialog(Some(path.clone())).unwrap();
    drain(&mut rt);
    assert!(!path.exists());
    assert!(rt.find("wave-warning").is_some());
    assert!(rt.a11y_json().contains("clipped PCM"));
    click(&mut rt, "wave-continue");
    drain(&mut rt);
    let wave = fs::read(&path).unwrap();
    assert!(
        wave[44..]
            .as_chunks::<3>()
            .0
            .iter()
            .any(|b| matches!(b, [255, 255, 127] | [0, 0, 128]))
    );
    assert!(rt.state.files.project.root().is_none());
    assert!(!rt.state.session.is_dirty() && !rt.state.session.can_undo());
}

#[test]
fn a_single_frame_wav_estimate_and_result_use_the_same_unit() {
    let dir = tempdir().unwrap();
    let mut rt = silent_project(dir.path());
    shortcut(&mut rt, 'e');
    click(&mut rt, "wave-custom");
    enter(&mut rt, "wave-start", "1");
    enter(&mut rt, "wave-end", "96001/96000");
    let estimate = rt
        .elements()
        .into_iter()
        .filter_map(|e| e.text)
        .find(|text| text.contains(" MB"))
        .expect("WAV estimate");
    click(&mut rt, "wave-render");
    drain(&mut rt);
    click(&mut rt, "wave-continue");
    drain(&mut rt);
    let wave = dir.path().join("Demo/Exports/Demo.wav");
    assert_eq!(fs::metadata(wave).unwrap().len(), 44 + 6);
    let notice = rt.state.notice.as_deref().unwrap();
    assert!(
        estimate.contains(" · 1 frame · ") && notice.starts_with("Exported 1 frame · "),
        "{estimate} / {notice}"
    );
}
