use super::*;
use diva_domain::{Effect, NodeKind, Param, Target};
use rune::{Key, Mods};

#[test]
fn frequency_shifter_editor_shows_signed_direction_and_undo_for_both_node_kinds() {
    for kind in [
        NodeKind::Effect(Effect::FrequencyShifter),
        NodeKind::Splitter,
    ] {
        let (mut rt, id) = super::processors::processor(kind);
        if kind == NodeKind::Splitter {
            click(&mut rt, &format!("split-effect-{id}"));
            click(&mut rt, "split-FrequencyShifter");
        }
        let profile = rt.state.files.registry.get("add-frequency-shifter");
        assert!(profile.is_some());
        assert!(rt.a11y_json().contains("Left up +50 Hz, right up +50 Hz"));
        click(&mut rt, &format!("node-exact-{id}-ShiftHz"));
        enter(&mut rt, "0");
        assert!(rt.a11y_json().contains("Left unchanged, right unchanged"));

        let dial = format!("node-{id}-ShiftFine");
        rt.update(|_, tx| tx.focus(dial.clone(), true));
        rt.frame(0.);
        assert_eq!(rt.presented_focus_key(), Some(dial.as_str()));
        key(&mut rt, Key::Left, Mods::NONE);
        assert!(
            rt.a11y_json()
                .contains("Left down -0.01 Hz, right down -0.01 Hz")
        );
        click(&mut rt, "undo");
        assert!(rt.a11y_json().contains("Left unchanged, right unchanged"));

        click(&mut rt, &format!("fx-page-{id}"));
        click(&mut rt, &format!("fx-choose-{id}-ShiftStereo"));
        click(&mut rt, &format!("node-exact-{id}-ShiftStereo"));
        enter(&mut rt, "21");
        assert!(
            rt.a11y_json()
                .contains("Left down -10.5 Hz, right up +10.5 Hz")
        );
        for key in ["ShiftStereo", "ShiftFeedback"] {
            assert!(rt.find(&format!("node-{id}-{key}")).is_some());
        }
        click(&mut rt, &format!("fx-page-{id}"));
        click(&mut rt, &format!("fx-choose-{id}-ShiftMix"));
        assert!(rt.a11y_json().contains("Dry/Wet"));
        click(&mut rt, &format!("bypass-{id}"));
        assert_eq!(rt.state.value(Target::Node(id, Param::Bypass)), 1.);
        click(&mut rt, "undo");
        assert_eq!(rt.state.value(Target::Node(id, Param::Bypass)), 0.);
    }
}
