use super::*;
use crate::{fixtures::*, live_tests::no_heap};
use diva_domain::{Project, Time};
use tempfile::tempdir;

struct Fake {
    connected: Vec<Endpoint>,
    default: Option<String>,
    fail: bool,
    opened: Vec<String>,
}

fn endpoint(id: &str, channels: u16, rate: u32, format: SampleFormat) -> Endpoint {
    Endpoint {
        id: id.into(),
        name: format!("{id} output"),
        rate,
        formats: vec![Format {
            channels,
            rates: 44_100..=48_000,
            buffers: Some(64..=512),
            format,
        }],
    }
}
impl Fake {
    fn new() -> Self {
        Self {
            connected: vec![
                endpoint("Mac", 2, 44_100, SampleFormat::F32),
                endpoint("USB", 4, 48_000, SampleFormat::I16),
            ],
            default: Some("Mac".into()),
            fail: false,
            opened: Vec::new(),
        }
    }
}
impl Backend for Fake {
    type Stream = Output;
    fn resolve(&mut self, choice: Option<&str>) -> Result<Endpoint, EngineError> {
        let target = choice
            .or(self.default.as_deref())
            .unwrap_or("System Default");
        self.connected
            .iter()
            .find(|e| e.id == target)
            .cloned()
            .ok_or_else(|| missing(choice))
    }
    fn open(
        &mut self,
        _settings: &DeviceSettings,
        selected: &Selection,
        output: Output,
    ) -> Result<Self::Stream, EngineError> {
        if self.fail {
            return Err(EngineError::Device("Interface in use".into()));
        }
        self.opened.push(selected.info.id.clone());
        Ok(output)
    }
}
fn usb() -> DeviceSettings {
    DeviceSettings {
        id: Some("USB".into()),
        first_channel: 2,
        rate: 48_000,
        buffer: 128,
    }
}
fn tick(host: &mut Host<Fake>) {
    let output = &mut host.active.as_mut().unwrap().stream;
    let mut buffer = vec![0f32; output.channels * 128];
    output.render(&mut buffer);
    host.poll();
}

#[test]
fn first_launch_uses_system_format_and_follows_changes_until_explicit_selection() {
    let mut host = Host::new(Fake::new(), DeviceSettings::default());
    tick(&mut host);
    let device = host.poll().device.as_ref().unwrap();
    assert_eq!(
        (
            device.id.as_str(),
            device.rate,
            device.buffer,
            device.format.as_str()
        ),
        ("Mac", 44_100, 128, "f32")
    );
    assert_eq!(device.rates, vec![44_100, 48_000]);
    host.backend.default = Some("USB".into());
    host.active
        .as_mut()
        .unwrap()
        .stream
        .events
        .notify(ErrorKind::DeviceChanged);
    assert_eq!(host.poll().device.as_ref().unwrap().id, "USB");
    host.select(usb()).unwrap();
    host.backend.default = Some("Mac".into());
    host.active
        .as_mut()
        .unwrap()
        .stream
        .events
        .notify(ErrorKind::DeviceChanged);
    assert_eq!(host.poll().device.as_ref().unwrap().id, "USB");
    assert_eq!(host.poll().device.as_ref().unwrap().first_channel, 2);
}

#[test]
fn rejected_system_default_reports_the_available_channel_count() {
    for (channels, first_channel, label) in [
        (0, 0, "0 output channels"),
        (2, 2, "2 output channels"),
        (1, 0, "1 output channel"),
    ] {
        let mut backend = Fake::new();
        backend.connected[0].formats[0].channels = channels;
        let settings = DeviceSettings {
            first_channel,
            ..DeviceSettings::default()
        };
        let mut host = Host::new(backend, settings);
        assert!(host.backend.opened.is_empty());
        let status = host.poll();
        assert!(status.device.is_none());
        let error = status.error.as_deref().unwrap();
        assert!(
            error.contains(&format!("Mac output supports {label}.")),
            "{error}"
        );
    }
}

