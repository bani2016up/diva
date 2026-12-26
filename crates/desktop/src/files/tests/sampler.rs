use super::*;
use crate::tests::{add_at, click, key};
use diva_domain::{Id, Node, SampleLayer};
use rune::{Key, Mods};
use std::path::{Path, PathBuf};
use tempfile::tempdir;

fn sources() -> [PathBuf; 2] {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/sounds");
    [
        dir.join("studio-kit/samples/ClosedHiHat01-01.wav"),
        dir.join("upright-piano/samples/C8vL.flac"),
    ]
}

fn draft() -> (Runtime<Workspace>, Id) {
    let mut rt = run_workspace();
    let node = add_at(&mut rt, "sampler", 370., 320.);
    let master = rt.state.project().master().id;
    click(&mut rt, &format!("out-{node}-Out"));
    click(&mut rt, &format!("in-{master}-0"));
    assert_eq!(rt.state.project().connections.len(), 1);
    click(&mut rt, &format!("fit-node-{node}"));
    (rt, node)
}

fn import(rt: &mut Runtime<Workspace>, node: Id, paths: Vec<PathBuf>) {
    click(rt, &format!("sampler-import-{node}"));
    rt.resolve_file_dialog_files(Some(paths)).unwrap();
    drain(rt);
}

fn layers(rt: &Runtime<Workspace>, node: Id) -> &[SampleLayer] {
    rt.state.project().node(node).unwrap().layers()
}

#[test]
fn sampler_collects_multiple_files_in_one_undo_and_reuses_them_in_independent_layers() {
    let (mut rt, node) = draft();
    let before = rt.state.session.snapshot();
    import(&mut rt, node, sources().into());
    let both = rt.state.session.snapshot();
    assert_eq!(both.assets.len(), 2, "{:?}", rt.state.notice);
    assert_eq!(layers(&rt, node).len(), 2);
    for layer in layers(&rt, node) {
        let info = rt.state.files.dependencies.waveforms[&layer.recording].info;
        assert_eq!((layer.start, layer.end), (0, info.frames));
    }
    let a = layers(&rt, node)[0].clone();
    let b = layers(&rt, node)[1].clone();
    click(&mut rt, "undo");
    drain(&mut rt);
    assert_eq!(rt.state.session.snapshot(), before);
    assert!(rt.state.files.dependencies.waveforms.is_empty());
    click(&mut rt, "redo");
    drain(&mut rt);
    assert_eq!(rt.state.session.snapshot(), both);
    assert_eq!(rt.state.files.dependencies.waveforms.len(), 2);
    click(&mut rt, &format!("sampler-add-{node}"));
    click(&mut rt, &format!("sampler-use-{}", a.recording));
    drain(&mut rt);
    let c = layers(&rt, node)[2].clone();
    assert_eq!(rt.state.project().assets.len(), 2);
    assert_ne!(a.id, c.id);
    assert_eq!(a.recording, c.recording);
    click(&mut rt, &format!("sampler-replace-{node}"));
    click(&mut rt, &format!("sampler-use-{}", b.recording));
    drain(&mut rt);
    let replaced = &layers(&rt, node)[2];
    assert_eq!(replaced.id, c.id);
    assert_eq!((replaced.recording, replaced.end), (b.recording, b.end));
    click(&mut rt, &format!("sampler-delete-{node}"));
    drain(&mut rt);
    assert_eq!(rt.state.session.snapshot(), both);
    click(&mut rt, &format!("sampler-layers-{node}"));
    click(&mut rt, &format!("sampler-layer-{}", a.id));
    click(&mut rt, &format!("sampler-delete-{node}"));
    drain(&mut rt);
    assert_eq!(layers(&rt, node), &[b]);
    assert_eq!(rt.state.files.dependencies.waveforms.len(), 1);
    assert!(
        !rt.state
            .files
            .dependencies
            .waveforms
            .contains_key(&a.recording)
    );
    click(&mut rt, "undo");
    drain(&mut rt);
    assert_eq!(rt.state.session.snapshot(), both);
    assert_eq!(rt.state.files.dependencies.waveforms.len(), 2);
}

