use super::small;
use crate::{Workspace, controls::control_id, menu::Menu, ui::*};
use diva_domain::{
    Command, Effect, Id, NodeKind, Param,
    Param::{
        UtilityBalance, UtilityBassMono, UtilityChannel, UtilityCrossover, UtilityDc, UtilityGain,
        UtilityInvertLeft, UtilityInvertRight, UtilityMidSide, UtilityMode, UtilityMono,
        UtilityMute, UtilityWidth,
    },
    Target,
};
use diva_engine::EffectListen;
use rune::{El, Key, Phase, Tx, el};

const STAGES: [(Param, &str, &str); 4] = [
    (UtilityChannel, "Input", "In"),
    (UtilityMode, "Image", "Image"),
    (UtilityBassMono, "Bass", "Bass"),
    (UtilityDc, "Output", "Out"),
];

impl Workspace {
    pub(crate) fn utility_listen_enabled(&self, id: Id) -> bool {
        let value = |key| self.value(Target::Node(id, key));
        let active = match self.project().node(id).map(|node| node.kind) {
            Some(NodeKind::Effect(effect)) => effect == Effect::Utility,
            Some(NodeKind::Splitter) => {
                Effect::from_value(value(Param::Effect)) == Some(Effect::Utility)
            }
            _ => false,
        };
        let stereo = matches!(value(UtilityChannel), 0. | 3.);
        active && stereo && value(UtilityBassMono) == 1. && value(Param::Bypass) == 0.
    }

    pub(super) fn utility_panel(&self, id: Id, width: f32, paged: bool) -> El {
        let target = move |key| Target::Node(id, key);
        let mut panel = el().size(width, if paged { 130. } else { 116. });
        if paged {
            let selected = STAGES
                .iter()
                .position(|(key, ..)| self.effect_pages.get(&id) == Some(&target(*key)))
                .unwrap_or(0);
            let tab_width = (width - 16.) / STAGES.len() as f32;
            for (i, &(key, title, caption)) in STAGES.iter().enumerate() {
                let tag = format!("utility-stage-{id}-{i}");
                let tab = if selected == i {
                    bright_button(tag, title, self.target_tint(target(key)))
                } else {
                    button(tag, title).fill(rgb(RAISED))
                };
                panel = panel.child(
                    tab.absolute(8. + i as f32 * tab_width, 3.)
                        .size(tab_width - 2., 19.)
                        .help("Utility signal flow · Input → Image → Bass → Output")
                        .child(small(caption).color(rgb(if selected == i { WELL } else { TEXT })))
                        .on_press(move |s: &mut Workspace, tx: &mut Tx| {
                            tx.instant();
                            s.effect_pages.insert(id, target(key));
                        }),
                );
            }
            return panel.child(
                self.utility_stage(id, selected, width - 18.)
                    .absolute(8., 28.),
            );
        }
        let stage_width = (width - 8.) / STAGES.len() as f32;
        for (i, &(_, title, _)) in STAGES.iter().enumerate() {
            let x = 8. + i as f32 * stage_width;
            panel = panel
                .child(small(title).absolute(x, 2.).color(rgb(NEUTRAL)))
                .child(
                    self.utility_stage(id, i, stage_width - 15.)
                        .absolute(x, 22.),
                );
            if i + 1 < STAGES.len() {
                panel = panel
                    .child(icon(NEXT, 12., rgb(MUTED)).absolute(x + stage_width - 27., 2.))
                    .child(
                        el().absolute(x + stage_width - 8., 21.)
                            .size(1., 90.)
                            .fill(rgb(LINE)),
                    );
            }
        }
        panel
    }

