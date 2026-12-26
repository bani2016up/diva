//! Playable ranges come from the bundled SFZ catalog. Imported patches remain editable at every pitch.
use crate::{Workspace, piano::pitch_name};
use diva_domain::Id;
use diva_library::Sound;

impl Workspace {
    pub(crate) fn bank(&self, id: Id) -> Option<&Sound> {
        let patch = self.project().node(id)?.patch.as_ref()?;
        self.files.registry.bank(&patch.bank, &patch.version)
    }

    fn mapped_sounds(&self, id: Id) -> Vec<&Sound> {
        if !self.files.registry.has_sample_banks() {
            return Vec::new();
        }
        #[cfg(test)]
        crate::tests::retained::MAPPINGS.set(crate::tests::retained::MAPPINGS.get() + 1);
        self.project()
            .branch_instruments(id)
            .into_iter()
            .filter_map(|node| self.bank(node.id))
            .collect()
    }

    pub fn pitch_hints(&self, id: Id) -> impl Fn(u8) -> String + '_ {
        let instruments = self.mapped_sounds(id);
        move |pitch| {
            let mut hint = format!("Audition {}", pitch_name(pitch));
            for sound in &instruments {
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
}

use crate::ui::*;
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
        let node = self.project().node(id).expect("Instrument node");
        let patch = node.patch.as_ref();
        let title = node
            .synth
            .map(|preset| preset.label())
            .or_else(|| patch.map(|p| p.bank.as_str()))
            .unwrap_or("Choose sound");
        let bank = self.bank(id);
        let hint = if let Some(bank) = bank {
            format!(
                "{} · {} · {} · {}",
                bank.name,
                bank.category,
                range(bank),
                bank.version
            )
        } else if let Some(preset) = node.synth {
            format!("{} · Built-in synth", preset.label())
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
            .on_press(move |s: &mut Workspace, tx: &mut Tx| s.open_sound_library(id, tx));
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
}
