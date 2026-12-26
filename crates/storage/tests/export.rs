#[path = "export/multiband.rs"]
mod multiband;
#[path = "export/phaser.rs"]
mod phaser;
#[path = "export/pitch_shifter.rs"]
mod pitch_shifter;
#[path = "export/utility.rs"]
mod utility;

use diva_domain::*;
use diva_storage::*;
use std::fs;
use std::path::Path;
use tempfile::tempdir;

#[path = "export/gate.rs"]
mod gate;

#[path = "export/grooves.rs"]
mod grooves;

struct Phrase {
    files: ProjectFiles,
    project: Project,
    instrument: Id,
}

fn phrase() -> Phrase {
    let src = tempdir().unwrap();
    let bank = src.path().join("Hit.sfz");
    fs::write(&bank, "<region> key=60 sample=Hit.wav").unwrap();
    let recording = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../assets/sounds/studio-kit/samples/ClosedHiHat01-01.wav");
    fs::copy(recording, src.path().join("Hit.wav")).unwrap();
    let mut files = ProjectFiles::scratch();
    let (patch, assets) = files.collect(&bank, "Kit", "1").unwrap();
    drop(src);
    let mut p = Project::new("Delivery");
    p.bpm = 120.;
    p.length = Time::bars(3);
    p.loop_range = LoopRange {
        enabled: false,
        start: Time::ZERO,
        end: Time::bars(2),
    };
    let osc = Node::new(NodeKind::Oscillator, "Hits", 0., 0.);
    let mut hit = Node::new(NodeKind::Instrument, "Sample", 0., 0.);
    hit.patch = Some(patch);
    hit.sync.remove(&Param::Attack);
    hit.controls.insert(Param::Attack, 0.);
    hit.controls.insert(Param::Pan, -100.);
    p.assets = assets;
    let mut pattern = Pattern::new("Hit", Time::ONE);
    pattern
        .notes
        .push(Note::new(60, Time::ZERO, Time::new(1, 8), 127));
    for bar in [0, 2] {
        p.placements
            .push(Placement::new(osc.id, &pattern, Time::bars(bar)));
    }
    p.patterns.push(pattern);
    p.connections.extend([
        Connection::new(&osc, Port::Out, &hit, 0),
        Connection::new(&hit, Port::Out, p.master(), 0),
    ]);
    let instrument = hit.id;
    p.nodes.extend([osc, hit]);
    p.validate().unwrap();
    Phrase {
        files,
        project: p,
        instrument,
    }
}

fn two_bars(project: &Project) -> ExportOptions {
    ExportOptions {
        start: Time::ZERO,
        end: Time::bars(2),
        ..ExportOptions::defaults(project, &[])
    }
}

fn word(data: &[u8], offset: usize) -> u16 {
    u16::from_le_bytes(data[offset..offset + 2].try_into().unwrap())
}

fn dword(data: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(data[offset..offset + 4].try_into().unwrap())
}

fn payload(data: &[u8]) -> &[u8] {
    assert_eq!(&data[0..4], b"RIFF");
    assert_eq!(dword(data, 4) as usize, data.len() - 8);
    assert_eq!(&data[8..16], b"WAVEfmt ");
    assert_eq!(word(data, 22), 2);
    let mut index = 12;
    while &data[index..index + 4] != b"data" {
        index += 8 + dword(data, index + 4) as usize;
    }
    assert_eq!(dword(data, index + 4) as usize, data.len() - index - 8);
    &data[index + 8..]
}

fn pcm24(bytes: &[u8]) -> i32 {
    i32::from_le_bytes([0, bytes[0], bytes[1], bytes[2]]) >> 8
}

#[test]
fn defaults_use_selection_including_gaps_then_enabled_loop_then_song() {
    let mut phrase = phrase();
    let p = &mut phrase.project;
    let full = ExportOptions::defaults(p, &[]);
    assert_eq!((full.start, full.end), (Time::ZERO, p.length));
    assert_eq!(
        (full.rate, full.format, full.tail_seconds, full.normalize),
        (48_000, WaveFormat::Pcm24, 0., false)
    );
    p.loop_range.enabled = true;
    p.loop_range.start = Time::ONE;
    let looped = ExportOptions::defaults(p, &[]);
    assert_eq!((looped.start, looped.end), (Time::ONE, Time::bars(2)));
    let selected = ExportOptions::defaults(p, &[p.placements[1].id, p.placements[0].id]);
    assert_eq!((selected.start, selected.end), (Time::ZERO, p.length));
}

#[test]
fn exported_pcm_and_float_samples_match_the_isolated_renderer_at_both_rates() {
    let Phrase { files, project, .. } = phrase();
    let dir = tempdir().unwrap();
    let dependencies = files.check(&project);
    for (rate, format, bits) in [
        (48_000, WaveFormat::Pcm24, 24),
        (44_100, WaveFormat::Pcm16, 16),
        (48_000, WaveFormat::Float32, 32),
    ] {
        let target = dir.path().join(format!("{bits}.wav"));
        let options = ExportOptions {
            rate,
            format,
            ..two_bars(&project)
        };
        let mut last = 0.;
        let report = files
            .export(
                &project,
                &target,
                &options,
                ExportConsent::default(),
                |progress| {
                    assert!(progress >= last && progress <= 1.);
                    last = progress;
                    true
                },
            )
            .unwrap();
        assert_eq!(last, 1.);
        assert_eq!(report.frames, 4 * u64::from(rate));
        assert_eq!(report.gain, 1.);
        let data = fs::read(&target).unwrap();
        let samples = payload(&data);
        assert_eq!(word(&data, 20), if bits == 32 { 3 } else { 1 });
        assert_eq!(word(&data, 34), bits);
        assert_eq!(dword(&data, 24), rate);
        assert_eq!(dword(&data, 28), rate * u32::from(bits / 4));
        assert_eq!(word(&data, 32), bits / 4);
        assert_eq!(samples.len(), report.frames as usize * (bits as usize / 4));
        let mut expected = diva_engine::Offline::new(
            &project,
            &dependencies.paths,
            rate,
            Time::ZERO,
            Time::bars(2),
            0.,
        )
        .unwrap();
        let mut original = vec![[0f32; 2]; report.frames as usize];
        assert_eq!(expected.read(&mut original).unwrap(), original.len());
        assert_eq!(expected.peak(), report.peak);
        assert!(original[..1000].iter().any(|frame| frame[0].abs() > 0.001));
        assert!(original.iter().all(|frame| frame[1].abs() < 1e-5));
        for (&value, bytes) in original
            .iter()
            .flatten()
            .zip(samples.chunks_exact(bits as usize / 8))
        {
            match format {
                WaveFormat::Pcm16 => assert_eq!(
                    i16::from_le_bytes(bytes.try_into().unwrap()),
                    (value * 32768.).round() as i16
                ),
                WaveFormat::Pcm24 => assert_eq!(pcm24(bytes), (value * 8_388_608.).round() as i32),
                WaveFormat::Float32 => {
                    assert_eq!(f32::from_le_bytes(bytes.try_into().unwrap()), value)
                }
            }
        }
    }
}

