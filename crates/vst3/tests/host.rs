#[path = "host/effects.rs"]
mod effects;
#[path = "host/instruments.rs"]
mod instruments;
#[path = "host/parameters.rs"]
mod parameters;
use diva_domain::Id;
use diva_vst3::{Direction, Fault, Media, Mode, Note, Role, Scan, Setup, Tail, Transport, scan};
use std::{fs, path::Path, time::Duration};

fn bundle(root: &Path, name: &str) {
    build_bundle(root, name, &[]);
}

fn build_bundle(root: &Path, name: &str, args: &[&str]) {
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
        .args(args)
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

// Leave room for process startup on shared build machines. The hanging
// fixture sleeps for 30 seconds, well beyond this per-bundle deadline.
const PROBE_TIMEOUT: Duration = Duration::from_secs(3);

const CLASS_NAMES: &[&str] = &[
    "Pulse",
    "Drums",
    "Echo",
    "Hybrid",
    "Surround",
    "CV Main",
    "CV Auxiliary",
    "CV Input",
    "Score",
    "Batch",
    "Stream",
    "Monitor",
];

fn discovery(found: &Scan) {
    assert!(found.failures.is_empty(), "{:?}", found.failures);
    assert_eq!(
        found
            .classes
            .iter()
            .map(|plugin| plugin.class.name.as_str())
            .collect::<Vec<_>>(),
        CLASS_NAMES,
        "enumerate the audio classes in one nested bundle, excluding the controller"
    );
    let pulse = &found.classes[0].class;
    assert_eq!(pulse.id, "44495641565354335445535400000001");
    assert_eq!(pulse.vendor, "Diva Tests");
    assert_eq!(pulse.version, "0.1.0");
    assert!(pulse.supports(Role::Instrument).is_ok());
    assert!(pulse.supports(Role::Effect).is_err());
    let drums = &found.classes[1].class;
    assert_eq!(
        drums.vendor, "Diva Tests",
        "blank class vendor uses trimmed factory vendor"
    );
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
    assert_eq!(
        hybrid.vendor, "Diva Tests 音",
        "Unicode-only factory metadata"
    );
    assert_eq!(hybrid.version, "0.1.0");
    assert!(hybrid.supports(Role::Instrument).is_ok());
    assert!(hybrid.supports(Role::Effect).is_ok());
    assert!(
        hybrid
            .buses
            .iter()
            .any(|b| b.media == Media::Event && b.direction == Direction::Output)
    );
    let surround = &found.classes[4].class;
    assert_eq!(surround.version, "unknown", "legacy factory fallback");
    assert_eq!(surround.vendor, "Diva Tests");
    assert_eq!(surround.buses[0].channels, 6);
    assert!(
        surround
            .supports(Role::Effect)
            .unwrap_err()
            .contains("6 channels")
    );
}

fn control_voltage(found: &Scan) {
    let library =
        unsafe { libloading::Library::new(found.classes[0].module.join("Contents/MacOS/Test")) }
            .unwrap();
    let setups =
        unsafe { library.get::<extern "system" fn() -> u32>(b"DivaFixtureSetups") }.unwrap();
    let baseline = setups();
    for (name, dir, index) in [
        ("CV Main", Direction::Output, 0),
        ("CV Auxiliary", Direction::Output, 1),
        ("CV Input", Direction::Input, 1),
    ] {
        let plugin = found
            .classes
            .iter()
            .find(|item| item.class.name == name)
            .unwrap();
        let bus = plugin
            .class
            .buses
            .iter()
            .find(|bus| bus.media == Media::Audio && bus.direction == dir && bus.index == index)
            .unwrap();
        assert_eq!(
            bus.channels, 2,
            "ordinary stereo layout does not imply audio"
        );
        for role in [Role::Instrument, Role::Effect] {
            for mode in [Mode::Live, Mode::Offline] {
                let reason = plugin
                    .prepare(Id::new(), Setup { role, mode, ..LIVE })
                    .err()
                    .unwrap_or_else(|| panic!("{name} reached activation"));
                assert!(
                    reason.contains("control voltage") && reason.contains(&bus.name),
                    "{reason}"
                );
                assert_eq!(setups(), baseline, "reject CV before setupProcessing");
            }
            assert!(
                plugin
                    .class
                    .supports(role)
                    .unwrap_err()
                    .contains("control voltage")
            );
        }
        assert!(bus.control_voltage);
        let mut stale = plugin.clone();
        for bus in &mut stale.class.buses {
            bus.control_voltage = false;
        }
        let reason = stale.prepare(Id::new(), LIVE).err().unwrap();
        assert!(reason.contains("control voltage"), "{reason}");
        assert_eq!(setups(), baseline, "verify native bus flags before setup");
    }
}

const RESTRICTIONS: &[(&str, &str, bool, bool)] = &[
    ("Score", "OnlyARA", false, false),
    ("Batch", "OnlyOfflineProcess", false, true),
    ("Stream", "NoOfflineProcess", true, false),
    ("Monitor", "OnlyRT", true, false),
    ("Hybrid", "OnlyRTPreview", true, true),
];

fn processing_modes(found: &Scan) {
    let library =
        unsafe { libloading::Library::new(found.classes[0].module.join("Contents/MacOS/Test")) }
            .unwrap();
    let setups =
        unsafe { library.get::<extern "system" fn() -> u32>(b"DivaFixtureSetups") }.unwrap();
    for &(name, token, live, offline) in RESTRICTIONS {
        let plugin = found
            .classes
            .iter()
            .find(|item| item.class.name == name)
            .unwrap();
        for role in [Role::Instrument, Role::Effect] {
            for (mode, supported) in [(Mode::Live, live), (Mode::Offline, offline)] {
                let before = setups();
                assert_eq!(plugin.class.supports_mode(role, mode).is_ok(), supported);
                let result = plugin.prepare(Id::new(), Setup { role, mode, ..LIVE });
                if supported {
                    let mut instance = result.unwrap();
                    assert_eq!(setups(), before + 1);
                    let block = [[0.; 2]];
                    let input = (role == Role::Effect).then_some(block.as_slice());
                    instance
                        .process(TIME, 1, input, &[note(0, 60, 127)])
                        .unwrap();
                    assert_eq!(instance.output(0).unwrap()[0][0], 0.5);
                } else {
                    let reason = result
                        .err()
                        .unwrap_or_else(|| panic!("{token} allowed {mode:?}"));
                    assert!(reason.contains(token), "{reason}");
                    let mut stale = plugin.clone();
                    stale.class.subcategories.clear();
                    let reason = stale
                        .prepare(Id::new(), Setup { role, mode, ..LIVE })
                        .err()
                        .unwrap();
                    assert!(reason.contains(token), "{reason}");
                    assert_eq!(setups(), before, "reject {token} before setupProcessing");
                }
            }
            assert_eq!(plugin.class.supports(role).is_ok(), live);
        }
    }
}

fn declared_roles() {
    let dir = tempfile::tempdir().unwrap();
    build_bundle(dir.path(), "Roles", &["--features", "instrument-only"]);
    let found = scan(&[dir.path().to_owned()], PROBE_TIMEOUT);
    assert!(found.failures.is_empty(), "{:?}", found.failures);
    let synth = &found.classes[3];
    assert_eq!(synth.class.subcategories, ["Instrument", "Synth"]);
    for mode in [Mode::Live, Mode::Offline] {
        let setup = Setup {
            role: Role::Effect,
            mode,
            ..LIVE
        };
        let reason = synth
            .prepare(Id::new(), setup)
            .err()
            .unwrap_or_else(|| panic!("Instrument|Synth accepted as a {mode:?} insert"));
        assert!(reason.contains("Instrument"), "{reason}");
        let mut stale = synth.clone();
        stale.class.subcategories.push("Fx".into());
        assert_eq!(stale.prepare(Id::new(), setup).err(), Some(reason));
        let mut instrument = synth.prepare(Id::new(), Setup { mode, ..LIVE }).unwrap();
        instrument
            .process(TIME, 1, None, &[note(0, 60, 127)])
            .unwrap();
        assert_eq!(instrument.output(0).unwrap()[0][0], 0.5);

        // Only the role tokens vary. These buses are compatible with both roles.
        for (tags, instrument, effect) in [
            ("Instrument", true, false),
            ("Instrument|External", true, false),
            ("Instrument|Fx|External", true, true),
            ("Fx|Instrument", true, true),
            ("Fx|Dynamics", false, true),
            ("Analyzer", false, false),
            ("Fx|Analyzer", false, true),
            ("Spatial", false, false),
            ("Spatial|Fx", false, true),
            ("Up-Downmix", false, false),
            ("Ambisonics", false, false),
            ("OnlyRTPreview", true, true),
            ("", true, true),
        ] {
            let mut class = synth.class.clone();
            class.subcategories = tags
                .split('|')
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .collect();
            for (role, allowed) in [(Role::Instrument, instrument), (Role::Effect, effect)] {
                assert_eq!(
                    class.supports_mode(role, mode).is_ok(),
                    allowed,
                    "{tags} {role:?} {mode:?}"
                );
            }
        }
    }
}

fn analyzer_inserts() {
    let dir = tempfile::tempdir().unwrap();
    build_bundle(dir.path(), "Meter", &["--features", "analyzers"]);
    let found = scan(&[dir.path().to_owned()], PROBE_TIMEOUT);
    assert!(found.failures.is_empty(), "{:?}", found.failures);
    let meter = &found.classes[2];
    let insert = &found.classes[3];
    assert_eq!(meter.class.subcategories, ["Analyzer"]);
    assert_eq!(insert.class.subcategories, ["Fx", "Analyzer"]);
    for mode in [Mode::Live, Mode::Offline] {
        let setup = Setup {
            role: Role::Effect,
            mode,
            ..LIVE
        };
        let reason = meter
            .class
            .supports_mode(Role::Effect, mode)
            .expect_err("a standalone Analyzer is not an insert effect");
        assert!(reason.contains("Analyzer"));
        assert_eq!(meter.prepare(Id::new(), setup).err(), Some(reason));
        let mut allowed = insert
            .prepare(Id::new(), setup)
            .expect("Fx|Analyzer accepts an insert slot");
        allowed.process(TIME, 1, Some(&[[0.25; 2]]), &[]).unwrap();
        assert_eq!(allowed.output(0).unwrap()[0][0], 0.25);
    }
}

fn diagnostics(root: &Path) {
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .arg("--scan-vst3")
        .arg(root)
        .output()
        .unwrap();
    assert!(output.status.success());
    let json: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    for &(name, token, live, offline) in RESTRICTIONS {
        let entry = json["classes"]
            .as_array()
            .unwrap()
            .iter()
            .find(|item| item["class"]["name"] == name)
            .unwrap();
        let tags = entry["class"]["subcategories"].as_array().unwrap();
        assert!(tags.iter().any(|tag| tag == token));
        for category in ["Fx", "Instrument"] {
            assert!(tags.iter().any(|tag| tag == category));
        }
        for role in ["Instrument", "Effect"] {
            for (key, supported) in [("roles", live), ("offline_roles", offline)] {
                assert_eq!(entry[key][role]["supported"], supported, "{name} {key}");
                if !supported {
                    assert!(entry[key][role]["reason"].as_str().unwrap().contains(token));
                }
            }
        }
    }
    for item in &json["classes"].as_array().unwrap()[5..8] {
        let flags = item["class"]["buses"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|bus| bus["control_voltage"] == true)
            .count();
        assert_eq!(flags, 1);
    }
    let hybrid = &json["classes"][3]["roles"];
    assert_eq!(hybrid["Instrument"]["supported"], true);
    assert_eq!(hybrid["Effect"]["supported"], true);
    let surround = &json["classes"][4]["roles"];
    assert!(
        surround["Effect"]["reason"]
            .as_str()
            .unwrap()
            .contains("speaker mask 0x3F")
    );
    assert!(
        surround["Effect"]["reason"]
            .as_str()
            .unwrap()
            .contains("6 channels")
    );
}

fn invalid_class_ids(healthy: &Scan) {
    let dir = tempfile::tempdir().unwrap();
    build_bundle(
        dir.path(),
        "InvalidIds",
        &["--features", "invalid-class-ids"],
    );
    let found = scan(&[dir.path().to_owned()], PROBE_TIMEOUT);
    let zero = "0".repeat(32);
    let mut stale = healthy.classes[0].clone();
    stale.module = found.classes[0].module.clone();
    stale.class.id = zero.clone();
    assert!(
        stale.prepare(Id::new(), LIVE).is_err(),
        "a stale catalog cannot create an instance with a zero CID"
    );
    assert!(found.classes.iter().all(|product| product.class.id != zero));
    assert_eq!(found.classes.len(), CLASS_NAMES.len() - 3);
    assert_eq!(found.failures.len(), 3);
    for index in [0, 3, 4] {
        assert!(
            found
                .failures
                .iter()
                .any(|issue| issue.reason.contains(&format!("index {index} "))
                    && issue.reason.contains("CID")),
            "missing zero CID diagnostic at {index}: {:?}",
            found.failures
        );
    }
    let drums = found
        .classes
        .iter()
        .find(|p| p.class.name == "Drums")
        .unwrap();
    let id = Id::new();
    let mut instance = drums.prepare(id, LIVE).unwrap();
    let mut saved = instance.requirement().unwrap();
    assert_eq!(found.resolve(&saved).unwrap().class.id, drums.class.id);
    drums.restore(id, LIVE, &saved).unwrap();
    saved.product_id = zero;
    assert!(found.resolve(&saved).is_err());
}

fn malformed_factory() {
    let dir = tempfile::tempdir().unwrap();
    build_bundle(dir.path(), "Faulty", &["--features", "malformed-factory"]);
    let found = scan(&[dir.path().to_owned()], PROBE_TIMEOUT);
    // A prepared class must never emit a requirement that blocks saving.
    use diva_domain::{Node, NodeKind, Project};
    for installed in &found.classes {
        let role = [Role::Instrument, Role::Effect]
            .into_iter()
            .find(|&role| installed.class.supports(role).is_ok());
        let Some(role) = role else { continue };
        let mut project = Project::new("Requirements");
        let node = Node::new(NodeKind::Instrument, "Instance", 0., 0.);
        let mut instance = installed.prepare(node.id, Setup { role, ..LIVE }).unwrap();
        project.nodes.push(node);
        project.requirements.push(instance.requirement().unwrap());
        project.validate().expect("saveable hosted requirement");
        let destination = tempfile::tempdir().unwrap();
        let mut files = diva_storage::ProjectFiles::scratch();
        files
            .save_as(&project, destination.path(), "Checked")
            .unwrap();
    }
    let errors = [
        (1, "vendor"),
        (2, "name"),
        (3, "version"),
        (4, "getClassInfo"),
        (6, "vendor"),
        (7, "name"),
        (8, "version"),
    ];
    assert_eq!(
        found.classes.len(),
        CLASS_NAMES.len() - errors.len(),
        "unreadable classes must not hide healthy siblings: {:?}",
        found.failures
    );
    assert_eq!(found.failures.len(), errors.len());
    for (index, field) in errors {
        assert!(
            found
                .failures
                .iter()
                .any(|issue| issue.path.ends_with("Faulty.vst3")
                    && issue.reason.contains(&format!("index {index} "))
                    && issue.reason.contains(field)),
            "missing failure for {index} {field}: {:?}",
            found.failures
        );
    }
    assert_eq!(found.classes[0].class.vendor, "Diva Tests");
    assert_eq!(found.classes[0].class.version, "0.1.0");
    for name in ["Pulse", "Monitor"] {
        let installed = found.classes.iter().find(|p| p.class.name == name).unwrap();
        let mut good = installed
            .prepare(Id::new(), LIVE)
            .expect("a healthy class on either side of a bad index still loads");
        good.process(TIME, 1, None, &[note(0, 60, 127)]).unwrap();
        assert_eq!(good.output(0).unwrap()[0][0], 0.5);
    }
}

fn bundle_aliases(found: &Scan) {
    let target = &found.classes[0].module;
    let dir = tempfile::tempdir().unwrap();
    let link = dir.path().join("NoExtension");
    std::os::unix::fs::symlink(target, &link).unwrap();
    bundle(dir.path(), "Alternate");
    let bare = dir.path().canonicalize().unwrap().join("Bare");
    fs::rename(dir.path().join("Nested/Alternate.vst3"), &bare).unwrap();
    let named = dir.path().join("Named.vst3");
    std::os::unix::fs::symlink(&bare, &named).unwrap();
    for (bundle, alias) in [
        (target, target.join("Contents/..")),
        (target, link),
        (&bare, named),
    ] {
        for roots in [
            vec![bundle.clone(), alias.clone()],
            vec![alias.clone(), bundle.clone()],
            vec![alias],
        ] {
            let report = scan(&roots, PROBE_TIMEOUT);
            assert!(report.failures.is_empty(), "{:?}", report.failures);
            assert_eq!(report.classes.len(), found.classes.len(), "{roots:?}");
            assert!(
                report
                    .classes
                    .iter()
                    .all(|installed| &installed.module == bundle)
            );
        }
    }
}

fn package_boundaries() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let bare = root.join("Bare");
    let named = root.join("Named.vst3");
    bundle(&root, "Outer");
    fs::rename(root.join("Nested/Outer.vst3"), &bare).unwrap();
    std::os::unix::fs::symlink(&bare, &named).unwrap();
    let resources = bare.join("Contents/Resources");
    bundle(&resources, "Internal");
    let inner = resources.join("Internal.vst3");
    fs::rename(resources.join("Nested/Internal.vst3"), &inner).unwrap();
    for roots in [
        vec![named.clone()],
        vec![root.clone()],
        vec![named.clone(), bare.clone()],
        vec![bare.clone(), named.clone()],
        vec![named.clone(), inner],
    ] {
        let report = scan(&roots, PROBE_TIMEOUT);
        assert!(report.failures.is_empty(), "{:?}", report.failures);
        assert_eq!(report.classes.len(), CLASS_NAMES.len(), "{roots:?}");
        assert!(report.classes.iter().all(|product| product.module == bare));
    }

    // The alias can also arrive after walking an extensionless target.
    // None of the private entries, including outgoing links, may be probed.
    let other = tempfile::tempdir().unwrap();
    bundle(other.path(), "Private");
    std::os::unix::fs::symlink(other.path(), resources.join("External")).unwrap();
    std::os::unix::fs::symlink("Missing", resources.join("Dangling")).unwrap();
    std::os::unix::fs::symlink(&root, resources.join("Back.vst3")).unwrap();
    let deep = root.join("Aliases/Folder/Subfolder/More");
    fs::create_dir_all(&deep).unwrap();
    fs::rename(named, deep.join("Late.vst3")).unwrap();
    for roots in [vec![root.clone()], vec![root.join("Aliases"), bare.clone()]] {
        let report = scan(&roots, PROBE_TIMEOUT);
        assert!(report.failures.is_empty(), "{:?}", report.failures);
        assert_eq!(report.classes.len(), CLASS_NAMES.len(), "{roots:?}");
        assert!(report.classes.iter().all(|product| product.module == bare));
    }
}

