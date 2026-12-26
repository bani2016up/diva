//! A note preview always starts from the original selection, even under playback Follow.
//! Keep only a validated candidate in the live workspace. The session owns Undo and Save.
mod view;
pub(super) use view::{choice, percentage};

use super::{groove::GrooveSettings, quantize::Quantize};
use crate::Workspace;
use diva_domain::{Command, Error, Id, Meter, Note, Prepared, Session, Time};
use rune::{El, Key, KeyEvent, Tx};

pub(super) enum NoteTool {
    Quantize(Quantize),
    Groove(GrooveSettings),
}

impl NoteTool {
    fn title(&self) -> &'static str {
        match self {
            Self::Quantize(_) => "Quantize",
            Self::Groove(_) => "Groove",
        }
    }

    fn hint(&self) -> &'static str {
        match self {
            Self::Quantize(q) => q.hint(),
            Self::Groove(_) => "Move and accent the notes using the template.",
        }
    }

    fn controls(&self) -> El {
        match self {
            Self::Quantize(q) => q.controls(),
            Self::Groove(g) => g.controls(),
        }
    }

    fn transform(&self, source: &[Note], meter: Meter, length: Time) -> Result<Vec<Note>, Error> {
        match self {
            Self::Quantize(q) => q.transform(source, meter, length),
            Self::Groove(g) => g.transform(source, meter),
        }
    }
}

pub(super) struct NotePreview {
    osc: Id,
    pattern: Id,
    revision: u64,
    source: Vec<Note>,
    tool: NoteTool,
    error: Option<String>,
}

impl NotePreview {
    fn prepare(&self, session: &Session) -> Result<Prepared, Error> {
        let project = session.project();
        if self.revision != session.revision() {
            return Err(Error::Invalid(
                "The project changed. Select the notes again.",
            ));
        }
        let pattern = project
            .pattern(self.pattern)
            .ok_or(Error::Missing("pattern", self.pattern))?;
        let notes = self
            .tool
            .transform(&self.source, project.meter, pattern.length)?;
        session.prepare(Command::EditNotes(self.pattern, notes))
    }
}

impl Workspace {
    pub(crate) fn note_preview_open(&self) -> bool {
        self.piano.note_preview.is_some()
    }

    pub(super) fn open_note_preview(
        &mut self,
        osc: Id,
        pattern: Id,
        source: Vec<Note>,
        tool: NoteTool,
        tx: &mut Tx,
    ) {
        if source.is_empty() || self.preview.is_some() || self.note_preview_open() {
            return;
        }
        self.piano.note_preview = Some(NotePreview {
            osc,
            pattern,
            source,
            tool,
            revision: self.session.revision(),
            error: None,
        });
        self.change_note_preview(tx, |_| {});
        tx.focus("note-preview-original", false);
    }

    pub(super) fn change_note_preview(&mut self, tx: &mut Tx, update: impl FnOnce(&mut NoteTool)) {
        let Some(mut dialog) = self.piano.note_preview.take() else {
            return;
        };
        tx.instant();
        update(&mut dialog.tool);
        let candidate = dialog
            .prepare(&self.session)
            .map_err(|e| e.to_string())
            .and_then(|p| match self.schedule_error(p.snapshot()) {
                None => Ok(p),
                Some(reason) => Err(reason),
            });
        // Invalid settings also withdraw the previous audible preview.
        match candidate {
            Ok(prepared) => {
                dialog.error = None;
                self.preview = Some(prepared);
            }
            Err(reason) => {
                dialog.error = Some(reason);
                self.preview = None;
            }
        }
        self.publish_note_preview();
        self.reveal_note_preview(dialog.osc, dialog.pattern);
        self.piano.note_preview = Some(dialog);
    }

    fn publish_note_preview(&mut self) {
        self.scheduled = diva_engine::midi_preview(self.project()).unwrap_or_default();
        self.refresh_audio();
    }

    fn reveal_note_preview(&mut self, osc: Id, pattern: Id) {
        if self.roll(osc).pattern == Some(pattern) {
            self.reveal_selection(osc, None, false);
        }
    }

    fn compare_original(&mut self, tx: &mut Tx) {
        tx.instant();
        if self.preview.take().is_some() {
            self.publish_note_preview();
            if let Some(dialog) = &self.piano.note_preview {
                self.reveal_note_preview(dialog.osc, dialog.pattern);
            }
        }
    }

    fn finish_note_preview(&mut self, apply: bool, tx: &mut Tx) {
        if apply && self.preview.is_none() {
            return;
        }
        let Some(dialog) = self.piano.note_preview.take() else {
            return;
        };
        tx.instant();
        if let Some(prepared) = self.preview.take()
            && !(apply && self.commit(prepared))
        {
            self.publish_note_preview();
        }
        self.reveal_note_preview(dialog.osc, dialog.pattern);
        tx.focus(format!("roll-{}", dialog.osc), false);
    }

    fn cancel_note_preview(&mut self, tx: &mut Tx) {
        self.finish_note_preview(false, tx);
    }

    pub(crate) fn note_preview_key(&mut self, event: &KeyEvent, tx: &mut Tx) -> bool {
        match &event.key {
            Key::Escape => {
                tx.cancel_pointer();
                self.cancel_note_preview(tx);
                true
            }
            Key::Text(s) if s == " " => self.transport_key(event, tx),
            // Let Rune handle focus, button activation and slider navigation.
            _ => false,
        }
    }
}
