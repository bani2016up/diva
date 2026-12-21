//! Playable ranges come from the bundled SFZ catalog. Imported patches remain editable at every pitch.
use crate::{Workspace, piano::pitch_name};
use diva_domain::{Id, NodeKind};
use diva_library::Sound;
use std::collections::BTreeSet;

impl Workspace {
    fn bank(&self, id: Id) -> Option<&Sound> {
        let patch = self.project().node(id)?.patch.as_ref()?;
        self.files
            .library
            .as_ref()?
            .sounds
            .iter()
            .find(|sound| sound.name == patch.bank && sound.version == patch.version)
    }

    fn mapped_sounds(&self, id: Id) -> Vec<&Sound> {
        if self.files.library.is_none() {
            return Vec::new();
        }
        let mut pending = vec![id];
        let mut seen = BTreeSet::new();
        let mut sounds = Vec::new();
        while let Some(source) = pending.pop() {
            if !seen.insert(source) {
                continue;
            }
            if self
                .project()
                .node(source)
                .is_some_and(|node| node.kind == NodeKind::Instrument)
            {
                if let Some(bank) = self.bank(source) {
                    sounds.push(bank)
                }
            } else {
                pending.extend(
                    self.project()
                        .connections
                        .iter()
                        .filter(|c| c.from == source)
                        .map(|c| c.to),
                );
            }
        }
        sounds
    }

    pub fn pitch_hint(&self, id: Id, pitch: u8) -> String {
        let mut hint = format!("Audition {}", pitch_name(pitch));
        for sound in self.mapped_sounds(id) {
            hint.push_str(" · ");
            hint.push_str(&sound.name);
            if let Some(hit) = sound.hits.get(&pitch) {
                hint.push_str(" · ");
                hint.push_str(hit);
            } else if !sound.supports(pitch) {
                hint.push_str(" (unmapped)");
            }
        }
        hint
    }
}

use crate::{menu::Menu, ui::*};
use rune::{El, Tx};

fn range(sound: &Sound) -> String {
    format!("{}–{}", pitch_name(sound.low), pitch_name(sound.high))
}

impl Workspace {
    pub fn starting_octave_for(&self, source: Id) -> Option<i8> {
        let sounds = self.mapped_sounds(source);
        if sounds.is_empty() {
            return None;
        }
        let octave = (0u8..=10).max_by_key(|i| {
            let count = (*i * 12..=*i * 12 + 11)
                .filter(|pitch| sounds.iter().any(|bank| bank.supports(*pitch)))
                .count();
            (count, u8::MAX - i.abs_diff(5))
        })?;
        Some(octave as i8 - 1)
    }

    pub(super) fn sound_selector(&self, id: Id) -> El {
        let patch = self.project().node(id).and_then(|n| n.patch.as_ref());
        let title = patch.map(|p| p.bank.as_str()).unwrap_or("Choose sound");
        let bank = self.bank(id);
        let hint = if let Some(bank) = bank {
            format!(
                "{} · {} · {} · {}",
                bank.name,
                bank.category,
                range(bank),
                bank.version
            )
        } else if let Some(patch) = patch {
            format!("{} · {}", patch.bank, patch.version)
        } else {
            "Choose a sound or import SFZ".to_owned()
        };
        let mut selector = button(format!("sound-{id}"), hint)
            .size(242., 26.)
            .fill(rgb(WELL))
            .child(
                label(title)
                    .absolute(7., 5.)
                    .w(if bank.is_some() { 144. } else { 202. }),
            )
            .child(icon(DOWN, 14., rgb(MUTED)).absolute(221., 6.))
            .on_press(move |s: &mut Workspace, tx: &mut Tx| s.sound_families(id, tx));
        if let Some(bank) = bank {
            selector = selector.child(
                super::small(range(bank))
                    .key(format!("range-{id}"))
                    .absolute(155., 6.)
                    .color(rgb(MUTED)),
            );
        }
        selector
    }

    fn sound_families(&mut self, id: Id, tx: &mut Tx) {
        let mut menu = Menu::new("Instrument sound");
        if let Some(library) = &self.files.library {
            let count = library.sounds.len();
            menu = menu.item(
                "sounds-all",
                format!("All sounds   {count}"),
                false,
                move |s, tx| s.choose_bank(id, None, tx),
            );
            let mut shown = BTreeSet::new();
            for entry in &library.sounds {
                if !shown.insert(&entry.category) {
                    continue;
                }
                let name = entry.category.clone();
                let count = library.sounds.iter().filter(|s| s.category == name).count();
                let current = self.bank(id).is_some_and(|s| s.category == name);
                menu = menu.item(
                    format!("sounds-{name}"),
                    format!("{name}   {count}"),
                    current,
                    move |s, tx| s.choose_bank(id, Some(&name), tx),
                );
            }
        }
        menu.item("import-sfz", "Import SFZ…", false, move |s, tx| {
            s.import_sfz(id, tx)
        })
        .show(self, tx)
    }

    fn choose_bank(&mut self, id: Id, family: Option<&str>, tx: &mut Tx) {
        let mut menu = Menu::new(family.unwrap_or("All sounds")).searchable();
        if let Some(library) = &self.files.library {
            for sound in &library.sounds {
                if family.is_some_and(|name| name != sound.category) {
                    continue;
                }
                let key = sound.id.clone();
                let current = self.bank(id).is_some_and(|s| s.id == key);
                let caption = format!("{}   ·   {}", sound.name, range(sound));
                menu = menu.item(format!("bank-{key}"), caption, current, move |s, _| {
                    if !current {
                        s.assign_sound(id, &key)
                    }
                });
            }
        }
        menu.show(self, tx)
    }
}