fn misleading_aliases() {
    use std::os::unix::fs::symlink;
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    bundle(&root, "Healthy");
    let normal = root.join("Nested");
    let healthy = normal.join("Healthy.vst3");
    let plugins = root.join("Plugins");
    fs::create_dir(&plugins).unwrap();
    let alias = plugins.join("Alias.vst3");
    symlink("../Nested", &alias).unwrap();
    symlink(".", normal.join("Loop.vst3")).unwrap();
    for roots in [
        vec![plugins.clone()],
        vec![alias.clone()],
        vec![plugins.clone(), normal.clone()],
        vec![normal.clone(), plugins],
        vec![normal.clone()],
        vec![root.clone()],
        vec![root.clone(), healthy.clone()],
        vec![healthy.clone(), root.clone()],
        vec![alias.clone(), healthy.clone()],
        vec![healthy.clone(), alias],
    ] {
        let report = scan(&roots, PROBE_TIMEOUT);
        assert_eq!(
            report.classes.len(),
            CLASS_NAMES.len(),
            "{roots:?}, {:?}",
            report.failures
        );
        assert!(
            report
                .classes
                .iter()
                .all(|product| product.module == healthy)
        );
        assert_eq!(
            report.failures.len(),
            1,
            "one failed probe per canonical target"
        );
    }
}

