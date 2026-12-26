use crate::{
    AudioStatus, Offline, PatchPaths,
    fixtures::{automation, node_mut, reference},
    live::{Action, Controller, Edit},
    live_tests::no_heap,
};
use diva_domain::{Command, Id, Note, Param, Project, Session, SynthPreset, Target, Time};

fn chord(preset: SynthPreset) -> (Project, Id, Id) {
    let (mut project, oscillator, instrument) = reference();
    project.loop_range.enabled = false;
    project.placements.truncate(1);
    project.patterns[0].notes = [48, 55, 60, 63]
        .map(|pitch| Note::new(pitch, Time::ZERO, Time::new(3, 4), 103))
        .to_vec();
    let mut session = Session::new(project).unwrap();
    session
        .execute(Command::SetSynth(instrument, preset))
        .unwrap();
    (session.snapshot().as_ref().clone(), oscillator, instrument)
}

fn offline(project: &Project) -> Vec<[f32; 2]> {
    let mut player = Offline::new(
        project,
        &PatchPaths::new(),
        48_000,
        Time::ZERO,
        Time::ONE,
        1.,
    )
    .expect("factory synth needs no project resource binding");
    let mut audio = vec![[0.; 2]; player.frames() as usize];
    assert_eq!(player.read(&mut audio).unwrap(), audio.len());
    audio
}

fn peak(audio: &[[f32; 2]]) -> f32 {
    audio
        .iter()
        .flatten()
        .map(|value| value.abs())
        .fold(0., f32::max)
}

fn brightness(audio: &[[f32; 2]]) -> f32 {
    let sum = audio
        .windows(2)
        .map(|p| (p[1][0] - p[0][0]).powi(2) + (p[1][1] - p[0][1]).powi(2))
        .sum::<f32>();
    sum / audio.len() as f32
}

#[test]
fn factory_presets_play_four_note_chords_with_release_and_headroom() {
    for preset in SynthPreset::ALL {
        let (project, _, _) = chord(preset);
        let audio = offline(&project);
        assert!(audio.iter().flatten().all(|value| value.is_finite()));
        let held = &audio[35_000..70_000];
        assert!((0.025..0.95).contains(&peak(held)), "{preset:?}");
        for ch in [0, 1] {
            let mean = held.iter().map(|frame| frame[ch]).sum::<f32>() / held.len() as f32;
            assert!(mean.abs() < 0.008, "{preset:?} DC {mean}");
        }
        assert!(peak(&audio[72_050..73_000]) > 0.003, "{preset:?} release");
        assert!(
            peak(&audio[130_000..]) < 0.00001,
            "{preset:?} release completed"
        );
    }
}

#[test]
fn cutoff_automation_changes_an_already_held_stereo_pad() {
    let (mut project, _, id) = chord(SynthPreset::DriftPad);
    let cutoff = Target::Node(id, Param::SynthCutoff);
    node_mut(&mut project, id)
        .controls
        .insert(Param::SynthCutoff, 14.);
    let base = offline(&project);
    automation(
        &mut project,
        cutoff,
        &[
            (Time::ZERO, 14.),
            (Time::new(1, 4), 14.),
            (Time::new(3, 8), 92.),
        ],
    );
    let swept = offline(&project);
    let unchanged = base[..20_000]
        .iter()
        .flatten()
        .zip(swept[..20_000].iter().flatten())
        .all(|(a, b)| (a - b).abs() <= 2. * f32::EPSILON);
    assert!(unchanged, "cutoff changed before the scheduled sweep");
    let (base, swept) = (&base[47_000..68_000], &swept[47_000..68_000]);
    assert!(brightness(swept) > brightness(base) * 2.5);
    assert!(
        swept
            .iter()
            .any(|frame| (frame[0] - frame[1]).abs() > 0.015)
    );
}

