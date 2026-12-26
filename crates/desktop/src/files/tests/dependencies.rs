use super::*;
use crate::tests::{click, key};
use diva_domain::{AssetKind, Id, Node, NodeKind, Requirement};
use rune::{FileDialogKind, Key, Mods};
use std::fs;
use std::path::Path;
use tempfile::tempdir;

fn draft() -> (Runtime<Workspace>, Id) {
    let mut rt = run_workspace();
    let node = Node::new(NodeKind::Instrument, "Lead", 312., 48.);
    let id = node.id;
    rt.update(|s, _| {
        s.files.registry = Library::bundled().unwrap().into();
        assert!(s.apply(Command::AddNode(node)));
    });
    rt.frame(0.);
    (rt, id)
}

fn import(rt: &mut Runtime<Workspace>, id: Id, path: &Path) {
    rt.update(|s, tx| s.import_sfz(id, tx));
    assert_eq!(rt.file_dialog().unwrap().0, FileDialogKind::Open);
    rt.resolve_file_dialog(Some(path.to_owned())).unwrap();
    drain(rt);
}

#[test]
fn a_catalog_only_bank_can_be_found_pinned_and_collected_from_its_declared_path() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let starter = Library::bundled().unwrap();
    let sample = starter
        .sound("studio-kit")
        .unwrap()
        .sfz
        .parent()
        .unwrap()
        .join("samples/ClosedHiHat01-01.wav");
    fs::copy(sample, root.join("hit.wav")).unwrap();
    fs::write(root.join("metal.sfz"), "<region> key=60 sample=hit.wav").unwrap();
    fs::write(
        root.join("catalog.json"),
        r#"[
        {"id":"custom-hit", "name":"Air Hit", "aliases":["clink"], "category":"Found sounds",
         "sfz":"metal.sfz", "version":"demo", "low":60, "high":60}
    ]"#,
    )
    .unwrap();
    let mut rt = run_workspace();
    rt.state.files.registry = Library::open(root).unwrap().into();
    key(&mut rt, Key::Text("A".into()), Mods::SHIFT);
    click(&mut rt, "section-3");
    click(&mut rt, "sounds-Found sounds");
    key(&mut rt, Key::Text("clink".into()), Mods::NONE);
    click(&mut rt, "pin-bank-custom-hit");
    key(&mut rt, Key::Escape, Mods::NONE);
    assert!(!rt.state.session.is_dirty());
    key(&mut rt, Key::Text("A".into()), Mods::SHIFT);
    click(&mut rt, "pinned-bank-custom-hit");
    drain(&mut rt);
    assert!(rt.state.files.ready(), "{:?}", rt.state.notice);
    let id = rt.state.project().nodes[1].id;
    let bank = rt.state.bank(id).unwrap();
    assert_eq!(bank.id, "custom-hit");
    assert_eq!(bank.version, "demo");
    assert!(bank.supports(60) && !bank.supports(61));
    let collected = &rt.state.files.dependencies.paths[&id];
    assert!(collected.is_file() && !collected.starts_with(root));
    assert_eq!(rt.state.session.revision(), 1);
}

