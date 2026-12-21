//! Single-value text prompts for names and musical lengths. Confirming calls the editor once.

use crate::{Workspace, layout::Layout, ui::*};
use rune::{El, TextStyle, Tx, el, text_input};

type Submit = Box<dyn FnOnce(&mut Workspace, String, &mut Tx)>;

pub struct Prompt {
    title: String,
    submit: Submit,
}

impl Workspace {
    pub fn ask(
        &mut self,
        title: &str,
        initial: impl Into<String>,
        tx: &mut Tx,
        submit: impl FnOnce(&mut Workspace, String, &mut Tx) + 'static,
    ) {
        self.prompt = Some(Prompt {
            title: title.into(),
            submit: Box::new(submit),
        });
        self.input = field(initial);
        self.input.set_selection(0, self.input.text.len());
        tx.focus("prompt-field", false);
        tx.instant();
    }

    pub fn cancel_prompt(&mut self, tx: &mut Tx) {
        self.prompt = None;
        tx.blur();
        tx.instant();
    }

    fn submit_prompt(&mut self, tx: &mut Tx) {
        if let Some(prompt) = self.prompt.take() {
            let value = self.input.text.trim().to_owned();
            tx.blur();
            tx.instant();
            (prompt.submit)(self, value, tx);
        }
    }

    pub fn prompt_view(&self, layout: Layout) -> Option<El> {
        let prompt = self.prompt.as_ref()?;
        Some(
            el().key("prompt")
                .role("dialog")
                .label(&prompt.title)
                .absolute((layout.width - 326.) / 2., layout.transport_y / 2. - 42.)
                .size(326., 128.)
                .fill(rgb(BAR))
                .radius(4.)
                .border(1., rgb(0x505158))
                .shadow(8., 22., rune::Color::BLACK.alpha(0.55))
                .modal_tx(true, Self::cancel_prompt)
                .on_escape(Self::cancel_prompt)
                .child(label(&prompt.title).absolute(14., 12.))
                .child(
                    text_input(&self.input, TextStyle::new(14., 500.))
                        .key("prompt-field")
                        .label(&prompt.title)
                        .absolute(14., 36.)
                        .size(298., 32.)
                        .px(8.)
                        .color(rgb(TEXT))
                        .fill(rgb(WELL))
                        .focus_border(rgb(ACCENT))
                        .autofocus()
                        .on_edit(|s: &mut Workspace| &mut s.input)
                        .on_submit(Self::submit_prompt),
                )
                .child(
                    button("prompt-cancel", "Cancel")
                        .absolute(142., 84.)
                        .size(80., 28.)
                        .child(label("Cancel"))
                        .on_press(Self::cancel_prompt),
                )
                .child(
                    button("prompt-ok", "OK")
                        .absolute(232., 84.)
                        .size(80., 28.)
                        .fill(rgb(ACCENT))
                        .child(label("OK").color(rgb(WELL)))
                        .on_press(Self::submit_prompt),
                ),
        )
    }
}
