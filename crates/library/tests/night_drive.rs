use diva_domain::*;
use diva_library::Library;
use diva_storage::ProjectFiles;

#[test]
fn night_drive_matches_the_overview_the_bridge_and_the_volume_rise() {
    let mut files = ProjectFiles::scratch();
    let p = Library::bundled().unwrap().night_drive(&mut files).unwrap();
    p.validate().unwrap();
    assert_eq!(p.name, "Night Drive");
    assert_eq!(p.length, Time::bars(32));
    assert_eq!(p.bpm, 124.);
    assert_eq!(p.patterns.len(), 4);
    assert_eq!(p.placements.len(), 76);
    assert_eq!(p.nodes.len(), 14);
    assert_eq!(p.connections.len(), 16);
    assert_eq!(p.groups.len(), 1);
    assert_eq!(p.groups[0].name, "Air & Space");
    assert_eq!(p.groups[0].members.len(), 4);
    assert_eq!(p.master().controls[&Param::Volume], -3.);
    let node = |name| p.nodes.iter().find(|node| node.name == name).unwrap();
    let chords = node("Chords");
    let keys = node("Glass Keys");
    let bass = node("Sub Pulse");
    let drum = node("Studio Kit");
    let split = node("Splitter");
    let blend = node("Blender");
    assert_eq!((chords.x, chords.y), (0., 38.));
    assert_eq!((keys.x, keys.y), (616., 98.));
    for (source, instrument, effect) in [
        (chords, keys, node("EQ")),
        (node("Drums"), drum, node("EQ 2")),
    ] {
        assert_eq!(source.y + 156., instrument.y + 96.);
        assert_eq!(instrument.y + 96., effect.y + 84.);
    }
    assert_eq!((keys.color, bass.color, drum.color), (0, 1, 2));
    assert_eq!(p.branch_color(chords.id), Some(0));
    assert_eq!(p.branch_color(node("Reverb").id), None);
    assert_eq!(p.branch_color(node("Compressor").id), None);
    assert_eq!(p.branch_color(node("EQ 2").id), Some(2));
    assert_eq!(keys.patch.as_ref().unwrap().bank, "Glass Keys");
    assert_eq!(bass.patch.as_ref().unwrap().bank, "Lately Bass");
    assert_eq!(drum.patch.as_ref().unwrap().bank, "Studio Kit");
    assert_eq!(drum.controls[&Param::Attack], 0.);
    assert_eq!(bass.controls[&Param::Release], 200.);
    assert_eq!(split.controls[&Param::LowCut], 90.);
    for port in [Port::A, Port::B] {
        let edge = p
            .connections
            .iter()
            .find(|edge| edge.from == split.id && edge.port == port)
            .unwrap();
        assert_eq!(edge.to, blend.id);
        assert_eq!(edge.controls[&Param::Send], 0.);
    }
    let level = Target::Node(keys.id, Param::Volume);
    assert_eq!(p.value(level, Time::bars(10)), Some(-8.));
    assert_eq!(p.value(level, Time::new(129, 16)), Some(-15.75));
    assert!(p.active_placement(chords.id, Time::bars(7)).is_none());
    assert!(p.active_placement(chords.id, Time::bars(31)).is_none());
    let intro = p.active_placement(chords.id, Time::ZERO).unwrap();
    let bridge = p.active_placement(chords.id, Time::bars(27)).unwrap();
    assert_eq!(bridge.duration, Time::bars(4));
    assert_eq!(p.pattern(bridge.pattern).unwrap().name, "Bridge");
    assert_eq!(p.uses(bridge.pattern), 1);
    assert_eq!(p.uses(intro.pattern), 22);
    assert_eq!(p.pattern(intro.pattern).unwrap().notes.len(), 18);
    assert_eq!(p.pattern(bridge.pattern).unwrap().notes.len(), 66);
    assert!(
        p.patterns
            .iter()
            .all(|pattern| pattern.notes.iter().all(|n| n.duration == Time::new(1, 16)))
    );
    let ready = files.check(&p);
    assert!(ready.is_ready(), "{:?}", ready.issues);
    assert_eq!(ready.paths.len(), 3);
    let mut render =
        diva_engine::Offline::new(&p, &ready.paths, 48_000, Time::ZERO, p.length, 0.).unwrap();
    let mut buffer = [[0f32; 2]; 4096];
    let mut energy = [0f64; 8];
    let mut position = 0u64;
    loop {
        let count = render.read(&mut buffer).unwrap();
        if count == 0 {
            break;
        }
        energy[(position * 8 / render.frames()) as usize] += buffer[..count]
            .iter()
            .flatten()
            .map(|&v| f64::from(v).powi(2))
            .sum::<f64>();
        position += count as u64;
    }
    let rms = energy.map(|sum| 10. * (sum * 4. / position as f64).log10());
    println!(
        "Night Drive peak {:.2} dBFS, four-bar RMS {rms:.1?}",
        20. * render.peak().log10()
    );
    assert_eq!(position, render.frames());
    assert!(rms.iter().all(|&db| db > -65.));
    assert!((0.05..1.).contains(&render.peak()));
    let mut session = Session::new(p).unwrap();
    assert!(!session.can_undo() && !session.is_dirty());
    let original = session.snapshot();
    let seventh = original
        .active_placement(chords_id(&original), Time::bars(6))
        .unwrap();
    session.execute(Command::Repeat(seventh.id)).unwrap();
    assert_eq!(session.project().uses(seventh.pattern), 23);
    session.undo();
    assert_eq!(session.snapshot(), original);
}

