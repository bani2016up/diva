use crate::{
    Workspace,
    layout::Layout,
    menu::Menu,
    signals::{db, peak},
    ui::*,
};
use diva_engine::{DeviceInfo, DeviceSettings};
use rune::{El, TextStyle, Tx, el};

fn pair(first: u16) -> String {
    format!("{} – {}", u32::from(first) + 1, u32::from(first) + 2)
}
fn rate(rate: u32) -> String {
    if rate == 0 {
        "Device default".into()
    } else {
        format!("{} Hz", rate)
    }
}
fn frames(buffer: u32) -> String {
    if buffer == 0 {
        "Device default".into()
    } else {
        format!("{buffer} frames")
    }
}
fn format(device: &DeviceInfo) -> String {
    format!(
        "{}   ·   {}   ·   {}   ·   {}",
        device.name,
        rate(device.rate),
        device.format,
        frames(device.buffer)
    )
}

#[derive(Clone, Copy)]
enum Setting {
    Device,
    Pair,
    Rate,
    Buffer,
}

impl Setting {
    fn label(self) -> (&'static str, &'static str) {
        match self {
            Self::Device => ("output-device", "Output device"),
            Self::Pair => ("output-pair", "Stereo pair"),
            Self::Rate => ("output-rate", "Sample rate"),
            Self::Buffer => ("output-buffer", "Buffer size"),
        }
    }

    fn caption(self, device: Option<&DeviceInfo>, choice: &DeviceSettings) -> String {
        match self {
            Self::Device if choice.id.is_none() => "System Default".into(),
            Self::Device => device
                .map(|d| d.name.clone())
                .unwrap_or_else(|| "Unavailable output".into()),
            Self::Pair => pair(choice.first_channel),
            Self::Rate => rate(choice.rate),
            Self::Buffer => frames(choice.buffer),
        }
    }

    fn options(self, s: &mut Workspace, tx: &mut Tx) {
        let Some(choice) = &s.output.draft else {
            return;
        };
        let device = s.output.device(choice, &s.status);
        let mut menu = Menu::new(self.label().1);
        match self {
            Self::Device => {
                menu = menu.item(
                    "device-default",
                    "System Default",
                    choice.id.is_none(),
                    |s, _| {
                        s.output.draft = Some(DeviceSettings::default());
                    },
                );
                for device in &s.output.devices {
                    let id = device.id.clone();
                    menu = menu.item(
                        format!("device-{id}"),
                        &device.name,
                        choice.id.as_ref() == Some(&id),
                        move |s, _| {
                            s.output.draft = Some(DeviceSettings {
                                id: Some(id.clone()),
                                ..Default::default()
                            });
                        },
                    );
                }
            }
            Self::Pair => {
                let channels = device.map_or(2, |info| info.channels);
                for first in (0..channels.saturating_sub(1)).step_by(2) {
                    menu = menu.item(
                        format!("pair-{first}"),
                        pair(first),
                        choice.first_channel == first,
                        move |s, _| {
                            if let Some(draft) = &mut s.output.draft {
                                draft.first_channel = first
                            }
                        },
                    );
                }
            }
            Self::Rate => {
                let rates = device
                    .map(|d| d.rates.as_slice())
                    .unwrap_or(&[44100, 48000]);
                for value in std::iter::once(0).chain(rates.iter().copied()) {
                    menu = menu.item(
                        format!("rate-{value}"),
                        rate(value),
                        choice.rate == value,
                        move |s, _| {
                            if let Some(draft) = &mut s.output.draft {
                                draft.rate = value
                            }
                        },
                    );
                }
            }
            Self::Buffer => {
                for size in [0, 64, 128, 256, 512, 1024] {
                    menu = menu.item(
                        format!("buffer-{size}"),
                        frames(size),
                        choice.buffer == size,
                        move |s, _| {
                            if let Some(draft) = &mut s.output.draft {
                                draft.buffer = size
                            }
                        },
                    );
                }
            }
        }
        menu.show(s, tx)
    }
}

impl Workspace {
    pub(in crate::audio) fn master_summary(&self) -> String {
        if self.output.suspended || (self.status.device.is_none() && self.status.error.is_some()) {
            return "Offline".into();
        }
        if self.status.device.is_none() {
            return "Audio output".into();
        }
        let peak = db(peak(&self.status.master));
        let state = if self.status.master.clip.contains(&true) {
            "CLIP"
        } else {
            "OK"
        };
        format!("{peak} · {state}")
    }