#[test]
fn sampler_failed_batch_cancel_and_failed_replacement_preserve_the_old_layer_and_audio() {
    let (mut rt, node) = draft();
    let [a, b] = sources();
    import(&mut rt, node, vec![a]);
    let before = rt.state.session.snapshot();
    let dir = tempdir().unwrap();
    let bad = dir.path().join("broken.wav");
    std::fs::write(&bad, b"RIFF").unwrap();
    import(&mut rt, node, vec![b.clone(), bad.clone()]);
    assert_eq!(rt.state.session.snapshot(), before);
    assert!(
        rt.state
            .notice
            .as_deref()
            .unwrap()
            .contains("Import failed")
    );
    click(&mut rt, "dismiss-notice");
    for (answer, failed) in [(None, false), (Some(bad), true), (Some(b), false)] {
        let cancelled = answer.is_none();
        click(&mut rt, &format!("sampler-replace-{node}"));
        click(&mut rt, "sampler-replace-file");
        rt.resolve_file_dialog(answer).unwrap();
        drain(&mut rt);
        assert_eq!(rt.state.notice.is_some(), failed);
        if cancelled || failed {
            assert_eq!(rt.state.session.snapshot(), before);
            if failed {
                assert!(
                    rt.state
                        .notice
                        .as_deref()
                        .unwrap()
                        .contains("Import failed")
                );
                click(&mut rt, "dismiss-notice");
            }
        }
        assert!(rt.state.files.ready());
        assert_eq!(rt.state.files.dependencies.render_paths().len(), 1);
    }
    let old = &before.node(node).unwrap().layers()[0];
    let new = &layers(&rt, node)[0];
    assert_eq!(new.id, old.id);
    assert_ne!(new.recording, old.recording);
    click(&mut rt, "undo");
    drain(&mut rt);
    assert_eq!(rt.state.session.snapshot(), before);
}

#[test]
fn sampler_missing_take_survives_another_import_and_can_be_located() {
    let [a, b] = sources();
    let dir = tempdir().unwrap();
    let (mut original, node) = draft();
    import(&mut original, node, vec![a.clone()]);
    let missing = original.state.project().assets[0].clone();
    let mut files = original.state.files.project.clone();
    files
        .save_as(original.state.project(), dir.path(), "Unresolved")
        .unwrap();
    let root = files.root().unwrap();
    std::fs::remove_file(root.join(&missing.path)).unwrap();
    let mut rt = run_workspace();
    key(
        &mut rt,
        Key::Command('o'),
        Mods {
            cmd: true,
            ..Mods::NONE
        },
    );
    rt.resolve_file_dialog(Some(root.into())).unwrap();
    drain(&mut rt);
    click(&mut rt, "file-close");
    click(&mut rt, &format!("fit-node-{node}"));
    assert!(!rt.state.files.ready());
    assert!(rt.find(&format!("sampler-missing-{node}")).is_some());
    assert!(rt.find(&format!("sampler-wave-{node}")).is_none());
    import(&mut rt, node, vec![b]);
    assert_eq!(layers(&rt, node).len(), 2, "{:?}", rt.state.notice);
    assert_eq!(rt.state.files.dependencies.issues.len(), 1);
    assert!(!rt.state.files.ready());
    click(&mut rt, &format!("locate-{}", missing.id));
    rt.resolve_file_dialog(Some(a)).unwrap();
    drain(&mut rt);
    assert!(rt.state.files.ready());
    assert_eq!(rt.state.files.dependencies.render_paths().len(), 2);
}