#[test]
fn exclusive_export_boundary_omits_next_attack_but_keeps_delay_in_the_tail() {
    let Phrase {
        files,
        mut project,
        instrument,
    } = phrase();
    let dir = tempdir().unwrap();
    let target = dir.path().join("Tail.wav");
    let options = ExportOptions {
        tail_seconds: 0.5,
        ..two_bars(&project)
    };
    let report = files
        .export(
            &project,
            &target,
            &options,
            ExportConsent::default(),
            |_| true,
        )
        .unwrap();
    assert_eq!(report.frames, 216_000);
    let raw = fs::read(&target).unwrap();
    assert!(payload(&raw)[192_000 * 6..].iter().all(|&b| b == 0));
    let mut delay = Node::new(NodeKind::Effect(Effect::Delay), "Echo", 0., 0.);
    delay.sync.remove(&Param::Time);
    delay.controls.insert(Param::Time, 180.);
    delay.controls.insert(Param::Feedback, 0.);
    project.connections.pop();
    project.connections.push(Connection::new(
        project.node(instrument).unwrap(),
        Port::Out,
        &delay,
        0,
    ));
    project
        .connections
        .push(Connection::new(&delay, Port::Out, project.master(), 0));
    project.nodes.push(delay);
    project.patterns[0]
        .notes
        .push(Note::new(60, Time::new(63, 64), Time::new(1, 64), 127));
    let mut middle = Placement::new(project.nodes[1].id, &project.patterns[0], Time::ONE);
    middle.id = Id::new();
    project.placements.push(middle);
    let consent = ExportConsent {
        replace: true,
        ..Default::default()
    };
    files
        .export(&project, &target, &options, consent, |_| true)
        .unwrap();
    let raw = fs::read(&target).unwrap();
    let tail = &payload(&raw)[192_000 * 6..];
    assert!(
        tail[7100 * 6..7700 * 6]
            .as_chunks::<6>()
            .0
            .iter()
            .any(|frame| pcm24(frame).abs() > 10_000)
    );
}

#[test]
fn clipping_warns_before_replacement_float_preserves_overs_and_normalization_uses_one_gain() {
    let Phrase {
        files, mut project, ..
    } = phrase();
    let root = tempdir().unwrap();
    let target = root.path().join("Loud.wav");
    fs::write(&target, b"keep").unwrap();
    project.nodes[0].controls.insert(Param::Volume, 6.);
    project.nodes[2].controls.insert(Param::Volume, 6.);
    project.connections[1].controls.insert(Param::Send, 12.);
    let mut options = two_bars(&project);
    let mut consent = ExportConsent::default();
    assert!(matches!(
        files.export(&project, &target, &options, consent, |_| true),
        Err(StorageError::NeedsReplacement)
    ));
    consent.replace = true;
    let Err(StorageError::Clipping(peak)) =
        files.export(&project, &target, &options, consent, |_| true)
    else {
        panic!("expected clipping confirmation");
    };
    assert!(peak > 1.);
    assert_eq!(fs::read(&target).unwrap(), b"keep");
    consent.clipping = true;
    files
        .export(&project, &target, &options, consent, |_| true)
        .unwrap();
    let bytes = fs::read(&target).unwrap();
    assert!(
        payload(&bytes)
            .as_chunks::<3>()
            .0
            .iter()
            .any(|b| matches!(pcm24(b), -8_388_608 | 8_388_607))
    );
    options.format = WaveFormat::Float32;
    consent.clipping = false;
    let loud = files
        .export(&project, &target, &options, consent, |_| true)
        .unwrap();
    let data = fs::read(&target).unwrap();
    let before: Vec<_> = payload(&data)
        .as_chunks::<4>()
        .0
        .iter()
        .map(|&b| f32::from_le_bytes(b))
        .collect();
    assert_eq!(
        loud.peak,
        before.iter().copied().map(f32::abs).fold(0., f32::max)
    );
    assert!(loud.peak > 1.);
    options.normalize = true;
    let normalized = files
        .export(&project, &target, &options, consent, |_| true)
        .unwrap();
    assert!((normalized.peak * normalized.gain - 10f32.powf(-0.05)).abs() < 1e-6);
    let data = fs::read(&target).unwrap();
    for (expected, &encoded) in before
        .into_iter()
        .zip(payload(&data).as_chunks::<4>().0.iter())
    {
        assert!((expected * normalized.gain - f32::from_le_bytes(encoded)).abs() < 1e-6);
    }
}

#[test]
fn silence_requires_consent_and_cancellation_does_not_replace_the_destination() {
    let Phrase { files, project, .. } = phrase();
    let dir = tempdir().unwrap();
    let target = dir.path().join("Output.wav");
    fs::write(&target, b"prior audio").unwrap();
    let mut consent = ExportConsent {
        replace: true,
        ..Default::default()
    };
    let mut options = ExportOptions {
        normalize: true,
        ..two_bars(&project)
    };
    for stop in [0., 0.35, 0.97] {
        assert!(matches!(
            files.export(&project, &target, &options, consent, |v| v < stop),
            Err(StorageError::Cancelled)
        ));
        assert_eq!(fs::read(&target).unwrap(), b"prior audio");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }
    options.start = Time::ONE;
    assert!(matches!(
        files.export(&project, &target, &options, consent, |_| true),
        Err(StorageError::Silent)
    ));
    assert_eq!(fs::read(&target).unwrap(), b"prior audio");
    consent.silence = true;
    let silent = files
        .export(&project, &target, &options, consent, |_| true)
        .unwrap();
    assert_eq!((silent.gain, silent.peak), (1., 0.));
    assert!(payload(&fs::read(&target).unwrap()).iter().all(|&b| b == 0));
}