#[test]
fn selecting_a_bank_adds_a_ready_instrument_at_the_captured_point_in_one_edit() {
    let mut rt = run_workspace();
    rt.state.files.registry = Library::bundled().unwrap().into();
    let before = rt.state.session.snapshot();
    let camera = rt.state.canvas.camera();
    rt.pointer_move(370., 270.);
    key(&mut rt, Key::Text("A".into()), Mods::SHIFT);
    key(&mut rt, Key::Text("nyl".into()), Mods::NONE);
    rt.pointer_move(690., 400.);
    key(&mut rt, Key::Enter, Mods::NONE);
    drain(&mut rt);
    let after = rt.state.session.snapshot();
    assert_eq!(after.nodes.len(), 2, "{:?}", rt.state.notice);
    let instrument = &after.nodes[1];
    assert_eq!(instrument.kind, NodeKind::Instrument);
    assert_eq!(instrument.name, "Nylon Guitar");
    assert_eq!(instrument.patch.as_ref().unwrap().bank, instrument.name);
    assert!(rt.state.files.ready());
    let id = instrument.id;
    let path = rt.state.files.dependencies.paths[&id].clone();
    assert!(path.is_file());
    assert_ne!(
        path,
        rt.state.files.registry.sound("nylon-guitar").unwrap().sfz
    );
    assert_eq!(rt.state.canvas.camera(), camera);
    let [x, y, w, h] = rt.presented(&format!("node-{id}")).unwrap().0;
    assert!((x + w / 2. - 370.).abs() <= 6. * camera.zoom);
    assert!((y + h / 2. - 270.).abs() <= 6. * camera.zoom);
    assert_eq!(rt.state.session.revision(), 1);
    click(&mut rt, "undo");
    drain(&mut rt);
    assert_eq!(rt.state.session.snapshot(), before);
    assert!(!rt.state.session.can_undo());
    assert!(rt.state.files.dependencies.paths.is_empty());
    click(&mut rt, "redo");
    drain(&mut rt);
    assert_eq!(rt.state.session.snapshot(), after);
    assert_eq!(rt.state.files.dependencies.paths[&id], path);

    click(&mut rt, &format!("fit-node-{id}"));
    click(&mut rt, &format!("sound-{id}"));
    assert!(rt.find("recent-bank-nylon-guitar").is_some());
    assert!(rt.find("section-4").is_none());
    assert!(rt.find("add-inst").is_none());
    let rev = rt.state.session.revision();
    click(&mut rt, "recent-bank-nylon-guitar");
    assert!(rt.state.files.worker.is_none());
    assert_eq!(rt.state.session.revision(), rev);
    click(&mut rt, &format!("sound-{id}"));
    click(&mut rt, "sounds-Keys");
    key(&mut rt, Key::Text("sax".into()), Mods::NONE);
    click(&mut rt, "library-expand");
    key(&mut rt, Key::Enter, Mods::NONE);
    drain(&mut rt);
    assert_eq!(rt.state.session.revision(), rev + 1);
    assert_eq!(rt.state.project().nodes.len(), 2);
    assert_eq!(rt.state.bank(id).unwrap().id, "tenor-sax");
    click(&mut rt, "undo");
    drain(&mut rt);
    assert_eq!(rt.state.session.snapshot(), after);
}

#[test]
fn failed_or_stale_library_collection_creates_neither_a_node_nor_a_recent_choice() {
    let mut rt = run_workspace();
    let mut library = Library::bundled().unwrap();
    let tmp = tempdir().unwrap();
    library.sounds[0].sfz = tmp.path().join("Missing.sfz");
    let missing = library.sounds[0].name.clone();
    rt.state.files.registry = library.into();
    key(&mut rt, Key::Text("A".into()), Mods::SHIFT);
    key(&mut rt, Key::Text(missing), Mods::NONE);
    key(&mut rt, Key::Enter, Mods::NONE);
    drain(&mut rt);
    assert!(
        rt.state
            .notice
            .as_deref()
            .unwrap()
            .contains("Import failed")
    );
    assert!(!rt.state.session.can_undo());
    // Change the song before Rune can poll even a very fast worker.
    rt.update(|s, _| {
        let node = Node::new(NodeKind::Instrument, "Nylon Guitar", 312., 48.);
        s.assign_sound(PatchTarget::New(Box::new(node)), "nylon-guitar");
        assert!(s.files.worker.is_some());
        assert!(!s.session.can_undo());
        assert!(s.apply(Command::SetTempo(142.)));
    });
    drain(&mut rt);
    assert!(rt.state.notice.as_deref().unwrap().contains("changed"));
    assert_eq!(rt.state.project().bpm, 142.);
    assert_eq!(rt.state.project().nodes.len(), 1);
    assert!(rt.state.files.dependencies.paths.is_empty());
    key(&mut rt, Key::Text("A".into()), Mods::SHIFT);
    assert!(rt.find("library-search").is_some());
    assert!(
        rt.elements()
            .iter()
            .all(|e| !e.key.as_deref().is_some_and(|k| k.starts_with("recent-")))
    );
}