#[test]
fn sampler_file_checks_follow_binding_and_region_validity_across_history() {
    let mut rt = run_workspace();
    let node = Node::sampler("Recovered", 100., 100.);
    let id = node.id;
    let (asset, info) = rt
        .state
        .files
        .project
        .collect_recording_with_info(&sources()[0])
        .unwrap();
    let mut layer = SampleLayer::new(asset.id, info.frames + 1);
    rt.update(|s, _| {
        assert!(s.apply(Command::Compound(vec![
            Command::AddNode(Node::sampler("Other", 20., 20.)),
            Command::AddNode(node),
            Command::AddSampleLayer(id, layer.clone(), Some(asset))
        ])));
    });
    drain(&mut rt);
    assert!(
        !rt.state.files.ready(),
        "An out-of-file region must block Play"
    );
    assert_eq!(rt.state.files.dependencies.waveforms.len(), 1);
    click(&mut rt, "file-close");
    click(&mut rt, &format!("fit-node-{id}"));
    click(&mut rt, &format!("sampler-full-{id}"));
    layer.end = info.frames;
    drain(&mut rt);
    assert!(
        rt.state.files.ready(),
        "The corrected range must clear the block"
    );
    layer.start = 1;
    rt.update(|s, _| {
        assert!(s.apply(Command::EditSampleLayer(id, layer, None)));
    });
    assert!(
        rt.state.files.ready(),
        "Moving a valid marker must not reopen files"
    );
    click(&mut rt, "undo");
    click(&mut rt, "undo");
    drain(&mut rt);
    assert!(!rt.state.files.ready());
}

fn set(rt: &mut Runtime<Workspace>, id: Id, field: &str, value: &str) {
    click(rt, &format!("sampler-{field}-{id}"));
    assert!(rt.find("prompt-field").is_some(), "{field}");
    crate::tests::enter(rt, value);
}

fn select(rt: &mut Runtime<Workspace>, node: Id, layer: Id) {
    click(rt, &format!("sampler-layers-{node}"));
    click(rt, &format!("sampler-layer-{layer}"));
}

#[test]
fn sampler_authors_all_four_zones_and_exact_boundary_values_from_the_canvas() {
    let (mut rt, node) = draft();
    let [a, b] = sources();
    import(&mut rt, node, vec![a.clone(), b.clone(), a, b]);
    let ids = layers(&rt, node).iter().map(|l| l.id).collect::<Vec<_>>();
    for (i, key) in ids.iter().enumerate() {
        select(&mut rt, node, *key);
        let lower = i < 2;
        set(&mut rt, node, "root", if lower { "48" } else { "72" });
        if lower {
            set(&mut rt, node, "key-high", "59");
        } else {
            set(&mut rt, node, "key-low", "60");
        }
        if i % 2 == 0 {
            set(&mut rt, node, "velocity-high", "63");
        } else {
            set(&mut rt, node, "velocity-low", "64");
        }
        assert!(rt.state.files.ready());
    }
    for (index, (pitch, velocity)) in [(59, 63), (59, 64), (60, 63), (60, 64)]
        .into_iter()
        .enumerate()
    {
        let hits = layers(&rt, node)
            .iter()
            .filter(|l| l.matches(pitch, velocity))
            .collect::<Vec<_>>();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].id, ids[index]);
        assert_eq!(hits[0].root, if pitch < 60 { 48 } else { 72 });
    }
    let before = rt.state.session.snapshot();
    for (field, bad) in [
        ("root", "128"),
        ("velocity-low", "0"),
        ("key-high", "59"),
        ("velocity-high", "63"),
    ] {
        set(&mut rt, node, field, bad);
        assert_eq!(rt.state.session.snapshot(), before);
        assert!(rt.state.notice.is_some(), "{field}");
        click(&mut rt, "dismiss-notice");
    }
    click(&mut rt, "undo");
    assert_eq!(layers(&rt, node)[3].velocity, [1, 127]);
    click(&mut rt, "redo");
    assert_eq!(rt.state.session.snapshot(), before);
}