fn hidden_plugins() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let opaque = root.join("Opaque");
    let contents = opaque.join("Contents");
    fs::create_dir_all(contents.join("MacOS")).unwrap();
    fs::write(contents.join("Info.plist"), "").unwrap();
    let resources = contents.join("Resources");
    bundle(&resources, "Private");
    let public = root.join("Public.vst3");
    std::os::unix::fs::symlink(resources.join("Nested/Private.vst3"), &public).unwrap();
    for roots in [
        vec![root.clone()],
        vec![public.clone(), opaque.clone()],
        vec![opaque.clone(), public.clone()],
        vec![public],
    ] {
        let report = scan(&roots, PROBE_TIMEOUT);
        assert!(report.failures.is_empty(), "{:?}", report.failures);
        assert!(
            report.classes.is_empty(),
            "{roots:?} exposed a private VST3 bundle"
        );
    }

    // Steinberg's application-local search root remains public.
    let app = root.join("Diva.app");
    fs::rename(opaque, &app).unwrap();
    let installed = app.join("Contents/VST3");
    bundle(&installed, "Embedded");
    let report = scan(&[installed], PROBE_TIMEOUT);
    assert_eq!(report.classes.len(), CLASS_NAMES.len());
    assert!(report.failures.is_empty(), "{:?}", report.failures);
}

