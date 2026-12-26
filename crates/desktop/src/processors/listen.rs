use crate::Workspace;
use diva_engine::EffectListen;
use rune::{El, Key, Phase, Tx};

impl Workspace {
    pub(super) fn hold_to_listen(&self, button: El, listen: EffectListen, enabled: bool) -> El {
        let active = self.effect_listen == Some(listen);
        if !enabled && !active {
            return button.disabled(true).opacity(0.45);
        }
        button
            .on_drag(move |s: &mut Workspace, gesture, tx| {
                tx.instant();
                if gesture.cancelled() || gesture.phase == Phase::Up {
                    if s.effect_listen == Some(listen) {
                        s.listen_effect(None);
                    }
                } else if enabled && gesture.phase == Phase::Down {
                    s.listen_effect(Some(listen));
                }
            })
            .on_key(move |s: &mut Workspace, event, tx| {
                if event.mods != rune::Mods::NONE || !matches!(&event.key, Key::Text(c) if c == " ")
                {
                    return false;
                }
                tx.instant();
                if enabled {
                    s.listen_effect(Some(listen));
                }
                true
            })
            .on_key_up(move |s: &mut Workspace, event, tx| {
                if !matches!(&event.key, Key::Text(c) if c == " ") {
                    return false;
                }
                tx.instant();
                if s.effect_listen == Some(listen) {
                    s.listen_effect(None);
                }
                true
            })
            .on_focus_change(move |s: &mut Workspace, focused, tx| {
                if !focused && s.effect_listen == Some(listen) {
                    tx.instant();
                    s.listen_effect(None);
                }
            })
    }
}