#[test]
fn sampler_editing_one_instance_leaves_another_using_the_same_recording_unchanged() {
    use crate::tests::at;
    use diva_domain::{Param, Target};
    let (mut rt, first) = draft();
    import(&mut rt, first, vec![sources()[0].clone()]);
    let saved = layers(&rt, first)[0].clone();
    let second = add_at(&mut rt, "sampler", 860., 300.);
    click(&mut rt, &format!("fit-node-{second}"));
    click(&mut rt, &format!("sampler-add-{second}"));
    click(&mut rt, &format!("sampler-use-{}", saved.recording));
    drain(&mut rt);
    let id = layers(&rt, second)[0].id;
    let base = rt.state.session.snapshot();
    set(&mut rt, second, "root", "42");
    for key in SampleLayer::PARAMS {
        let target = Target::Layer(second, id, key);
        let old = rt.state.value(target);
        let control = crate::controls::control_id("node", target);
        at(&mut rt, &control, (0.2, 0.5), (0.5, 0.), true);
        assert_eq!(rt.state.value(target), old);
        at(&mut rt, &control, (0.2, 0.5), (0.5, 0.), false);
        assert_ne!(rt.state.value(target), old);
        let (x, y) = rt.find(&control).unwrap();
        rt.secondary_down(x, y);
        rt.secondary_up(x, y);
        rt.frame(0.);
        assert!(rt.state.project().curve(target).is_some());
        click(&mut rt, "undo");
        assert!(rt.state.project().curve(target).is_none());
    }
    assert_eq!(layers(&rt, first), &[saved]);
    assert_eq!(layers(&rt, second)[0].root, 42);
    assert_eq!(rt.state.project().assets.len(), 1);
    assert_eq!(rt.state.value(Target::Node(second, Param::Pan)), 0.);
    for _ in 0..5 {
        click(&mut rt, "undo");
    }
    assert_eq!(rt.state.session.snapshot(), base);
}

#[test]
fn sampler_range_drags_set_inclusive_endpoints_and_cancel_without_history() {
    use crate::tests::at;
    let (mut rt, node) = draft();
    import(&mut rt, node, vec![sources()[0].clone()]);
    let base = rt.state.session.snapshot();
    let keys = format!("sampler-keys-{node}");
    let velocity = format!("sampler-velocity-{node}");
    let start = (59.5 / 128., 0.5);
    at(&mut rt, &keys, start, (1. / 128., 0.), true);
    assert_eq!(rt.state.session.snapshot(), base);
    at(&mut rt, &keys, start, (1. / 128., 0.), false);
    assert_eq!(layers(&rt, node)[0].keys, [59, 60]);
    at(
        &mut rt,
        &velocity,
        (63.5 / 127., 0.5),
        (-1. / 127., 0.),
        false,
    );
    assert_eq!(layers(&rt, node)[0].velocity, [63, 64]);
    click(&mut rt, "undo");
    click(&mut rt, "undo");
    assert_eq!(rt.state.session.snapshot(), base);
}

#[test]
fn sampler_waveform_selects_a_native_region_and_crossfaded_loop_in_one_gesture_each() {
    use crate::tests::{at, modifiers};
    use diva_domain::SampleLoop;
    let (mut rt, node) = draft();
    import(&mut rt, node, vec![sources()[0].clone()]);
    let wave = format!("sampler-wave-{node}");
    let base = rt.state.session.snapshot();
    let frames = layers(&rt, node)[0].end;
    assert!(frames > 1000);
    at(&mut rt, &wave, (0.2, 0.5), (0.6, 0.), true);
    assert_eq!(rt.state.session.snapshot(), base);
    at(&mut rt, &wave, (0.2, 0.5), (0.6, 0.), false);
    let at_frame = |x: f64| (frames as f64 * x).round() as u64;
    let layer = &layers(&rt, node)[0];
    assert_eq!((layer.start, layer.end), (at_frame(0.2), at_frame(0.8)));
    assert!(layer.loop_range.is_none());
    assert!(rt.find(&format!("sampler-region-{node}")).is_some());
    modifiers(&mut rt, Mods::SHIFT);
    at(&mut rt, &wave, (0.7, 0.5), (-0.4, 0.), false);
    modifiers(&mut rt, Mods::NONE);
    assert_eq!(
        layers(&rt, node)[0].loop_range,
        Some(SampleLoop {
            start: at_frame(0.3),
            end: at_frame(0.7),
            crossfade: 0
        })
    );
    assert!(rt.find(&format!("sampler-loop-range-{node}")).is_some());
    set(&mut rt, node, "fade", "37");
    assert_eq!(layers(&rt, node)[0].loop_range.unwrap().crossfade, 37);
    for _ in 0..3 {
        click(&mut rt, "undo");
    }
    assert_eq!(rt.state.session.snapshot(), base);
    assert!(rt.state.files.ready());
}