    fn utility_stage(&self, id: Id, stage: usize, w: f32) -> El {
        let target = |key| Target::Node(id, key);
        let channel = self.value(target(UtilityChannel)) as usize;
        let stereo = channel == 0 || channel == 3;
        let half = (w - 4.) / 2.;
        let view = el().size(w, 90.);
        match stage {
            0 => view
                .child(self.utility_channel(id, channel, w))
                .child(
                    self.utility_switch(target(UtilityInvertLeft), "Ø L", half, channel != 2)
                        .absolute(0., 34.),
                )
                .child(
                    self.utility_switch(target(UtilityInvertRight), "Ø R", half, channel != 1)
                        .absolute(half + 4., 34.),
                ),
            1 => {
                let mode = self.value(target(UtilityMode)) as usize;
                let image = if mode == 0 {
                    UtilityWidth
                } else {
                    UtilityMidSide
                };
                let spatial = stereo && self.value(target(UtilityMono)) == 0.;
                view.child(self.utility_switch(
                    target(UtilityMode),
                    UtilityMode.spec().choices[mode],
                    w,
                    spatial,
                ))
                .child(
                    self.compact_range_enabled(target(image), w, spatial)
                        .absolute(0., 25.),
                )
                .child(
                    self.utility_switch(target(UtilityMono), "Mono", w, stereo)
                        .absolute(0., 60.),
                )
            }
            2 => {
                let bass_on = stereo && self.value(target(UtilityBassMono)) == 1.;
                let listen = self.utility_listen_enabled(id);
                view.child(self.utility_switch(target(UtilityBassMono), "Bass Mono", w, stereo))
                    .child(
                        self.compact_range_enabled(target(UtilityCrossover), w, bass_on)
                            .absolute(0., 25.),
                    )
                    .child(self.utility_listen(id, w, listen).absolute(0., 60.))
            }
            3 => view
                .child(self.utility_switch(target(UtilityDc), "DC", half, true))
                .child(
                    self.utility_switch(target(UtilityMute), "Mute", half, true)
                        .absolute(half + 4., 0.),
                )
                .child(
                    self.compact_range_enabled(target(UtilityBalance), w, true)
                        .absolute(0., 25.),
                )
                .child(
                    self.compact_range_enabled(target(UtilityGain), w, true)
                        .absolute(0., 58.),
                ),
            _ => unreachable!("registered Utility stage"),
        }
    }

    fn utility_switch(&self, target: Target, caption: &str, width: f32, enabled: bool) -> El {
        let name = target.param().spec().name;
        let tag = control_id("node", target);
        let on = self.value(target) == 1.;
        let button = if on && enabled {
            bright_button(tag, name, self.target_tint(target))
        } else {
            button(tag, name).fill(rgb(RAISED))
        };
        let button = button
            .size(width, 20.)
            .child(small(caption).color(rgb(if on && enabled { WELL } else { TEXT })))
            .child(self.curve_mark(target).absolute(width - 13., 4.));
        if !enabled {
            return button.disabled(true).opacity(0.45);
        }
        button
            .help(format!(
                "{name} · {} · Right-click for automation",
                target.param().spec().choices[on as usize]
            ))
            .on_press(move |s: &mut Workspace, tx: &mut Tx| {
                tx.instant();
                s.toggle(target);
            })
            .on_secondary_press(move |s: &mut Workspace, _, tx| s.add_curve(target, tx))
    }

    fn utility_channel(&self, id: Id, channel: usize, width: f32) -> El {
        let target = Target::Node(id, UtilityChannel);
        let options = UtilityChannel.spec().choices;
        dropdown(
            control_id("node", target),
            "Channel routing",
            options[channel],
            width,
        )
        .child(self.curve_mark(target).absolute(width - 31., 8.))
        .on_secondary_press(move |s: &mut Workspace, _, tx| s.add_curve(target, tx))
        .on_press(move |s: &mut Workspace, tx: &mut Tx| {
            let mut menu = Menu::new("Channel routing").checked_item(move |s| {
                format!("utility-channel-{id}-{}", s.value(target) as usize)
            });
            for (n, &name) in options.iter().enumerate() {
                menu = menu.item(
                    format!("utility-channel-{id}-{n}"),
                    name,
                    n == channel,
                    move |s, _| {
                        s.apply(Command::SetValue(target, n as f64));
                    },
                );
            }
            menu.show(s, tx);
        })
    }

    fn utility_listen(&self, id: Id, width: f32, enabled: bool) -> El {
        let listen = EffectListen {
            node: id,
            effect: Effect::Utility,
            band: None,
        };
        let active = self.effect_listen == Some(listen);
        let tag = format!("utility-listen-{id}");
        let title = "Hold to listen to the low band";
        let button = if active {
            bright_button(
                tag,
                title,
                self.target_tint(Target::Node(id, UtilityBassMono)),
            )
        } else {
            button(tag, title).fill(rgb(RAISED))
        };
        let button = button
            .size(width, 20.)
            .child(small("Hold to listen").color(rgb(if active { WELL } else { TEXT })));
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