fn native_path_bytes(valid: &Path, found: &Scan) {
    use std::{ffi::OsStr, os::unix::ffi::OsStrExt};
    let missing = OsStr::from_bytes(b"missing-\xff");
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .arg("--scan-vst3")
        .arg(valid)
        .arg(missing)
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    let report: Scan = serde_json::from_slice(&output.stdout)
        .expect("one non-UTF-8 path must not suppress the scan report");
    assert_eq!(report.classes.len(), found.classes.len());
    assert_eq!(report.failures.len(), 1);
    assert_eq!(report.failures[0].path, Path::new(missing));
    assert!(!report.failures[0].reason.is_empty());

    // The probe protocol also transports module paths. Preserve their exact
    // bytes, even if a mounted filesystem exposes non-UTF-8 names.
    let mut installed = found.classes[0].clone();
    installed.module = missing.into();
    let data = serde_json::to_vec(&installed).unwrap();
    let decoded: diva_vst3::Installed = serde_json::from_slice(&data).unwrap();
    assert_eq!(decoded.module, installed.module);
    let valid_path = serde_json::to_value(&found.classes[0]).unwrap();
    assert_eq!(
        valid_path["module"],
        found.classes[0].module.to_str().unwrap()
    );
}

fn invalid_roots(valid: &Path) {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("README.md");
    let missing = dir.path().join("Absent");
    fs::write(&file, "ordinary text").unwrap();
    for invalid in [&file, &missing] {
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .arg("--scan-vst3")
            .arg(invalid)
            .output()
            .unwrap();
        assert!(
            !output.status.success(),
            "invalid explicit root {invalid:?}"
        );
        let report: Scan = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(report.failures.len(), 1);
        assert_eq!(report.failures[0].path, *invalid);
        assert!(!report.failures[0].reason.is_empty());
    }
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .arg("--scan-vst3")
        .args([&file, &missing])
        .arg(valid)
        .output()
        .unwrap();
    assert!(!output.status.success());
    let report: Scan = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report.failures.len(), 2);
    assert_eq!(report.classes.len(), CLASS_NAMES.len());
    assert!(
        scan(&[dir.path().to_owned()], PROBE_TIMEOUT)
            .failures
            .is_empty(),
        "a regular file inside a valid scan root should be ignored"
    );
}