#[test]
fn invalid_bounds_rates_sizes_or_dependencies_are_rejected_before_render_or_publication() {
    let Phrase {
        files, mut project, ..
    } = phrase();
    let dir = tempdir().unwrap();
    let target = dir.path().join("Invalid.wav");
    let base = two_bars(&project);
    for options in [
        ExportOptions {
            end: Time::ZERO,
            ..base
        },
        ExportOptions {
            start: Time::bars(-1),
            ..base
        },
        ExportOptions {
            end: Time::bars(4),
            ..base
        },
        ExportOptions {
            start: Time::bars(3),
            ..base
        },
        ExportOptions {
            rate: 96_000,
            ..base
        },
        ExportOptions {
            tail_seconds: f64::NAN,
            ..base
        },
        ExportOptions {
            tail_seconds: -1.,
            ..base
        },
        ExportOptions {
            tail_seconds: 30.001,
            ..base
        },
    ] {
        assert!(
            files
                .export(
                    &project,
                    &target,
                    &options,
                    ExportConsent::default(),
                    |_| true
                )
                .is_err()
        );
    }
    project.length = Time::bars(10_000_000);
    let huge = ExportOptions::defaults(&project, &[]);
    assert!(matches!(
        files.export(
            &project,
            &target,
            &huge,
            ExportConsent::default(),
            |_| panic!("rendered oversized RIFF")
        ),
        Err(StorageError::TooLarge)
    ));
    project.requirements.push(Requirement {
        kind: "VST3".into(),
        vendor: "Vendor".into(),
        product_id: "123".into(),
        name: "Missing".into(),
        version: "1".into(),
        nodes: vec![project.nodes[2].id],
        state: None,
    });
    assert!(matches!(
        files.export(&project, &target, &base, ExportConsent::default(), |_| true),
        Err(StorageError::Unresolved(_))
    ));
    assert!(fs::read_dir(dir.path()).unwrap().next().is_none());
}

#[test]
fn export_never_replaces_the_project_manifest_or_collected_sample() {
    let Phrase {
        mut files, project, ..
    } = phrase();
    let parent = tempdir().unwrap();
    files.save_as(&project, parent.path(), "Safe").unwrap();
    let root = files.root().unwrap();
    let options = two_bars(&project);
    let consent = ExportConsent {
        replace: true,
        ..Default::default()
    };
    let asset = project
        .assets
        .iter()
        .find(|a| a.kind == AssetKind::Sample)
        .unwrap();
    for path in [root.join("project.diva.json"), root.join(&asset.path)] {
        let original = fs::read(&path).unwrap();
        assert!(
            files
                .export(&project, &path, &options, consent, |_| true)
                .is_err()
        );
        assert_eq!(fs::read(path).unwrap(), original);
    }
}

#[test]
fn staged_files_are_protected_from_export() {
    let Phrase {
        files,
        project,
        instrument,
    } = phrase();
    let options = two_bars(&project);
    let consent = ExportConsent {
        replace: true,
        ..Default::default()
    };
    let staged = files.check(&project).paths[&instrument].clone();
    let staged_bytes = fs::read(&staged).unwrap();
    assert!(
        files
            .export(&project, &staged, &options, consent, |_| true)
            .is_err()
    );
    assert_eq!(fs::read(staged).unwrap(), staged_bytes);
}

#[test]
fn case_aliases_of_the_project_are_protected_from_export() {
    let Phrase {
        mut files, project, ..
    } = phrase();
    let options = two_bars(&project);
    let consent = ExportConsent {
        replace: true,
        ..Default::default()
    };
    let parent = tempdir().unwrap();
    files.save_as(&project, parent.path(), "Current").unwrap();
    let manifest = files.root().unwrap().join("PROJECT.DIVA.JSON");
    if manifest.exists() {
        let expected = fs::read(&manifest).unwrap();
        assert!(
            files
                .export(&project, &manifest, &options, consent, |_| true)
                .is_err()
        );
        assert_eq!(fs::read(manifest).unwrap(), expected);
    }
}

#[test]
fn the_suggested_export_is_portable_and_cannot_escape_through_the_project_name_or_a_link() {
    use std::os::unix::fs::symlink;
    let mut song = phrase();
    let dir = tempdir().unwrap();
    assert_eq!(
        song.files.suggested_wav(&song.project),
        Path::new("Delivery.wav")
    );
    song.files
        .save_as(&song.project, dir.path(), "Portable")
        .unwrap();
    let root = song.files.root().unwrap();
    let target = song.files.suggested_wav(&song.project);
    assert_eq!(target, root.join("Exports/Delivery.wav"));
    let options = two_bars(&song.project);
    let cancel = song.files.export(
        &song.project,
        &target,
        &options,
        ExportConsent::default(),
        |_| false,
    );
    assert!(matches!(cancel, Err(StorageError::Cancelled)));
    assert!(!root.join("Exports").exists());
    song.files
        .export(
            &song.project,
            &target,
            &options,
            ExportConsent::default(),
            |_| true,
        )
        .unwrap();
    assert!(target.is_file());
    song.project.name = "../Elsewhere/Take:2".into();
    let safe = song.files.suggested_wav(&song.project);
    assert_eq!(safe.parent().unwrap(), root.join("Exports"));
    assert!(!safe.file_name().unwrap().to_string_lossy().contains(':'));
    fs::rename(root.join("Exports"), dir.path().join("Saved")).unwrap();
    let outside = tempdir().unwrap();
    symlink(outside.path(), root.join("Exports")).unwrap();
    let result = song.files.export(
        &song.project,
        &safe,
        &options,
        ExportConsent::default(),
        |_| true,
    );
    assert!(matches!(result, Err(StorageError::UnsafePath(_))));
    assert_eq!(fs::read_dir(outside.path()).unwrap().count(), 0);
}

#[test]
fn export_estimate_and_worker_share_the_same_duration_and_riff_limits() {
    let source = phrase();
    let mut options = two_bars(&source.project);
    assert_eq!(options.frames(&source.project).unwrap(), 192_000);
    options.tail_seconds = 0.5;
    assert_eq!(options.frames(&source.project).unwrap(), 216_000);
    options.tail_seconds = 0.;
    options.end = Time::new(1, 1_000_000);
    assert!(matches!(
        options.frames(&source.project),
        Err(StorageError::Invalid(_))
    ));
    let mut giant = source.project.clone();
    giant.length = Time::bars(1_000_000);
    options.end = giant.length;
    assert!(matches!(
        options.frames(&giant),
        Err(StorageError::TooLarge)
    ));
}

