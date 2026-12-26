use diva_domain::Time;

#[test]
fn signatures_trims_and_rate_changes_preserve_exact_bar_positions() {
    let step = Time::new(1, 14);
    let end = (0..14).fold(Time::ZERO, |cursor, _| cursor + step);
    assert_eq!(end, Time::ONE);
    let duration = Time::bars(2) - step;
    assert_eq!(duration * Time::new(1, 2), Time::new(27, 28));
    assert_eq!(duration / Time::bars(2), Time::new(27, 28));
    assert!(duration > Time::ONE);
    assert_eq!(duration.ceil(), 2);
    assert_eq!(duration.floor(), 1);
    assert_eq!(Time::new(-1, 2).floor(), -1);
    assert_eq!(Time::new(-1, 2).ceil(), 0);
    assert_eq!(Time::new(3, -9), Time::new(-1, 3));
    assert_eq!(Time::new(2, 4).as_f64(), 0.5);
}

#[test]
fn manifest_time_is_canonical_and_rejects_malformed_values() {
    let time = Time::new(10, 14);
    assert_eq!((time.num(), time.den()), (5, 7));
    let json = serde_json::to_string(&time).unwrap();
    assert_eq!(json, r#"{"num":5,"den":7}"#);
    assert_eq!(serde_json::from_str::<Time>(&json).unwrap(), time);
    for bad in [
        r#"{"num":0,"den":0}"#,
        r#"{"num":2,"den":4}"#,
        r#"{"num":1,"den":-4}"#,
        r#"{"num":0.5,"den":1}"#,
    ] {
        assert!(serde_json::from_str::<Time>(bad).is_err(), "{bad}");
    }
}

#[test]
fn checked_operations_fail_before_overflow_and_reduce_wide_intermediates() {
    let max = Time::bars(i64::MAX);
    assert!(Time::checked(1, 0).is_err());
    assert!(Time::checked(i64::MIN, -1).is_err());
    assert!(max.checked_add(Time::ONE).is_err());
    assert!(max.checked_mul(Time::bars(2)).is_err());
    assert!(max.checked_div(Time::ZERO).is_err());
    assert!(Time::bars(i64::MIN).checked_sub(Time::ONE).is_err());
    let small = Time::new(1, i64::MAX);
    assert_eq!(small + small, Time::new(2, i64::MAX));
    assert!(Time::new(i64::MAX - 1, i64::MAX) > small);
    assert_eq!(max * small, Time::ONE);
}

#[test]
fn rebasing_reduces_the_final_position_before_narrowing() {
    let tiny = Time::new(1, (1_i64 << 60) + 1);
    let at = Time::new(1, 16);
    assert!(at.checked_sub(tiny).is_err());
    assert_eq!(
        (Time::ONE + tiny).checked_rebase(tiny, at),
        Ok(Time::ONE + at)
    );
    assert!((tiny + tiny).checked_rebase(tiny, at).is_err());
    let max = Time::bars(i64::MAX);
    let min = Time::bars(i64::MIN);
    assert_eq!(max.checked_rebase(min, min), Ok(max));
    assert!(max.checked_rebase(min, Time::ZERO).is_err());
}

#[test]
fn rebasing_checks_wide_denominator_and_tick_overflow() {
    let a = Time::new(1, i64::MAX);
    let b = Time::new(1, i64::MAX - 1);
    let c = Time::new(1, i64::MAX - 2);
    assert!(b.checked_rebase(a, c).is_err());
    assert!(Time::bars(i64::MAX).checked_rebase(a, b).is_err());
}
