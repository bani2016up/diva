use crate::{
    Failure, Installed, Mode, Role, Scan,
    module::{Component, Module},
};
use objc2::MainThreadMarker;
use std::collections::{BTreeMap, BTreeSet};
use std::io::{self, Read, Write};
use std::os::fd::OwnedFd;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::time::{Duration, Instant};

const PROBE: &str = "--diva-vst3-probe";
const MARKER: &[u8] = b"DIVA-VST3-1 ";
const MAX_REPLY: usize = 4 * 1024 * 1024;

/// Call at process entry before creating a window, opening audio or a project.
/// The desktop and the integration test use the same probe protocol.
pub fn command() -> Option<ExitCode> {
    let mut args = std::env::args_os().skip(1);
    let flag = args.next()?;
    if flag == PROBE {
        let Some(path) = args.next().map(PathBuf::from) else {
            return Some(ExitCode::FAILURE);
        };
        let result = objc2::rc::autoreleasepool(|_| inspect(&path));
        let Ok(payload) = serde_json::to_string(&result) else {
            return Some(ExitCode::FAILURE);
        };
        let mut out = io::stdout().lock();
        return Some(if writeln!(out, "\nDIVA-VST3-1 {payload}").is_ok() {
            ExitCode::SUCCESS
        } else {
            ExitCode::FAILURE
        });
    }
    if flag == "--scan-vst3" {
        let mut roots = args.map(PathBuf::from).collect::<Vec<_>>();
        if roots.is_empty() {
            roots = installed_roots();
        }
        let report = scan(&roots, Duration::from_secs(10));
        let ok = diagnostics(&report).is_ok();
        return Some(if ok && report.failures.is_empty() {
            ExitCode::SUCCESS
        } else {
            ExitCode::FAILURE
        });
    }
    None
}

fn diagnostics(scan: &Scan) -> serde_json::Result<()> {
    let mut report = serde_json::to_value(scan)?;
    for (index, plugin) in scan.classes.iter().enumerate() {
        for (field, mode) in [("roles", Mode::Live), ("offline_roles", Mode::Offline)] {
            for (key, role) in [("Instrument", Role::Instrument), ("Effect", Role::Effect)] {
                let reason = plugin.class.supports_mode(role, mode).err();
                report["classes"][index][field][key] = serde_json::json!({
                    "supported": reason.is_none(), "reason": reason,
                });
            }
        }
    }
    serde_json::to_writer_pretty(io::stdout(), &report)
}

pub fn installed_roots() -> Vec<PathBuf> {
    let relative = "Library/Audio/Plug-Ins/VST3";
    let mut roots = vec![Path::new("/").join(relative)];
    if let Some(home) = std::env::var_os("HOME") {
        roots.push(Path::new(&home).join(relative));
    }
    if let Ok(exe) = std::env::current_exe()
        && let Some(contents) = exe.parent().and_then(Path::parent)
        && contents.ends_with("Contents")
    {
        roots.push(contents.join("VST3"));
    }
    // A standard directory may never have been created. Keep permission
    // failures visible. Explicit roots always go through full validation.
    roots.retain(|path| !matches!(path.try_exists(), Ok(false)));
    roots
}

fn inspect(path: &Path) -> Result<Scan, String> {
    let module = Module::open(
        path,
        MainThreadMarker::new().ok_or("Expected the macOS main thread")?,
    )?;
    let mut scan = Scan::default();
    let products = module.products()?;
    scan.failures
        .extend(products.failures.into_iter().map(|reason| Failure {
            path: path.into(),
            reason,
        }));
    for product in products.classes {
        match Component::open(module.clone(), &product)
            .and_then(|component| component.inspect(&product))
        {
            Ok(class) => scan.classes.push(Installed {
                class,
                module: path.into(),
            }),
            Err(reason) => scan.failures.push(Failure {
                path: path.into(),
                reason: format!("{} · {reason}", product.name),
            }),
        }
    }
    Ok(scan)
}

fn vst3_extension(path: &Path) -> bool {
    path.extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("vst3"))
}

#[derive(Default)]
struct Packages(BTreeMap<PathBuf, bool>);

impl Packages {
    // Only the canonical directory can define a package boundary. A .vst3
    // alias requests a probe, but cannot turn its parent into a package.
    fn opaque(&mut self, path: &Path) -> bool {
        if let Some(&known) = self.0.get(path) {
            return known;
        }
        let opaque = vst3_extension(path)
            || (path.join("Contents/Info.plist").is_file() && path.join("Contents/MacOS").is_dir());
        self.0.insert(path.into(), opaque);
        opaque
    }