#[test]
fn hotplug_never_falls_back_to_speakers_and_reopens_paused_at_the_same_position() {
    let mut host = Host::new(Fake::new(), usb());
    let p = Project::new("Playback");
    host.update(&p, &PatchPaths::new()).unwrap();
    host.action(Action::Play);
    tick(&mut host);
    assert!(host.poll().playing);
    let position = host.poll().position;
    let device = host.backend.connected.pop().unwrap();
    host.active
        .as_ref()
        .unwrap()
        .stream
        .events
        .notify(ErrorKind::DeviceNotAvailable);
    let status = host.poll();
    assert!(!status.playing);
    assert!(status.device.is_none());
    assert!(status.error.as_ref().unwrap().contains("USB"));
    host.update(&p, &PatchPaths::new()).unwrap();
    host.action(Action::Play);
    assert!(!host.poll().playing);
    host.backend.connected.push(device);
    host.next_probe = Instant::now();
    host.poll();
    tick(&mut host);
    assert_eq!(host.backend.opened, ["USB", "USB"]);
    assert!(!host.poll().playing);
    assert_eq!(host.poll().position, position);
    host.action(Action::Play);
    tick(&mut host);
    assert!(host.poll().playing);
}

#[test]
fn failed_configuration_or_open_keeps_previous_audio_and_allows_unsupported_device_startup() {
    let mut host = Host::new(Fake::new(), DeviceSettings::default());
    host.update(&Project::new("Safe"), &PatchPaths::new())
        .unwrap();
    host.action(Action::Play);
    tick(&mut host);
    for invalid in [
        DeviceSettings {
            first_channel: u16::MAX,
            ..usb()
        },
        DeviceSettings {
            rate: 96_000,
            ..usb()
        },
        DeviceSettings {
            buffer: 1024,
            ..usb()
        },
        DeviceSettings {
            id: Some("gone".into()),
            ..usb()
        },
    ] {
        assert!(host.select(invalid).is_err());
        tick(&mut host);
        assert!(host.poll().playing);
        assert_eq!(host.poll().device.as_ref().unwrap().id, "Mac");
    }
    host.backend.fail = true;
    assert!(host.select(usb()).is_err());
    tick(&mut host);
    assert!(host.poll().playing);
    assert_eq!(host.backend.opened, ["Mac"]);
    let mut absent = Host::new(
        Fake::new(),
        DeviceSettings {
            id: Some("Missing".into()),
            ..usb()
        },
    );
    absent
        .update(&Project::new("Editable"), &PatchPaths::new())
        .unwrap();
    absent.action(Action::Seek(Time::new(1, 2)));
    assert_eq!(absent.poll().position, 0.5);
    assert!(absent.poll().error.as_ref().unwrap().contains("Missing"));
    assert!(absent.backend.opened.is_empty());
    absent.clear();
    assert_eq!(absent.poll().position, 0.);
}

#[test]
fn actual_odd_sized_interleaved_buffers_map_only_the_selected_pair_and_report_timing() {
    let mut host = Host::new(Fake::new(), usb());
    let temp = tempdir().unwrap();
    let (mut p, _, inst) = reference();
    let path = collected(&mut p, inst, temp.path());
    host.update(&p, &PatchPaths::from([(inst, path)])).unwrap();
    host.action(Action::Play);
    let output = &mut host.active.as_mut().unwrap().stream;
    for size in [64, 127, 128, 256, 1025] {
        let mut interleaved = vec![i16::MIN; size * 4];
        no_heap(|| output.render(&mut interleaved));
        assert!(
            interleaved
                .as_chunks::<4>()
                .0
                .iter()
                .all(|c| c[0] == 0 && c[1] == 0)
        );
        assert!(
            interleaved
                .as_chunks::<4>()
                .0
                .iter()
                .any(|c| c[2].abs() > 500 && (i32::from(c[2]) - 2 * i32::from(c[3])).abs() < 30)
        );
    }
    output.events.notify(ErrorKind::Xrun);
    let status = host.poll();
    assert_eq!(status.device.as_ref().unwrap().buffer, 1025);
    assert_eq!(status.position, 1600. / 96_000.);
    assert_eq!(status.xruns, 1);
    let times = host.timings();
    assert_eq!(
        times.iter().map(|t| t.frames).collect::<Vec<_>>(),
        [64, 127, 128, 256, 1025]
    );
    assert!(times.iter().all(|t| t.nanos > 0));
    assert!(host.timings().is_empty());
}

