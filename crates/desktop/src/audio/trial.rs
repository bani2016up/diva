//! Reproducible opt-in macOS trial. Never falls back to the speakers or changes system audio.
use super::{Request, Workspace};
use crate::application;
use diva_domain::{Command, Id, NodeKind, Signal, SignalDisplay, Time};
use diva_engine::{Analysis, CallbackTiming, DeviceSettings, list_devices};
use rune::tooling::headless::{HeadlessStepper, HeadlessStepperConfig};
use rune::{Key, Runtime};
use std::time::{Duration, Instant};

type Window = HeadlessStepper<Workspace>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Load {
    Playback,
    Notes,
    Pan,
    Rewire,
}

struct Fixture {
    source: Id,
    cable: Id,
    start: Time,
}

impl Fixture {
    fn new(s: &Workspace) -> Self {
        let p = s.project();
        let source = p
            .nodes
            .iter()
            .find(|n| n.kind == NodeKind::Oscillator)
            .expect("oscillator")
            .id;
        let cable = p
            .connections
            .iter()
            .find(|c| p.node(c.from).unwrap().kind.output(c.port) == Some(Signal::Audio))
            .expect("audio cable")
            .id;
        Self {
            source,
            cable,
            start: s.transport.cursor,
        }
    }

    fn set_up(&self, window: &mut Window, mode: Analysis, load: Load) {
        let key = format!("roll-{}", self.source);
        window.update(|s, tx| {
            s.pause();
            while s.session.can_undo() {
                s.history(false)
            }
            s.seek(self.start);
            s.transport.follow = load != Load::Notes;
            s.default_display = if mode == Analysis::All {
                SignalDisplay::SpectrumPeak
            } else {
                SignalDisplay::Wire
            };
            s.inspect(match mode {
                Analysis::Selected(id) => Some(id),
                _ => None,
            });
            s.send_audio(Request::Analysis(mode));
            s.canvas.shortcut(&Key::Text("f".into()));
            s.canvas.pan_tool = load == Load::Pan;
            if load == Load::Notes {
                s.focus_node(self.source)
            }
            tx.instant();
        });
        window.step_frame().unwrap();
        press(window.runtime_mut(), "play");
        let until = Instant::now() + Duration::from_secs(10);
        loop {
            window.step_frame().unwrap();
            let s = window.state();
            if s.status.playing && s.transport.cursor != self.start {
                break;
            }
            assert!(
                Instant::now() < until,
                "playback did not advance, {:?}",
                s.notice
            );
            std::thread::sleep(Duration::from_millis(12));
        }
        if load == Load::Notes {
            assert!(window.runtime().find(&key).is_some())
        }
        if load == Load::Pan {
            window.runtime_mut().pointer_down(360., 320.)
        }
    }

    fn edit(&self, rt: &mut Runtime<Workspace>, load: Load, n: usize) {
        match load {
            Load::Playback => (),
            Load::Pan => {
                let t = n as f32 * 0.3;
                rt.pointer_move(360. + t.sin() * 100., 320. + t.cos() * 50.)
            }
            Load::Notes => {
                let [x, y, w, h] = rt.presented(&format!("roll-{}", self.source)).unwrap().0;
                let x = x + 0.52 * w;
                let y = y + 0.96 * h;
                rt.pointer_down(x, y);
                rt.pointer_up(x, y);
            }
            Load::Rewire => {
                if n.is_multiple_of(10) {
                    rt.update(|s, tx| {
                        if s.project().connection(self.cable).is_some() {
                            assert!(s.apply(Command::Disconnect(self.cable)));
                        } else {
                            s.history(false)
                        }
                        tx.instant()
                    });
                } else if !rt.state.status.playing {
                    press(rt, "play")
                }
            }
        }
    }
}

fn press(rt: &mut Runtime<Workspace>, key: &str) {
    let (x, y) = rt.find(key).unwrap_or_else(|| panic!("missing {key}"));
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
}

fn process() -> (f64, f64) {
    let out = std::process::Command::new("/bin/ps")
        .args(["-p", &std::process::id().to_string(), "-o", "rss=,time="])
        .output()
        .unwrap();
    let raw = String::from_utf8_lossy(&out.stdout);
    let mut fields = raw.split_whitespace();
    let memory = fields.next().unwrap().parse::<f64>().unwrap() / 1024.;
    let seconds = fields
        .next()
        .unwrap()
        .split(':')
        .fold(0., |sum, part| sum * 60. + part.parse::<f64>().unwrap());
    (memory, seconds)
}

fn distribution(mut times: Vec<f64>) -> String {
    times.sort_by(f64::total_cmp);
    if times.is_empty() {
        return "n/a".into();
    }
    let quantile = |q: f64| times[((times.len() - 1) as f64 * q).round() as usize];
    format!(
        "{:.3}/{:.3}/{:.3}",
        quantile(0.5),
        quantile(0.95),
        quantile(1.)
    )
}