    pub fn output_status(&self, layout: Layout) -> El {
        let overrides = self
            .project()
            .curves
            .iter()
            .any(|curve| curve.override_value.is_some());
        let reserve = match (overrides, layout.width >= 1180.) {
            (true, true) => 484.,
            (true, false) => 342.,
            _ => 288.,
        };
        let right = layout.width - reserve;
        let width = (right - 526.).clamp(36., 194.);
        let name = self
            .status
            .device
            .as_ref()
            .map(format)
            .unwrap_or_else(|| "Audio Settings".into());
        let mut output = button("output-status", format!("{name} · Audio Settings (⌘,)"))
            .absolute(right - width, 6.)
            .size(width, 28.)
            .on_press(Self::open_output);
        let warning = self.status.master.clip.contains(&true)
            || self.status.error.is_some()
            || self.output.suspended;
        let color = rgb(if warning { ACCENT } else { TEXT });
        if width >= 178. {
            output = output.child(label("Master").absolute(8., 6.).color(rgb(MUTED)));
        }
        let offset = if width >= 178. { 61. } else { 3. };
        if width >= 121. {
            output = output.child(
                mono(self.master_summary())
                    .absolute(offset, 7.)
                    .w(width - offset)
                    .color(color),
            );
        } else {
            output = output.child(icon(MASTER, 18., color));
        }
        output
    }

    pub fn output_overlay(&self, layout: Layout) -> Option<El> {
        let choice = self.output.draft.as_ref()?;
        if let Some(settings) = self.output.autosave {
            return Some(self.autosave_settings(layout, settings));
        }
        let device = self.output.device(choice, &self.status);
        let actual = self
            .status
            .device
            .as_ref()
            .map(format)
            .unwrap_or_else(|| "No active output".into());
        let mut panel = el()
            .key("audio-settings")
            .label("Audio Settings")
            .role("dialog")
            .absolute((layout.width - 496.) / 2., (layout.height - 368.) / 2.)
            .size(496., 368.)
            .radius(6.)
            .fill(rgb(BAR))
            .border(1., rgb(0x505158))
            .shadow(8., 22., rune::Color::BLACK.alpha(0.55))
            .modal_tx(true, Self::cancel_output)
            .child(
                label("Audio Settings")
                    .font(TextStyle::new(15., 650.))
                    .absolute(18., 15.),
            )
            .child(
                label(&actual)
                    .key("output-actual")
                    .absolute(18., 43.)
                    .w(460.)
                    .color(rgb(MUTED))
                    .help(actual),
            );
        for (index, setting) in [
            Setting::Device,
            Setting::Pair,
            Setting::Rate,
            Setting::Buffer,
        ]
        .into_iter()
        .enumerate()
        {
            let (key, title) = setting.label();
            let y = 78. + index as f32 * 42.;
            panel = panel.child(label(title).absolute(18., y + 6.)).child(
                dropdown(key, title, setting.caption(device, choice), 320.)
                    .absolute(158., y)
                    .disabled(self.output.applying)
                    .on_press(move |s: &mut Workspace, tx: &mut Tx| setting.options(s, tx)),
            );
        }
        if let Some(error) = self.output.error.as_ref() {
            panel = panel.child(
                label(error)
                    .key("output-error")
                    .role("alert")
                    .absolute(18., 246.)
                    .w(460.)
                    .color(rgb(ACCENT))
                    .help(error),
            )
        } else {
            panel = panel.child(
                label("Apply pauses playback. Defaults keep current hardware settings.")
                    .absolute(18., 246.)
                    .w(460.)
                    .color(rgb(MUTED)),
            );
        }
        let details = if self.output.applying {
            "Opening output…".into()
        } else {
            format!(
                "{}   ·   {}",
                count_label(self.status.xruns, "underrun", "underruns"),
                count_label(
                    self.status.skipped_analysis,
                    "skipped analysis",
                    "skipped analyses"
                )
            )
        };
        Some(
            panel
                .child(mono(details).absolute(18., 274.).w(460.).color(rgb(MUTED)))
                .child(
                    button("output-refresh", "Refresh devices")
                        .absolute(18., 318.)
                        .size(116., 30.)
                        .fill(rgb(RAISED))
                        .child(label("Refresh devices"))
                        .on_press(|s: &mut Workspace| s.reload_devices()),
                )
                .child(
                    button("output-autosave", "Autosave settings")
                        .absolute(146., 318.)
                        .size(104., 30.)
                        .fill(rgb(RAISED))
                        .disabled(self.output.applying)
                        .child(label("Autosave…"))
                        .on_press(|s: &mut Workspace, tx: &mut Tx| {
                            s.output.autosave = Some(s.files.autosave.settings);
                            tx.instant()
                        }),
                )
                .child(
                    button("audio-cancel", "Cancel")
                        .absolute(276., 318.)
                        .size(94., 30.)
                        .fill(rgb(RAISED))
                        .disabled(self.output.applying)
                        .child(label("Cancel"))
                        .on_press(Self::cancel_output),
                )
                .child(
                    primary_button("audio-apply", "Apply")
                        .absolute(382., 318.)
                        .size(96., 30.)
                        .disabled(self.output.applying)
                        .child(label("Apply").color(rgb(WELL)))
                        .on_press(Self::apply_output),
                ),
        )
    }
}