    fn private(&mut self, path: &Path) -> bool {
        // Check every canonical ancestor, even when the only requested root
        // is a public symlink that bypasses an enclosing package.
        path.ancestors().skip(1).any(|ancestor| {
            if !self.opaque(ancestor) {
                return false;
            }
            // Applications can ship a public VST3 library at this location.
            !(ancestor
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("app"))
                && path.starts_with(ancestor.join("Contents/VST3")))
        })
    }
}

fn candidates(roots: &[PathBuf], failures: &mut Vec<Failure>) -> BTreeMap<PathBuf, PathBuf> {
    let mut packages = Packages::default();
    let mut visited = BTreeSet::new();
    let mut probes = BTreeMap::new();
    let mut pending = roots
        .iter()
        .cloned()
        .map(|path| (path, true))
        .collect::<Vec<_>>();
    while let Some((path, explicit)) = pending.pop() {
        let target = match path.canonicalize() {
            Ok(target) => target,
            Err(error) => {
                failures.push(Failure {
                    path,
                    reason: error.to_string(),
                });
                continue;
            }
        };
        let probe = vst3_extension(&path) || vst3_extension(&target);
        let directory = target.is_dir();
        if !probe && !directory {
            if explicit {
                failures.push(Failure {
                    path,
                    reason: "Expected a VST3 bundle or a directory".into(),
                });
            }
            continue;
        }
        if packages.private(&target) {
            continue;
        }
        if probe {
            // Probe once per target, reporting the same visible alias on error
            // regardless of the order in which the caller supplied the roots.
            let name = probes.entry(target.clone()).or_insert_with(|| path.clone());
            if path < *name {
                name.clone_from(&path);
            }
        }
        // An ordinary directory may only be reachable through a misleading
        // .vst3 link. Keep walking it independently of the queued probe.
        if !directory || packages.opaque(&target) || !visited.insert(target.clone()) {
            continue;
        }
        match target.read_dir() {
            Ok(entries) => {
                for entry in entries {
                    match entry {
                        Ok(entry) => pending.push((entry.path(), false)),
                        Err(error) => failures.push(Failure {
                            path: target.clone(),
                            reason: error.to_string(),
                        }),
                    }
                }
            }
            Err(error) => failures.push(Failure {
                path,
                reason: error.to_string(),
            }),
        }
    }
    probes
}

/// Run on a control worker. Each rescan is a fresh, independent catalog.
/// Resolve package aliases before probing, without following directory cycles.
pub fn scan(roots: &[PathBuf], timeout: Duration) -> Scan {
    let mut scan = Scan::default();
    for (path, visible) in candidates(roots, &mut scan.failures) {
        match probe(&path, timeout) {
            Ok(found) => {
                scan.classes
                    .extend(found.classes.into_iter().map(|mut plugin| {
                        plugin.module = path.clone();
                        plugin
                    }));
                scan.failures.extend(found.failures);
            }
            Err(reason) => scan.failures.push(Failure {
                path: visible,
                reason,
            }),
        }
    }
    scan.failures.sort_by(|a, b| a.path.cmp(&b.path));
    scan
}

fn probe(path: &Path, timeout: Duration) -> Result<Scan, String> {
    // Drain while polling, regardless of how much a plugin logs to stdout.
    // Never block on EOF from a helper a plugin may have spawned.
    let (mut reader, writer) = UnixStream::pair().map_err(|e| e.to_string())?;
    reader.set_nonblocking(true).map_err(|e| e.to_string())?;
    let mut child = Command::new(std::env::current_exe().map_err(|e| e.to_string())?)
        .arg(PROBE)
        .arg(path)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .stdout(OwnedFd::from(writer))
        .spawn()
        .map_err(|e| e.to_string())?;
    let started = Instant::now();
    let mut bytes = Vec::new();
    let result = loop {
        let status = match child.try_wait() {
            Ok(status) => status,
            Err(e) => break Err(e.to_string()),
        };
        let available = MAX_REPLY + 1 - bytes.len();
        if let Err(e) = Read::by_ref(&mut reader)
            .take(available as u64)
            .read_to_end(&mut bytes)
            && e.kind() != io::ErrorKind::WouldBlock
        {
            break Err(e.to_string());
        }
        if bytes.len() > MAX_REPLY {
            break Err("VST3 scan reply too large".into());
        }
        if let Some(status) = status {
            if !status.success() {
                break Err(format!("VST3 scan failed with {status}"));
            }
            let Some(payload) = bytes
                .rsplit(|&b| b == b'\n')
                .find_map(|line| line.strip_prefix(MARKER))
            else {
                break Err("Missing VST3 scan reply".into());
            };
            return serde_json::from_slice(payload)
                .map_err(|e| format!("Invalid VST3 scan reply ({e})"))?;
        }
        if started.elapsed() >= timeout {
            break Err(format!("VST3 scan timed out after {timeout:?}"));
        }
        std::thread::sleep(Duration::from_millis(5));
    };
    let _ = child.kill();
    let _ = child.wait();
    result
}