#[test]
fn legacy_eq_reopens_with_its_curves_and_new_bands_export_to_float_wav() {
    use Command::*;
    let parent = tempdir().unwrap();
    let Phrase {
        mut files,
        mut project,
        instrument,
    } = phrase();
    let eq = Node::new(NodeKind::Splitter, "Filter", 0., 0.);
    let id = eq.id;
    project.connections.pop();
    project.connections.extend([
        Connection::new(project.node(instrument).unwrap(), Port::Out, &eq, 0),
        Connection::new(&eq, Port::A, project.master(), 0),
    ]);
    project.nodes.push(eq);
    let mut session = Session::new(project).unwrap();
    let old = Target::Node(id, Param::HighShelf);
    session
        .execute(Compound(vec![
            AddCurve(old),
            SetPoint(old, Time::new(1, 16), 6.),
        ]))
        .unwrap();
    files
        .save_as(session.project(), parent.path(), "Legacy")
        .unwrap();
    let root = files.root().unwrap();
    let path = root.join("project.diva.json");
    let mut data: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    let filter = data["nodes"].as_array_mut().unwrap().last_mut().unwrap();
    assert!(filter.get("bands").is_none());
    filter["controls"]
        .as_object_mut()
        .unwrap()
        .remove("shelfFrequency")
        .unwrap();
    fs::write(&path, serde_json::to_vec(&data).unwrap()).unwrap();
    let (reopened, legacy) = ProjectFiles::open(root).unwrap();
    assert_eq!(&legacy, session.project());
    let mut session = Session::new(legacy).unwrap();
    let (a, b) = (EqBand::default(), EqBand::default());
    let gain = Target::Band(id, a.id, Param::Gain);
    let other = Target::Band(id, b.id, Param::Gain);
    session
        .execute(Compound(vec![
            AddBand(id, a.clone()),
            AddBand(id, b.clone()),
            SetValue(Target::Node(id, Param::ShelfFrequency), 750.),
            SetValue(Target::Band(id, b.id, Param::Frequency), 4000.),
            AddCurve(gain),
            SetPoint(gain, Time::new(1, 64), 7.5),
            AddCurve(other),
            SetValue(other, -3.2),
            MoveBand(id, a.id, 1),
        ]))
        .unwrap();
    reopened.save(session.project()).unwrap();
    let (files, project) = ProjectFiles::open(root).unwrap();
    assert_eq!(&project, session.project());
    let paths = files.check(&project).paths;
    for rate in [44_100, 48_000] {
        let options = ExportOptions {
            rate,
            format: WaveFormat::Float32,
            end: Time::new(1, 16),
            ..two_bars(&project)
        };
        let path = parent.path().join(format!("{rate}.wav"));
        let report = files
            .export(&project, &path, &options, ExportConsent::default(), |_| {
                true
            })
            .unwrap();
        assert!(report.peak > 0.);
        let wav = fs::read(&path).unwrap();
        let data = payload(&wav);
        assert_eq!(data.len(), report.frames as usize * 8);
        // Match the source sampler's internal 128-frame calls in the WAV writer.
        for size in [128, 512] {
            let mut offline =
                diva_engine::Offline::new(&project, &paths, rate, options.start, options.end, 0.)
                    .unwrap();
            let mut rendered = vec![[0.; 2]; report.frames as usize];
            for block in rendered.chunks_mut(size) {
                assert_eq!(offline.read(block).unwrap(), block.len());
            }
            for (frame, &sample) in rendered.iter().flatten().zip(data.as_chunks::<4>().0) {
                let exported = f32::from_le_bytes(sample);
                assert_eq!(*frame, exported, "rate {rate} read size {size}");
            }
        }
    }
}

#[test]
fn tempo_sync_exports_each_division_at_128_bpm_and_reopens_a_slow_automated_echo() {
    use Command::*;
    let Phrase {
        mut files,
        mut project,
        instrument,
    } = phrase();
    project.bpm = 128.;
    let dir = tempdir().unwrap();
    let export = |files: &ProjectFiles, project: &Project, name: &str| {
        let options = ExportOptions {
            format: WaveFormat::Float32,
            end: Time::ONE,
            ..two_bars(project)
        };
        let path = dir.path().join(name);
        files
            .export(project, &path, &options, ExportConsent::default(), |_| true)
            .unwrap();
        payload(&fs::read(path).unwrap()).to_vec()
    };
    let dry = export(&files, &project, "Dry.wav");
    assert!(dry[..8_000].iter().any(|b| *b != 0));
    let mut delay = Node::new(NodeKind::Effect(Effect::Delay), "Echo", 0., 0.);
    delay.controls.insert(Param::Feedback, 0.);
    let target = Target::Node(delay.id, Param::Time);
    project.connections.pop();
    project.connections.extend([
        Connection::new(project.node(instrument).unwrap(), Port::Out, &delay, 0),
        Connection::new(&delay, Port::Out, project.master(), 0),
    ]);
    project.nodes.push(delay);
    let mut s = Session::new(project).unwrap();
    for (den, frames) in [
        (2, 45_000),
        (4, 22_500),
        (6, 15_000),
        (8, 11_250),
        (12, 7_500),
        (16, 5_625),
    ] {
        let division = Division::try_from([1, den]).unwrap();
        s.execute(SetDivision(target, division)).unwrap();
        let wet = export(&files, s.project(), &format!("Wet-{den}.wav"));
        let offset = frames * 8;
        assert!(wet[..offset].iter().all(|b| *b == 0));
        assert!(wet[offset..] == dry[..dry.len() - offset], "1/{den}");
    }
    s.execute(Compound(vec![
        SetTempo(40.),
        SetMeter(Meter {
            beats: 7,
            denominator: 8,
        }),
        AddCurve(target),
        SetPoint(target, Time::ZERO, 0.5),
        SetPoint(target, Time::new(4, 5), 0.25),
        SetValue(target, 500.125),
    ]))
    .unwrap();
    files.save_as(s.project(), dir.path(), "Slow").unwrap();
    let (reopened, project) = ProjectFiles::open(files.root().unwrap()).unwrap();
    assert_eq!(s.project(), &project);
    let mut s = Session::new(project).unwrap();
    assert_eq!(s.project().value(target, Time::ZERO), Some(500.125));
    s.execute(ResumeAutomation(None)).unwrap();
    let wet = export(&reopened, s.project(), "Slow.wav");
    let offset = 144_000 * 8;
    assert!(wet[..offset].iter().all(|b| *b == 0));
    assert!(wet[offset..offset + 8_000] == dry[..8_000]);
}

