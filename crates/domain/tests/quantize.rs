use diva_domain::{Division, Meter, Time};

const FOUR: Meter = Meter {
    beats: 4,
    denominator: 4,
};

#[test]
fn quantize_interpolates_exactly_and_resolves_ties_towards_the_later_grid_line() {
    let grid = Division::try_from([1, 16]).unwrap();
    let at = Time::new(35, 32);
    for (percent, expected) in [(0, at), (50, Time::new(71, 64)), (100, Time::new(9, 8))] {
        assert_eq!(grid.quantize(at, FOUR, percent), Ok(expected));
    }
    assert_eq!(
        grid.quantize(Time::new(9, 64), FOUR, 25),
        Ok(Time::new(35, 256))
    );
    assert_eq!(
        grid.quantize(Time::new(1, 16), FOUR, 83),
        Ok(Time::new(1, 16))
    );
}

#[test]
fn quantize_treats_the_next_downbeat_as_a_grid_line_in_an_incomplete_triplet() {
    let triplets = Division::try_from([1, 12]).unwrap();
    let meter = Meter {
        beats: 7,
        denominator: 8,
    };
    // A 7/8 bar holds ten complete eighth-note triplets, then half a step.
    for (at, expected) in [
        (Time::new(97, 100), Time::new(20, 21)),
        (Time::new(41, 42), Time::ONE),
        (Time::new(11, 10), Time::new(23, 21)),
    ] {
        assert_eq!(triplets.quantize(at, meter, 100), Ok(expected));
    }
}

#[test]
fn quantize_checks_invalid_or_unrepresentable_input_without_rounding_or_panicking() {
    let grid = Division::try_from([1, 16]).unwrap();
    let tiny = Time::new(1, i64::MAX);
    assert_eq!(grid.quantize(tiny, FOUR, 0), Ok(tiny));
    assert_eq!(grid.quantize(tiny, FOUR, 100), Ok(Time::ZERO));
    assert!(grid.quantize(tiny, FOUR, 50).is_err());
    assert!(grid.quantize(tiny, FOUR, 101).is_err());
    assert!(grid.quantize(Time::bars(-1), FOUR, 100).is_err());
    assert!(
        grid.quantize(tiny, Meter { beats: 0, ..FOUR }, 100)
            .is_err()
    );
    assert!(
        grid.quantize(
            tiny,
            Meter {
                denominator: 0,
                ..FOUR
            },
            100
        )
        .is_err()
    );
    let last = Time::bars(i64::MAX);
    assert_eq!(grid.quantize(last, FOUR, 95), Ok(last));
    // Both positions look identical in binary64, but the first is just before the tie.
    let before = Time::new((1i64 << 57) - 1, 1i64 << 62);
    let tie = Time::new(1, 32);
    assert_eq!(before.as_f64(), tie.as_f64());
    assert_eq!(grid.quantize(before, FOUR, 100), Ok(Time::ZERO));
    assert_eq!(grid.quantize(tie, FOUR, 100), Ok(Time::new(1, 16)));
}