fn isolation(open: &Scan) {
    let mut live = open.classes[0].prepare(Id::new(), LIVE).unwrap();
    let state = live.requirement().unwrap();
    live.process(TIME, 1, None, &[note(0, 60, 127)]).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let roots = [dir.path().to_owned()];
    assert!(scan(&roots, PROBE_TIMEOUT).classes.is_empty());
    bundle(dir.path(), "Hang");
    bundle(dir.path(), "Crash");
    bundle(dir.path(), "Working");
    fs::create_dir(dir.path().join("Invalid.vst3")).unwrap();
    std::os::unix::fs::symlink(dir.path(), dir.path().join("Loop")).unwrap();
    let started = std::time::Instant::now();
    let rescanned = std::thread::scope(|s| {
        let job = s.spawn(|| scan(&roots, PROBE_TIMEOUT));
        for _ in 0..50 {
            live.process(TIME, 64, None, &[]).unwrap();
            assert_eq!(live.output(0).unwrap(), &[[0.5; 2]; 64]);
        }
        job.join().unwrap()
    });
    assert_eq!(live.requirement().unwrap(), state);
    live.process(TIME, 1, None, &[]).unwrap();
    assert_eq!(live.output(0).unwrap(), &[[0.5; 2]]);
    eprintln!("Probe failure matrix took {:?}", started.elapsed());
    assert!(started.elapsed() < PROBE_TIMEOUT * 5);
    assert_eq!(
        rescanned.classes.len(),
        CLASS_NAMES.len(),
        "{:?}",
        rescanned.failures
    );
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
    let found = scan(&[dir.path().into()], PROBE_TIMEOUT);
    if std::env::args().any(|arg| arg == "--midi-expression") {
        instruments::midi_expression(&found);
        return std::process::ExitCode::SUCCESS;
    }
    if std::env::args().any(|arg| arg == "--missing-plugin-recovery") {
        effects::missing_plugin_recovery(&found);
        return std::process::ExitCode::SUCCESS;
    }
    declared_roles();
    invalid_class_ids(&found);
    analyzer_inserts();
    hidden_plugins();
    misleading_aliases();
    package_boundaries();
    malformed_factory();
    discovery(&found);
    eprintln!(
        "Verified {} classes and all four bus directions",
        CLASS_NAMES.len()
    );
    control_voltage(&found);
    processing_modes(&found);
    diagnostics(dir.path());
    invalid_roots(dir.path());
    native_path_bytes(dir.path(), &found);
    bundle_aliases(&found);
    isolation(&found);
    processing(&found);
    states(&found);
    parameters::parameters(&found);
    parameters::editors(&found);
    instruments::parameter_project(&found);
    effects::routed(&found);
    effects::missing_plugin_recovery(&found);
    effects::latency_change();
    instruments::bindings(&found);
    instruments::midi_expression(&found);
    instruments::export(&found);
    instruments::playback(&found);
    instruments::workers(&found);
    instruments::failed_block();
    instruments::latency();
    timing(&found);
    std::process::ExitCode::SUCCESS
}

const TIME: Transport = Transport {
    position: 48_000,
    tempo: 120.,
    numerator: 4,
    denominator: 4,
    playing: true,
};

const LIVE: Setup = Setup {
    role: Role::Instrument,
    sample_rate: 48_000,
    max_frames: 128,
    mode: Mode::Live,
};

fn note(offset: usize, pitch: u8, velocity: u8) -> Note {
    Note {
        offset,
        pitch,
        velocity,
    }
}

