use diva_domain::{Id, Node, NodeKind, Project};
use diva_engine::{Instrument, Sampler};
use diva_storage::{MANIFEST, ProjectFiles};
use serde_json::{Value, json};
use std::fs;
use std::path::Path;
use tempfile::tempdir;

const LEGACY: &str = include_str!("fixtures/sfz-v1.json");

#[test]
fn legacy_sfz_only_project_roundtrips_with_only_the_two_publication_fields() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let doc: Value = serde_json::from_str(LEGACY).unwrap();
    let patch = root.join(doc["assets"][0]["path"].as_str().unwrap());
    fs::create_dir_all(patch.parent().unwrap()).unwrap();
    fs::write(&patch, "<region> key=60 sample=hat.wav\n").unwrap();
    let sample = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../assets/sounds/studio-kit/samples/ClosedHiHat01-01.wav");
    fs::copy(sample, patch.with_file_name("hat.wav")).unwrap();
    fs::write(root.join(MANIFEST), LEGACY).unwrap();
    let (mut files, project) = ProjectFiles::open(root).unwrap();
    let report = files.check(&project);
    assert!(report.is_ready(), "{:?}", report.issues);
    assert_eq!(
        report.paths[&project.nodes[1].id],
        patch.canonicalize().unwrap()
    );
    let mut voice = Sampler::load(&patch, 48_000).unwrap();
    voice.note_on(60, 120, 0., 40.);
    let mut out = [[0.; 2]; 128];
    voice.render(&mut out);
    assert!(out.iter().flatten().any(|&v| v != 0.));
    let corrupt = root.join("broken.wav");
    fs::write(&corrupt, b"not a recording").unwrap();
    assert!(files.collect_recording(&corrupt).is_err());
    assert_eq!(files.check(&project).paths, report.paths);
    out.fill([0.; 2]);
    voice.render(&mut out);
    assert!(out.iter().flatten().any(|&v| v != 0.));
    files.save(&project).unwrap();
    let mut saved: Value = serde_json::from_slice(&fs::read(root.join(MANIFEST)).unwrap()).unwrap();
    let fields = saved.as_object_mut().unwrap();
    // A legacy manual file may have backups on an unavailable volume.
    assert_eq!(fields.remove("saveSequence"), Some(json!(1_u64 << 32)));
    assert!(
        fields
            .remove("savedAtMs")
            .and_then(|v| v.as_u64())
            .is_some_and(|stamp| stamp > 0)
    );
    // The full legacy payload must survive, including absence of optional recording fields.
    assert_eq!(doc, saved);
    assert_eq!(ProjectFiles::open(root).unwrap().1, project);
}

#[test]
fn standalone_recording_is_owned_by_its_consumers_without_a_fake_patch() {
    let mut doc: Value = serde_json::from_str(LEGACY).unwrap();
    let id = Id::new();
    doc["assets"].as_array_mut().unwrap().push(json!({
        "kind":"recording", "id":id, "path":format!("Assets/{id}/take.wav"),
        "bytes":48, "checksum":"a".repeat(64), "patches":[]
    }));
    for name in ["Short", "Long"] {
        let mut node = serde_json::to_value(Node::new(NodeKind::Instrument, name, 0., 0.)).unwrap();
        node["recordings"] = json!([id]);
        doc["nodes"].as_array_mut().unwrap().push(node);
    }
    let project: Project = serde_json::from_value(doc.clone()).unwrap();
    project.validate().unwrap();
    assert_eq!(serde_json::to_value(project).unwrap(), doc);
}

#[test]
fn unresolvable_recording_references_are_structural_errors_even_on_legacy_documents() {
    for asset in [
        json!(Id::new()),
        json!("00000000-0000-4000-8000-000000000005"),
    ] {
        let mut doc: Value = serde_json::from_str(LEGACY).unwrap();
        let mut node =
            serde_json::to_value(Node::new(NodeKind::Instrument, "Empty", 0., 0.)).unwrap();
        node["recordings"] = json!([asset]);
        doc["nodes"].as_array_mut().unwrap().push(node);
        let project: Project = serde_json::from_value(doc).unwrap();
        assert!(
            project.validate().is_err(),
            "accepted invalid reference {asset}"
        );
    }
}
