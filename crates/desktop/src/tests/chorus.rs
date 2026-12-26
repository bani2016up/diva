use super::*;
use diva_domain::{Effect, NodeKind, Param, Target, Time};

#[test]
fn chorus_library_nodes_show_voice_ranges_and_native_timing_controls() {
    for (entry, name, voices) in [
        ("chorus-classic", "Classic Chorus", 2),
        ("chorus-ensemble", "Ensemble Chorus", 3),
    ] {
        let mut rt = run_workspace();
        let id = add_at(&mut rt, entry, 540., 335.);
        let node = rt.state.project().node(id).unwrap();
        assert_eq!(node.name, name);
        let NodeKind::Effect(effect) = node.kind else {
            panic!("expected a Chorus effect")
        };
        let rate = effect.params()[0];
        let target = Target::Node(id, rate);
        let before = rt.state.value(target);
        assert!(rt.a11y_json().contains(&format!("{voices} voices")));
        click(&mut rt, &format!("node-timing-{id}-{rate:?}"));
        click(&mut rt, "timing-free");
        assert_eq!(rt.state.project().division(target, Time::ZERO), None);
        assert_eq!(rt.state.value(target), before);
        click(&mut rt, "undo");
        assert_eq!(
            rt.state.project().division(target, Time::ZERO),
            Some(rate.timing().unwrap().default)
        );
        click(&mut rt, &format!("bypass-{id}"));
        assert_eq!(rt.state.value(Target::Node(id, Param::Bypass)), 1.);
    }
}

#[test]
fn chorus_splitter_selects_the_same_library_implementations() {
    let (mut rt, id) = super::processors::processor(NodeKind::Splitter);
    for name in ["chorus-classic", "chorus-ensemble"] {
        let effect = Effect::ALL
            .into_iter()
            .find(|fx| fx.info().id == name)
            .unwrap();
        click(&mut rt, &format!("split-effect-{id}"));
        click(&mut rt, &format!("split-{effect:?}"));
        assert_eq!(
            rt.state.value(Target::Node(id, Param::Effect)),
            effect.selector().unwrap() as f64
        );
        assert!(rt.a11y_json().contains("A + B = Input"));
    }
}
