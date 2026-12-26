use crate::{
    Analysis, BLOCK, MeterReading,
    analysis::{Analyzer, Feed, Levels, SpectrumReader},
    fixtures::*,
    render::{Observer, Player},
    render_tests::plan,
};
use diva_domain::*;
use std::time::{Duration, Instant};

#[test]
fn actual_post_send_and_master_peaks_hold_for_one_second_and_latch_over_unity() {
    let (mut p, _, inst) = reference();
    let cable = p.connections[1].id;
    p.connections[1].controls.insert(Param::Send, 6.);
    let master = p.master().id;
    node_mut(&mut p, master).controls.insert(Param::Volume, -6.);
    let (mut feed, _reader) = Feed::channel(1);
    let mut levels = Levels::new(&p, 48_000);
    let view = levels.published();
    let mut player = Player::new(plan(&p));
    player.play();
    player
        .render(&mut [[0.; 2]; 1], &mut levels.observe(&mut feed))
        .unwrap();
    let left = view.signal(cable);
    assert!((left.peak_db[0] - 6.).abs() < 1e-4);
    assert!((left.peak_db[1] + 0.0206).abs() < 1e-4);
    assert_eq!(left.clip, [true, false]);
    assert!(view.master().peak_db[0].abs() < 1e-4);
    assert_eq!(view.master().clip, [false, false]);
    assert_eq!(view.voices(inst), 1);
    levels.idle(47_999);
    assert!(view.signal(cable).peak_db[0] > 5.9);
    levels.idle(1);
    assert_eq!(view.signal(cable).peak_db, [f32::NEG_INFINITY; 2]);
    assert_eq!(view.signal(cable).clip, [true, false]);
    levels.reset_clip();
    assert_eq!(view.signal(cable).clip, [false, false]);
    assert_eq!(view.voices(inst), 0);
    levels.observe(&mut feed).master(&[[1., -1.], [0.2, -1.01]]);
    assert_eq!(view.master().clip, [false, true]);
    levels.reset_clip();
    assert_eq!(view.master().clip, [false, false]);
}

#[test]
fn logarithmic_spectrum_preserves_opposite_polarity_stereo_and_silence() {
    let mut fft = Analyzer::new(48_000);
    let mut samples = vec![[0.; 2]; 4096];
    for (i, frame) in samples.iter_mut().enumerate() {
        let signal = 0.5 * (std::f32::consts::TAU * i as f32 * 96. / 4096.).sin();
        *frame = [signal, -signal];
    }
    let plot = fft.analyze(&samples);
    assert_eq!(plot.spectrum_db.len(), 64);
    assert!(plot.waveform.iter().any(|v| v.abs() > 0.45));
    let (bin, peak) = plot
        .spectrum_db
        .iter()
        .enumerate()
        .max_by(|a, b| a.1.total_cmp(b.1))
        .unwrap();
    let hz = 20. * 1000f32.powf(bin as f32 / 63.);
    assert!((hz - 1125.).abs() < 65., "{hz}");
    assert!((peak + 6.0206).abs() < 0.02, "{peak}");
    samples.fill([0.; 2]);
    let quiet = fft.analyze(&samples);
    assert_eq!(quiet.spectrum_db, [f32::NEG_INFINITY; 64]);
    assert!(quiet.waveform.iter().all(|v| *v == 0.));
    assert!(MeterReading::default().spectrum_db.is_empty());
    assert_eq!(MeterReading::default().peak_db, [f32::NEG_INFINITY; 2]);
}

#[test]
fn stalled_or_disabled_analysis_never_changes_master_samples_or_loses_clip_state() {
    let (mut p, _, _) = reference();
    let id = p.master().id;
    node_mut(&mut p, id).controls.insert(Param::Volume, 3.);
    let cable = p.connections[1].id;
    let mut baseline = Player::new(plan(&p));
    baseline.play();
    let mut expected = vec![[0.; 2]; 97001];
    baseline.render(&mut expected, &mut ()).unwrap();
    for mode in [Analysis::Off, Analysis::Selected(cable), Analysis::All] {
        let (mut feed, _blocked) = Feed::channel(2);
        feed.select(mode);
        let mut levels = Levels::new(&p, 48_000);
        let mut player = Player::new(plan(&p));
        player.play();
        let mut out = vec![[0.; 2]; expected.len()];
        player
            .render(&mut out, &mut levels.observe(&mut feed))
            .unwrap();
        assert_eq!(out, expected);
        assert_eq!(levels.published().master().clip, [true, false]);
        assert_eq!(feed.skipped() > 0, mode != Analysis::Off);
    }
}

