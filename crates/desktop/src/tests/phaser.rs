use super::*;
use diva_domain::{Effect, NodeKind, Param, Target};
use rune::{Key, Mods};

#[test]
fn phaser_native_controls_select_manual_sweep_and_preserve_sync_on_undo() {
    for kind in [NodeKind::Effect(Effect::Phaser), NodeKind::Splitter] {
        let (mut rt, id) = super::processors::processor(kind);
        if kind == NodeKind::Splitter {
            click(&mut rt, &format!("split-effect-{id}"));
            click(&mut rt, "split-Phaser");
        }
        let target = |key| Target::Node(id, key);
        assert!(rt.state.files.registry.get("add-phaser").is_some());
        assert!(rt.a11y_json().contains("Auto center and sweep limits"));

        click(&mut rt, &format!("fx-page-{id}"));
        click(&mut rt, &format!("fx-choose-{id}-PhaserSweep"));
        let mode = format!("node-{id}-PhaserSweep");
        rt.update(|_, tx| tx.focus(mode.clone(), true));
        rt.frame(0.);
        key(&mut rt, Key::Right, Mods::NONE);
        assert_eq!(rt.state.value(target(Param::PhaserSweep)), 1.);
        assert!(
            rt.a11y_json()
                .contains("Phaser notch response · Manual 50%")
        );
        let position = format!("node-{id}-PhaserPosition");
        drag(&mut rt, &position, 0., -26., false);
        assert!(rt.state.value(target(Param::PhaserPosition)) > 50.);
        click(&mut rt, "undo");
        assert_eq!(rt.state.value(target(Param::PhaserPosition)), 50.);

        click(&mut rt, &format!("fx-page-{id}"));
        click(&mut rt, &format!("fx-choose-{id}-PhaserRate"));
        assert!(rt.a11y_json().contains("Sync 1/1"));
        let rate = target(Param::PhaserRate);
        let before = rt.state.value(rate);
        click(&mut rt, &format!("node-timing-{id}-PhaserRate"));
        click(&mut rt, "timing-free");
        assert!(!rt.state.project().synced(rate));
        assert_eq!(rt.state.value(rate), before);
        click(&mut rt, "undo");
        assert!(rt.state.project().synced(rate));

        click(&mut rt, &format!("fx-page-{id}"));
        click(&mut rt, &format!("fx-choose-{id}-PhaserStages"));
        let stages = format!("node-{id}-PhaserStages");
        rt.update(|_, tx| tx.focus(stages.clone(), true));
        rt.frame(0.);
        key(&mut rt, Key::Right, Mods::NONE);
        key(&mut rt, Key::Right, Mods::NONE);
        assert_eq!(rt.state.value(target(Param::PhaserStages)), 2.);

        click(&mut rt, &format!("bypass-{id}"));
        assert_eq!(rt.state.value(target(Param::Bypass)), 1.);
        click(&mut rt, "undo");
        assert_eq!(rt.state.value(target(Param::Bypass)), 0.);
        assert_eq!(rt.state.value(target(Param::PhaserStages)), 2.);
    }
}