#[test]
fn repeated_starts_retrigger_the_same_sample_even_when_pause_shares_a_callback() {
    let mut host = Host::new(Fake::new(), usb());
    let temp = tempdir().unwrap();
    let (mut project, osc, instrument) = reference();
    let path = collected(&mut project, instrument, temp.path());
    host.update(&project, &PatchPaths::from([(instrument, path)]))
        .unwrap();
    // At 120 BPM the E4 attack is 130 frames after this marker, in block two.
    let marker = Time::new(47_870, 96_000);
    host.action(Action::Seek(marker));
    for separate_pause in [false, true, false] {
        host.action(Action::Pause);
        if separate_pause {
            tick(&mut host);
            assert!(!host.poll().playing);
        }
        host.action(Action::PlayFrom(marker));
        let output = &mut host.active.as_mut().unwrap().stream;
        let mut data = [0i16; 256 * 4];
        no_heap(|| output.render(&mut data));
        let (frames, _) = data.as_chunks::<4>();
        let first = frames.iter().position(|frame| frame[2] != 0);
        assert_eq!(first, Some(130));
        let status = host.poll();
        assert_eq!(status.position, (47_870. + 256.) / 96_000.);
        assert_eq!(status.midi[&osc][0].pitch, 64);
        assert!(status.playing);
        assert!(status.error.is_none());
    }
}

#[test]
fn start_from_a_marker_is_one_queue_action_and_obeys_loop_and_song_end() {
    let mut host = Host::new(Fake::new(), usb());
    let (mut p, _, _) = reference();
    host.update(&p, &PatchPaths::new()).unwrap();
    tick(&mut host);
    let marker = Time::new(7, 8);
    // Leave one command slot in the 64-entry audio queue.
    for _ in 0..63 {
        host.action(Action::Release);
    }
    host.action(Action::PlayFrom(marker));
    tick(&mut host);
    let status = host.poll();
    assert!(status.error.is_none());
    assert_eq!(status.position, marker.as_f64() + 128. / 96_000.);
    host.action(Action::Seek(p.length));
    tick(&mut host);
    assert!(!host.poll().playing);
    host.action(Action::PlayFrom(marker));
    tick(&mut host);
    assert_eq!(host.poll().position, marker.as_f64() + 128. / 96_000.);
    p.loop_range.enabled = true;
    p.loop_range.start = Time::ONE;
    host.update(&p, &PatchPaths::new()).unwrap();
    host.action(Action::PlayFrom(marker));
    tick(&mut host);
    assert_eq!(host.poll().position, 96_128. / 96_000.);
}

#[test]
fn callback_observes_first_signal_even_after_a_silent_internal_block() {
    let mut host = Host::new(Fake::new(), usb());
    let temp = tempdir().unwrap();
    let (mut p, _, instrument) = reference();
    let path = collected(&mut p, instrument, temp.path());
    host.update(&p, &PatchPaths::from([(instrument, path)]))
        .unwrap();
    let mut data = [i16::MIN; 256 * 4];
    for (action, audible) in [
        (Action::Seek(Time::new(47_870, 96_000)), false),
        (Action::Play, true),
        (Action::Stop, false),
    ] {
        host.action(action);
        let output = &mut host.active.as_mut().unwrap().stream;
        let before = Instant::now();
        no_heap(|| output.render(&mut data));
        let after = Instant::now();
        assert!(data[..128 * 4].iter().all(|&v| v == 0));
        assert_eq!(data.iter().any(|&v| v != 0), audible);
        let measurement = host.timings()[0];
        assert!((before..=after).contains(&measurement.started));
        assert_eq!(measurement.signal, audible);
    }
}

