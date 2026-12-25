use diva_domain::{Groove, Meter, Time, TimeError};

const FOUR: Meter = Meter {
    beats: 4,
    denominator: 4,
};

#[test]
fn grooves_compare_the_same_drum_attacks_at_120_bpm_and_48_khz() {
    // One 4/4 bar is 96,000 frames. Keep the same straight input for each comparison.
    let hits = |groove: Groove, amount| {
        [0, 1, 2, 3, 4].map(|i| {
            let time = Time::new(i, 16);
            (
                groove.position(time, FOUR, amount).unwrap() * Time::bars(96_000),
                groove.velocity(time, FOUR, amount, 90),
            )
        })
    };
    let straight = hits(Groove::Straight, 100);
    assert_eq!(
        straight,
        [(0, 90), (6000, 90), (12000, 90), (18000, 90), (24000, 90)]
            .map(|(frame, v)| (Time::bars(frame), v))
    );
    for groove in Groove::ALL {
        assert_eq!(hits(groove, 0), straight);
    }
    assert_eq!(
        hits(Groove::Swing, 100),
        [(0, 90), (8000, 90), (16000, 80), (20000, 80), (24000, 90)]
            .map(|(frame, v)| (Time::bars(frame), v))
    );
    assert_eq!(
        hits(Groove::PushPull, 100),
        [(0, 90), (5000, 98), (13000, 84), (18500, 95), (24000, 90)]
            .map(|(frame, v)| (Time::bars(frame), v))
    );
    assert_eq!(hits(Groove::Swing, 50)[2], (Time::bars(14000), 85));
    assert_eq!(hits(Groove::PushPull, 50)[1], (Time::bars(5500), 94));
}

#[test]
fn grooves_preserve_order_and_repeat_from_every_downbeat_in_short_and_asymmetric_meters() {
    for (beats, denominator) in [(1, 8), (3, 4), (4, 4), (6, 8), (7, 8), (255, 4)] {
        let meter = Meter { beats, denominator };
        for groove in Groove::ALL {
            for amount in [0, 33, 100] {
                let position = |t| groove.position(t, meter, amount).unwrap();
                let mut previous = Time::ZERO;
                for i in 1..=513 {
                    let time = Time::new(i, 513);
                    let moved = position(time);
                    assert!(moved > previous);
                    assert_eq!(position(time + Time::bars(7)), moved + Time::bars(7));
                    previous = moved;
                }
                assert_eq!(previous, Time::ONE);
                assert_eq!(groove.velocity(Time::ONE, meter, amount, 65), 65);
            }
        }
    }

    let seven = Meter {
        beats: 7,
        denominator: 8,
    };
    // Two swung eighths take the same time as two straight eighths.
    assert_eq!(
        Groove::Swing.position(Time::new(1, 7), seven, 100),
        Ok(Time::new(4, 21))
    );
    // Leave the unmatched last eighth straight instead of pushing the next downbeat.
    assert_eq!(
        Groove::Swing.position(Time::new(13, 14), seven, 100),
        Ok(Time::new(13, 14))
    );
}

#[test]
fn grooves_clip_velocity_round_signed_offsets_and_reject_unrepresentable_times() {
    assert_eq!(Groove::Swing.velocity(Time::new(1, 8), FOUR, 100, 2), 1);
    assert_eq!(
        Groove::PushPull.velocity(Time::new(1, 16), FOUR, 100, 125),
        127
    );
    assert_eq!(Groove::Swing.velocity(Time::new(1, 8), FOUR, 5, 65), 64);
    assert_eq!(
        Groove::PushPull.velocity(Time::new(3, 16), FOUR, 10, 65),
        66
    );
    let tiny = Time::new(1, i64::MAX);
    assert_eq!(Groove::Swing.position(tiny, FOUR, 0), Ok(tiny));
    assert_eq!(
        Groove::Swing.position(tiny, FOUR, 100),
        Err(TimeError::Overflow)
    );
    for groove in Groove::ALL {
        assert_eq!(
            serde_json::from_str::<Groove>(&serde_json::to_string(&groove).unwrap()).unwrap(),
            groove
        );
    }
}

#[test]
fn grooves_warp_both_boundaries_of_touching_gates_and_preserve_chords() {
    use diva_domain::Note;
    let original = [
        Note::new(60, Time::ZERO, Time::new(1, 8), 90),
        Note::new(60, Time::new(1, 8), Time::new(1, 8), 95),
        Note::new(62, Time::new(1, 8), Time::new(1, 8), 90),
        Note::new(64, Time::new(7, 8), Time::new(1, 4), 90),
    ];
    for groove in Groove::ALL {
        assert_eq!(groove.notes(&original, FOUR, 0).unwrap(), original);
    }
    let take = Groove::Swing.notes(&original, FOUR, 100).unwrap();
    assert_eq!(take[0].end(), Time::new(1, 6));
    assert_eq!(take[0].end(), take[1].start);
    assert_eq!(take[1].start, take[2].start);
    assert_eq!(take[2].end(), Time::new(1, 4));
    assert_eq!(take[3].end(), Time::new(7, 6));
    for (before, after) in original.iter().zip(take) {
        assert_eq!((after.id, after.pitch), (before.id, before.pitch));
    }
}