fn processing(scan: &Scan) {
    let pulse = &scan.classes[0];
    let id = Id::new();
    let library =
        unsafe { libloading::Library::new(pulse.module.join("Contents/MacOS/Test")) }.unwrap();
    let active =
        unsafe { library.get::<extern "system" fn() -> u32>(b"DivaFixtureActive") }.unwrap();
    let handlers =
        unsafe { library.get::<extern "system" fn() -> u32>(b"DivaFixtureHandlers") }.unwrap();
    assert_eq!(active(), 0);
    assert_eq!(handlers(), 0);
    {
        let mut live = pulse.prepare(id, LIVE).expect("prepare a live Instrument");
        let mut offline = pulse
            .prepare(
                id,
                Setup {
                    mode: Mode::Offline,
                    max_frames: 256,
                    sample_rate: 44_100,
                    ..LIVE
                },
            )
            .unwrap();
        assert_eq!(active(), 4, "two components and two controllers");
        assert_eq!(
            handlers(),
            2,
            "one registered handler per separate controller"
        );
        let mut changed = pulse.clone();
        changed.class.buses[0].name.push('!');
        assert!(changed.prepare(id, LIVE).is_err(), "reject a stale scan");
        assert!(
            pulse
                .prepare(
                    id,
                    Setup {
                        max_frames: 0,
                        ..LIVE
                    }
                )
                .is_err()
        );
        assert!(
            pulse
                .prepare(
                    id,
                    Setup {
                        role: Role::Effect,
                        ..LIVE
                    }
                )
                .is_err()
        );
        assert!(std::thread::scope(|s| s
            .spawn(|| pulse.prepare(id, LIVE).is_err())
            .join()
            .unwrap()));
        std::thread::scope(|s| {
            let play = s.spawn(|| {
                live.process(TIME, 128, None, &[note(46, 60, 127)]).unwrap();
                let out = live.output(0).unwrap();
                assert_eq!(&out[..46], &[[0.; 2]; 46]);
                assert_eq!(&out[46..], &[[0.5; 2]; 82]);
                live.process(TIME, 5, None, &[note(2, 60, 0)]).unwrap();
                assert_eq!(
                    live.output(0).unwrap(),
                    &[[0.5; 2], [0.5; 2], [0.; 2], [0.; 2], [0.; 2]]
                );
                live.process(TIME, 1, None, &[note(0, 60, 127)]).unwrap();
                live.reset().unwrap();
                live.process(TIME, 3, None, &[]).unwrap();
                assert_eq!(live.output(0).unwrap(), &[[0.; 2]; 3]);
            });
            offline.process(TIME, 256, None, &[]).unwrap();
            assert_eq!(offline.output(0).unwrap(), &[[0.; 2]; 256]);
            play.join().unwrap();
        });
        assert_eq!(
            live.process(TIME, 1, None, &[note(1, 60, 127)]),
            Err(Fault::Event)
        );
        assert_eq!(
            live.process(TIME, 8, None, &[note(4, 60, 127), note(3, 60, 0)]),
            Err(Fault::Event)
        );
        assert_eq!(
            live.process(TIME, 1, None, &[note(0, 60, 100); 4097]),
            Err(Fault::Event)
        );
        assert_eq!(live.process(TIME, 129, None, &[]), Err(Fault::Block));
        assert_eq!(
            live.process(
                Transport {
                    tempo: f64::NAN,
                    ..TIME
                },
                1,
                None,
                &[]
            ),
            Err(Fault::Block)
        );
        assert!(live.output(0).is_none());
    }
    assert_eq!(active(), 0);
    // Retiring a worker-owned instance must never synchronously wait for
    // the main queue. Pump the macOS run loop to observe deferred teardown.
    let mut retired = pulse.prepare(id, LIVE).unwrap();
    let (send, receive) = std::sync::mpsc::channel();
    let worker = std::thread::spawn(move || {
        retired.process(TIME, 1, None, &[]).unwrap();
        drop(retired);
        send.send(()).unwrap();
    });
    receive.recv_timeout(Duration::from_secs(2)).unwrap();
    worker.join().unwrap();
    let started = std::time::Instant::now();
    while active() != 0 && started.elapsed() < Duration::from_secs(2) {
        use core_foundation_sys::runloop::{CFRunLoopRunInMode, kCFRunLoopDefaultMode};
        unsafe {
            CFRunLoopRunInMode(kCFRunLoopDefaultMode, 0.01, 1);
        }
    }
    assert_eq!(active(), 0);
    {
        let mut refused = pulse
            .prepare(
                id,
                Setup {
                    sample_rate: 8_000,
                    ..LIVE
                },
            )
            .unwrap();
        assert_eq!(
            refused.process(TIME, 1, None, &[]),
            Err(Fault::Processing(vst3::Steinberg::kResultFalse))
        );
        let mut drums = scan.classes[1].prepare(Id::new(), LIVE).unwrap();
        drums
            .process(
                TIME,
                4,
                None,
                &[note(1, 60, 127), note(2, 61, 64), note(3, 62, 32)],
            )
            .unwrap();
        for bus in 0..3 {
            let out = drums.output(bus).unwrap();
            assert_eq!(out.iter().position(|f| f[0] != 0.), Some(bus + 1));
            assert_eq!(out[3][0], 0.5 * [127., 64., 32.][bus] / 127.);
        }
        drums
            .reset()
            .expect("allow the SDK default setProcessing(false)");
        drums
            .process(TIME, 1, None, &[])
            .expect("restart after a no-op setProcessing");
        let mut echo = scan.classes[2]
            .prepare(
                Id::new(),
                Setup {
                    role: Role::Effect,
                    ..LIVE
                },
            )
            .unwrap();
        assert_eq!(echo.latency(), 3);
        let saved = echo.requirement().unwrap();
        let mut offline = scan
            .resolve(&saved)
            .unwrap()
            .restore(
                echo.node(),
                Setup {
                    role: Role::Effect,
                    mode: Mode::Offline,
                    ..LIVE
                },
                &saved,
            )
            .unwrap();
        assert_eq!(offline.requirement().unwrap(), saved);
        assert_eq!(echo.tail(), Tail::Frames(4));
        echo.process(TIME, 1, Some(&[[1., -1.]]), &[]).unwrap();
        echo.process(TIME, 9, Some(&[[0.; 2]; 9]), &[]).unwrap();
        let mut expected = [[0.; 2]; 9];
        expected[2] = [0.5, -0.5];
        expected[6] = [0.25, -0.25];
        assert_eq!(echo.output(0).unwrap(), &expected);
        offline.process(TIME, 9, Some(&[[0.; 2]; 9]), &[]).unwrap();
        assert_eq!(offline.output(0).unwrap(), &[[0.; 2]; 9]);
        echo.process(TIME, 1, Some(&[[1., 1.]]), &[]).unwrap();
        echo.reset().unwrap();
        echo.process(TIME, 8, Some(&[[0.; 2]; 8]), &[]).unwrap();
        assert_eq!(echo.output(0).unwrap(), &[[0.; 2]; 8]);
        let mut invalid = [[0.; 2]; 4];
        invalid[0][0] = f32::NAN;
        assert_eq!(
            echo.process(TIME, 4, Some(&invalid), &[]),
            Err(Fault::NonFinite)
        );
        assert!(echo.output(0).is_none());
        assert_eq!(
            echo.process(TIME, 3, Some(&[[0.; 2]; 1]), &[]),
            Err(Fault::Block)
        );
        assert_eq!(
            echo.process(TIME, 1, Some(&[[0.; 2]]), &[note(0, 60, 127)]),
            Err(Fault::Event)
        );
    }
    assert_eq!(active(), 0);
    for mode in [Mode::Live, Mode::Offline] {
        let mut hybrid = scan.classes[3]
            .prepare(
                Id::new(),
                Setup {
                    mode,
                    role: Role::Effect,
                    ..LIVE
                },
            )
            .unwrap();
        assert_eq!(active(), 1, "the combined controller shares its component");
        assert_eq!(
            handlers(),
            1,
            "register a handler for a combined controller"
        );
        assert_eq!(hybrid.tail(), Tail::Infinite);
        let time = Transport {
            position: 96_000,
            tempo: 90.,
            numerator: 3,
            denominator: 8,
            ..TIME
        };
        hybrid
            .process(time, 2, Some(&[[0.25; 2]; 2]), &[note(1, 60, 127)])
            .unwrap();
        let transport = if mode == Mode::Live { 93. } else { 95. };
        assert_eq!(
            hybrid.output(0).unwrap(),
            &[[0.25, transport], [0.75, transport]]
        );
    }
    assert_eq!(active(), 0);
    assert_eq!(handlers(), 0, "detach all controllers before termination");
    eprintln!(
        "Verified lifecycle, independent live/offline processors, context, multi-output events, latency and tails"
    );
}