#[test]
fn vertical_jump_reopens_and_starts_a_partial_wav_on_the_outgoing_value() {
    let Phrase {
        mut files,
        mut project,
        ..
    } = phrase();
    let target = Target::Node(project.master().id, Param::Volume);
    project.placements[1].start = Time::ONE;
    let mut lane = Curve::new(target, 0.);
    lane.points
        .extend([Point::new(Time::ONE, -6.), Point::new(Time::ONE, -24.)]);
    project.curves.push(lane);
    let dir = tempdir().unwrap();
    files.save_as(&project, dir.path(), "Jump").unwrap();
    let (files, reopened) = ProjectFiles::open(files.root().unwrap()).unwrap();
    assert_eq!(project, reopened);
    let export = |project: &Project, name: &str| {
        let options = ExportOptions {
            start: Time::ONE,
            end: Time::bars(2),
            format: WaveFormat::Float32,
            ..two_bars(project)
        };
        let path = dir.path().join(name);
        files
            .export(project, &path, &options, ExportConsent::default(), |_| true)
            .unwrap();
        fs::read(path).unwrap()
    };
    let jumped = export(&reopened, "jump.wav");
    project.curves.clear();
    let mut s = Session::new(project).unwrap();
    s.execute(Command::SetValue(target, -24.)).unwrap();
    let constant = export(s.project(), "reference.wav");
    assert!(payload(&constant).iter().any(|b| *b != 0));
    assert!(payload(&jumped) == payload(&constant));
}

#[test]
fn extending_a_shared_pattern_preserves_independent_lengths_on_disk_and_in_wav() {
    let Phrase {
        mut files,
        mut project,
        ..
    } = phrase();
    project.length = Time::bars(8);
    project.patterns[0].length = Time::bars(2);
    project.placements[1].start = Time::bars(4);
    for clip in &mut project.placements {
        clip.duration = Time::bars(2);
    }
    let first = project.placements[0].id;
    let pattern = project.patterns[0].id;
    let mut s = Session::new(project).unwrap();
    s.execute(Command::Trim(first, Time::ZERO, Time::bars(4)))
        .unwrap();
    s.execute(Command::AddNote(
        pattern,
        Note::new(60, Time::bars(2), Time::new(1, 8), 127),
    ))
    .unwrap();
    let parent = tempdir().unwrap();
    files
        .save_as(s.project(), parent.path(), "Extended")
        .unwrap();
    let (files, project) = ProjectFiles::open(files.root().unwrap()).unwrap();
    assert_eq!(&project, s.project());
    assert_eq!(project.placements[0].duration, Time::bars(4));
    assert_eq!(project.placements[1].duration, Time::bars(2));

    let target = parent.path().join("Extended.wav");
    let options = ExportOptions {
        format: WaveFormat::Float32,
        ..ExportOptions::defaults(&project, &[])
    };
    files
        .export(
            &project,
            &target,
            &options,
            ExportConsent::default(),
            |_| true,
        )
        .unwrap();
    let data = fs::read(target).unwrap();
    let audio = payload(&data);
    for (bar, audible) in [(0, true), (2, true), (4, true), (6, false)] {
        let start = bar * 96_000 * 8;
        assert_eq!(
            audio[start..start + 8_000]
                .as_chunks::<4>()
                .0
                .iter()
                .any(|bytes| f32::from_le_bytes(*bytes).abs() > 0.001),
            audible,
            "bar index {bar}"
        );
    }
}

#[test]
fn master_meter_matches_final_wav_bytes_for_normalized_and_unnormalized_ranges() {
    let source = phrase();
    let dir = tempdir().unwrap();
    for (i, (rate, format, normalize)) in [
        (48000, WaveFormat::Pcm24, true),
        (44100, WaveFormat::Pcm16, true),
        (48000, WaveFormat::Float32, true),
        (44100, WaveFormat::Pcm16, false),
    ]
    .into_iter()
    .enumerate()
    {
        let path = dir.path().join(format!("master-{i}.wav"));
        let options = ExportOptions {
            rate,
            format,
            normalize,
            start: Time::bars(2),
            end: Time::bars(3),
            tail_seconds: 0.5,
        };
        let report = source
            .files
            .export(
                &source.project,
                &path,
                &options,
                ExportConsent::default(),
                |_| true,
            )
            .unwrap();
        let data = fs::read(path).unwrap();
        let mut meter = diva_engine::MasterMeter::new(rate);
        let width = (word(&data, 34) / 8) as usize;
        let decode = |s: &[u8]| match format {
            WaveFormat::Pcm16 => i16::from_le_bytes(s.try_into().unwrap()) as f32 / 32768.,
            WaveFormat::Pcm24 => i32::from_le_bytes([0, s[0], s[1], s[2]]) as f32 / 2147483648.,
            WaveFormat::Float32 => f32::from_le_bytes(s.try_into().unwrap()),
        };
        let frames: Vec<_> = payload(&data)
            .chunks_exact(2 * width)
            .map(|pair| [decode(&pair[..width]), decode(&pair[width..])])
            .collect();
        meter.push(&frames);
        let measured = meter.finish();
        assert_eq!(measured.frames, report.frames);
        assert!(measured.integrated.is_some());
        assert_eq!(report.integrated_lufs, measured.integrated);
        assert_eq!(report.true_peak_db, measured.true_peak_db);
        assert_eq!(report.sample_peak_db, measured.sample_peak_db);
        if normalize {
            assert!((report.sample_peak_db[0] + 1.).abs() < 0.001);
            assert!((20. * report.peak.log10() - report.sample_peak_db[0]).abs() > 0.5);
        }
    }
}

#[test]
fn autosave_snapshots_are_protected_from_explicit_wav_replacement() {
    let Phrase {
        mut files,
        mut project,
        ..
    } = phrase();
    let dir = tempdir().unwrap();
    files.save_as(&project, dir.path(), "Protected").unwrap();
    project.bpm = 100.;
    let copy = files.autosave(&project, 1, || false).unwrap().unwrap();
    let original = fs::read(&copy.path).unwrap();
    let consent = ExportConsent {
        replace: true,
        silence: true,
        clipping: true,
    };
    let opts = two_bars(&project);
    let result = files.export(&project, &copy.path, &opts, consent, |_| true);
    assert!(matches!(result, Err(StorageError::Invalid(_))));
    assert_eq!(fs::read(&copy.path).unwrap(), original);
}