#[test]
fn sampler_exact_endpoints_keep_loops_in_region_and_reject_invalid_fades() {
    use diva_domain::SampleLoop;
    let (mut rt, node) = draft();
    import(&mut rt, node, vec![sources()[0].clone()]);
    let frames = layers(&rt, node)[0].end;
    set(&mut rt, node, "start", "23");
    set(&mut rt, node, "end", "501");
    click(&mut rt, &format!("sampler-loop-{node}"));
    assert!(
        rt.presented(&format!("sampler-loop-start-{node}"))
            .unwrap()
            .1
            > 0.95
    );
    set(&mut rt, node, "loop-start", "45");
    set(&mut rt, node, "loop-end", "225");
    set(&mut rt, node, "fade", "90");
    let layer = &layers(&rt, node)[0];
    assert_eq!((layer.start, layer.end), (23, 501));
    assert_eq!(
        layer.loop_range,
        Some(SampleLoop {
            start: 45,
            end: 225,
            crossfade: 90
        })
    );
    let before = rt.state.session.snapshot();
    for (field, bad) in [
        ("loop-start", "225"),
        ("loop-end", "502"),
        ("start", "501"),
        ("end", "0"),
        ("fade", "91"),
    ] {
        set(&mut rt, node, field, bad);
        assert!(rt.state.notice.is_some(), "{field}");
        assert_eq!(rt.state.session.snapshot(), before);
        click(&mut rt, "dismiss-notice");
    }
    set(&mut rt, node, "end", "144");
    assert_eq!(
        layers(&rt, node)[0].loop_range,
        Some(SampleLoop {
            start: 45,
            end: 144,
            crossfade: 49
        })
    );
    click(&mut rt, &format!("sampler-loop-{node}"));
    assert!(layers(&rt, node)[0].loop_range.is_none());
    click(&mut rt, &format!("sampler-full-{node}"));
    let layer = &layers(&rt, node)[0];
    assert_eq!((layer.start, layer.end), (0, frames));
    assert!(rt.state.files.ready());
}

#[test]
fn sampler_shows_every_layer_hit_and_explains_a_missing_route_to_master() {
    use diva_domain::MAX_SAMPLE_LAYERS;
    let mut rt = run_workspace();
    let node = add_at(&mut rt, "sampler", 370., 320.);
    click(&mut rt, &format!("fit-node-{node}"));
    import(&mut rt, node, vec![sources()[0].clone()]);
    let first = layers(&rt, node)[0].clone();
    let edits = (1..MAX_SAMPLE_LAYERS)
        .map(|_| Command::AddSampleLayer(node, SampleLayer::new(first.recording, first.end), None))
        .collect();
    rt.update(|s, _| {
        assert!(s.apply(Command::Compound(edits)));
    });
    drain(&mut rt);
    let ids = layers(&rt, node).iter().map(|l| l.id).collect::<Vec<_>>();
    rt.update(|s, _| {
        s.status.triggered_layers.extend(ids.iter().copied());
    });
    rt.frame(0.);
    for layer in ids {
        assert!(rt.find(&format!("sampler-hit-{layer}")).is_some());
    }
    click(&mut rt, &format!("sampler-audition-{node}"));
    assert!(rt.state.notice.as_deref().unwrap().contains("Master"));
    click(&mut rt, "dismiss-notice");
    let full = rt.state.session.snapshot();
    import(&mut rt, node, vec![sources()[1].clone()]);
    assert_eq!(rt.state.session.snapshot(), full);
    assert!(rt.state.notice.as_deref().unwrap().contains("64 layers"));
}

