use super::*;
use diva_domain::{Division, Param, Target};

#[test]
fn master_limiter_controls_and_history_share_the_native_meter_panel() {
    let mut rt = application().headless_runtime(
        (960., 520.),
        Env {
            system_dark: true,
            scale: 2.,
        },
    );
    rt.frame(0.);
    drag(&mut rt, "resize-timeline", 0., -180., false);
    click(&mut rt, "signals");
    click(&mut rt, "signals-master-meter");
    click(&mut rt, "master-limiter-tab");
    let id = rt.state.project().master().id;
    let target = |key| Target::Node(id, key);
    assert!(!rt.state.session.can_undo());
    assert!(rt.find("limiter-history").is_some());
    for word in [
        "True peak limiter",
        "Gain reduction",
        "Drive",
        "Ceiling",
        "Release",
        "Bypass",
    ] {
        assert!(rt.a11y_json().contains(word), "missing {word}");
    }
    let [x, y, w, h] = rt.presented("master-meter").unwrap().0;
    let [_, top, _, height] = rt.presented("canvas").unwrap().0;
    assert!(x >= 0. && x + w <= 960. && y >= top && y + h <= top + height);
    click(&mut rt, "limiter-on");
    assert_eq!(rt.state.value(target(Param::Limiter)), 1.);
    click(&mut rt, "limiter-bypass");
    assert_eq!(rt.state.value(target(Param::Limiter)), 2.);
    click(&mut rt, "undo");
    assert_eq!(rt.state.value(target(Param::Limiter)), 1.);
    let drive = format!("limiter-{id}-LimiterDrive");
    at(&mut rt, &drive, (0.5, 0.5), (0., 0.), false);
    assert_eq!(rt.state.value(target(Param::LimiterDrive)), 12.);
    click(&mut rt, &format!("limiter-timing-{id}-LimiterRelease"));
    click(&mut rt, "division-1-8");
    assert_eq!(
        rt.state
            .project()
            .base_division(target(Param::LimiterRelease)),
        Division::try_from([1, 8]).ok()
    );
    secondary(&mut rt, &format!("limiter-{id}-LimiterCeiling"));
    assert!(
        rt.state
            .project()
            .curve(target(Param::LimiterCeiling))
            .is_some()
    );
    click(&mut rt, "master-limiter-tab");
    assert!(rt.find("master-scope").is_some());
}