#[test]
fn patch_change_is_one_undoable_command_and_failed_or_stale_preflight_keeps_the_old_graph() {
    let (mut rt, id) = draft();
    let original = rt.state.session.snapshot();
    rt.update(|s, _| s.assign_sound(PatchTarget::Existing(id), "studio-kit"));
    drain(&mut rt);
    assert!(rt.state.files.ready());
    let with_kit = rt.state.session.snapshot();
    let patch = with_kit.node(id).unwrap().patch.as_ref().unwrap();
    assert_eq!(patch.bank, "Studio Kit");
    let path = rt.state.files.dependencies.paths[&id].clone();
    assert!(path.is_file());
    assert_ne!(
        path,
        rt.state.files.registry.sound("studio-kit").unwrap().sfz
    );
    rt.update(|s, _| s.history(false));
    drain(&mut rt);
    assert_eq!(rt.state.session.snapshot(), original);
    assert!(rt.state.files.dependencies.paths.is_empty());
    rt.update(|s, _| s.history(true));
    drain(&mut rt);
    assert_eq!(rt.state.session.snapshot(), with_kit);
    assert_eq!(rt.state.files.dependencies.paths[&id], path);
    let temp = tempdir().unwrap();
    let broken = temp.path().join("Bad.sfz");
    fs::write(&broken, "<region> key=60 sample=missing.wav").unwrap();
    import(&mut rt, id, &broken);
    assert!(rt.state.notice.is_some());
    assert_eq!(rt.state.session.snapshot(), with_kit);
    assert!(rt.state.files.ready());
    assert_eq!(rt.state.files.dependencies.paths[&id], path);
    rt.update(|s, _| {
        s.assign_sound(PatchTarget::Existing(id), "lately-bass");
        assert!(s.apply(Command::SetTempo(142.)));
    });
    drain(&mut rt);
    assert_eq!(rt.state.project().bpm, 142.);
    assert_eq!(
        rt.state.project().node(id).unwrap().patch.as_ref(),
        Some(patch)
    );
    assert!(rt.state.notice.as_ref().unwrap().contains("changed"));
    assert_eq!(rt.state.files.dependencies.paths[&id], path);
}

#[test]
fn missing_and_corrupt_assets_are_visible_and_locate_rechecks_each_copy() {
    let (mut rt, id) = draft();
    let dir = tempdir().unwrap();
    let source = dir.path().join("Chimes.sfz");
    let sample = rt
        .state
        .files
        .registry
        .sound("studio-kit")
        .unwrap()
        .sfz
        .parent()
        .unwrap()
        .join("samples/ClosedHiHat01-01.wav");
    fs::copy(&sample, dir.path().join("chime.wav")).unwrap();
    fs::write(&source, "<region> key=60 sample=chime.wav").unwrap();
    import(&mut rt, id, &source);
    let mut files = rt.state.files.project.clone();
    let p = rt.state.session.snapshot();
    assert_eq!(p.node(id).unwrap().patch.as_ref().unwrap().bank, "Chimes");
    files.save_as(&p, dir.path(), "Portable").unwrap();
    let root = files.root().unwrap();
    for asset in &p.assets {
        let path = root.join(&asset.path);
        let backup = dir.path().join(asset.id.to_string());
        fs::copy(&path, backup).unwrap();
        if asset.kind == AssetKind::Sample {
            fs::remove_file(&path).unwrap();
        } else {
            fs::write(&path, "corrupt").unwrap();
        }
    }
    rt.update(|s, _| {
        s.install_project(Loaded::new(files.clone(), (*p).clone(), Time::ZERO));
    });
    rt.frame(0.);
    assert!(!rt.state.files.ready());
    assert_eq!(rt.state.files.dependencies.issues.len(), 2);
    assert!(rt.find("file-dependencies").is_some());
    click(&mut rt, &format!("locate-{}", p.assets[0].id));
    rt.resolve_file_dialog(Some(source)).unwrap();
    drain(&mut rt);
    assert!(rt.find("file-error").is_some());
    assert_eq!(rt.state.files.dependencies.issues.len(), 2);
    for asset in &p.assets {
        let button = format!("locate-{}", asset.id);
        click(&mut rt, &button);
        rt.resolve_file_dialog(Some(dir.path().join(asset.id.to_string())))
            .unwrap();
        drain(&mut rt);
        assert!(rt.find(&button).is_none());
        assert!(rt.find("file-error").is_none());
    }
    assert!(
        rt.state.files.ready(),
        "{:?}",
        rt.state.files.dependencies.issues
    );
    assert_eq!(rt.state.files.dependencies.paths.len(), 1);
    assert!(!rt.state.session.is_dirty());
    assert_eq!(rt.state.session.snapshot(), p);
}

