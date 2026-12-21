use diva_engine::{Instrument, Sampler};
use diva_library::Library;
use diva_storage::ProjectFiles;
use std::fs;
use std::path::Path;
use tempfile::tempdir;

#[test]
fn keyboard_guides_cover_real_notes_including_sparse_maps_and_named_hits() {
    let library = Library::bundled().unwrap();
    assert!(library.sounds.len() >= 27, "missing starter banks");
    let hang = library.sound("hang").unwrap();
    assert!(hang.supports(57) && hang.supports(74));
    assert!(!hang.supports(60));
    let ukulele = library.sound("ukulele").unwrap();
    assert!(ukulele.supports(47) && ukulele.supports(48) && ukulele.supports(58));
    assert!(!ukulele.supports(56));
    let studio = library.sound("studio-kit").unwrap();
    assert_eq!((studio.low, studio.high), (48, 71));
    assert!(studio.hits[&61].contains("Kick"));
    assert!(studio.hits[&64].contains("Snare"));
    for drums in library.sounds.iter().filter(|s| s.category == "Drums") {
        for key in drums.low..=drums.high {
            assert!(drums.hits.contains_key(&key), "{} key {key}", drums.name);
        }
    }
}

#[test]
fn new_categories_and_search_aliases_are_catalog_data() {
    let root = tempdir().unwrap();
    fs::write(root.path().join("existing.sfz"), "").unwrap();
    fs::write(root.path().join("new.sfz"), "").unwrap();
    fs::write(
        root.path().join("catalog.json"),
        r#"[
            {"id":"existing","name":"Existing","category":"Keys","version":"1",
             "sfz":"existing.sfz","low":0,"high":127},
            {"id":"new","name":"Cello","category":"Bowed strings","version":"1",
             "sfz":"new.sfz","low":32,"high":84,"aliases":["violoncello","vc"]}
        ]"#,
    )
    .unwrap();
    let library = Library::open(root.path()).unwrap();
    assert!(library.sound("existing").unwrap().aliases.is_empty());
    let cello = library.sound("new").unwrap();
    assert_eq!(cello.category, "Bowed strings");
    assert_eq!(cello.aliases, ["violoncello", "vc"]);
}

#[test]
fn every_key_guide_matches_a_real_native_attack_on_each_collected_starter_bank() {
    let library = Library::bundled().unwrap();
    let mut keys = 0;
    for sound in &library.sounds {
        let mut files = ProjectFiles::scratch();
        let mut session =
            diva_domain::Session::new(diva_domain::Project::new(&sound.name)).unwrap();
        let node = diva_domain::Node::new(diva_domain::NodeKind::Instrument, &sound.name, 0., 0.);
        session
            .execute(diva_domain::Command::AddNode(node.clone()))
            .unwrap();
        let (patch, assets) = files
            .collect(&sound.sfz, &sound.name, &sound.version)
            .unwrap();
        session
            .execute(diva_domain::Command::SetPatch(node.id, patch, assets))
            .unwrap();
        let dependencies = files.check(session.project());
        assert!(
            dependencies.is_ready(),
            "{} {:?}",
            sound.name,
            dependencies.issues
        );
        let mut voice = Sampler::load(&dependencies.paths[&node.id], 48_000).unwrap();
        for pitch in 0..=127 {
            voice.reset();
            voice.note_on(pitch, 100, 0., 80.);
            let mut peak = 0f32;
            for _ in 0..38 {
                let mut block = [[0f32; 2]; 128];
                voice.render(&mut block);
                for value in block.iter().flatten() {
                    assert!(value.is_finite());
                    peak = peak.max(value.abs());
                }
            }
            voice.note_off(pitch);
            assert_eq!(
                sound.supports(pitch),
                peak > 1e-5,
                "{} pitch {pitch} peak {peak}",
                sound.name
            );
            keys += usize::from(sound.supports(pitch));
        }
    }
    println!("{keys} mapped pitches rendered");
    assert!(keys > 1000);
}

#[test]
fn malformed_catalog_entries_cannot_replace_the_bundled_sound_location() {
    let root = tempdir().unwrap();
    let installed = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/sounds/catalog.json");
    let mut catalog: Vec<serde_json::Value> =
        serde_json::from_slice(&fs::read(installed).unwrap()).unwrap();
    catalog.truncate(1);
    catalog[0]["sfz"] = serde_json::Value::String("../outside.sfz".into());
    fs::write(
        root.path().join("catalog.json"),
        serde_json::to_vec(&catalog).unwrap(),
    )
    .unwrap();
    assert!(Library::open(root.path()).is_err());
}