#[test]
fn bend_segment_partial_wav_starts_mid_fall_then_jumps_and_rises_after_reopen() {
    let Phrase {
        mut files,
        mut project,
        ..
    } = phrase();
    let dir = tempdir().unwrap();
    let options = ExportOptions {
        rate: 48000,
        start: Time::bars(2),
        end: Time::new(201, 100),
        tail_seconds: 0.,
        format: WaveFormat::Float32,
        ..two_bars(&project)
    };
    let render = |files: &ProjectFiles, p: &Project, name: &str| {
        let path = dir.path().join(name);
        files
            .export(p, &path, &options, ExportConsent::default(), |_| true)
            .unwrap();
        let data = fs::read(path).unwrap();
        payload(&data)
            .as_chunks::<8>()
            .0
            .iter()
            .map(|b| f32::from_le_bytes(b[0..4].try_into().unwrap()))
            .collect::<Vec<_>>()
    };
    let dry = render(&files, &project, "dry.wav");
    let target = Target::Node(project.master().id, Param::Volume);
    let mut lane = Curve::new(target, 0.);
    let at = Time::new(401, 200);
    lane.points = vec![
        Point::new(Time::new(399, 200), 0.),
        Point::new(at, -10.),
        Point::new(at, -30.),
        Point::new(options.end, 0.),
    ];
    lane.points[0].bend = -0.5;
    lane.points[2].bend = 0.5;
    project.curves.push(lane);
    files.save_as(&project, dir.path(), "Bend").unwrap();
    let (files, reopened) = ProjectFiles::open(files.root().unwrap()).unwrap();
    assert_eq!(project, reopened);
    let result = render(&files, &reopened, "curve.wav");
    assert_eq!(result.len(), 960);
    for range in [0..480, 480..960] {
        assert!(dry[range].iter().any(|v| v.abs() > 0.01));
    }
    for (i, &sample) in result.iter().enumerate() {
        let db = project
            .value(target, Time::new(192000 + i as i64, 96000))
            .unwrap();
        let expected = dry[i] * 10f32.powf(db as f32 / 20.);
        assert!(
            (sample - expected).abs() < 1e-6,
            "{i}: {sample} vs {expected}"
        );
    }
}

#[cfg(feature = "registry-fixtures")]
#[test]
fn registry_fixture_bypass_exports_the_original_first_and_last_samples() {
    let Phrase {
        files,
        mut project,
        instrument,
    } = phrase();
    let dir = tempdir().unwrap();
    let export = |project: &Project, name: &str| {
        let path = dir.path().join(name);
        let options = ExportOptions {
            format: WaveFormat::Float32,
            end: Time::new(1, 100),
            tail_seconds: 0.,
            ..two_bars(project)
        };
        files
            .export(project, &path, &options, ExportConsent::default(), |_| true)
            .unwrap();
        fs::read(path).unwrap()
    };
    let direct = export(&project, "direct.wav");
    let mut fx = Node::new(NodeKind::Effect(Effect::Hollow), "Latency", 0., 0.);
    fx.controls.insert(Param::Bypass, 1.);
    project.connections.retain(|c| c.from != instrument);
    project.connections.extend([
        Connection::new(project.node(instrument).unwrap(), Port::Out, &fx, 0),
        Connection::new(&fx, Port::Out, project.master(), 0),
    ]);
    project.nodes.push(fx);
    let bypassed = export(&project, "bypass.wav");
    let reference = payload(&direct);
    let result = payload(&bypassed);
    assert!(reference.iter().rev().take(11 * 8).any(|&v| v != 0));
    assert_eq!(reference.len(), result.len());
    assert_eq!(reference.iter().zip(result).position(|(a, b)| a != b), None);
}

#[cfg(feature = "registry-fixtures")]
#[test]
fn registry_fixture_older_splitters_gain_only_new_defaults_and_keep_their_selector_curve() {
    let dir = tempdir().unwrap();
    let (files, mut p) = ProjectFiles::create(dir.path(), "Legacy").unwrap();
    let mut split = Node::new(NodeKind::Splitter, "Pair", 0., 0.);
    split.controls.insert(Param::Effect, 3.);
    let target = Target::Node(split.id, Param::Effect);
    let mut lane = Curve::new(target, 3.);
    lane.points.push(Point::new(Time::ONE, 4.));
    p.curves.push(lane);
    p.nodes.push(split);
    files.save(&p).unwrap();
    let path = files.root().unwrap().join(MANIFEST);
    let mut previous: serde_json::Value =
        serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    let settings = previous["nodes"][1]["controls"].as_object_mut().unwrap();
    for added in [Param::HollowDepth, Param::JetDepth] {
        settings
            .remove(serde_json::to_value(added).unwrap().as_str().unwrap())
            .unwrap();
    }
    fs::write(&path, serde_json::to_vec(&previous).unwrap()).unwrap();
    let (_, actual) = ProjectFiles::open(&path).unwrap();
    assert_eq!(actual, p);
    for (time, kind) in [
        (Time::ZERO, Effect::Compressor),
        (Time::ONE, Effect::Saturator),
    ] {
        assert_eq!(
            Effect::from_selector(actual.value(target, time).unwrap() as usize),
            Some(kind)
        );
    }
}

#[cfg(feature = "registry-fixtures")]
mod compensated_registry {
    use super::*;
    use diva_engine::Offline;

    fn render(files: &ProjectFiles, project: &Project, block: usize) -> Vec<[f32; 2]> {
        let mut offline = Offline::new(
            project,
            &files.check(project).paths,
            48000,
            Time::ZERO,
            Time::new(1, 100),
            0.,
        )
        .unwrap();
        let mut frames = vec![[0.; 2]; offline.frames() as usize];
        for slice in frames.chunks_mut(block) {
            assert_eq!(offline.read(slice).unwrap(), slice.len());
        }
        frames
    }

    fn pair(split: bool) -> (ProjectFiles, Project, Project) {
        let Phrase {
            files,
            mut project,
            instrument,
        } = phrase();
        let mut fx = Node::new(
            if split {
                NodeKind::Splitter
            } else {
                NodeKind::Effect(Effect::Hollow)
            },
            "Pair",
            0.,
            0.,
        );
        fx.controls.insert(Param::Bypass, 1.);
        project.connections.retain(|c| c.from != instrument);
        project.connections.extend([
            Connection::new(project.node(instrument).unwrap(), Port::Out, &fx, 0),
            Connection::new(
                &fx,
                if split { Port::A } else { Port::Out },
                project.master(),
                0,
            ),
        ]);
        if split {
            let delay = Effect::Delay.selector().unwrap() as f64;
            fx.controls.insert(Param::Effect, delay);
            let mut bypass = Curve::new(Target::Node(fx.id, Param::Bypass), 1.);
            bypass.points.push(Point::new(Time::new(1, 200), 0.));
            project.curves.push(bypass);
            project.nodes.push(fx.clone());
            let mut delayed = project.clone();
            let mut choice = Curve::new(Target::Node(fx.id, Param::Effect), delay);
            choice.points.push(Point::new(
                Time::ONE,
                Effect::Hollow.selector().unwrap() as f64,
            ));
            delayed.curves.push(choice);
            (files, project, delayed)
        } else {
            let mut reference = project.clone();
            reference.connections.pop();
            reference.connections.pop();
            reference.connections.push(Connection::new(
                reference.node(instrument).unwrap(),
                Port::Out,
                reference.master(),
                0,
            ));
            project.nodes.push(fx);
            (files, reference, project)
        }
    }