#[test]
fn unsupported_hosts_remain_editable_but_block_export_until_removed() {
    let (mut rt, id) = draft();
    let mut p = rt.state.project().clone();
    p.requirements.push(Requirement {
        kind: "VST3".into(),
        product_id: "test.audio".into(),
        name: "Unknown".into(),
        vendor: "Example".into(),
        version: "7.3".into(),
        nodes: vec![id],
        state: None,
    });
    p.validate().unwrap();
    rt.update(|s, _| s.install_project(Loaded::new(ProjectFiles::scratch(), p, Time::ZERO)));
    rt.frame(0.);
    assert!(rt.find("file-dependencies").is_some());
    click(&mut rt, "file-recheck");
    drain(&mut rt);
    assert!(!rt.state.files.ready());
    assert_eq!(rt.state.files.dependencies.issues.len(), 1);
    assert!(
        rt.elements()
            .iter()
            .any(|e| e.text.as_deref() == Some("1 resource issue"))
    );
    assert!(
        rt.state.files.dependencies.issues[0]
            .expected
            .contains("test.audio")
    );
    key(&mut rt, Key::Escape, Mods::NONE);
    click(&mut rt, "project");
    click(&mut rt, "project-dependencies");
    assert!(rt.find("file-dependencies").is_some());
    key(&mut rt, Key::Escape, Mods::NONE);
    rt.update(|s, _| {
        assert!(s.apply(Command::DeleteNode(id)));
    });
    drain(&mut rt);
    assert!(rt.state.files.ready());
    assert!(rt.state.project().requirements.is_empty());
    rt.update(|s, _| s.history(false));
    drain(&mut rt);
    assert!(!rt.state.files.ready());
    assert_eq!(rt.state.files.dependencies.issues[0].nodes, [id]);
}

#[test]
fn replacing_a_saved_unresolved_draft_clears_the_previous_warning_panel() {
    let (mut rt, id) = draft();
    let dir = tempdir().unwrap();
    let mut p = rt.state.project().clone();
    p.requirements.push(Requirement {
        kind: "VST3".into(),
        product_id: "test.audio".into(),
        name: "Unknown".into(),
        vendor: "Example".into(),
        version: "7.3".into(),
        nodes: vec![id],
        state: None,
    });
    let mut files = ProjectFiles::scratch();
    files.save_as(&p, dir.path(), "Unresolved").unwrap();
    rt.update(|s, _| s.install_project(Loaded::new(files, p, Time::ZERO)));
    rt.frame(0.);
    click(&mut rt, "file-close");
    rt.update(|s, _| {
        assert!(s.apply(Command::SetTempo(113.)));
    });
    click(&mut rt, "project");
    click(&mut rt, "project-blank");
    click(&mut rt, "file-save");
    drain(&mut rt);
    assert_eq!(rt.state.project().name, "Untitled");
    assert!(rt.state.files.ready());
    assert!(rt.find("file-dependencies").is_none());
}

