use super::*;
use diva_domain::{Effect, NodeKind, Target};
use diva_engine::{EffectListen, GateReading, GateState};

#[test]
fn gate_editor_exposes_timing_detector_and_temporary_listen_in_both_layouts() {
    for (effect, kind) in [
        (Effect::Gate, NodeKind::Effect(Effect::Gate)),
        (Effect::DrumGate, NodeKind::Splitter),
    ] {
        let (mut rt, id) = super::processors::processor(kind);
        if kind == NodeKind::Splitter {
            click(&mut rt, &format!("split-effect-{id}"));
            click(&mut rt, "split-DrumGate");
        }
        let [_, _, range, attack, hold, release, hp, lp] = effect.params() else {
            unreachable!("gate test settings");
        };
        let accessibility = rt.a11y_json();
        assert!(accessibility.contains("Processor audio Program"));
        assert!(accessibility.contains("Processor audio Sidechain"));
        let page = format!("fx-page-{id}");
        click(&mut rt, &page);
        for title in [
            "Trigger · Threshold · Hysteresis",
            "Opening · Range · Attack",
            "Closing · Hold · Release",
            "Detector · Detector HP · Detector LP",
        ] {
            assert!(rt.a11y_json().contains(title), "{title}");
        }
        click(&mut rt, &format!("fx-choose-{id}-{range:?}"));
        let target = Target::Node(id, *attack);
        let timing = format!("node-timing-{id}-{attack:?}");
        assert!(rt.state.project().synced(target));
        click(&mut rt, &timing);
        click(&mut rt, "timing-free");
        assert!(!rt.state.project().synced(target));
        click(&mut rt, "undo");
        assert!(rt.state.project().synced(target));

        click(&mut rt, &page);
        click(&mut rt, &format!("fx-choose-{id}-{hold:?}"));
        for param in [hold, release] {
            let target = Target::Node(id, *param);
            assert!(rt.state.project().synced(target));
            assert!(rt.find(&format!("node-timing-{id}-{param:?}")).is_some());
        }
        click(&mut rt, &page);
        click(&mut rt, &format!("fx-choose-{id}-{hp:?}"));
        for param in [hp, lp] {
            assert!(rt.find(&format!("node-{id}-{param:?}")).is_some());
        }

        rt.update(|ws, tx| {
            ws.status.gates.insert(
                id,
                GateReading {
                    state: GateState::Holding,
                    gain: 0.5,
                },
            );
            tx.instant();
        });
        rt.frame(0.);
        assert!(rt.a11y_json().contains("Holding  6.0 dB"));
        let snapshot = rt.state.project().clone();
        let key = format!("gate-listen-{id}");
        let (x, y) = rt.find(&key).unwrap();
        rt.pointer_down(x, y);
        rt.frame(0.);
        assert_eq!(
            rt.state.effect_listen,
            Some(EffectListen {
                node: id,
                effect,
                band: None
            })
        );
        rt.cancel_pointer();
        rt.frame(0.);
        assert!(rt.state.effect_listen.is_none());
        assert_eq!(rt.state.project(), &snapshot);

        rt.update(|_, tx| tx.focus(key.clone(), true));
        rt.frame(0.);
        assert_eq!(rt.presented_focus_key(), Some(key.as_str()));
        let space = rune::Key::Text(" ".into());
        super::key(&mut rt, space.clone(), rune::Mods::NONE);
        assert!(rt.state.effect_listen.is_some());
        rt.key_up(rune::KeyEvent {
            key: space.clone(),
            mods: rune::Mods::NONE,
        });
        rt.frame(0.);
        assert!(rt.state.effect_listen.is_none());
        assert_eq!(rt.state.project(), &snapshot);
        super::key(&mut rt, space, rune::Mods::NONE);
        assert!(rt.state.effect_listen.is_some());
        click(&mut rt, &format!("bypass-{id}"));
        assert!(rt.state.effect_listen.is_none());
        assert!(!rt.a11y_json().contains("Holding  6.0 dB"));
    }
}