#[test]
fn live_synth_automation_keeps_held_voices_and_stop_resets_them() {
    let (mut project, osc, instrument) = chord(SynthPreset::PulseLead);
    let paths = PatchPaths::new();
    let (mut ui, mut audio) = Controller::channel(48_000).unwrap();
    let mut status = AudioStatus::default();
    let mut out = [[0.; 2]; 4096];
    assert_eq!(ui.update(&project, &paths).unwrap(), Edit::Plan);
    ui.action(Action::Audition(osc, 67, 102));
    no_heap(|| audio.render(&mut out));
    assert!(peak(&out) > 0.02);
    ui.action(Action::Stop);
    no_heap(|| audio.render(&mut out));
    assert_eq!(peak(&out), 0.);

    ui.action(Action::Play);
    no_heap(|| audio.render(&mut out));
    ui.poll(&mut status);
    assert!(status.playing);
    let held = status.voices[&instrument];
    assert!(held >= 4);
    node_mut(&mut project, instrument)
        .controls
        .insert(Param::SynthCutoff, 1.);
    assert_eq!(ui.update(&project, &paths).unwrap(), Edit::Score);
    no_heap(|| audio.render(&mut out));
    ui.poll(&mut status);
    assert!(status.playing);
    assert_eq!(status.voices[&instrument], held);
    ui.action(Action::Stop);
    no_heap(|| audio.render(&mut out));
    ui.poll(&mut status);
    assert_eq!(status.voices[&instrument], 0);
    assert_eq!(peak(&out), 0.);
}

#[test]
fn midi_expression_bends_all_factory_synths_and_releases_the_pedal() {
    use diva_domain::{ExpressionLane as Lane, ExpressionPoint};
    let at = |frame| Time::new(frame, 96_000);
    for preset in SynthPreset::ALL {
        let (mut project, _, id) = chord(preset);
        project.patterns[0].notes = vec![Note::new(69, at(0), at(24_000), 103)];
        let synth = node_mut(&mut project, id);
        synth.sync.clear();
        synth.controls.insert(Param::Attack, 0.);
        synth.controls.insert(Param::Release, 6.);
        let baseline = offline(&project);
        project.patterns[0].expression = [
            (Lane::Sustain, 0, 127),
            (Lane::PitchBend, 6000, 16_383),
            (Lane::PitchBend, 16_000, 8192),
            (Lane::Sustain, 34_000, 0),
        ]
        .map(|(lane, frame, value)| ExpressionPoint {
            lane,
            time: at(frame),
            value,
        })
        .to_vec();
        let audio = offline(&project);
        assert!(
            audio[..4500]
                .iter()
                .flatten()
                .zip(baseline[..4500].iter().flatten())
                .all(|(a, b)| (a - b).abs() < 1e-5),
            "{preset:?} changed before bend"
        );
        let delta = audio[8000..15_000]
            .iter()
            .flatten()
            .zip(baseline[8000..15_000].iter().flatten())
            .map(|(a, b)| (a - b).abs())
            .fold(0., f32::max);
        assert!(delta > 0.01, "{preset:?} did not respond to bend");
        assert!(
            peak(&audio[26_000..32_000]) > 0.008,
            "{preset:?} pedal did not sustain"
        );
        assert!(
            peak(&audio[40_000..]) < 0.0001,
            "{preset:?} pedal did not release"
        );
    }
}

#[test]
fn midi_expression_mod_wheel_moves_vibrato_on_a_held_pulse_lead() {
    use diva_domain::{ExpressionLane, ExpressionPoint};
    let (mut project, _, id) = chord(SynthPreset::PulseLead);
    project.patterns[0].notes.truncate(1);
    node_mut(&mut project, id)
        .controls
        .insert(Param::SynthMotion, 0.);
    let baseline = offline(&project);
    project.patterns[0].expression.push(ExpressionPoint {
        lane: ExpressionLane::Modulation,
        time: Time::new(1, 4),
        value: 127,
    });
    let modulated = offline(&project);
    assert!(
        baseline[..24_000]
            .iter()
            .flatten()
            .zip(modulated[..24_000].iter().flatten())
            .all(|(a, b)| (a - b).abs() <= 2. * f32::EPSILON)
    );
    let delta = baseline[28_000..60_000]
        .iter()
        .flatten()
        .zip(modulated[28_000..60_000].iter().flatten())
        .map(|(a, b)| (a - b).abs())
        .fold(0., f32::max);
    assert!(delta > 0.02, "no modulation on the held voice");
}
