use super::*;
use crate::{Player, schedule::Sequence};

fn point(lane: ExpressionLane, time: Time, value: u16) -> ExpressionPoint {
    ExpressionPoint { lane, time, value }
}

#[test]
fn midi_expression_sustain_releases_both_notes_and_seek_stays_silent() {
    let (mut project, _, _) = reference();
    let pattern = &mut project.patterns[0];
    pattern.notes.truncate(1);
    pattern
        .notes
        .push(Note::new(67, Time::ZERO, Time::new(1, 4), 100));
    pattern.expression = vec![
        point(ExpressionLane::Sustain, Time::ZERO, 127),
        point(ExpressionLane::Sustain, Time::new(3, 8), 0),
    ];
    let mut player = Player::new(plan(&project));
    player.play();
    let mut output = vec![[0.; 2]; 96_010];
    player.read(&mut output).unwrap();
    assert_eq!(output[0], [2., -1.]);
    assert_eq!(output[24_000], [2., -1.]);
    assert_eq!(output[35_999], [2., -1.]);
    assert_eq!(output[36_000], [0.; 2]);
    assert_eq!(output[96_000], [2., -1.]);
    player.seek(Time::new(5, 16));
    let mut buffer = [[1.; 2]; 128];
    player.read(&mut buffer).unwrap();
    assert_eq!(buffer, [[0.; 2]; 128]);
    player.stop();
    player.read(&mut buffer).unwrap();
    assert_eq!(buffer, [[0.; 2]; 128]);
}

#[test]
fn midi_expression_trim_and_rate_chase_then_reset_in_exact_time() {
    let (mut project, source, _) = reference();
    project.patterns[0].expression = vec![
        point(ExpressionLane::PitchBend, Time::new(1, 8), 12_288),
        point(ExpressionLane::PitchBend, Time::new(1, 2), 4096),
    ];
    project.placements[0].offset = Time::new(1, 4);
    project.placements[0].rate = Time::bars(2);
    project.placements[0].duration = Time::new(3, 8);
    let tracks = Sequence::compile(&project).unwrap().expression;
    let states = tracks[&source].boundaries(None);
    let values: Vec<_> = states
        .iter()
        .filter(|x| x.lane == ExpressionLane::PitchBend)
        .map(|x| (x.at, x.value))
        .collect();
    assert_eq!(
        values,
        [
            (Time::ZERO, 12_288),
            (Time::new(1, 8), 4096),
            (Time::new(3, 8), 8192),
            (Time::new(9, 8), 12_288),
            (Time::new(3, 2), 4096),
            (Time::bars(2), 8192),
        ]
    );
}
