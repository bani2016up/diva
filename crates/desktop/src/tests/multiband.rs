use super::*;
use diva_domain::{Effect, MultibandBand, NodeKind, Param, Target, Time};
use rune::{Key, Mods};

pub(super) fn exercise_controls(rt: &mut Runtime<Workspace>, id: Id) {
    let mut covered = Vec::new();
    for parameter in [
        Param::MultibandLowerCrossover,
        Param::MultibandUpperCrossover,
    ] {
        exercise_parameter(rt, id, parameter, "crossover");
        covered.push(parameter);
    }
    for band in MultibandBand::ALL {
        click(rt, &format!("multiband-band-{id}-{band:?}"));
        let keys = band.parameters();
        for (page, parameters) in [
            &[keys.down_threshold, keys.down_ratio][..],
            &[keys.up_threshold, keys.up_ratio],
            &[keys.attack, keys.release],
            &[keys.gain],
        ]
        .into_iter()
        .enumerate()
        {
            click(rt, &format!("multiband-page-{id}"));
            click(rt, &format!("multiband-page-{page}"));
            for &parameter in parameters {
                exercise_parameter(rt, id, parameter, "multiband");
                covered.push(parameter);
            }
        }
        exercise_parameter(rt, id, keys.bypass, "multiband");
        covered.push(keys.bypass);
    }
    let params = Effect::MultibandDynamics.params();
    assert_eq!(covered.len(), params.len());
    assert!(params.iter().all(|key| covered.contains(key)));
}

fn exercise_parameter(rt: &mut Runtime<Workspace>, id: Id, parameter: Param, scope: &str) {
    let target = Target::Node(id, parameter);
    let name = crate::controls::control_id(scope, target);
    let initial = rt.state.value(target);
    if parameter.stepped() {
        click(rt, &name);
    } else {
        assert!(rt.find(&name).is_some(), "{name}");
        rt.update(|_, tx| tx.focus(name.clone(), true));
        rt.frame(0.);
        key(rt, Key::Right, Mods::NONE);
    }
    assert_ne!(rt.state.value(target), initial, "{parameter:?}");
    click(rt, "undo");
    assert_eq!(rt.state.value(target), initial);

    secondary(rt, &name);
    assert!(rt.state.project().curve(target).is_some(), "{parameter:?}");
    click(rt, "undo");
    assert!(rt.state.project().curve(target).is_none());
}

#[test]
fn multiband_editor_exposes_accessible_crossovers_band_levels_and_timing() {
    for kind in [
        NodeKind::Effect(Effect::MultibandDynamics),
        NodeKind::Splitter,
    ] {
        let (mut rt, id) = super::processors::processor(kind);
        if kind == NodeKind::Splitter {
            click(&mut rt, &format!("split-effect-{id}"));
            click(&mut rt, "split-MultibandDynamics");
        }
        let target = |key| Target::Node(id, key);
        for key in [
            "Low crossover",
            "High crossover",
            "Multiband crossover frequencies",
        ] {
            assert!(rt.a11y_json().contains(key), "{key}");
        }
        assert!(
            rt.state
                .files
                .registry
                .get("add-multiband-dynamics")
                .is_some()
        );
        rt.update(|s, tx| {
            s.status.multiband.insert(id, [-4.8, 0., 2.1]);
            tx.instant();
        });
        rt.frame(0.);
        let view = rt.a11y_json();
        assert!(view.contains("Low gain change -4.8 dB"));
        assert!(view.contains("High gain change +2.1 dB"));

        let cutoff = Param::MultibandLowerCrossover;
        let handle = format!("crossover-{id}-{cutoff:?}");
        rt.update(|_, tx| tx.focus(handle.clone(), true));
        rt.frame(0.);
        assert_eq!(rt.presented_focus_key(), Some(handle.as_str()));
        key(&mut rt, Key::Right, Mods::NONE);
        assert_eq!(rt.state.value(target(cutoff)), 181.);
        click(&mut rt, "undo");
        assert_eq!(rt.state.value(target(cutoff)), 180.);

        click(&mut rt, &format!("multiband-band-{id}-High"));
        click(&mut rt, &format!("multiband-page-{id}"));
        click(&mut rt, "multiband-page-2");
        let params = MultibandBand::High.parameters();
        let timing = format!("multiband-timing-{id}-{:?}", params.attack);
        assert!(rt.a11y_json().contains("Sync 1/128"));
        click(&mut rt, &timing);
        click(&mut rt, "timing-free");
        assert!(!rt.state.project().synced(target(params.attack)));
        click(&mut rt, "undo");
        assert!(rt.state.project().synced(target(params.attack)));

        let before = rt.state.project().clone();
        click(&mut rt, &format!("multiband-solo-{id}"));
        assert_eq!(
            rt.state.effect_listen.unwrap().band,
            Some(MultibandBand::High.listen_id())
        );
        assert_eq!(rt.state.project(), &before);
        click(&mut rt, &format!("bypass-{id}"));
        assert!(rt.state.effect_listen.is_none());
        assert!(!rt.a11y_json().contains("+2.1 dB"));
        click(&mut rt, "undo");
        assert_eq!(rt.state.project(), &before);

        let bypass = format!("multiband-{id}-{:?}", params.bypass);
        click(&mut rt, &bypass);
        assert_eq!(
            rt.state.project().value(target(params.bypass), Time::ZERO),
            Some(1.)
        );
        assert_eq!(
            rt.state
                .project()
                .value(target(Param::MultibandMidBypass), Time::ZERO),
            Some(0.)
        );
        click(&mut rt, "undo");
        assert_eq!(rt.state.project(), &before);
    }
}
