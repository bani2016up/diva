//! A transport cursor, MIDI gates and an audition key are distinct sources of visual feedback.
use super::{Roll, view::tiny};
use crate::{Workspace, audio::Request, ui::*};
use diva_domain::{Id, Note, Time};
use rune::El;

impl Workspace {
    pub fn audition(&mut self, source: Id, pitch: u8, velocity: u8) {
        if !self.check_live_schedule() {
            return;
        }
        if self.files.ready() {
            if self.recover_audio() {
                self.send_audio(Request::Audition(source, pitch, velocity));
            }
        } else {
            self.notice = Some("Resolve project dependencies before auditioning.".into());
        }
    }

    pub(super) fn release_key(&mut self) {
        self.piano.held = None;
        self.send_audio(Request::Release);
    }

    pub(super) fn roll_time(&self, id: Id, roll: Roll) -> Option<Time> {
        if !self.status.playing {
            return None;
        }
        let current = self.project().active_placement(id, self.transport.cursor)?;
        if Some(current.id) != roll.placement || Some(current.pattern) != roll.pattern {
            return None;
        }
        Some(super::source_cursor(current, self.transport.cursor))
    }

    pub(super) fn held_pitch(&self, id: Id, pitch: u8) -> bool {
        self.status.playing
            && self
                .status
                .midi
                .get(&id)
                .is_some_and(|notes| notes.iter().any(|note| note.pitch == pitch))
            && self.project().audible(id, self.transport.cursor)
            && self
                .project()
                .active_placement(id, self.transport.cursor)
                .is_some()
    }

    pub(super) fn active_note(&self, id: Id, roll: Roll, note: &Note) -> bool {
        self.held_pitch(id, note.pitch)
            && self
                .roll_time(id, roll)
                .is_some_and(|cursor| note.start <= cursor && cursor < note.end())
    }

    pub(super) fn roll_status(&self, id: Id, note_count: usize) -> El {
        if !self.status.playing {
            return tiny(count_label(note_count, "note", "notes")).color(rgb(MUTED));
        }
        let count = self.status.midi.get(&id).map_or(0, Vec::len);
        let (key, label, color) = if !self.project().audible(id, self.transport.cursor) {
            ("muted", "Muted".into(), MUTED)
        } else if self
            .project()
            .active_placement(id, self.transport.cursor)
            .is_none()
        {
            ("gap", "No placement".into(), MUTED)
        } else if count == 0 {
            ("rest", "Rest".into(), MUTED)
        } else {
            ("held", format!("{count} held"), ACCENT)
        };
        tiny(label)
            .key(format!("{key}-{id}"))
            .font(rune::TextStyle::new(9., 550.))
            .color(rgb(color))
    }
}
