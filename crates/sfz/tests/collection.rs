use diva_sfz::{SfzError, collect, open};
use std::fs;
use std::path::Path;
use tempfile::tempdir;

fn put(root: &Path, name: &str, body: &str) {
    let path = root.join(name);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, body).unwrap();
}

#[test]
fn nested_definitions_and_spaced_samples_reopen_away_from_the_source() {
    let staged = tempdir().unwrap();
    let src = tempdir().unwrap();
    let root = src.path();
    put(
        root,
        "Main.sfz",
        r#"
        #define $pitch 60
        <global> ampeg_release=0.4
        #include "Parts/chords.sfz"
        <control> default_path=Bell Samples/
        <region> sample=hit #1.FLAC key=65
        <region> key=66 sample=hit #1.FLAC // shared
    "#,
    );
    put(
        root,
        "Parts/chords.sfz",
        r#"
        <group> key=$pitch /* sample=not audio.wav */
        #include "nested layer.inc"
        <region> sample=Samples\A sharp.wav hivel=80
    "#,
    );
    put(
        root,
        "Parts/nested layer.inc",
        r#"
        <region> lovel=81 sample="../Other/A sharp.wav"
    "#,
    );
    put(root, "Parts/Samples/A sharp.wav", "first");
    put(root, "Other/A sharp.wav", "second");
    put(root, "Bell Samples/hit #1.FLAC", "third");

    let bank = collect(&root.join("Main.sfz")).unwrap();
    assert_eq!(bank.files.len(), 6);
    assert_eq!(bank.files[0].relative, Path::new("patch.sfz"));
    assert_eq!(bank.regions, 4);
    let mut names = std::collections::BTreeSet::new();
    for file in &bank.files {
        assert!(names.insert(file.relative.clone()));
        let path = staged.path().join(&file.relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        if let Some(text) = &file.definition {
            assert!(!text.contains(".."));
            assert!(!text.contains(root.to_str().unwrap()));
            fs::write(path, text).unwrap();
        } else {
            fs::copy(&file.source, path).unwrap();
        }
    }
    drop(src);
    let moved = open(staged.path(), &staged.path().join("patch.sfz")).unwrap();
    assert_eq!(moved.files.len(), 6);
    assert_eq!(moved.regions, 4);
    assert!(moved.playback.contains("key=60"));
    assert!(!moved.playback.contains("#include"));
    assert!(!moved.playback.contains("default_path"));
    assert_eq!(moved.playback.matches("sample=").count(), 4);
    let mut samples: Vec<String> = moved
        .files
        .iter()
        .filter(|f| f.definition.is_none())
        .map(|f| fs::read_to_string(&f.source).unwrap())
        .collect();
    samples.sort();
    assert_eq!(samples, ["first", "second", "third"]);
}

#[test]
fn missing_audio_is_diagnostic_and_is_distinct_from_an_escaping_path() {
    let home = tempdir().unwrap();
    let root = home.path().join("bank");
    let patch = root.join("patch.sfz");
    put(&root, "patch.sfz", "<region> sample=Lost sample.flac");
    let error = open(&root, &patch).unwrap_err();
    assert!(error.to_string().contains("Lost sample.flac"));
    assert!(!error.is_unsafe_path());
    put(home.path(), "outside.wav", "unrelated");
    std::os::unix::fs::symlink(home.path().join("outside.wav"), root.join("link.wav")).unwrap();
    for text in [
        "<region> sample=../outside.wav",
        "<region> sample=/outside.wav",
        "<region> sample=link.wav",
        "#include \"../missing.sfz\"",
        "<region> sample=C:\\secret\\hidden.wav",
    ] {
        put(&root, "patch.sfz", text);
        assert!(open(&root, &patch).unwrap_err().is_unsafe_path(), "{text}");
    }
}

#[test]
fn rejects_include_loops_unsupported_files_and_ambiguous_source() {
    let src = tempdir().unwrap();
    let root = src.path();
    put(root, "loop.sfz", "#include \"loop.sfz\"");
    assert!(matches!(
        collect(&root.join("loop.sfz")),
        Err(SfzError::Invalid { .. })
    ));
    put(root, "bad.ogg", "x");
    for invalid in [
        "<region> sample=bad.ogg",
        "<region> sample=",
        "#include \"unfinished",
        "/* unterminated",
        "<region> key=$undefined",
        "<region> sample=*sine",
        "<sample> name=embedded data=...",
    ] {
        put(root, "patch.sfz", invalid);
        assert!(collect(&root.join("patch.sfz")).is_err(), "{invalid}");
    }
}

#[test]
fn multiple_same_line_opcodes_paths_and_round_robin_parameters_keep_their_values() {
    let root = tempdir().unwrap();
    put(root.path(), "C#4.wav", "audio");
    put(
        root.path(),
        "p.sfz",
        "\u{feff}<global> seq_length=2\n<region> key = C#4 sample=C#4.wav seq_position=1\r\n<region> key=C#4 seq_position=2 sample=C#4.wav",
    );
    let bank = collect(&root.path().join("p.sfz")).unwrap();
    assert_eq!(bank.files.len(), 2);
    assert_eq!(bank.regions, 2);
    for opcode in [
        "seq_length=2",
        "key=C#4",
        "seq_position=1",
        "seq_position=2",
    ] {
        assert!(bank.playback.contains(opcode));
    }
}
