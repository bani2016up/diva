//! Transform the selected notes, or the whole pattern, through the shared audition.
use super::note_preview::{NoteTool, choice, percentage};
use crate::{Workspace, ui::label};
use diva_domain::{Error, Groove, Id, Meter, Note};
use rune::{El, Tx, el};

#[derive(Clone, Copy)]
pub(super) struct GrooveSettings {
    template: Groove,
    amount: u8,
}

impl GrooveSettings {
    pub(super) fn transform(self, source: &[Note], meter: Meter) -> Result<Vec<Note>, Error> {
        Ok(self.template.notes(source, meter, self.amount)?)
    }

    pub(super) fn controls(self) -> El {
        let mut controls = el()
            .size(472., 96.)
            .child(label("Template").absolute(0., 6.))
            .child(label("Amount").absolute(0., 40.));
        for (i, (template, key)) in [
            (Groove::Swing, "groove-template-swing"),
            (Groove::PushPull, "groove-template-push-pull"),
        ]
        .into_iter()
        .enumerate()
        {
            controls = controls.child(
                choice(key, template.label(), self.template == template)
                    .absolute(78. + i as f32 * 198., 0.)
                    .size(196., 28.)
                    .on_press(move |s: &mut Workspace, tx: &mut Tx| {
                        Self { template, ..self }.preview(s, tx);
                    }),
            );
        }
        controls.child(
            percentage(
                "groove-amount",
                "Amount",
                self.amount,
                move |s, amount, tx| {
                    Self { amount, ..self }.preview(s, tx);
                },
            )
            .absolute(78., 34.),
        )
    }

    fn preview(self, s: &mut Workspace, tx: &mut Tx) {
        s.change_note_preview(tx, |tool| *tool = NoteTool::Groove(self));
    }
}

impl Workspace {
    pub(crate) fn open_groove_preview(
        &mut self,
        osc: Id,
        pattern: Id,
        template: Groove,
        tx: &mut Tx,
    ) -> bool {
        if self.note_preview_open() || self.session.project().node(osc).is_none() {
            return false;
        }
        let Some(p) = self.session.project().pattern(pattern) else {
            return false;
        };
        let mut source = self.piano.selected_notes(osc, p);
        if source.is_empty() {
            source.clone_from(&p.notes);
        }
        let tool = NoteTool::Groove(GrooveSettings {
            template,
            amount: 100,
        });
        self.open_note_preview(osc, pattern, source, tool, tx);
        self.note_preview_open()
    }
}
