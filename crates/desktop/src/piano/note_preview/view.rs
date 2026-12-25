use crate::{Workspace, layout::Layout, ui::*};
use rune::{Cursor, El, Phase, TextStyle, Tx, el};

pub(in crate::piano) fn choice(key: impl Into<String>, title: &str, active: bool) -> El {
    button(key, title)
        .checked(active)
        .press_on_return()
        .focus_ring(2., -2., rgb(ACCENT))
        .fill(rgb(if active { ACTIVE } else { WELL }))
        .child(label(title).color(rgb(if active { ACCENT } else { TEXT })))
}

pub(in crate::piano) fn percentage(
    key: &'static str,
    name: &'static str,
    value: u8,
    set: impl Fn(&mut Workspace, u8, &mut Tx) + Copy + 'static,
) -> El {
    const WIDTH: f32 = 342.;
    let x = f32::from(value) / 100. * WIDTH;
    let slider = el()
        .key(key)
        .role("slider")
        .label(name)
        .range_value(f64::from(value), 0., 100.)
        .range_step(1.)
        .a11y_value(format!("{value}%"))
        .focusable(true)
        .focus_ring(2., -2., rgb(ACCENT))
        .cursor(Cursor::ResizeEw)
        .size(WIDTH, 28.)
        .child(
            el().absolute(0., 12.)
                .size(WIDTH, 4.)
                .radius(2.)
                .fill(rgb(WELL)),
        )
        .child(
            el().absolute(0., 12.)
                .size(x, 4.)
                .radius(2.)
                .fill(rgb(ACCENT)),
        )
        .child(
            el().absolute(x.clamp(5., WIDTH - 5.) - 5., 7.)
                .size(10., 14.)
                .radius(3.)
                .fill(rgb(TEXT)),
        )
        .on_drag(move |s: &mut Workspace, d, tx| {
            if d.phase == Phase::Down {
                d.data = f32::from(value);
                tx.focus(key, false);
            }
            let next = if d.cancelled() {
                d.data
            } else {
                (d.x / d.w).clamp(0., 1.) * 100.
            };
            set(s, next.round() as u8, tx);
        })
        .on_step(move |s, step, tx| set(s, (i32::from(value) + step).clamp(0, 100) as u8, tx))
        .on_step_limit(move |s, max, tx| set(s, if max { 100 } else { 0 }, tx))
        .on_set_value(move |s, v, tx| set(s, v.round() as u8, tx));
    el().size(394., 28.).child(slider).child(
        el().absolute(348., 0.)
            .size(46., 28.)
            .center()
            .child(mono(format!("{value}%"))),
    )
}

impl Workspace {
    pub(crate) fn note_preview_view(&self, layout: Layout) -> Option<El> {
        let dialog = self.piano.note_preview.as_ref()?;
        let pattern = self.session.project().pattern(dialog.pattern)?;
        let uses = count_label(self.project().uses(pattern.id), "use", "uses");
        let notes = count_label(dialog.source.len(), "note", "notes");
        let original = self.preview.is_none();
        let status = if let Some(message) = &dialog.error {
            label(message)
                .key("note-preview-error")
                .role("alert")
                .color(rgb(ACCENT))
                .help(message)
        } else {
            label(dialog.tool.hint()).color(rgb(MUTED))
        };
        let (play, glyph) = if self.status.playing {
            ("Pause (Space)", PAUSE)
        } else {
            ("Play from marker (Space)", PLAY)
        };
        // Dock over the timeline so the musician can watch the roll while comparing.
        Some(
            el().key("note-preview")
                .role("dialog")
                .label(dialog.tool.title())
                .absolute((layout.width - 500.) / 2., layout.height - 222.)
                .size(500., 210.)
                .radius(5.)
                .fill(rgb(BAR))
                .border(1., rgb(0x505158))
                .shadow(8., 22., rune::Color::BLACK.alpha(0.55))
                .modal_tx(true, Self::cancel_note_preview)
                .on_escape(Self::cancel_note_preview)
                .focus_return(format!("roll-{}", dialog.osc))
                .child(
                    label(dialog.tool.title())
                        .font(TextStyle::new(14., 650.))
                        .absolute(14., 12.),
                )
                .child(
                    label(format!("{notes}  ·  {uses}  ·  {}", pattern.name))
                        .absolute(102., 14.)
                        .w(382.)
                        .color(rgb(MUTED))
                        .help(&pattern.name),
                )
                .child(dialog.tool.controls().absolute(14., 40.))
                .child(status.absolute(14., 143.).w(472.))
                .child(
                    tool("note-preview-play", play, glyph, self.status.playing)
                        .absolute(14., 170.)
                        .press_on_return()
                        .on_press(Self::toggle_marker_playback),
                )
                .child(
                    choice("note-preview-original", "Original", original)
                        .absolute(54., 170.)
                        .size(76., 28.)
                        .on_press(Self::compare_original),
                )
                .child(
                    choice("note-preview-result", "Preview", !original)
                        .absolute(132., 170.)
                        .size(76., 28.)
                        .disabled(dialog.error.is_some())
                        .on_press(|s: &mut Workspace, tx: &mut Tx| {
                            s.change_note_preview(tx, |_| {})
                        }),
                )
                .child(
                    button("note-preview-cancel", "Cancel")
                        .absolute(322., 170.)
                        .size(76., 28.)
                        .press_on_return()
                        .child(label("Cancel"))
                        .on_press(Self::cancel_note_preview),
                )
                .child(
                    primary_button("note-preview-apply", "Apply")
                        .absolute(406., 170.)
                        .size(80., 28.)
                        .press_on_return()
                        .disabled(original)
                        .opacity(if original { 0.4 } else { 1. })
                        .child(label("Apply").color(rgb(WELL)))
                        .on_press(|s: &mut Workspace, tx: &mut Tx| s.finish_note_preview(true, tx)),
                ),
        )
    }
}