fn callbacks(s: &Workspace) -> Vec<CallbackTiming> {
    let bridge = s.audio.as_ref().unwrap();
    std::mem::take(&mut bridge.mail.lock().unwrap().timings)
}

fn measure(window: &mut Window, fixture: &Fixture, mode: Analysis, load: Load, count: usize) {
    fixture.set_up(window, mode, load);
    let s = window.state();
    let song = s.project().name.clone();
    let initial = s.status.xruns;
    let device = s.status.device.clone().unwrap();
    assert!(device.name.contains("BlackHole"));
    let (rss, cpu) = process();
    callbacks(s);
    let mut inputs = Vec::new();
    let mut frames = Vec::new();
    let mut gpu = Vec::new();
    let mut advancing = 0;
    let mut revisions = 0;
    let mut current_revision = window.state().session.revision();
    let mut audible = 0;
    let start = Instant::now();
    for n in 0..count {
        let now = Instant::now();
        fixture.edit(window.runtime_mut(), load, n);
        inputs.push(now.elapsed().as_secs_f64() * 1000.);
        let frame = window.step_frame().unwrap();
        let ms = now.elapsed().as_secs_f64() * 1000.;
        frames.push(ms);
        if let Some(value) = frame.gpu_ms {
            gpu.push(value);
        }
        if ms > 100. {
            eprintln!(
                "STALL {song} {mode:?} {load:?} {n} frame={ms:.2} update={:.2} paint={:.2} layout={:.2} encode={:.2}",
                frame.update_ms, frame.paint_ms, frame.layout_ms, frame.encode_ms
            )
        }
        let next_revision = window.state().session.revision();
        revisions += usize::from(next_revision != current_revision);
        current_revision = next_revision;
        let status = &window.state().status;
        advancing += usize::from(status.playing);
        audible += usize::from(status.master.peak_db.iter().any(|v| *v > -100.));
        std::thread::sleep(Duration::from_secs_f64(1. / 30.).saturating_sub(now.elapsed()));
    }
    let wall = start.elapsed().as_secs_f64();
    let captured = callbacks(window.state());
    let (after, end_cpu) = process();
    let misses = captured
        .iter()
        .filter(|c| c.nanos * device.rate as u64 > c.frames as u64 * 1_000_000_000)
        .count();
    let xruns = window.state().status.xruns.saturating_sub(initial);
    let level = match mode {
        Analysis::All => "all",
        Analysis::Off => "off",
        Analysis::Selected(_) => "one",
        Analysis::Equalizer(_) => "equalizer",
    };
    eprintln!(
        "TRIAL | {song} | {load:?} | {level} | {} | {} | {} | {:.2} | {} | {} | {} | {} | {} | {} | {} | {} | {:.0} | {:.1} |",
        device.rate,
        device.buffer,
        count,
        wall,
        distribution(inputs),
        distribution(frames),
        distribution(gpu),
        distribution(captured.iter().map(|c| c.nanos as f64 / 1e6).collect()),
        captured.len(),
        misses,
        xruns,
        format_args!("{advancing}/{audible}"),
        100. * (end_cpu - cpu) / wall,
        rss.max(after)
    );
    assert!(advancing > 0 && !captured.is_empty());
    assert!(window.state().status.error.is_none());
    if load == Load::Pan {
        window.runtime_mut().pointer_up(360., 320.);
    }
    if matches!(load, Load::Notes | Load::Rewire) {
        assert!(revisions >= count / 10, "{revisions} edits under {load:?}")
    }
    press(window.runtime_mut(), "stop");
    window.step_frame().unwrap();
}

#[test]
#[ignore = "requires macOS Metal and the BlackHole 2ch virtual audio output"]
fn rune_playback_matrix() {
    let device = list_devices()
        .unwrap()
        .into_iter()
        .find(|d| d.name == "BlackHole 2ch")
        .expect("BlackHole 2ch must be available");
    let count = std::env::var("DIVA_TRIAL_FRAMES")
        .ok()
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(60)
        .clamp(12, 300);
    for song in ["Night Drive", "First Light"] {
        let mut s = Workspace::demo(song);
        assert!(s.files.ready());
        let fixture = Fixture::new(&s);
        s.connect_audio(DeviceSettings {
            id: Some(device.id.clone()),
            ..Default::default()
        });
        let config = HeadlessStepperConfig::default().scale(2.).fps(30.);
        let mut window = application()
            .with_state(s)
            .headless_stepper(config)
            .unwrap();
        window.step_frame().unwrap();
        for mode in [
            Analysis::Off,
            Analysis::Selected(fixture.cable),
            Analysis::All,
        ] {
            for load in [Load::Playback, Load::Notes, Load::Pan, Load::Rewire] {
                measure(&mut window, &fixture, mode, load, count);
            }
        }
        window.finish().unwrap();
    }
}

