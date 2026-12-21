use diva_vst3::{Direction, Media, Role, Scan, scan};
use std::{fs, path::Path, time::Duration};

fn bundle(root: &Path, name: &str) {
    let path = root.join(format!("Nested/{name}.vst3/Contents"));
    fs::create_dir_all(path.join("MacOS")).unwrap();
    let output = std::process::Command::new(env!("CARGO"))
        .args([
            "build",
            "--locked",
            "--offline",
            "-p",
            "diva-vst3-fixture",
            "--message-format",
            "json",
        ])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let binary = String::from_utf8(output.stdout)
        .unwrap()
        .lines()
        .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
        .find(|json| json["target"]["name"] == "diva_vst3_fixture")
        .unwrap();
    fs::copy(
        binary["filenames"][0].as_str().unwrap(),
        path.join("MacOS/Test"),
    )
    .unwrap();
    fs::write(
        path.join("Info.plist"),
        format!(
            r#"<plist version="1.0"><dict>
        <key>CFBundleExecutable</key><string>Test</string>
        <key>CFBundleIdentifier</key><string>org.diva.fixture.{name}</string>
        <key>CFBundlePackageType</key><string>BNDL</string>
        </dict></plist>"#
        ),
    )
    .unwrap();
}

fn discovery(found: &Scan) {
    assert!(found.failures.is_empty(), "{:?}", found.failures);
    assert_eq!(
        found
            .classes
            .iter()
            .map(|plugin| plugin.class.name.as_str())
            .collect::<Vec<_>>(),
        ["Pulse", "Drums", "Echo", "Hybrid", "Surround"],
        "enumerate the audio classes in one nested bundle, excluding the controller"
    );
    let pulse = &found.classes[0].class;
    assert_eq!(pulse.id, "44495641565354335445535400000001");
    assert_eq!(pulse.vendor, "Diva Tests");
    assert_eq!(pulse.version, "0.1.0");
    assert!(pulse.supports(Role::Instrument).is_ok());
    assert!(pulse.supports(Role::Effect).is_err());
    let drums = &found.classes[1].class;
    let outputs = drums
        .buses
        .iter()
        .filter(|bus| bus.media == Media::Audio && bus.direction == Direction::Output)
        .collect::<Vec<_>>();
    assert_eq!(
        outputs
            .iter()
            .map(|bus| bus.name.as_str())
            .collect::<Vec<_>>(),
        ["Kick", "Snare", "Overheads"]
    );
    assert_eq!(outputs[2].index, 2);
    assert!(outputs[2].auxiliary && !outputs[2].default_active);
    assert_eq!(outputs[2].arrangement, Some(3));
    let echo = &found.classes[2].class;
    assert!(echo.supports(Role::Effect).is_ok());
    assert!(echo.supports(Role::Instrument).is_err());
    assert!(
        echo.buses
            .iter()
            .any(|b| b.name == "Sidechain" && b.auxiliary && b.direction == Direction::Input)
    );
    let hybrid = &found.classes[3].class;
    assert!(hybrid.supports(Role::Instrument).is_ok());
    assert!(hybrid.supports(Role::Effect).is_ok());
    assert!(
        hybrid
            .buses
            .iter()
            .any(|b| b.media == Media::Event && b.direction == Direction::Output)
    );
    let surround = &found.classes[4].class;
    assert_eq!(surround.buses[0].channels, 6);
    assert!(
        surround
            .supports(Role::Effect)
            .unwrap_err()
            .contains("6 channels")
    );
}

fn isolation() {
    let dir = tempfile::tempdir().unwrap();
    let roots = [dir.path().to_owned()];
    assert!(scan(&roots, Duration::from_secs(2)).classes.is_empty());
    bundle(dir.path(), "Hang");
    bundle(dir.path(), "Crash");
    bundle(dir.path(), "Working");
    fs::create_dir(dir.path().join("Invalid.vst3")).unwrap();
    std::os::unix::fs::symlink(dir.path(), dir.path().join("Loop")).unwrap();
    let started = std::time::Instant::now();
    let rescanned = scan(&roots, Duration::from_secs(1));
    eprintln!("Probe failure matrix took {:?}", started.elapsed());
    assert!(started.elapsed() < Duration::from_secs(6));
    assert_eq!(rescanned.classes.len(), 5);
    assert_eq!(rescanned.failures.len(), 3, "{:?}", rescanned.failures);
    for (name, reason) in [
        ("Hang.vst3", "timed out"),
        ("Crash.vst3", "42"),
        ("Invalid.vst3", "bundle"),
    ] {
        assert!(
            rescanned
                .failures
                .iter()
                .any(|issue| issue.path.ends_with(name) && issue.reason.contains(reason)),
            "{:?}",
            rescanned.failures
        );
    }
}

fn main() -> std::process::ExitCode {
    if let Some(result) = diva_vst3::command() {
        return result;
    }
    let dir = tempfile::tempdir().unwrap();
    bundle(dir.path(), "Anything");
    let found = scan(&[dir.path().into()], Duration::from_secs(2));
    discovery(&found);
    eprintln!("Verified five classes and all four bus directions");
    isolation();
    std::process::ExitCode::SUCCESS
}
