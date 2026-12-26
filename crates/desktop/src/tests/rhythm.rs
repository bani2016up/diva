use super::*;
use diva_domain::{Command, Effect, NodeKind, Param, Target};

#[test]
fn tremolo_and_auto_pan_have_library_cards_and_accessible_envelopes() {
    for effect in [Effect::Tremolo, Effect::AutoPan] {
        let (mut rt, id) = super::processors::processor(NodeKind::Effect(effect));
        let keys = effect.rhythm_parameters().unwrap();
        for expected in [
            "Left channel gain envelope",
            "Right channel gain envelope",
            "Sync 1/4",
        ] {
            assert!(rt.a11y_json().contains(expected), "{expected}");
        }
        assert!(
            rt.state
                .files
                .registry
                .get(&format!("add-{}", effect.info().id))
                .is_some()
        );
        click(&mut rt, &format!("node-timing-{id}-{:?}", keys.rate));
        click(&mut rt, "timing-free");
        assert!(!rt.state.project().synced(Target::Node(id, keys.rate)));
        click(&mut rt, "undo");
        assert!(rt.state.project().synced(Target::Node(id, keys.rate)));
    }
}

#[test]
fn splitter_switch_restores_independent_settings_and_offers_copy_rhythm() {
    let (mut rt, id) = super::processors::processor(NodeKind::Splitter);
    let tremolo = Effect::Tremolo.rhythm_parameters().unwrap();
    let pan = Effect::AutoPan.rhythm_parameters().unwrap();
    let target = |key| Target::Node(id, key);
    let menu = format!("split-effect-{id}");
    let select = |rt: &mut Runtime<Workspace>, effect| {
        click(rt, &menu);
        click(rt, &format!("split-{effect:?}"));
    };
    select(&mut rt, Effect::Tremolo);
    rt.update(|s, _| {
        assert!(s.apply(Command::SetValue(target(tremolo.depth), 39.)));
    });
    select(&mut rt, Effect::AutoPan);
    rt.update(|s, _| {
        assert!(s.apply(Command::SetValue(target(pan.depth), 97.)));
    });
    select(&mut rt, Effect::Tremolo);
    assert_eq!(rt.state.value(target(tremolo.depth)), 39.);
    click(&mut rt, &menu);
    click(&mut rt, "split-copy-rhythm");
    assert_eq!(
        Effect::from_value(rt.state.value(target(Param::Effect))),
        Some(Effect::AutoPan)
    );
    assert_eq!(rt.state.value(target(pan.depth)), 39.);
    click(&mut rt, "undo");
    assert_eq!(
        Effect::from_value(rt.state.value(target(Param::Effect))),
        Some(Effect::Tremolo)
    );
    assert_eq!(rt.state.value(target(pan.depth)), 97.);
}