    fn compare(files: &ProjectFiles, reference: &Project, delayed: &Project, sizes: &[usize]) {
        for &block in sizes {
            let a = render(files, reference, block);
            let b = render(files, delayed, block);
            assert!(a[469..480].iter().any(|f| f[0] != 0.));
            assert_eq!(
                a.iter().zip(&b).position(|(x, y)| x != y),
                None,
                "first different frame, block {block}"
            );
        }
    }

    #[test]
    fn registry_fixture_bypass_preserves_instrument_block_boundaries() {
        let (files, a, b) = pair(false);
        compare(&files, &a, &b, &[511, 129, 255, 31, 128, 1024]);
    }

    #[test]
    fn registry_fixture_keeps_master_and_send_jumps_at_the_audible_frame() {
        for send in [false, true] {
            let (files, mut a, mut b) = pair(false);
            for p in [&mut a, &mut b] {
                let target = if send {
                    Target::Connection(p.connections.last().unwrap().id, Param::Send)
                } else {
                    Target::Node(p.master().id, Param::Volume)
                };
                let mut lane = Curve::new(target, 0.);
                let at = Time::new(1, 200);
                lane.points
                    .extend([Point::new(at, 0.), Point::new(at, -24.)]);
                p.curves.push(lane);
            }
            compare(&files, &a, &b, &[31, 128, 1024, 511]);
        }
    }

    #[test]
    fn registry_fixture_choice_after_export_does_not_move_splitter_bypass() {
        let (files, a, b) = pair(true);
        compare(&files, &a, &b, &[31, 128, 1024, 511]);
    }
}

#[test]
fn midi_splitter_exports_the_named_output_and_silences_its_disjoint_remainder_after_reopen() {
    let Phrase {
        mut files,
        mut project,
        instrument,
    } = phrase();
    let dir = tempdir().unwrap();
    let render = |files: &ProjectFiles, p: &Project, name: &str| {
        let path = dir.path().join(name);
        let options = ExportOptions {
            format: WaveFormat::Float32,
            ..two_bars(p)
        };
        files
            .export(
                p,
                &path,
                &options,
                ExportConsent {
                    silence: name == "rest.wav",
                    ..Default::default()
                },
                |_| true,
            )
            .unwrap();
        payload(&fs::read(path).unwrap()).to_vec()
    };
    let original = render(&files, &project, "dry.wav");
    assert!(original.iter().any(|b| *b != 0));
    let mut split = Node::new(NodeKind::Splitter, "Hits", 100., 0.);
    let hit = MidiGroup::new("C4", vec![PitchRange::one(60)]);
    let port = Port::MidiGroup(hit.id);
    split.midi_split = MidiSplit {
        enabled: true,
        groups: vec![hit],
    };
    let input = project
        .connections
        .iter_mut()
        .find(|c| c.to == instrument)
        .unwrap();
    input.to = split.id;
    let cable = Connection::new(&split, port, project.node(instrument).unwrap(), 0);
    let id = cable.id;
    project.connections.push(cable);
    project.nodes.push(split);
    files.save_as(&project, dir.path(), "Split").unwrap();
    let (fresh, mut reopened) = ProjectFiles::open(files.root().unwrap()).unwrap();
    assert_eq!(reopened, project);
    assert!(render(&fresh, &reopened, "hit.wav") == original);
    reopened
        .connections
        .iter_mut()
        .find(|c| c.id == id)
        .unwrap()
        .port = Port::Remainder;
    let silent = render(&fresh, &reopened, "rest.wav");
    assert_eq!(silent.len(), original.len());
    assert!(
        silent
            .as_chunks::<4>()
            .0
            .iter()
            .all(|s| f32::from_le_bytes(*s) == 0.)
    );
}

#[test]
fn midi_splitter_studio_kit_chord_matches_the_individual_pitches_on_every_output() {
    let Phrase {
        mut files,
        mut project,
        instrument,
    } = phrase();
    let kit =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/sounds/studio-kit/patch.sfz");
    let (patch, assets) = files.collect(&kit, "Studio Kit", "1").unwrap();
    project.assets = assets;
    project
        .nodes
        .iter_mut()
        .find(|n| n.id == instrument)
        .unwrap()
        .patch = Some(patch);
    project.patterns[0].notes = [(61, 88), (64, 78), (68, 95), (69, 83)]
        .map(|(pitch, v)| Note::new(pitch, Time::ZERO, Time::new(1, 8), v))
        .to_vec();
    let original = project.clone();
    let mut split = Node::new(NodeKind::Splitter, "Drums", 0., 0.);
    let kick = MidiGroup::new("Kick", vec![PitchRange::one(61)]);
    let range = MidiGroup::new("Band", vec![PitchRange::new(64, 68)]);
    let routes = [
        (Port::MidiGroup(kick.id), &[61][..]),
        (Port::MidiGroup(range.id), &[64, 68][..]),
        (Port::Remainder, &[69][..]),
    ];
    split.midi_split = MidiSplit {
        enabled: true,
        groups: vec![kick, range],
    };
    project.connections[0].to = split.id;
    let output = Connection::new(
        &split,
        Port::Remainder,
        project.node(instrument).unwrap(),
        0,
    );
    project.nodes.push(split);
    project.connections.push(output);
    let dir = tempdir().unwrap();
    let render = |p: &Project, file: String| {
        let path = dir.path().join(file);
        let options = ExportOptions {
            end: Time::ONE,
            format: WaveFormat::Float32,
            ..two_bars(p)
        };
        files
            .export(p, &path, &options, ExportConsent::default(), |_| true)
            .unwrap();
        payload(&fs::read(path).unwrap()).to_vec()
    };
    for (i, (port, pitches)) in routes.into_iter().enumerate() {
        let mut reference = original.clone();
        reference.patterns[0]
            .notes
            .retain(|n| pitches.contains(&n.pitch));
        let expected = render(&reference, format!("source-{i}.wav"));
        project.connections.last_mut().unwrap().port = port;
        let actual = render(&project, format!("output-{i}.wav"));
        assert!(actual.iter().any(|b| *b != 0));
        assert!(actual == expected, "Studio Kit pitches {pitches:?}");
    }
    assert_eq!(project.patterns, original.patterns);
}