#[test]
fn sampler_flushes_layer_indicators_on_stop_pause_and_seek_before_the_next_poll() {
    let (mut rt, node) = draft();
    import(&mut rt, node, vec![sources()[0].clone()]);
    let layer = layers(&rt, node)[0].id;
    let hit = format!("sampler-hit-{layer}");
    for action in ["stop", "pause", "seek"] {
        rt.update(|s, tx| {
            s.status.playing = true;
            s.status.voices.insert(node, 1);
            s.status.triggered_layers.insert(layer);
            tx.instant();
        });
        rt.frame(0.);
        assert!(rt.find(&hit).is_some());
        if action == "seek" {
            rt.update(|s, tx| {
                s.seek(Time::ONE);
                tx.instant();
            });
            rt.frame(0.);
        } else {
            click(&mut rt, action);
        }
        assert!(rt.state.status.voices.is_empty());
        assert!(rt.state.status.triggered_layers.is_empty(), "{action}");
        assert!(rt.find(&hit).is_none(), "{action}");
    }
}

#[test]
fn sampler_decay_timing_menu_shares_an_exact_value_with_its_own_automation_row() {
    use crate::controls::control_id;
    use diva_domain::{Param, Target};
    let (mut rt, node) = draft();
    import(&mut rt, node, sources().into());
    let first = layers(&rt, node)[0].clone();
    let layer = layers(&rt, node)[1].id;
    let decay = Target::Layer(node, layer, Param::AmpDecay);
    let edit = control_id("node-timing", decay);
    let row = control_id("curve-timing", decay);
    for other in [Param::Sustain, Param::Tune, Param::LayerGain] {
        assert!(
            rt.find(&control_id(
                "node-timing",
                Target::Layer(node, layer, other)
            ))
            .is_none()
        );
    }
    rt.update(|s, tx| {
        assert!(s.apply(Command::SetTempo(128.)));
        tx.instant();
    });
    rt.frame(0.);
    assert!(rt.find(&edit).is_some(), "missing Decay timing button");
    click(&mut rt, &edit);
    assert!(rt.a11y_json().contains("1/16 · 117.1875 ms"));
    click(&mut rt, "division-1-16");
    assert_eq!(rt.state.value(decay), 117.1875);
    let (x, y) = rt.find(&edit).unwrap();
    rt.secondary_down(x, y);
    rt.secondary_up(x, y);
    rt.frame(0.);
    assert!(rt.state.project().curve(decay).unwrap().stepped());
    click(&mut rt, &row);
    click(&mut rt, "timing-free");
    assert!(!rt.state.project().synced(decay));
    rt.update(|s, tx| {
        assert!(s.apply(Command::SetTempo(64.)));
        tx.instant();
    });
    rt.frame(0.);
    assert_eq!(rt.state.value(decay), 117.1875);
    click(&mut rt, &edit);
    click(&mut rt, "timing-entry");
    crate::tests::enter(&mut rt, "95.123456789");
    assert_eq!(rt.state.value(decay), 95.123456789);
    click(&mut rt, "undo");
    assert_eq!(rt.state.value(decay), 117.1875);
    rt.update(|s, tx| {
        assert!(s.apply(Command::ResumeAutomation(Some(decay))));
        tx.instant();
    });
    rt.frame(0.);
    assert_eq!(rt.state.value(decay), 234.375);
    assert_eq!(layers(&rt, node)[0], first);
    assert!(rt.state.files.ready());
}
