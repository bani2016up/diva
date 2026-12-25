use super::{db, peak, spectrum};
use crate::{Workspace, menu::Menu, ui::*};
use diva_domain::{Command, Id, Signal, SignalDisplay};
use rune::{El, TextStyle, Tx, el};

pub(super) fn display_name(view: SignalDisplay) -> &'static str {
    match view {
        SignalDisplay::SpectrumPeak => "Spectrum + peak",
        SignalDisplay::Spectrum => "Spectrum only",
        SignalDisplay::Peak => "Peak only",
        SignalDisplay::Wire => "Wire only",
    }
}

impl Workspace {
    pub fn display_control(&self, bar: El, width: f32) -> El {
        bar.child(
            button("signals", "Default audio display")
                .absolute(width - 280., 6.)
                .size(112., 28.)
                .child(icon(SIGNALS, 16., rgb(MUTED)).absolute(7., 6.))
                .child(label("Signals").absolute(31., 6.))
                .child(icon(DOWN, 12., rgb(MUTED)).absolute(92., 8.))
                .on_press(|s: &mut Workspace, tx: &mut Tx| s.display_menu(None, tx)),
        )
    }

    pub(super) fn display_menu(&mut self, cable: Option<Id>, tx: &mut Tx) {
        let selected = cable
            .map(|id| self.project().connection(id).and_then(|e| e.display))
            .unwrap_or(Some(self.default_display));
        let (prefix, heading) = if cable.is_some() {
            ("view", "Connection display")
        } else {
            ("signals", "Default audio display")
        };
        let mut menu = Menu::new(heading);
        if let Some(id) = cable {
            menu = menu.item(
                "view-inherit",
                format!("Default · {}", display_name(self.default_display)),
                selected.is_none(),
                move |s, _| {
                    s.apply(Command::SetDisplay(id, None));
                },
            );
        }
        for mode in [
            SignalDisplay::SpectrumPeak,
            SignalDisplay::Spectrum,
            SignalDisplay::Peak,
            SignalDisplay::Wire,
        ] {
            menu = menu.item(
                format!("{prefix}-{mode:?}"),
                display_name(mode),
                selected == Some(mode),
                move |s, _| {
                    if let Some(id) = cable {
                        s.apply(Command::SetDisplay(id, Some(mode)));
                    } else {
                        s.default_display = mode;
                        s.persist_preferences();
                    }
                },
            );
        }
        if cable.is_none() {
            menu = menu.item(
                "signals-master-meter",
                "Master meters",
                self.canvas.meter_open,
                Self::toggle_meter,
            );
        }
        menu.show(self, tx);
    }

    pub fn cable_display(&self, id: Id, signal: Signal, at: [f32; 2], zoom: f32) -> El {
        let Some(edge) = self.project().connection(id) else {
            return el();
        };
        let panel = el()
            .absolute(at[0] - 27. * zoom, at[1] - 23. * zoom)
            .size(54., 20.)
            .origin(0., 0.)
            .scale(zoom)
            .inert();
        if signal == Signal::Midi {
            return panel.child(
                self.midi_plot(Some(edge.midi_source()), 50., 20.)
                    .absolute(2., 0.),
            );
        }
        if signal == Signal::Modulation {
            return el();
        }
        let mode = edge.display.unwrap_or(self.default_display);
        let reading = self.status.signals.get(&id);
        let color = tint(self.project().connection_color(id));
        let mut panel = panel;
        if matches!(mode, SignalDisplay::SpectrumPeak | SignalDisplay::Spectrum) {
            panel = panel.child(
                spectrum(reading, 52., 20., color, false)
                    .key(format!("signal-spectrum-{id}"))
                    .absolute(1., 0.),
            );
        }
        if matches!(mode, SignalDisplay::SpectrumPeak | SignalDisplay::Peak) {
            let label = reading.map(|r| db(peak(r))).unwrap_or_else(|| "—".into());
            panel = panel.child(
                el().key(format!("signal-peak-{id}"))
                    .absolute(0., 26.)
                    .size(54., 14.)
                    .fill(rune::Color::BLACK)
                    .center()
                    .child(
                        mono(label)
                            .font(TextStyle::new(10., 500.).mono())
                            .color(color),
                    ),
            );
        }
        panel
    }
}
