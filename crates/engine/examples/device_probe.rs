//! Reproducible, attenuated output timing probe. Does not write project or system settings.
use diva_domain::*;
use diva_engine::{
    Analysis, AudioEngine, CallbackTiming, DeviceSettings, PatchPaths, list_devices,
};
use std::collections::BTreeSet;
use std::error::Error as StdError;
use std::path::Path;
use std::time::{Duration, Instant};
use std::{fs, thread};

struct Stats {
    median: u64,
    p95: u64,
    max: u64,
    missed: usize,
}

fn summarize(timings: &[CallbackTiming], rate: u32) -> Stats {
    let mut nanos: Vec<_> = timings.iter().map(|t| t.nanos).collect();
    nanos.sort_unstable();
    let percentile = |p: usize| nanos[(p * nanos.len()).div_ceil(100) - 1];
    let missed = timings
        .iter()
        .filter(|t| u128::from(t.nanos) * u128::from(rate) >= u128::from(t.frames) * 1_000_000_000)
        .count();
    Stats {
        median: percentile(50),
        p95: percentile(95),
        max: percentile(100),
        missed,
    }
}

fn attenuate(project: &mut Project) {
    project.metronome.enabled = false;
    project.loop_range.enabled = false;
    let master = project.master().id;
    let volume = Target::Node(master, Param::Volume);
    project.curves.retain(|c| c.target != volume);
    project
        .nodes
        .iter_mut()
        .find(|n| n.id == master)
        .unwrap()
        .controls
        .insert(Param::Volume, -30.);
    for cable in project.connections.iter_mut().filter(|c| c.to == master) {
        cable.controls.insert(Param::Send, -36.);
        project
            .curves
            .retain(|c| c.target != Target::Connection(cable.id, Param::Send));
    }
}