#[test]
fn recording_references_refresh_after_history_and_locate_rechecks_every_consumer() {
    let (mut rt, first) = draft();
    let source = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../assets/sounds/studio-kit/samples/ClosedHiHat01-01.wav");
    let asset = rt.state.files.project.collect_recording(&source).unwrap();
    let id = asset.id;
    rt.update(|s, _| {
        assert!(s.apply(Command::SetRecordings(first, vec![id], vec![asset])));
        assert!(
            !s.files.ready(),
            "new recording skipped worker verification"
        );
    });
    drain(&mut rt);
    let path = rt.state.files.dependencies.recordings[&id].clone();
    assert_ne!(path, source);
    assert!(path.is_file());
    rt.update(|s, _| s.history(false));
    drain(&mut rt);
    assert!(rt.state.files.dependencies.recordings.is_empty());
    assert!(rt.state.files.ready());
    rt.update(|s, _| s.history(true));
    drain(&mut rt);
    assert_eq!(rt.state.files.dependencies.recordings[&id], path);

    let second = Node::new(NodeKind::Instrument, "Layer", 120., 0.);
    let other = second.id;
    fs::remove_file(&path).unwrap();
    rt.update(|s, _| {
        assert!(s.apply(Command::Compound(vec![
            Command::AddNode(second),
            Command::SetRecordings(other, vec![id], vec![]),
        ])));
    });
    drain(&mut rt);
    assert!(!rt.state.files.ready());
    assert!(rt.find("file-dependencies").is_some());
    assert_eq!(rt.state.files.dependencies.issues[0].nodes, [first, other]);
    assert!(
        rt.elements()
            .iter()
            .any(|e| e.text.as_deref().is_some_and(|s| s.contains("Lead, Layer")))
    );
    click(&mut rt, &format!("locate-{id}"));
    rt.resolve_file_dialog(Some(source)).unwrap();
    drain(&mut rt);
    assert!(rt.state.files.ready());
    assert_eq!(rt.state.files.dependencies.recordings[&id], path);
    assert!(path.is_file());

    fs::remove_file(&path).unwrap();
    rt.update(|s, _| {
        s.check_dependencies(true);
        s.history(false);
    });
    drain(&mut rt);
    assert_eq!(rt.state.files.dependencies.issues[0].nodes, [first]);
}

fn missing_vst_instrument() -> (Runtime<Workspace>, Id) {
    use diva_domain::{VstBus, VstInstrument};
    let (mut rt, id) = draft();
    rt.update(|s, _| {
        assert!(s.apply(Command::BindVstInstrument(
            id,
            VstInstrument {
                outputs: vec![VstBus {
                    id: Id::new(),
                    index: 0,
                    name: "Stereo".into(),
                    channels: 2,
                    arrangement: 3,
                }],
            },
            Box::new(Requirement {
                kind: "VST3".into(),
                name: "Missing".into(),
                vendor: "Example".into(),
                version: "3".into(),
                product_id: "11223344556677889900112233445566".into(),
                nodes: vec![id],
                state: Some("saved".into()),
            }),
        )));
    });
    drain(&mut rt);
    (rt, id)
}

#[test]
fn open_and_crash_recovery_check_the_active_vst3_scan_before_installing_a_document() {
    use std::sync::Arc;
    let (rt, _) = missing_vst_instrument();
    let mut project = rt.state.project().clone();
    let req = &project.requirements[0];
    // A different version gives a specific resolution result without loading
    // native code in the Rust test runner's worker thread.
    let scan = Arc::new(diva_vst3::Scan {
        classes: vec![diva_vst3::Installed {
            module: "/missing/Example.vst3".into(),
            class: diva_vst3::Class {
                id: req.product_id.clone(),
                name: req.name.clone(),
                vendor: req.vendor.clone(),
                version: "4".into(),
                subcategories: vec!["Instrument".into()],
                sample32: true,
                buses: vec![],
            },
        }],
        failures: vec![],
    });
    for interrupted in [false, true] {
        let dir = tempdir().unwrap();
        let state = dir.path().join("Recovery");
        let mut files = ProjectFiles::scratch();
        files.save_as(&project, dir.path(), "Take").unwrap();
        if interrupted {
            let session = diva_storage::Recovery::start(&state, &files, project.id).unwrap();
            project.name = "Recovered kit".into();
            files.autosave(&project, 100, || false).unwrap();
            drop(session);
        }
        let mut rt = run_workspace();
        rt.update(|s, tx| {
            s.files.project.set_vst_scan(scan.clone());
            s.files.recovery.directory = Some(state);
            s.change(Change::Open(files.root().unwrap().to_owned()), tx);
        });
        drain(&mut rt);
        assert_eq!(rt.state.project().name, project.name);
        assert_eq!(rt.state.session.is_dirty(), interrupted);
        let reason = &rt.state.files.dependencies.issues[0].reason;
        assert!(
            reason.contains("version 3 required, 4 installed"),
            "interrupted={interrupted}, {reason}"
        );
        assert!(Arc::ptr_eq(&scan, rt.state.files.project.vst_scan()));
    }
}

