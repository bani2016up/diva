use crate::{Error, Id, Note, Pattern};
use std::collections::{HashMap, HashSet};

impl Pattern {
    // Match by stable ID in one pass. Keep the project's order and let the
    // dispatcher validate overlaps once every voice is in its final position.
    pub(super) fn edit_notes(&mut self, notes: Vec<Note>) -> Result<(), Error> {
        let count = notes.len();
        let mut edits: HashMap<_, _> = notes.into_iter().map(|note| (note.id, note)).collect();
        if count != edits.len() {
            return Err(Error::Invalid("Select each note at most once"));
        }
        for note in &mut self.notes {
            if let Some(replacement) = edits.remove(&note.id) {
                *note = replacement;
            }
        }
        if let Some(id) = edits.keys().next() {
            return Err(Error::Missing("note", *id));
        }
        Ok(())
    }

    pub(super) fn delete_notes(&mut self, ids: Vec<Id>) -> Result<(), Error> {
        let count = ids.len();
        let selected: HashSet<_> = ids.into_iter().collect();
        let before = self.notes.len();
        self.notes.retain(|n| !selected.contains(&n.id));
        if before - self.notes.len() != count {
            return Err(Error::Invalid("Select existing notes exactly once"));
        }
        Ok(())
    }
}