#[test]
fn worker_publishes_only_requested_connections_and_ignores_old_epochs() {
    let (mut p, _, _) = reference();
    let first = p.connections[1].id;
    let mut second = p.connections[1].clone();
    second.id = Id::new();
    let other = second.id;
    p.connections.push(second);
    let mut levels = Levels::new(&p, 48_000);
    let (mut feed, rx) = Feed::channel(256);
    let reader = SpectrumReader::start(48_000, rx).unwrap();
    for mode in [Analysis::Selected(first), Analysis::All, Analysis::Off] {
        feed.select(mode);
        {
            let mut tap = levels.observe(&mut feed);
            for _ in 0..40 {
                tap.cable(first, &[[0.25, 0.]; BLOCK]);
                tap.cable(other, &[[0.75, 0.]; BLOCK]);
                tap.master(&[[1., 0.]; BLOCK]);
            }
        }
        let deadline = Instant::now() + Duration::from_secs(2);
        loop {
            let plots = reader.snapshot(feed.epoch());
            if mode == Analysis::Off {
                assert!(plots.is_empty());
                break;
            }
            if plots.len() == if mode == Analysis::All { 3 } else { 2 } {
                assert!(plots.contains_key(&None));
                assert!(plots.contains_key(&Some(first)));
                assert_eq!(plots.contains_key(&Some(other)), mode == Analysis::All);
                break;
            }
            assert!(Instant::now() < deadline, "missing {mode:?}");
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

#[test]
fn master_meter_reports_final_intersample_peak_on_pause_without_an_extra_audio_frame() {
    let (p, _, _) = reference();
    let (mut feed, _reader) = Feed::channel(1);
    let mut levels = Levels::new(&p, 48000);
    let view = levels.published();
    levels
        .observe(&mut feed)
        .programme(&[[0.8, 0.], [0.8, 0.]], None);
    levels.publish_meter(true, false);
    let during = view.programme().unwrap().0;
    levels.publish_meter(false, false);
    let paused = view.programme().unwrap().0;
    assert_eq!(paused.frames, during.frames);
    assert!(paused.true_peak_db[0] > during.true_peak_db[0] + 1.);
}

#[test]
fn master_meter_never_loses_the_final_intersample_peak_on_resume() {
    for held in [false, true] {
        let (p, _, _) = reference();
        let (mut feed, _reader) = Feed::channel(1);
        let mut levels = Levels::new(&p, 48000);
        let view = levels.published();
        levels
            .observe(&mut feed)
            .programme(&[[0.8, 0.], [0.8, 0.]], None);
        levels.publish_meter(held, held);
        let peak = view.programme().unwrap().0.true_peak_db[0];
        levels.observe(&mut feed).programme(&[[0.8, 0.]], None);
        levels.publish_meter(true, false);
        levels.publish_meter(false, false);
        let after = view.programme().unwrap().0;
        assert_eq!(after.frames, 3);
        assert!(
            after.true_peak_db[0] >= peak,
            "{peak} fell to {}",
            after.true_peak_db[0]
        );
    }
}

#[test]
fn master_meter_pan_extremes_have_one_audible_channel_and_no_phase_warning() {
    for layout in [crate::Layout::Mono, crate::Layout::Stereo] {
        for pan in [100., -100.] {
            let frame = crate::dsp::balance([0.1, 0.1], layout, pan);
            let mut meter = crate::MasterMeter::new(48000);
            meter.push(&vec![frame; 19200]);
            let m = meter.reading();
            assert_eq!(m.balance, Some(pan.signum() as f32));
            assert_eq!(m.correlation, None);
        }
    }
    let mut meter = crate::MasterMeter::new(44100);
    meter.push(&[[1e-25, -1e-25]; 128]);
    assert_eq!(meter.reading().correlation, Some(-1.));
}

#[test]
fn master_meter_pan_extremes_on_unbalanced_channels_do_not_report_false_phase() {
    for rate in [44100, 48000] {
        for pan in [100., -100.] {
            for source in [[0.5, 0.01], [0.01, -0.5], [0.5, -0.0001]] {
                let frame = crate::dsp::balance(source, crate::Layout::Stereo, pan);
                let mut meter = crate::MasterMeter::new(rate);
                meter.push(&vec![frame; rate as usize * 2 / 5]);
                let m = meter.reading();
                assert_eq!(m.balance, Some(pan.signum() as f32));
                assert_eq!(m.correlation, None, "{rate}/{pan} {source:?} -> {frame:?}");
            }
        }
    }
}