fn example(path: &Path) -> Result<(Project, PatchPaths), Box<dyn StdError>> {
    let root = path.canonicalize()?;
    let mut project: Project = serde_json::from_slice(&fs::read(root.join("project.diva.json"))?)?;
    project.validate()?;
    attenuate(&mut project);
    let mut patches = PatchPaths::new();
    for node in &project.nodes {
        if let Some(patch) = &node.patch {
            let asset = project
                .assets
                .iter()
                .find(|a| a.id == patch.definition)
                .ok_or("missing patch")?;
            let file = root.join(&asset.path).canonicalize()?;
            if !file.starts_with(&root) {
                return Err("uncollected patch".into());
            }
            patches.insert(node.id, file);
        }
    }
    Ok((project, patches))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Trial {
    Playing,
    Notes,
    Panning,
    Rewire,
}

fn run(
    engine: &mut AudioEngine,
    base: &Project,
    patches: &PatchPaths,
    trial: Trial,
    mode: Analysis,
    ms: u64,
) -> Result<(), Box<dyn StdError>> {
    let mut p = base.clone();
    let wire = p
        .connections
        .iter()
        .position(|c| {
            p.node(c.to).unwrap().kind == NodeKind::Effect(Effect::Reverb)
                && p.curves
                    .iter()
                    .all(|l| !matches!(l.target,Target::Connection(id,_) if id==c.id))
        })
        .ok_or("demo needs an unautomated room send")?;
    engine.stop();
    engine.update(&p, patches)?;
    engine.set_analysis(mode);
    engine.play();
    thread::sleep(Duration::from_millis(100));
    let before = engine.poll().clone();
    if let Some(error) = before.error {
        return Err(error.into());
    }
    let device = before.device.ok_or("no output device")?;
    if !before.playing {
        return Err("transport did not start".into());
    }
    engine.take_timings();
    let start = Instant::now();
    let mut turns = 0;
    let mut worst_edit = 0u128;
    let mut changes = 0usize;
    let mut play = 0.;
    let mut peak = f32::NEG_INFINITY;
    while start.elapsed() < Duration::from_millis(ms) {
        let began = Instant::now();
        let odd = turns % 2 != 0;
        match trial {
            Trial::Playing => (),
            Trial::Notes => {
                let note = p
                    .patterns
                    .iter_mut()
                    .find_map(|pattern| pattern.notes.first_mut())
                    .ok_or("missing notes")?;
                note.velocity = if odd { 83 } else { 94 };
            }
            Trial::Panning => {
                let inst = p
                    .nodes
                    .iter_mut()
                    .find(|n| n.kind == NodeKind::Instrument)
                    .ok_or("missing Instrument")?;
                inst.controls.insert(Param::Pan, if odd { 4. } else { -4. });
                inst.x += if odd { 1. } else { -1. };
            }
            Trial::Rewire => {
                if odd {
                    p.connections.insert(wire, base.connections[wire].clone())
                } else {
                    p.connections.remove(wire);
                }
            }
        }
        if trial != Trial::Playing {
            engine.update(&p, patches)?;
            worst_edit = worst_edit.max(began.elapsed().as_micros());
            if trial == Trial::Rewire {
                thread::sleep(Duration::from_millis(30));
                let stopped = engine.poll();
                if stopped.playing || stopped.voices.values().any(|&v| v > 0) {
                    return Err("structural switch failed to pause and clear voices".into());
                }
                changes += 1;
                engine.play();
            }
        }
        let status = engine.poll();
        if let Some(error) = &status.error {
            return Err(error.clone().into());
        }
        play = status.position;
        peak = peak
            .max(status.master.peak_db[0])
            .max(status.master.peak_db[1]);
        turns += 1;
        let interval = if trial == Trial::Rewire { 160 } else { 33 };
        thread::sleep(Duration::from_millis(interval).saturating_sub(began.elapsed()));
    }
    let elapsed = start.elapsed().as_millis();
    let timings = engine.take_timings();
    let after = engine.poll().clone();
    engine.stop();
    if timings.is_empty() || play <= 0. {
        return Err("no output progress".into());
    }
    let values = summarize(&timings, device.rate);
    let sizes: BTreeSet<_> = timings.iter().map(|t| t.frames).collect();
    let mode = match mode {
        Analysis::Off => "off",
        Analysis::Selected(_) => "one",
        Analysis::All => "all",
        Analysis::Equalizer(_) => "equalizer",
    };
    println!(
        "{} | {trial:?} | {mode} | {elapsed}ms | {sizes:?} | {} | {:.2} | {:.2} | {:.2} | {} | {} | {} | {worst_edit} | {changes} | {peak:.1}",
        base.name,
        timings.len(),
        values.median as f64 / 1e3,
        values.p95 as f64 / 1e3,
        values.max as f64 / 1e3,
        values.missed,
        after.xruns - before.xruns,
        after.skipped_analysis - before.skipped_analysis
    );
    Ok(())
}

fn main() -> Result<(), Box<dyn StdError>> {
    let mut args = std::env::args().skip(1);
    let available = list_devices()?;
    let Some(path) = args.next() else {
        for d in available {
            println!(
                "{} {} ch {} {} Hz {:?}",
                d.name, d.channels, d.format, d.rate, d.rates
            )
        }
        return Ok(());
    };
    let choice = args.next().unwrap_or_else(|| "default".into());
    let id = if choice == "default" {
        None
    } else {
        Some(
            available
                .iter()
                .find(|d| d.name == choice)
                .ok_or("output name not found")?
                .id
                .clone(),
        )
    };
    let (project, patches) = example(Path::new(&path))?;
    let mut engine = AudioEngine::new(DeviceSettings {
        id,
        ..Default::default()
    });
    let status = engine.poll();
    if let Some(error) = &status.error {
        return Err(error.clone().into());
    }
    let output = status.device.as_ref().unwrap();
    println!(
        "{} at {} Hz, {} ch, {}",
        output.name, output.rate, output.channels, output.format
    );
    println!(
        "song | trial | analysis | elapsed | frames | callbacks | p50us | p95us | maxus | late | xruns | skipped | edit-us | switches | dBFS"
    );
    let cable = project
        .connections
        .iter()
        .find(|c| c.controls.contains_key(&Param::Send))
        .ok_or("missing audio route")?
        .id;
    if args.next().as_deref() == Some("--full") {
        for trial in [Trial::Playing, Trial::Notes, Trial::Panning, Trial::Rewire] {
            for mode in [Analysis::Off, Analysis::Selected(cable), Analysis::All] {
                run(&mut engine, &project, &patches, trial, mode, 1_150)?;
            }
        }
    } else {
        run(
            &mut engine,
            &project,
            &patches,
            Trial::Playing,
            Analysis::All,
            700,
        )?;
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn quantiles_use_nearest_rank_and_each_callback_uses_its_own_frame_budget() {
        let timings = (1..=100)
            .rev()
            .map(|i| CallbackTiming {
                started: Instant::now(),
                frames: if i == 100 { 1 } else { 128 },
                nanos: i * 10_000,
                signal: false,
            })
            .collect::<Vec<_>>();
        let stats = summarize(&timings, 48_000);
        assert_eq!(
            (stats.median, stats.p95, stats.max, stats.missed),
            (500_000, 950_000, 1_000_000, 1)
        );
    }

    #[test]
    fn attenuation_owns_last_send_and_master_even_with_automation() {
        let mut p = Project::new("Monitor");
        let inst = Node::new(NodeKind::Instrument, "Test", 0., 0.);
        let route = Connection::new(&inst, Port::Out, p.master(), 0);
        let id = route.id;
        p.nodes.push(inst);
        p.connections.push(route);
        p.metronome.enabled = true;
        let master = p.master().id;
        p.curves
            .push(Curve::new(Target::Node(master, Param::Volume), 0.));
        p.curves
            .push(Curve::new(Target::Connection(id, Param::Send), 0.));
        attenuate(&mut p);
        p.validate().unwrap();
        assert_eq!(
            p.value(Target::Node(master, Param::Volume), Time::ZERO),
            Some(-30.)
        );
        assert_eq!(
            p.value(Target::Connection(id, Param::Send), Time::ZERO),
            Some(-36.)
        );
        assert!(!p.metronome.enabled);
    }
}