#[test]
fn phrase_editing_renders_identical_placement_repeats_before_and_after_reopen() {
    let Phrase {
        mut files,
        mut project,
        ..
    } = phrase();
    let pattern = &mut project.patterns[0];
    pattern
        .notes
        .push(Note::new(60, Time::new(1, 2), Time::new(1, 8), 88));
    let pid = pattern.id;
    let mut notes = pattern.notes.clone();
    for note in &mut notes {
        note.start = note.start + Time::new(1, 8);
        note.duration = Time::new(1, 16);
    }
    let mut session = Session::new(project).unwrap();
    session.execute(Command::EditNotes(pid, notes)).unwrap();
    let parent = tempdir().unwrap();
    let export = |files: &ProjectFiles, project: &Project, name: &str| {
        let path = parent.path().join(name);
        let options = ExportOptions {
            format: WaveFormat::Float32,
            ..ExportOptions::defaults(project, &[])
        };
        files
            .export(project, &path, &options, ExportConsent::default(), |_| true)
            .unwrap();
        payload(&fs::read(path).unwrap()).to_vec()
    };
    let expected = export(&files, session.project(), "Before.wav");
    files
        .save_as(session.project(), parent.path(), "Phrases")
        .unwrap();
    let (files, project) = ProjectFiles::open(files.root().unwrap()).unwrap();
    assert_eq!(session.project(), &project);
    let actual = export(&files, &project, "After.wav");
    assert!(expected == actual);
    for eighth in [0, 1, 5, 8, 9, 13, 16, 17, 21] {
        let offset = eighth * 12_000 * 8;
        let audible = actual[offset..offset + 8_000]
            .as_chunks::<4>()
            .0
            .iter()
            .any(|b| f32::from_le_bytes(*b).abs() > 0.001);
        assert_eq!(
            audible,
            matches!(eighth, 1 | 5 | 17 | 21),
            "eighth {eighth}"
        );
    }
}

#[test]
fn automation_write_reopened_partial_wav_matches_the_recording_on_both_boundaries() {
    let Phrase {
        mut files, project, ..
    } = phrase();
    let dir = tempdir().unwrap();
    let settings = ExportOptions {
        rate: 48000,
        start: Time::bars(2),
        end: Time::new(201, 100),
        tail_seconds: 0.,
        format: WaveFormat::Float32,
        ..two_bars(&project)
    };
    let render = |files: &ProjectFiles, p: &Project, name: &str| {
        let dest = dir.path().join(name);
        files
            .export(p, &dest, &settings, ExportConsent::default(), |_| true)
            .unwrap();
        let wav = fs::read(dest).unwrap();
        payload(&wav)
            .as_chunks::<8>()
            .0
            .iter()
            .map(|b| f32::from_le_bytes(b[0..4].try_into().unwrap()))
            .collect::<Vec<_>>()
    };
    let dry = render(&files, &project, "dry.wav");
    let target = Target::Node(project.master().id, Param::Volume);
    let stamp = |offset| diva_engine::CaptureStamp {
        frame: 192000 + offset,
        elapsed: offset,
        run: 3,
        rate: 48000,
    };
    let mut take = diva_engine::AutomationTake::begin(&project, target, stamp(181), -3.).unwrap();
    take.push(stamp(437), -12.).unwrap();
    let mut session = Session::new(project).unwrap();
    session.execute(take.finish(stamp(703)).unwrap()).unwrap();
    files
        .save_as(session.project(), dir.path(), "Touched")
        .unwrap();
    let (files, reopened) = ProjectFiles::open(files.root().unwrap()).unwrap();
    assert_eq!(session.project(), &reopened);
    let wet = render(&files, &reopened, "written.wav");
    assert_eq!(wet.len(), 960);
    for range in [0..181, 181..437, 437..703, 703..960] {
        assert!(dry[range].iter().any(|v| v.abs() > 0.01));
    }
    for (i, sample) in wet.iter().enumerate() {
        let db = match i {
            181..437 => -3. - 9. * (i - 181) as f32 / 256.,
            437..703 => -12.,
            _ => 0.,
        };
        assert!((sample - dry[i] * 10f32.powf(db / 20.)).abs() < 1e-6, "{i}");
    }
}

#[test]
fn clocked_arpeggiator_hold_exports_the_same_bounded_eighths_after_reopen() {
    let Phrase {
        mut files,
        mut project,
        instrument,
    } = phrase();
    project.placements.truncate(1);
    project.loop_range = LoopRange {
        enabled: true,
        start: Time::new(1, 2),
        end: Time::ONE,
    };
    let mut arp = Node::new(NodeKind::Arpeggiator, "Clocked hits", 0., 0.);
    arp.controls.insert(Param::ArpGate, 50.);
    arp.controls.insert(Param::ArpHold, 1.);
    let id = arp.id;
    project.connections[0].to = id;
    project.connections.push(Connection::new(
        &arp,
        Port::Out,
        project.node(instrument).unwrap(),
        0,
    ));
    project.nodes.push(arp);

    // Independent score with the same sixteenth-note gates written into the
    // pattern. The source project still has the original single note.
    let mut baked = project.clone();
    baked
        .nodes
        .iter_mut()
        .find(|node| node.id == id)
        .unwrap()
        .controls
        .insert(Param::Bypass, 1.);
    baked.placements[0].duration = baked.length;
    baked.patterns[0].length = baked.length;
    baked.patterns[0].notes = (0..24)
        .map(|step| Note::new(60, Time::new(step, 8), Time::new(1, 16), 127))
        .collect();

    let directory = tempdir().unwrap();
    files
        .save_as(&project, directory.path(), "Arpeggiator")
        .unwrap();
    let (files, reopened) = ProjectFiles::open(files.root().unwrap()).unwrap();
    assert_eq!(reopened.patterns, project.patterns);
    assert_eq!(reopened, project);

    let export = |song: &Project, name: &str| {
        let path = directory.path().join(name);
        let options = ExportOptions {
            start: Time::ONE,
            end: Time::new(9, 8),
            format: WaveFormat::Float32,
            ..ExportOptions::defaults(song, &[])
        };
        let report = files
            .export(song, &path, &options, ExportConsent::default(), |_| true)
            .unwrap();
        assert_eq!(report.frames, 12_000);
        payload(&fs::read(path).unwrap()).to_vec()
    };

    let expected = export(&baked, "written.wav");
    let actual = export(&reopened, "held.wav");
    assert!(actual == expected);
    assert!(actual.iter().any(|byte| *byte != 0));
}

#[path = "export/vocoder.rs"]
mod vocoder;