fn save_frame(window: &mut Window, name: &str) {
    let image = window.read_rgba_buffer().unwrap();
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/screenshots");
    std::fs::create_dir_all(&folder).unwrap();
    let data = rune::encode_png_rgba8(image.width, image.height, &image.bytes).unwrap();
    std::fs::write(folder.join(format!("{name}.png")), data).unwrap();
}

fn live_frame(window: &mut Window, source: Id) {
    window.runtime_mut().pointer_move(2., 2.);
    let deadline = Instant::now() + Duration::from_secs(8);
    loop {
        std::thread::sleep(Duration::from_millis(32));
        window.step_frame().unwrap();
        let s = window.state();
        let status = &s.status;
        if status.playing
            && status.midi.values().filter(|held| !held.is_empty()).count() == 3
            && !status.master.spectrum_db.is_empty()
            && status.master.peak_db.iter().any(|d| *d > -60.)
            && status
                .midi
                .get(&source)
                .is_some_and(|notes| !notes.is_empty())
            && status.signals.values().any(|m| !m.spectrum_db.is_empty())
        {
            eprintln!(
                "LIVE {} {:.4} bar {:?} dBFS, {} MIDI sources, {} cables",
                s.project().name,
                status.position,
                status.master.peak_db,
                status.midi.len(),
                status.signals.len()
            );
            break;
        }
        assert!(
            Instant::now() < deadline,
            "no live frame for {source}, {:?}",
            s.notice
        );
    }
}

#[test]
#[ignore = "renders 2x Metal PNGs with real instrument analysis through BlackHole 2ch"]
fn capture_workspace() {
    let device = list_devices()
        .unwrap()
        .into_iter()
        .find(|d| d.name == "BlackHole 2ch")
        .expect("BlackHole 2ch must be available");
    let mut s = Workspace::demo("Night Drive");
    assert!(s.files.ready());
    let fixture = Fixture {
        start: Time::bars(12),
        ..Fixture::new(&s)
    };
    let source = fixture.source;
    let sources: Vec<_> = s
        .project()
        .nodes
        .iter()
        .filter(|n| n.kind == NodeKind::Oscillator)
        .map(|n| n.id)
        .collect();
    assert_eq!(sources.len(), 3);
    for id in &sources {
        assert!(
            s.project().active_placement(*id, fixture.start).is_some(),
            "every branch needs an active placement at the overview cue"
        );
    }
    let group = s
        .project()
        .groups
        .iter()
        .find(|g| g.name == "Air & Space")
        .unwrap()
        .id;
    let instrument = s
        .project()
        .nodes
        .iter()
        .find(|n| n.name == "Glass Keys")
        .unwrap()
        .id;
    s.connect_audio(DeviceSettings {
        id: Some(device.id),
        ..Default::default()
    });
    let config = HeadlessStepperConfig::default().scale(2.).fps(30.);
    let mut window = application()
        .with_state(s)
        .headless_stepper(config)
        .unwrap();
    window.step_frame().unwrap();
    fixture.set_up(&mut window, Analysis::All, Load::Playback);
    live_frame(&mut window, source);
    for id in sources {
        let p = window
            .state()
            .project()
            .active_placement(id, window.state().transport.cursor)
            .unwrap();
        assert!(
            window
                .runtime()
                .find(&format!("current-{}", p.id))
                .is_some()
        );
    }
    save_frame(&mut window, "night-drive");
    press(window.runtime_mut(), &format!("fit-node-{source}"));
    live_frame(&mut window, source);
    assert!(
        window
            .runtime()
            .find(&format!("page-cursor-{source}"))
            .is_some()
    );
    save_frame(&mut window, "piano");
    press(window.runtime_mut(), "fit-canvas");
    window.step_frame().unwrap();
    press(window.runtime_mut(), &format!("fit-group-{group}"));
    live_frame(&mut window, source);
    save_frame(&mut window, "effects");
    press(window.runtime_mut(), "fit-canvas");
    window.step_frame().unwrap();
    window.resize((960., 520.), 2.).unwrap();
    live_frame(&mut window, source);
    save_frame(&mut window, "compact");
    window.resize((1512., 982.), 2.).unwrap();
    window.step_frame().unwrap();
    press(window.runtime_mut(), "stop");
    window.step_frame().unwrap();
    press(window.runtime_mut(), &format!("fit-node-{instrument}"));
    window.step_frame().unwrap();
    press(window.runtime_mut(), &format!("sound-{instrument}"));
    window.runtime_mut().pointer_move(2., 2.);
    window.step_frame().unwrap();
    assert!(window.runtime().find("sounds-Drums").is_some());
    save_frame(&mut window, "sounds");
    window.finish().unwrap();
}

mod song;