fn states(scan: &Scan) {
    use base64::{Engine, engine::general_purpose::STANDARD};
    use diva_domain::{Node, NodeKind, Project};
    use diva_storage::{MANIFEST, ProjectFiles};
    let plugin = &scan.classes[0];
    let mut project = Project::new("States");
    let a = Node::new(NodeKind::Instrument, "First", 12., 24.);
    let b = Node::new(NodeKind::Instrument, "Second", 12., 72.);
    let (a_id, b_id) = (a.id, b.id);
    project.nodes.extend([a, b]);
    let mut first = plugin.prepare(a_id, LIVE).unwrap();
    let mut second = plugin.prepare(b_id, LIVE).unwrap();
    let original = first
        .requirement()
        .expect("capture component and controller");
    assert_eq!(original.kind, "VST3");
    assert_eq!(original.product_id, plugin.class.id);
    assert_eq!(original.nodes, [a_id]);
    let mut edited = second.requirement().unwrap();
    let mut payload: serde_json::Value =
        serde_json::from_str(edited.state.as_ref().unwrap()).unwrap();
    assert_eq!(payload["component"], STANDARD.encode([0xff, 0, 50]));
    assert_eq!(payload["controller"], STANDARD.encode([0xfe, 0, 77]));
    let mut legacy = payload.clone();
    for bus in legacy["buses"].as_array_mut().unwrap() {
        bus.as_object_mut().unwrap().remove("control_voltage");
    }
    let mut old = edited.clone();
    old.state = Some(legacy.to_string());
    plugin
        .restore(b_id, LIVE, &old)
        .expect("a pre-CV audio layout remains readable");
    payload["component"] = STANDARD.encode([0xff, 0, 25]).into();
    payload["controller"] = STANDARD.encode([0xfe, 0, 128]).into();
    edited.state = Some(payload.to_string());
    for (field, bytes, operation) in [
        (
            "component",
            [0xffu8, 0, 254],
            "controller.setComponentState",
        ),
        ("component", [0xff, 0, 255], "component.setState"),
        ("controller", [0xfe, 0, 255], "controller.setState"),
    ] {
        let mut bad = payload.clone();
        bad["component"] = STANDARD.encode([0xff, 0, 50]).into();
        bad[field] = STANDARD.encode(bytes).into();
        let mut item = edited.clone();
        item.state = Some(bad.to_string());
        assert!(
            plugin
                .restore(b_id, LIVE, &item)
                .err()
                .unwrap()
                .contains(operation)
        );
    }
    let mut modified = plugin
        .restore(b_id, LIVE, &edited)
        .expect("an optional controller mirror can return kNotImplemented");
    let saved = modified.requirement().unwrap();
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(saved.state.as_ref().unwrap()).unwrap(),
        payload
    );
    project
        .requirements
        .extend([original.clone(), saved.clone()]);
    let dir = tempfile::tempdir().unwrap();
    let mut files = ProjectFiles::scratch();
    files.save_as(&project, dir.path(), "Music").unwrap();
    let moved = dir.path().join("Moved");
    fs::rename(files.root().unwrap(), &moved).unwrap();
    let manifest = fs::read_to_string(moved.join(MANIFEST)).unwrap();
    assert!(!manifest.contains("Anything.vst3"));
    assert!(!manifest.contains(&plugin.module.display().to_string()));
    assert_eq!(fs::read_dir(&moved).unwrap().count(), 1);
    let (_, reopened) = ProjectFiles::open(&moved).unwrap();
    assert_eq!(reopened.requirements, project.requirements);
    assert!(reopened.assets.is_empty());
    let offline = Setup {
        mode: Mode::Offline,
        ..LIVE
    };
    for (item, expected) in reopened.requirements.iter().zip([0.5, 0.25]) {
        let local = scan.resolve(item).unwrap();
        let mut instance = local.restore(item.nodes[0], offline, item).unwrap();
        instance
            .process(TIME, 2, None, &[note(1, 60, 127)])
            .unwrap();
        assert_eq!(instance.output(0).unwrap(), &[[0.; 2], [expected; 2]]);
        assert_eq!(instance.requirement().unwrap(), *item);
    }
    assert!(plugin.restore(a_id, LIVE, &saved).is_err());
    let mut retargeted = saved.clone();
    retargeted.nodes = vec![a_id];
    assert!(plugin.restore(a_id, LIVE, &retargeted).is_err());
    assert!(scan.classes[1].restore(b_id, LIVE, &saved).is_err());
    let mut newer = saved.clone();
    newer.version = "999".into();
    assert!(scan.resolve(&newer).is_err());
    assert!(plugin.restore(b_id, LIVE, &newer).is_err());
    let mut broken = saved.clone();
    for field in ["component", "controller"] {
        let mut damaged = payload.clone();
        damaged[field] = STANDARD.encode([0, 0, 0]).into();
        broken.state = Some(damaged.to_string());
        assert!(
            plugin.restore(b_id, LIVE, &broken).is_err(),
            "reject malformed {field} state"
        );
    }
    let missing = Scan::default();
    assert!(missing.resolve(&original).is_err());
    let duplicate = Scan {
        classes: vec![plugin.clone(), plugin.clone()],
        failures: vec![],
    };
    assert!(duplicate.resolve(&original).is_err());
    assert_eq!(first.requirement().unwrap(), original);
    eprintln!(
        "Verified component/controller snapshots, portable Save As, relocation, resolution and restoration"
    );
}

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