fn chords_id(project: &Project) -> Id {
    project
        .nodes
        .iter()
        .find(|n| n.name == "Chords")
        .unwrap()
        .id
}

#[test]
fn the_three_parts_share_the_main_phrase_without_masking_each_other() {
    let mut files = ProjectFiles::scratch();
    let p = Library::bundled().unwrap().night_drive(&mut files).unwrap();
    let ready = files.check(&p);
    assert!(ready.is_ready(), "{:?}", ready.issues);
    // Chords, bass and drums all play together at the crest of the Volume rise.
    let [keys, bass, drums] = ["Glass Keys", "Sub Pulse", "Studio Kit"].map(|name| {
        let mut stem = p.clone();
        let voice = stem.nodes.iter_mut().find(|n| n.name == name).unwrap();
        voice.controls.insert(Param::Solo, 1.);
        let mut render = diva_engine::Offline::new(
            &stem,
            &ready.paths,
            48_000,
            Time::bars(12),
            Time::bars(15),
            0.,
        )
        .unwrap();
        let mut buffer = [[0f32; 2]; 4096];
        let mut energy = 0.;
        loop {
            let count = render.read(&mut buffer).unwrap();
            if count == 0 {
                break;
            }
            energy += buffer[..count]
                .iter()
                .flatten()
                .map(|&v| f64::from(v).powi(2))
                .sum::<f64>();
        }
        let rms = 10. * (energy / (2. * render.frames() as f64)).log10();
        println!(
            "{name}: {rms:.2} dBFS RMS, peak {:.2} dBFS",
            20. * render.peak().log10()
        );
        rms
    });
    assert!((keys - bass).abs() < 5., "keys {keys}, bass {bass}");
    assert!((drums - bass).abs() < 8., "drums {drums}, bass {bass}");
}

#[test]
fn tempo_sync_keeps_both_authored_songs_in_their_original_physical_units() {
    // Only the two authored arrangements pin the original Master timing.
    let blank = Project::new("Untitled");
    assert!(blank.master().sync.contains_key(&Param::LimiterRelease));
    let library = Library::bundled().unwrap();
    for night in [true, false] {
        let mut files = ProjectFiles::scratch();
        let project = if night {
            library.night_drive(&mut files)
        } else {
            library.showcase(&mut files)
        }
        .unwrap();
        for node in &project.nodes {
            assert!(node.sync.is_empty(), "{}", node.name);
            for (&key, &value) in &node.controls {
                if key.timing().is_some() {
                    assert_eq!(
                        project.value(Target::Node(node.id, key), Time::ZERO),
                        Some(value)
                    );
                }
            }
        }
    }
}