#[test]
fn missing_vst_instruments_offer_an_explicit_scan_and_disabled_ones_do_not_block() {
    let (mut rt, id) = missing_vst_instrument();
    assert!(!rt.state.files.ready());
    assert!(rt.find("file-scan-vst3").is_some());
    assert_eq!(rt.state.files.dependencies.issues[0].nodes, [id]);
    click(&mut rt, "file-close");
    click(&mut rt, &format!("vst-toggle-{id}"));
    drain(&mut rt);
    assert!(rt.state.files.ready());
    assert!(rt.state.files.dependencies.instruments.is_empty());
    assert!(rt.state.project().node(id).unwrap().disabled);
    let disabled = rt.state.session.snapshot();
    click(&mut rt, &format!("vst-toggle-{id}"));
    drain(&mut rt);
    assert_eq!(rt.state.session.snapshot(), disabled);
    assert!(rt.state.files.ready());
    assert!(
        rt.state
            .notice
            .as_deref()
            .is_some_and(|text| text.contains("not installed"))
    );
    click(&mut rt, "undo");
    drain(&mut rt);
    assert!(!rt.state.files.ready());
    assert!(rt.find("file-scan-vst3").is_some());
    assert_eq!(
        rt.state.project().requirements[0].state.as_deref(),
        Some("saved")
    );
}

#[test]
fn missing_vst_nodes_offer_individual_recovery_from_the_dependency_panel() {
    use diva_domain::{VstEffect, VstEffectBus};

    let (mut rt, instrument) = missing_vst_instrument();
    let node = Node::new(NodeKind::VstEffect, "Insert", 550., 48.);
    let effect = node.id;
    let bus = |name: &str| VstEffectBus {
        index: 0,
        name: name.into(),
        channels: 2,
        arrangement: 3,
    };
    rt.update(|s, _| {
        assert!(s.apply(Command::Compound(vec![
            Command::AddNode(node),
            Command::BindVstEffect(
                effect,
                VstEffect {
                    input: bus("Input"),
                    output: bus("Output"),
                },
                Box::new(Requirement {
                    kind: "VST3".into(),
                    product_id: "22334455667788990011223344556677".into(),
                    vendor: "Example FX".into(),
                    name: "Missing processor".into(),
                    version: "2.1".into(),
                    nodes: vec![effect],
                    state: Some("effect state".into()),
                }),
            ),
        ])));
    });
    drain(&mut rt);
    let initial = rt.state.session.snapshot();
    let missing = &rt.state.files.dependencies.issues;
    assert_eq!(missing.len(), 2);
    assert_eq!(missing[1].nodes, [effect]);
    assert!(
        missing[1]
            .expected
            .contains("Missing processor · Example FX")
    );
    assert_eq!(missing[1].version, "2.1");

    click(&mut rt, &format!("dependency-replace-{effect}"));
    assert!(rt.find("vst-replacement-library").is_some());
    assert!(rt.find("import-sfz").is_none());
    key(&mut rt, Key::Escape, Mods::NONE);
    assert!(rt.find("file-dependencies").is_some());
    assert_eq!(rt.state.session.snapshot(), initial);

    for id in [effect, instrument] {
        click(&mut rt, &format!("dependency-disable-{id}"));
        drain(&mut rt);
        let mut original = initial.node(id).unwrap().clone();
        original.disabled = true;
        assert_eq!(*rt.state.project().node(id).unwrap(), original);
    }
    assert!(rt.state.files.ready());
    assert_eq!(rt.state.project().requirements, initial.requirements);
    assert_eq!(rt.state.project().connections, initial.connections);
    assert_eq!(rt.state.project().curves, initial.curves);
    let disabled = rt.state.session.snapshot();

    click(&mut rt, &format!("dependency-enable-{effect}"));
    assert!(rt.find("file-error").is_some());
    assert_eq!(rt.state.session.snapshot(), disabled);
    assert!(rt.state.files.ready());
}

