use super::{Range, Wave, Workspace};
use crate::{
    files::dialogs::{action, cancel, panel, with_error},
    layout::Layout,
    ui::*,
};
use diva_domain::Project;
use diva_storage::WaveFormat;
use rune::{El, TextStyle, Tx, el, text_input};

fn chip(key: &str, title: &str, active: bool) -> El {
    button(key, title)
        .fill(rgb(if active { ACTIVE } else { RAISED }))
        .child(label(title).color(rgb(if active { ACCENT } else { TEXT })))
}

pub(in crate::files) fn progress_panel(layout: Layout, fraction: f32) -> El {
    let title = format!("Exporting WAV · {:.0}%", 100. * fraction);
    panel(layout, "wave-progress", &title, 432., 134.)
        .child(
            el().absolute(16., 54.)
                .size(400., 5.)
                .radius(2.5)
                .fill(rgb(WELL))
                .child(el().size(400. * fraction, 5.).radius(2.5).fill(rgb(ACCENT))),
        )
        .child(cancel(318., 88.))
}

impl Wave {
    pub(in crate::files) fn view(&self, layout: Layout, project: &Project) -> El {
        let path = self.target.to_string_lossy().to_string();
        if let Some(warning) = &self.warning {
            return panel(layout, "wave-warning", warning, 480., 144.)
                .child(
                    label(&path)
                        .absolute(16., 48.)
                        .w(448.)
                        .help(path)
                        .color(rgb(MUTED)),
                )
                .child(cancel(258., 98.))
                .child(
                    action("wave-continue", "Continue", 366., 98., true)
                        .on_press(Workspace::start_export),
                );
        }
        let mut form = panel(
            layout,
            "file-export",
            "Export WAV · Stereo Master",
            580.,
            458.,
        )
        .child(
            label("End is exclusive. No notes start during the tail.")
                .absolute(16., 41.)
                .color(rgb(MUTED)),
        );
        form = self.range_controls(form);
        form = self.output_controls(form);
        let estimate = self.estimate(project);
        let enabled = estimate.is_ok();
        let valid = match estimate {
            Ok(info) => mono(info).key("wave-info").color(rgb(MUTED)),
            Err(error) => label(error).key("wave-invalid").color(rgb(ACCENT)),
        };
        with_error(form, self.error.as_deref(), 330., 419.)
            .child(label("Destination").absolute(16., 314.).color(rgb(MUTED)))
            .child(label(&path).absolute(16., 340.).w(426.).help(path))
            .child(
                action("wave-choose", "Choose…", 466., 333., false)
                    .on_press(|s: &mut Workspace, tx: &mut Tx| s.choose_wav(tx, false)),
            )
            .child(valid.absolute(16., 379.).w(548.))
            .child(cancel(358., 412.))
            .child(
                action("wave-render", "Export WAV", 466., 412., true)
                    .disabled(!enabled)
                    .opacity(if enabled { 1. } else { 0.4 })
                    .on_press(Workspace::start_export),
            )
    }

    fn range_controls(&self, mut form: El) -> El {
        let active = self.selected();
        for (index, (range, key, title)) in [
            (Range::Full, "wave-full", "Full song"),
            (Range::Loop, "wave-loop", "Loop"),
            (Range::Selection, "wave-selection", "Selection"),
            (Range::Custom, "wave-custom", "Custom"),
        ]
        .into_iter()
        .enumerate()
        {
            let enabled = range != Range::Selection || self.selection.is_some();
            form = form.child(
                chip(key, title, active == range)
                    .absolute(16. + index as f32 * 139., 74.)
                    .size(131., 30.)
                    .disabled(!enabled)
                    .opacity(if enabled { 1. } else { 0.4 })
                    .on_press(move |s: &mut Workspace, tx: &mut Tx| {
                        if let Some(editor) = s.wave_mut() {
                            editor.select(range);
                        }
                        tx.blur();
                        tx.instant();
                    }),
            );
        }
        for (index, (key, title)) in [
            ("wave-start", "Start bar"),
            ("wave-end", "End bar"),
            ("wave-tail", "Tail in seconds"),
        ]
        .into_iter()
        .enumerate()
        {
            let x = 16. + index as f32 * 185.;
            form = form
                .child(label(title).absolute(x, 121.).color(rgb(MUTED)))
                .child(
                    text_input(&self.fields[index], TextStyle::new(14., 500.).mono())
                        .key(key)
                        .label(title)
                        .absolute(x, 144.)
                        .size(178., 32.)
                        .px(8.)
                        .radius(2.)
                        .color(rgb(TEXT))
                        .fill(rgb(WELL))
                        .focus_border(rgb(ACCENT))
                        .on_edit_opt(move |s: &mut Workspace| {
                            s.wave_mut().map(|editor| &mut editor.fields[index])
                        })
                        .on_submit(Workspace::start_export),
                );
        }
        form
    }

    fn output_controls(&self, mut form: El) -> El {
        form = form
            .child(label("Sample rate").absolute(16., 194.).color(rgb(MUTED)))
            .child(label("Format").absolute(240., 194.).color(rgb(MUTED)));
        for (x, rate, title) in [(16., 44_100, "44.1 kHz"), (122., 48_000, "48 kHz")] {
            form = form.child(
                chip(&format!("wave-{rate}"), title, self.rate == rate)
                    .absolute(x, 218.)
                    .size(100., 30.)
                    .on_press(move |s: &mut Workspace| {
                        if let Some(editor) = s.wave_mut() {
                            editor.rate = rate;
                        }
                    }),
            );
        }
        for (index, (format, title)) in [
            (WaveFormat::Pcm16, "16-bit PCM"),
            (WaveFormat::Pcm24, "24-bit PCM"),
            (WaveFormat::Float32, "32-bit float"),
        ]
        .into_iter()
        .enumerate()
        {
            form = form.child(
                chip(
                    &format!("wave-{}", format.bits()),
                    title,
                    self.format == format,
                )
                .absolute(240. + 110. * index as f32, 218.)
                .size(104., 30.)
                .on_press(move |s: &mut Workspace| {
                    if let Some(editor) = s.wave_mut() {
                        editor.format = format;
                    }
                }),
            );
        }
        let mut check = el()
            .absolute(8., 7.)
            .size(16., 16.)
            .radius(2.)
            .fill(rgb(WELL));
        if self.normalize {
            check = check.child(icon(CHECK, 16., rgb(ACCENT)));
        }
        form.child(
            button("wave-normalize", "Normalize peak to −1 dBFS")
                .absolute(16., 264.)
                .size(212., 30.)
                .child(check)
                .child(label("Normalize peak to −1 dBFS").absolute(32., 7.))
                .on_press(|s: &mut Workspace| {
                    if let Some(editor) = s.wave_mut() {
                        editor.normalize = !editor.normalize;
                    }
                }),
        )
    }
}
