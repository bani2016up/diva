use diva_domain::{Command, Node, NodeKind, Project, Session};
use diva_storage::ProjectFiles;
use std::fs;
use std::path::Path;
use tempfile::tempdir;

const SAMPLE: &str = "../../assets/sounds/studio-kit/samples/ClosedHiHat01-01.wav";

#[test]
fn import_refuses_a_truncated_riff_even_when_the_channel_count_is_readable() {
    let bank = tempdir().unwrap();
    let wave = fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join(SAMPLE)).unwrap();
    fs::write(bank.path().join("broken.wav"), &wave[..44]).unwrap();
    let sfz = bank.path().join("Broken.sfz");
    fs::write(&sfz, "<region> key=60 sample=broken.wav").unwrap();
    let imported = ProjectFiles::scratch().collect(&sfz, "Broken", "1");
    assert!(
        imported.is_err(),
        "a truncated RIFF activated a silent patch"
    );
}

#[test]
fn malformed_pcm_headers_are_rejected_before_patch_activation() {
    let bank = tempdir().unwrap();
    let wave = fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join(SAMPLE)).unwrap();
    let sfz = bank.path().join("Broken.sfz");
    fs::write(&sfz, "<region> key=60 sample=broken.wav").unwrap();
    let mut accepted = Vec::new();
    for (name, range) in [
        ("format code", 20..22),
        ("sample rate", 24..28),
        ("sample width", 34..36),
    ] {
        let mut bytes = wave.clone();
        bytes[range].fill(0);
        fs::write(bank.path().join("broken.wav"), bytes).unwrap();
        if ProjectFiles::scratch().collect(&sfz, "Broken", "1").is_ok() {
            accepted.push(name);
        }
    }
    assert!(accepted.is_empty(), "accepted invalid {accepted:?}");
}

#[test]
fn macro_defined_sample_directory_resolves_from_the_included_definition() {
    let bank = tempdir().unwrap();
    let patches = bank.path().join("Parts");
    let samples = patches.join("Bell Samples");
    fs::create_dir_all(&samples).unwrap();
    fs::copy(
        Path::new(env!("CARGO_MANIFEST_DIR")).join(SAMPLE),
        samples.join("Note #1.wav"),
    )
    .unwrap();
    let sfz = bank.path().join("Instrument.sfz");
    fs::write(&sfz, "#define $pitch 60\n#include \"Parts/keyboard.inc\"").unwrap();
    fs::write(patches.join("keyboard.inc"), "#define $samples Bell Samples/\n<control> default_path=$samples\n<region> key=$pitch sample=Note #1.wav").unwrap();
    let mut files = ProjectFiles::scratch();
    let (patch, assets) = files.collect(&sfz, "Bell", "1").unwrap();
    drop(bank);
    let keys = Node::new(NodeKind::Instrument, "Keys", 0., 0.);
    let mut session = Session::new(Project::new("Bells")).unwrap();
    session
        .execute(Command::Compound(vec![
            Command::AddNode(keys.clone()),
            Command::SetPatch(keys.id, patch, assets),
        ]))
        .unwrap();
    let parent = tempdir().unwrap();
    files
        .save_as(session.project(), parent.path(), "Portable")
        .unwrap();
    let (opened, project) = ProjectFiles::open(files.root().unwrap()).unwrap();
    assert!(opened.check(&project).is_ready());
}