#[test]
fn missing_vst_replacement_does_not_change_sound_picker_scope_or_enabled_state() {
    use diva_domain::SynthPreset;
    use diva_vst3::{Bus, Class, Direction, Installed, Media, Scan};
    use std::sync::Arc;

    let (mut rt, affected) = missing_vst_instrument();
    click(&mut rt, "file-close");
    let new_class = "22334455667788990011223344556677";
    let audio = |direction, name: &str| Bus {
        media: Media::Audio,
        direction,
        index: 0,
        name: name.into(),
        channels: 2,
        arrangement: Some(3),
        auxiliary: false,
        default_active: true,
        control_voltage: false,
    };
    let scan = Arc::new(Scan {
        classes: vec![Installed {
            module: "/missing/Hybrid.vst3".into(),
            class: Class {
                id: new_class.into(),
                name: "Recovery Probe".into(),
                vendor: "Example".into(),
                version: "1".into(),
                subcategories: vec!["Instrument".into(), "Fx".into()],
                sample32: true,
                buses: vec![
                    Bus {
                        media: Media::Event,
                        direction: Direction::Input,
                        index: 0,
                        name: "Notes".into(),
                        channels: 16,
                        arrangement: None,
                        auxiliary: false,
                        default_active: true,
                        control_voltage: false,
                    },
                    audio(Direction::Input, "Input"),
                    audio(Direction::Output, "Output"),
                ],
            },
        }],
        failures: vec![],
    });
    let ordinary = Node::new(NodeKind::Instrument, "Synth", 550., 48.);
    let ordinary_id = ordinary.id;
    rt.update(|s, tx| {
        assert_eq!(s.files.registry.set_vst_plugins(&scan), 2);
        s.files.project.set_vst_scan(scan);
        assert!(s.apply(Command::AddNode(ordinary)));
        s.open_sound_library(ordinary_id, tx);
    });
    rt.frame(0.);
    key(&mut rt, Key::Text("Pulse Lead".into()), Mods::NONE);
    assert!(rt.find("synth-pulse-lead").is_some());
    key(&mut rt, Key::Enter, Mods::NONE);
    assert_eq!(
        rt.state.project().node(ordinary_id).unwrap().synth,
        Some(SynthPreset::PulseLead)
    );

    rt.update(|s, tx| {
        s.return_to_dependencies();
        tx.instant();
    });
    rt.frame(0.);
    let before = rt.state.session.snapshot();
    let revision = rt.state.session.revision();
    click(&mut rt, &format!("dependency-replace-{affected}"));
    key(&mut rt, Key::Text("Pulse Lead".into()), Mods::NONE);
    assert!(rt.find("synth-pulse-lead").is_none());
    click(&mut rt, "library-clear");
    key(&mut rt, Key::Text("Recovery Probe".into()), Mods::NONE);
    assert!(rt.find(&format!("vst3-{new_class}")).is_some());
    assert!(rt.find(&format!("vst3-effect-{new_class}")).is_none());
    key(&mut rt, Key::Enter, Mods::NONE);
    assert!(rt.find("file-error").is_some());
    assert_eq!(rt.state.session.snapshot(), before);
    assert_eq!(rt.state.session.revision(), revision);
    assert!(!rt.state.project().node(affected).unwrap().disabled);
}