struct CountingAllocator;
static HEAP_CALLS: AtomicUsize = AtomicUsize::new(0);
#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

// Only count allocations made in this Rust executable. A separately linked
// native plugin may have an allocator of its own.
unsafe impl GlobalAlloc for CountingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        HEAP_CALLS.fetch_add(1, Relaxed);
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        HEAP_CALLS.fetch_add(1, Relaxed);
        unsafe { System.dealloc(ptr, layout) }
    }
}

fn timing(scan: &Scan) {
    use std::time::Instant;
    const BLOCKS: usize = 512;
    for (mode, sample_rate, frames) in [
        (Mode::Live, 48_000, 64),
        (Mode::Live, 48_000, 128),
        (Mode::Offline, 44_100, 256),
    ] {
        let setup = Setup {
            mode,
            sample_rate,
            max_frames: frames,
            ..LIVE
        };
        let mut synth = scan.classes[0].prepare(Id::new(), setup).unwrap();
        let mut fx = scan.classes[2]
            .prepare(
                Id::new(),
                Setup {
                    role: Role::Effect,
                    ..setup
                },
            )
            .unwrap();
        std::thread::scope(|scope| {
            scope.spawn(|| {
            let mut timings = [Duration::ZERO; BLOCKS];
            let mut time = TIME;
            let baseline = HEAP_CALLS.load(Relaxed);
            for elapsed in &mut timings {
                let started = Instant::now();
                synth.process(time, frames, None, &[note(0, 60, 127), note(frames - 8, 60, 0)]).unwrap();
                fx.process(time, frames, synth.output(0), &[]).unwrap();
                *elapsed = started.elapsed();
                assert_eq!(fx.output(0).unwrap()[3], [0.25; 2]);
                time.position += frames as u64;
            }
            synth.reset().unwrap();
            fx.reset().unwrap();
            assert_eq!(HEAP_CALLS.load(Relaxed), baseline, "Rust host heap calls while processing");
            timings.sort_unstable();
            let budget = Duration::from_secs_f64(frames as f64 / f64::from(sample_rate));
            let over = timings.iter().filter(|&&t| t > budget).count();
            eprintln!("{mode:?} {sample_rate} Hz, {frames} frames, {BLOCKS} blocks, p50 {:?}, p99 {:?}, max {:?}, over block duration {over}, Rust host heap calls 0",
                timings[BLOCKS / 2], timings[BLOCKS * 99 / 100], timings[BLOCKS - 1]);
        }).join().unwrap()
        });
    }
}