#[test]
fn lost_stream_reopens_at_the_new_format_and_waits_for_play() {
    let mut host = Host::new(Fake::new(), DeviceSettings::default());
    host.update(&Project::new("Playback"), &PatchPaths::new())
        .unwrap();
    host.action(Action::Play);
    tick(&mut host);
    host.backend.connected[0].rate = 48_000;
    host.active
        .as_ref()
        .unwrap()
        .stream
        .events
        .notify(ErrorKind::StreamInvalidated);
    assert!(!host.poll().playing);
    host.next_probe = Instant::now();
    host.poll();
    tick(&mut host);
    assert_eq!(host.poll().device.as_ref().unwrap().rate, 48_000);
    assert!(!host.poll().playing);
}

#[test]
fn audio_player_reconnects_the_last_complete_revision_after_output_loss() {
    let dir = tempdir().unwrap();
    let (mut project, paths) = crate::audio_player_tests::song(dir.path());
    let b = project.audio_placements[1].recording;
    project.audio_placements.truncate(1);
    let mut host = Host::new(Fake::new(), usb());
    host.update(&project, &paths).unwrap();
    let mut empty = paths.clone();
    empty.insert(b, Default::default());
    assert!(matches!(
        host.update(&project, &empty),
        Err(EngineError::Dependency(_))
    ));
    host.action(Action::Play);
    tick(&mut host);
    let position = host.poll().position;
    assert!(host.poll().playing && position > 0.);

    let device = host.backend.connected.pop().unwrap();
    host.active
        .as_ref()
        .unwrap()
        .stream
        .events
        .notify(ErrorKind::DeviceNotAvailable);
    assert!(host.poll().device.is_none());
    let mut missing = paths.clone();
    missing.remove(&b).unwrap();
    let mut edit = project.clone();
    edit.bpm = 95.;
    assert!(matches!(
        host.update(&edit, &missing),
        Err(EngineError::Dependency(_))
    ));
    assert_eq!(
        host.current.as_ref().unwrap(),
        &(project, paths, Instruments::new())
    );

    host.backend.connected.push(device);
    host.next_probe = Instant::now();
    assert_eq!(host.poll().device.as_ref().unwrap().id, "USB");
    tick(&mut host);
    assert_eq!(host.poll().position, position);
    assert!(!host.poll().playing);
    host.action(Action::Play);
    tick(&mut host);
    assert!(host.poll().playing);
}

#[test]
fn no_device_accepts_a_disabled_host_and_reattaches_a_silent_plan() {
    use diva_domain::{Command, Requirement, Session, VstBus, VstInstrument};
    let (project, _, id) = reference();
    let mut session = Session::new(project).unwrap();
    let layout = VstInstrument {
        outputs: vec![VstBus {
            id: Id::new(),
            index: 0,
            channels: 2,
            name: "Main".into(),
            arrangement: 3,
        }],
    };
    let requirement = Requirement {
        kind: "VST3".into(),
        product_id: "44495641565354335445535400000001".into(),
        name: "Pulse".into(),
        vendor: "Diva".into(),
        version: "1".into(),
        nodes: vec![id],
        state: Some("unavailable".into()),
    };
    session
        .execute(Command::Compound(vec![
            Command::BindVstInstrument(id, layout, Box::new(requirement)),
            Command::SetDisabled(id, true),
        ]))
        .unwrap();
    let mut backend = Fake::new();
    backend.default = None;
    let mut host = Host::new(backend, DeviceSettings::default());
    assert!(host.active.is_none());
    host.update(session.project(), &PatchPaths::new()).unwrap();
    host.select(usb()).unwrap();
    host.action(Action::Play);
    tick(&mut host);
    assert!(host.poll().playing);
    session.execute(Command::SetDisabled(id, false)).unwrap();
    assert!(matches!(
        host.update(session.project(), &PatchPaths::new()),
        Err(EngineError::Dependency(_))
    ));
    assert!(host.poll().playing);
}
