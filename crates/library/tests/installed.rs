use std::collections::BTreeSet;
use std::path::Path;

#[test]
fn each_starter_sound_has_a_unique_local_patch_and_bank_version() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/sounds");
    let manifest = std::fs::read(root.join("catalog.json")).expect("starter sound catalog");
    let catalog: Vec<serde_json::Value> = serde_json::from_slice(&manifest).unwrap();
    let categories = [
        (
            "Keys",
            "upright-piano fm-piano drawbar-organ glass-keys concert-grand soft-piano",
        ),
        (
            "Mallets",
            "concert-harp kalimba xylophone tubular-bells hang",
        ),
        (
            "Guitar",
            "nylon-guitar ukulele clean-guitar jazz-guitar direct-electric-guitar archtop-acoustic",
        ),
        (
            "Bass",
            "finger-bass picked-bass lately-bass hollow-bass growl-bass upright-bass",
        ),
        ("Synth", "synth-strings synth-brass synth-lead crystal"),
        ("Pads", "choir sweep new-age"),
        ("Winds", "clarinet tenor-sax"),
        ("Drums", "studio-kit world-percussion"),
    ];
    let mut ids = BTreeSet::new();
    for (category, expected) in categories {
        for id in expected.split_whitespace() {
            assert!(ids.insert(id));
            let entry = catalog
                .iter()
                .find(|sound| sound["id"] == id)
                .unwrap_or_else(|| panic!("missing {id}"));
            assert_eq!(entry["category"], category);
            assert!(!entry["name"].as_str().unwrap().trim().is_empty());
            assert_eq!(entry["version"].as_str().unwrap().len(), 10);
            let path = format!("{id}/patch.sfz");
            assert_eq!(entry["sfz"], path);
            assert!(root.join(path).is_file(), "{id}");
        }
    }
    assert_eq!(catalog.len(), ids.len());
}
