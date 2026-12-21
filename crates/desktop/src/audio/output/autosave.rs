use super::AutosaveSettings;
use crate::{Workspace, layout::Layout, menu::Menu, ui::*};
use rune::{El, TextStyle, Tx, el};

fn show_interval(s: &mut Workspace, tx: &mut Tx) {
    let Some(settings) = s.output.autosave else {
        return;
    };
    let mut menu = Menu::new("Autosave interval");
    for minutes in [1u16, 2, 3, 5, 10, 15, 20, 30, 60] {
        menu = menu.item(
            format!("minutes-{minutes}"),
            count_label(minutes, "minute", "minutes"),
            settings.minutes == minutes,
            move |s, _| {
                if let Some(value) = &mut s.output.autosave {
                    value.minutes = minutes;
                }
            },
        );
    }
    menu.show(s, tx);
}

fn show_retention(s: &mut Workspace, tx: &mut Tx) {
    let Some(settings) = s.output.autosave else {
        return;
    };
    let mut menu = Menu::new("Copies per project");
    for keep in [1usize, 5, 10, 20, 25, 50, 100, 250, 500, 1000] {
        menu = menu.item(
            format!("keep-{keep}"),
            count_label(keep, "copy", "copies"),
            settings.keep == keep,
            move |s, _| {
                if let Some(value) = &mut s.output.autosave {
                    value.keep = keep;
                }
            },
        );
    }
    menu.show(s, tx);
}

impl Workspace {
    pub(super) fn autosave_settings(&self, layout: Layout, settings: AutosaveSettings) -> El {
        el().key("autosave-settings")
            .label("Autosave settings")
            .role("dialog")
            .absolute((layout.width - 496.) / 2., (layout.height - 296.) / 2.)
            .size(496., 296.)
            .radius(6.)
            .fill(rgb(BAR))
            .border(1., rgb(0x505158))
            .shadow(8., 22., rune::Color::BLACK.alpha(0.55))
            .modal_tx(true, Self::cancel_output)
            .child(
                label("Autosave")
                    .font(TextStyle::new(15., 650.))
                    .absolute(18., 15.),
            )
            .child(
                label("Diva saves changed projects in the project’s Autosave folder.")
                    .absolute(18., 46.)
                    .w(460.)
                    .color(rgb(MUTED)),
            )
            .child(label("Check every").absolute(18., 92.))
            .child(
                dropdown(
                    "autosave-interval",
                    "Check every",
                    count_label(settings.minutes, "minute", "minutes"),
                    244.,
                )
                .absolute(234., 86.)
                .on_press(show_interval),
            )
            .child(label("Keep per project").absolute(18., 134.))
            .child(
                dropdown(
                    "autosave-keep",
                    "Keep per project",
                    count_label(settings.keep, "copy", "copies"),
                    244.,
                )
                .absolute(234., 128.)
                .on_press(show_retention),
            )
            .child(
                label("Manual Save and Undo stay separate. Playback continues.")
                    .absolute(18., 184.)
                    .w(460.)
                    .color(rgb(MUTED)),
            )
            .child(
                label(if self.output.suspended {
                    "Choose an output in Audio Settings before saving preferences."
                } else {
                    "Use Save As for an example before relying on autosave."
                })
                .absolute(18., 205.)
                .w(460.)
                .color(rgb(MUTED)),
            )
            .child(
                button("autosave-back", "Audio Settings")
                    .absolute(18., 246.)
                    .size(116., 30.)
                    .fill(rgb(RAISED))
                    .child(label("Audio Settings"))
                    .on_press(|s: &mut Workspace, tx: &mut Tx| {
                        s.output.autosave = None;
                        tx.instant();
                    }),
            )
            .child(
                button("autosave-cancel", "Cancel")
                    .absolute(276., 246.)
                    .size(94., 30.)
                    .fill(rgb(RAISED))
                    .child(label("Cancel"))
                    .on_press(Self::cancel_output),
            )
            .child(
                primary_button("autosave-apply", "Apply")
                    .absolute(382., 246.)
                    .size(96., 30.)
                    .disabled(self.output.suspended)
                    .opacity(if self.output.suspended { 0.45 } else { 1. })
                    .child(label("Apply").color(rgb(WELL)))
                    .on_press(move |s: &mut Workspace, tx: &mut Tx| {
                        s.files.autosave.configure(settings);
                        s.persist_preferences();
                        s.cancel_output(tx);
                    }),
            )
    }
}
