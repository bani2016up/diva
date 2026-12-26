use super::*;
use diva_domain::{Effect, NodeKind, Target, Time};

#[test]
fn flanger_variants_have_independent_library_entries_and_native_controls() {
    for effect in [Effect::Flanger, Effect::ThroughZeroFlanger] {
        let keys = effect.flanger_keys().unwrap();
        for kind in [NodeKind::Effect(effect), NodeKind::Splitter] {
            let (mut rt, id) = super::processors::processor(kind);
            let name = effect.info().name;
            let key = format!("add-{}", effect.info().id);
            let entry = rt.state.files.registry.get(&key).unwrap();
            assert_eq!(entry.name, name);
            assert_eq!(entry.detail(), "Audio → Audio");
            if kind == NodeKind::Splitter {
                click(&mut rt, &format!("split-effect-{id}"));
                click(&mut rt, &format!("split-{effect:?}"));
                assert!(rt.a11y_json().contains("A + B = Input"));
            }
            assert!(rt.a11y_json().contains("Flanger sweep"));
            let delay = format!("node-timing-{id}-{:?}", keys.base);
            let target = Target::Node(id, keys.base);
            let original = rt.state.value(target);
            click(&mut rt, &delay);
            assert!(rt.find("division-1-64").is_some());
            assert!(rt.find("division-1-32").is_none());
            click(&mut rt, "timing-free");
            assert!(!rt.state.project().synced(target));
            assert_eq!(rt.state.value(target), original);
            click(&mut rt, "undo");
            assert_eq!(
                rt.state
                    .project()
                    .division(target, Time::ZERO)
                    .unwrap()
                    .parts(),
                (1, 128)
            );

            let page = format!("fx-page-{id}");
            click(&mut rt, &page);
            click(&mut rt, &format!("fx-choose-{id}-{:?}", keys.rate));
            click(&mut rt, &format!("node-timing-{id}-{:?}", keys.rate));
            click(&mut rt, "division-1-4");
            assert_eq!(
                rt.state
                    .project()
                    .division(Target::Node(id, keys.rate), Time::ZERO)
                    .unwrap()
                    .parts(),
                (1, 4)
            );

            click(&mut rt, &page);
            click(&mut rt, &format!("fx-choose-{id}-{:?}", keys.sweep_mode));
            let mode = format!("node-{id}-{:?}", keys.sweep_mode);
            drag(&mut rt, &mode, 0., -96., false);
            assert_eq!(rt.state.value(Target::Node(id, keys.sweep_mode)), 1.);
            assert!(rt.a11y_json().contains("Left"));
            let position = format!("node-{id}-{:?}", keys.position);
            drag(&mut rt, &position, 0., -48., false);
            assert!(rt.state.value(Target::Node(id, keys.position)) > 0.);
            click(&mut rt, "undo");
            assert_eq!(rt.state.value(Target::Node(id, keys.position)), 0.);
        }
    }
}
