use super::*;
use diva_domain::{
    Effect, NodeKind, Param,
    Param::{
        UtilityBalance, UtilityBassMono, UtilityChannel, UtilityCrossover, UtilityDc, UtilityGain,
        UtilityInvertLeft, UtilityInvertRight, UtilityMidSide, UtilityMode, UtilityMono,
        UtilityMute, UtilityWidth,
    },
    Target,
};

fn control(id: Id, key: Param) -> String {
    format!("node-{id}-{key:?}")
}

fn stage(rt: &mut Runtime<Workspace>, id: Id, stage: usize) {
    if rt.state.project().node(id).unwrap().kind == NodeKind::Splitter {
        click(rt, &format!("utility-stage-{id}-{stage}"));
    }
}

// Exercise the native toggles, channel menu and faders in place of generic dial pages.
pub(super) fn exercise_controls(rt: &mut Runtime<Workspace>, id: Id) {
    let mut covered = Vec::new();
    for (page, keys) in [
        &[UtilityInvertLeft, UtilityInvertRight, UtilityChannel][..],
        &[UtilityWidth, UtilityMono, UtilityMode, UtilityMidSide],
        &[UtilityBassMono, UtilityCrossover],
        &[UtilityGain, UtilityBalance, UtilityMute, UtilityDc],
    ]
    .into_iter()
    .enumerate()
    {
        stage(rt, id, page);
        for &key in keys {
            let switch = match key {
                UtilityMidSide => Some(UtilityMode),
                UtilityCrossover => Some(UtilityBassMono),
                _ => None,
            };
            if let Some(switch) = switch {
                click(rt, &control(id, switch));
            }
            let target = Target::Node(id, key);
            let name = control(id, key);
            let initial = rt.state.value(target);
            assert_eq!(initial, key.spec().default);
            if key.stepped() {
                click(rt, &name);
                if key == UtilityChannel {
                    click(rt, &format!("utility-channel-{id}-3"));
                }
            } else {
                at(rt, &name, (0.25, 0.5), (0.75, 0.), false);
            }
            assert_ne!(rt.state.value(target), initial, "{key:?}");
            click(rt, "undo");
            assert_eq!(rt.state.value(target), initial);
            secondary(rt, &name);
            assert!(rt.state.project().curve(target).is_some(), "{key:?}");
            click(rt, "undo");
            if switch.is_some() {
                click(rt, "undo");
            }
            covered.push(key);
        }
    }
    assert_eq!(covered.len(), Effect::Utility.params().len());
    assert!(
        Effect::Utility
            .params()
            .iter()
            .all(|key| covered.contains(key))
    );
}

#[test]
fn utility_library_entry_and_channel_constraints_keep_the_stereo_settings() {
    let mut rt = run_workspace();
    let id = add_at(&mut rt, "utility", 350., 150.);
    assert_eq!(
        rt.state.project().node(id).unwrap().kind,
        NodeKind::Effect(Effect::Utility)
    );
    click(&mut rt, &format!("fit-node-{id}"));
    for label in ["Input", "Image", "Bass", "Output"] {
        assert!(rt.a11y_json().contains(label));
    }
    let value = |rt: &Runtime<Workspace>, key| rt.state.value(Target::Node(id, key));
    at(
        &mut rt,
        &control(id, UtilityWidth),
        (0.87, 0.5),
        (0., 0.),
        false,
    );
    let width = value(&rt, UtilityWidth);
    assert!(width > 200.);
    for (channel, unused) in [(1, UtilityInvertRight), (2, UtilityInvertLeft)] {
        click(&mut rt, &control(id, UtilityChannel));
        click(&mut rt, &format!("utility-channel-{id}-{channel}"));
        let original = rt.state.project().clone();
        for key in [
            unused,
            UtilityWidth,
            UtilityMode,
            UtilityMono,
            UtilityBassMono,
        ] {
            click(&mut rt, &control(id, key));
            assert_eq!(rt.state.project(), &original, "{channel}, {key:?}");
        }
    }
    click(&mut rt, &control(id, UtilityChannel));
    click(&mut rt, &format!("utility-channel-{id}-0"));
    assert_eq!(value(&rt, UtilityWidth), width);
    assert_eq!(
        crate::controls::parameter_value(UtilityGain, UtilityGain.spec().min),
        "−∞ dB"
    );
    assert_eq!(
        crate::controls::parameter_value(UtilityMidSide, -100.),
        "100 M"
    );
    assert_eq!(
        crate::controls::parameter_value(UtilityMidSide, 100.),
        "100 S"
    );
}

#[test]
fn utility_listen_ends_on_release_or_cancel_without_adding_undo() {
    for kind in [NodeKind::Effect(Effect::Utility), NodeKind::Splitter] {
        let (mut rt, id) = super::processors::processor(kind);
        if kind == NodeKind::Splitter {
            click(&mut rt, &format!("split-effect-{id}"));
            click(&mut rt, "split-Utility");
            stage(&mut rt, id, 2);
        }
        let key = format!("utility-listen-{id}");
        let (x, y) = rt.find(&key).unwrap();
        rt.pointer_down(x, y);
        rt.frame(0.);
        assert!(rt.state.effect_listen.is_none());
        rt.pointer_up(x, y);
        rt.frame(0.);
        click(&mut rt, &control(id, UtilityBassMono));
        let snapshot = rt.state.project().clone();
        for cancel in [true, false] {
            let (x, y) = rt.find(&key).unwrap();
            rt.pointer_down(x, y);
            rt.frame(0.);
            assert_eq!(
                rt.state.effect_listen,
                Some(diva_engine::EffectListen {
                    node: id,
                    effect: Effect::Utility,
                    band: None
                })
            );
            if cancel {
                rt.cancel_pointer()
            } else {
                rt.pointer_up(x, y)
            }
            rt.frame(0.);
            assert!(rt.state.effect_listen.is_none());
            assert_eq!(rt.state.project(), &snapshot);
        }
        rt.update(|_, tx| tx.focus(key.clone(), true));
        rt.frame(0.);
        assert_eq!(rt.presented_focus_key(), Some(key.as_str()));
        let space = rune::Key::Text(" ".into());
        super::key(&mut rt, space.clone(), rune::Mods::NONE);
        assert!(
            rt.state.effect_listen.is_some(),
            "focused Space starts listening"
        );
        rt.key_up(rune::KeyEvent {
            key: space,
            mods: rune::Mods::NONE,
        });
        rt.frame(0.);
        assert!(rt.state.effect_listen.is_none());
        assert_eq!(rt.state.project(), &snapshot);
        super::key(&mut rt, rune::Key::Text(" ".into()), rune::Mods::NONE);
        assert!(rt.state.effect_listen.is_some());
        rt.update(|s, tx| {
            assert!(s.apply(diva_domain::Command::SetValue(
                Target::Node(id, Param::Bypass),
                1.
            )));
            tx.instant();
        });
        rt.frame(0.);
        assert!(rt.state.effect_listen.is_none());
        click(&mut rt, "undo");
        click(&mut rt, "undo");
        assert_eq!(rt.state.value(Target::Node(id, UtilityBassMono)), 0.);
    }
}
