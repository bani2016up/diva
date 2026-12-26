//! The browser reads one immutable index. Only this module knows the built-in
//! menu entries. Sample banks and their families come from catalog.json.
use crate::{piano::pitch_name, ui};
use diva_domain::{Effect, Groove, NodeKind, Port, Signal, SynthPreset};
use diva_library::{Library, Sound};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Section {
    Sources,
    MidiFx,
    Instruments,
    AudioFx,
    Routing,
    Grooves,
}

impl Section {
    pub const ALL: [Self; 6] = [
        Self::Sources,
        Self::MidiFx,
        Self::Instruments,
        Self::AudioFx,
        Self::Routing,
        Self::Grooves,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Sources => "Sources",
            Self::MidiFx => "MIDI FX",
            Self::Instruments => "Instruments",
            Self::AudioFx => "Audio FX",
            Self::Routing => "Routing",
            Self::Grooves => "Grooves",
        }
    }
}

#[derive(Clone)]
pub(crate) enum Action {
    Sampler,
    Node(NodeKind),
    Sound(Box<Sound>),
    Synth(SynthPreset),
    VstInstrument(String),
    VstEffect(String),
    Groove(Groove),
}

pub(crate) struct Entry {
    pub key: String,
    pub name: String,
    pub section: Section,
    pub category: Option<String>,
    pub description: String,
    pub glyph: &'static str,
    pub action: Action,
    normalized: String,
    keywords: String,
}

impl Entry {
    pub fn detail(&self) -> &'static str {
        let kind = match self.action {
            Action::Node(kind) => kind,
            Action::Sampler | Action::Sound(_) | Action::Synth(_) | Action::VstInstrument(_) => {
                NodeKind::Instrument
            }
            Action::VstEffect(_) => NodeKind::VstEffect,
            Action::Groove(Groove::Swing) => return "1/8",
            Action::Groove(Groove::PushPull) => return "1/16",
            Action::Groove(Groove::Straight) => return "",
        };
        match kind {
            NodeKind::MidiCombiner => "2 MIDI → MIDI",
            NodeKind::Splitter => "Audio or MIDI",
            _ => match (kind.input(), kind.output(Port::Out)) {
                (None, Some(Signal::Midi)) => "MIDI out",
                (None, Some(Signal::Audio)) => "Audio out",
                (None, Some(Signal::Modulation)) => "Modulation out",
                (Some(Signal::Audio), Some(Signal::Modulation)) => "Audio → Modulation",
                (Some(Signal::Midi), Some(Signal::Midi)) => "MIDI → MIDI",
                (Some(Signal::Midi), Some(Signal::Audio)) => "MIDI → Audio",
                (Some(Signal::Audio), Some(Signal::Audio)) => "Audio → Audio",
                _ => "",
            },
        }
    }

    pub fn is_sound(&self) -> bool {
        matches!(
            self.action,
            Action::Sound(_) | Action::Synth(_) | Action::VstInstrument(_)
        )
    }

    pub fn sound(&self) -> Option<&Sound> {
        match &self.action {
            Action::Sound(sound) => Some(sound),
            _ => None,
        }
    }

    // Prefix matching keeps short commands like "eq" out of "sequencer".
    fn rank(&self, query: &str, terms: &[&str]) -> Option<usize> {
        if query.is_empty() || self.normalized == query {
            return Some(0);
        }
        let mut rank = if self.normalized.starts_with(query) {
            1
        } else {
            2
        };
        for term in terms {
            let matches = |s: &str| {
                s.split_whitespace().any(|w| w.starts_with(term))
                    || (term.chars().count() > 3 && s.contains(term))
            };
            if !matches(&self.normalized) {
                if !matches(&self.keywords) {
                    return None;
                }
                rank = 3;
            }
        }
        Some(rank)
    }
}

pub(crate) struct Registry {
    pub(super) entries: Vec<Entry>,
    by_key: HashMap<String, usize>,
    // Collected patches in existing projects refer to bank name and version.
    by_bank: HashMap<String, Vec<usize>>,
    categories: HashMap<Section, Vec<String>>,
}

pub(crate) fn bank_key(id: &str) -> String {
    format!("bank-{id}")
}

pub(crate) fn synth_key(preset: SynthPreset) -> String {
    format!("synth-{}", preset.id())
}

impl Default for Registry {
    fn default() -> Self {
        Self::from(Library { sounds: vec![] })
    }
}

impl From<Library> for Registry {
    fn from(library: Library) -> Self {
        Self::with_effects(library, Effect::ALL)
    }
}

impl Registry {
    pub(super) fn with_effects(
        library: Library,
        effects: impl IntoIterator<Item = Effect>,
    ) -> Self {
        let mut entries: Vec<_> = SOURCES
            .iter()
            .cloned()
            .chain(effects.into_iter().map(Builtin::effect))
            .chain(ROUTING.iter().cloned())
            .map(|b| Entry {
                key: format!("add-{}", b.id),
                name: b.name.into(),
                section: b.section,
                category: b.category.map(String::from),
                description: b.description.into(),
                glyph: b.glyph,
                action: b.action,
                normalized: b.name.to_lowercase(),
                keywords: b.aliases.into(),
            })
            .collect();

        entries.reserve(library.sounds.len() + SynthPreset::ALL.len() + 2);
        let mut by_bank = HashMap::with_capacity(library.sounds.len());
        for sound in library.sounds {
            let (glyph, family_aliases) = instrument_family(&sound.category);
            by_bank
                .entry(sound.name.clone())
                .or_insert_with(Vec::new)
                .push(entries.len());
            entries.push(Entry {
                key: bank_key(&sound.id),
                name: sound.name.clone(),
                section: Section::Instruments,
                category: Some(sound.category.clone()),
                description: format!(
                    "{} · {}–{}",
                    sound.name,
                    pitch_name(sound.low),
                    pitch_name(sound.high)
                ),
                glyph,
                normalized: sound.name.to_lowercase(),
                keywords: format!("{} {}", family_aliases, sound.aliases.join(" ")),
                action: Action::Sound(Box::new(sound)),
            });
        }
        entries.extend(SynthPreset::ALL.map(|preset| {
            let (category, description, aliases) = match preset {
                SynthPreset::CircuitBass => (
                    "Bass",
                    "Filtered saw with a sine sub and a quick filter envelope.",
                    "synth synthesizer subtractive sub saw",
                ),
                SynthPreset::PulseLead => (
                    "Synth",
                    "Square and saw lead with velocity brightness and delayed vibrato.",
                    "pulse square saw lead vibrato",
                ),
                SynthPreset::DriftPad => (
                    "Pads",
                    "Detuned stereo pad with independent filter movement on both sides.",
                    "synth synthesizer evolving stereo drift",
                ),
            };
            let (glyph, family_aliases) = instrument_family(category);
            Entry {
                key: synth_key(preset),
                name: preset.label().into(),
                section: Section::Instruments,
                category: Some(category.into()),
                description: description.into(),
                glyph,
                action: Action::Synth(preset),
                normalized: preset.label().to_lowercase(),
                keywords: format!("{family_aliases} {aliases}"),
            }
        }));
        for (groove, key, description, aliases) in [
            (
                Groove::Swing,
                "groove-swing",
                "Delays and softens every other eighth note.",
                "eighth shuffle feel timing 1/8",
            ),
            (
                Groove::PushPull,
                "groove-push-pull",
                "Moves and accents sixteenth notes around the beat.",
                "sixteenth syncopation feel timing 1/16",
            ),
        ] {
            entries.push(Entry {
                key: key.into(),
                name: groove.label().into(),
                section: Section::Grooves,
                category: None,
                description: description.into(),
                glyph: ui::SIGNALS,
                action: Action::Groove(groove),
                normalized: groove.label().to_lowercase(),
                keywords: aliases.into(),
            });
        }
        let mut by_key = HashMap::with_capacity(entries.len());
        let mut categories = HashMap::<_, Vec<_>>::new();
        let mut seen = HashSet::new();
        for (index, entry) in entries.iter_mut().enumerate() {
            assert!(
                by_key.insert(entry.key.clone(), index).is_none(),
                "Duplicate browser key {}",
                entry.key
            );
            entry.keywords = format!(
                "{} {} {}",
                entry.keywords,
                entry.section.label(),
                entry.category.as_deref().unwrap_or_default()
            )
            .to_lowercase();
            if let Some(name) = &entry.category
                && seen.insert((entry.section, name.as_str()))
            {
                categories
                    .entry(entry.section)
                    .or_default()
                    .push(name.clone());
            }
        }
        Self {
            entries,
            by_key,
            by_bank,
            categories,
        }
    }

    /// Rebuild the installed suffix without moving built-ins or collected banks.
    /// Ambiguous class IDs cannot become valid shortcuts by scan order.
    pub fn set_vst_plugins(&mut self, scan: &diva_vst3::Scan) -> usize {
        use diva_vst3::{Direction, Media, Role};
        self.entries.retain(|entry| {
            !matches!(
                entry.action,
                Action::VstInstrument(_) | Action::VstEffect(_)
            )
        });
        let base = self.entries.len();
        self.by_key.retain(|_, index| *index < base);
        let mut counts = HashMap::<_, usize>::new();
        for plugin in &scan.classes {
            *counts.entry(&plugin.class.id).or_default() += 1;
        }
        for plugin in &scan.classes {
            let class = &plugin.class;
            if counts[&class.id] != 1 {
                continue;
            }
            for role in [Role::Instrument, Role::Effect] {
                if class.supports(role).is_err() {
                    continue;
                }
                let (prefix, section, glyph, action, detail, search) = match role {
                    Role::Instrument => {
                        let outputs = class
                            .buses
                            .iter()
                            .filter(|bus| {
                                bus.media == Media::Audio && bus.direction == Direction::Output
                            })
                            .count();
                        (
                            "vst3",
                            Section::Instruments,
                            KEYS,
                            Action::VstInstrument(class.id.clone()),
                            ui::count_label(outputs, "output", "outputs"),
                            "instrument",
                        )
                    }
                    Role::Effect => (
                        "vst3-effect",
                        Section::AudioFx,
                        ui::POWER,
                        Action::VstEffect(class.id.clone()),
                        "Audio effect".into(),
                        "effect",
                    ),
                };
                let key = format!("{prefix}-{}", class.id);
                self.by_key.insert(key.clone(), self.entries.len());
                self.entries.push(Entry {
                    key,
                    name: class.name.clone(),
                    section,
                    category: Some("VST3".into()),
                    description: format!("{} · {} · {detail}", class.vendor, class.version),
                    glyph,
                    action,
                    normalized: class.name.to_lowercase(),
                    keywords: format!(
                        "vst3 {search} {} {}",
                        class.vendor,
                        class.subcategories.join(" ")
                    )
                    .to_lowercase(),
                });
            }
        }
        for section in [Section::Instruments, Section::AudioFx] {
            let categories = self.categories.entry(section).or_default();
            categories.retain(|s| s != "VST3");
            if self.entries[base..].iter().any(|e| e.section == section) {
                categories.push("VST3".into());
            }
        }
        self.entries.len() - base
    }

    #[cfg(test)]
    pub fn builtin_keys(&self) -> impl Iterator<Item = &str> {
        self.entries
            .iter()
            .filter(|e| matches!(e.action, Action::Node(_) | Action::Sampler))
            .map(|e| e.key.as_str())
    }

    pub fn get(&self, key: &str) -> Option<&Entry> {
        self.by_key.get(key).map(|&i| &self.entries[i])
    }

    pub fn has_sample_banks(&self) -> bool {
        !self.by_bank.is_empty()
    }

    pub fn bank(&self, name: &str, version: &str) -> Option<&Sound> {
        self.by_bank
            .get(name)?
            .iter()
            .filter_map(|&i| self.entries[i].sound())
            .find(|sound| sound.version == version)
    }

    pub fn sound(&self, id: &str) -> Option<&Sound> {
        self.get(&bank_key(id))?.sound()
    }

    pub fn categories(&self, section: Section) -> &[String] {
        self.categories.get(&section).map_or(&[], Vec::as_slice)
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Hash, Debug)]
pub(crate) enum Sort {
    #[default]
    Default,
    Name,
    Recent,
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Scope {
    #[default]
    Add,
    Sounds,
    VstInstruments,
    VstEffects,
    Grooves,
}

impl Scope {
    pub fn fixed_section(self) -> Option<Section> {
        match self {
            Self::Add => None,
            Self::Sounds | Self::VstInstruments => Some(Section::Instruments),
            Self::VstEffects => Some(Section::AudioFx),
            Self::Grooves => Some(Section::Grooves),
        }
    }

    pub fn shows_section(self, section: Option<Section>) -> bool {
        self.fixed_section()
            .map_or(section != Some(Section::Grooves), |fixed| {
                section == Some(fixed)
            })
    }

    pub fn includes(self, entry: &Entry) -> bool {
        match self {
            Self::Add => !matches!(entry.action, Action::Groove(_)),
            Self::Sounds => entry.is_sound(),
            Self::VstInstruments => matches!(entry.action, Action::VstInstrument(_)),
            Self::VstEffects => matches!(entry.action, Action::VstEffect(_)),
            Self::Grooves => matches!(entry.action, Action::Groove(_)),
        }
    }
}

#[derive(Default, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Filter {
    pub section: Option<Section>,
    pub category: Option<String>,
    pub sort: Sort,
    pub scope: Scope,
}

impl Filter {
    pub fn results(&self, registry: &Registry, query: &str, recent: &[String]) -> Vec<usize> {
        let query = query.trim().to_lowercase();
        let terms: Vec<_> = query.split_whitespace().collect();
        let mut ranks: [Vec<usize>; 4] = Default::default();
        for (i, entry) in registry.entries.iter().enumerate() {
            if self.section.is_some_and(|s| s != entry.section)
                || !self.scope.includes(entry)
                || self.category.as_ref().is_some_and(|category| {
                    let midi_split = category == "MIDI routing"
                        && matches!(entry.action, Action::Node(NodeKind::Splitter));
                    !midi_split && Some(category) != entry.category.as_ref()
                })
            {
                continue;
            }
            if let Some(mut rank) = entry.rank(&query, &terms) {
                // A section starts on a playable sound. The empty Instrument
                // remains in its regular signal-flow position in All.
                if query.is_empty()
                    && self.section == Some(Section::Instruments)
                    && !entry.is_sound()
                {
                    rank = 1;
                }
                ranks[rank].push(i);
            }
        }
        let mut rows = ranks.into_iter().flatten().collect::<Vec<_>>();
        let entries = &registry.entries;
        match self.sort {
            Sort::Default => (),
            Sort::Name => rows.sort_by(|&a, &b| entries[a].normalized.cmp(&entries[b].normalized)),
            Sort::Recent => rows.sort_by_cached_key(|&i| {
                recent
                    .iter()
                    .position(|key| key == &entries[i].key)
                    .unwrap_or(usize::MAX)
            }),
        }
        rows
    }
}

pub(super) const KEYS: &str = "M2 5h20v14H2z M8.7 5v14M15.3 5v14 M7 5v7h3V5M14 5v7h3V5";
pub(super) const WAVE: &str = "M2 12c4 0 3-8 7-8s2 16 6 16 3-8 7-8";

// Optional icon and search vocabulary. Every new family works without this customization.
fn instrument_family(category: &str) -> (&'static str, &'static str) {
    match category {
        "Guitar" => (
            "M12 11l7-7 2 2-7 7c1 3-1 4-3 4-1 6-10 4-8-2 0-2 2-3 4-3 1-3 3-3 5-1z M7 16l1 1",
            "gtr guitars strings",
        ),
        "Keys" => (KEYS, "keyboard"),
        "Bass" => (ui::INST, "bass"),
        "Mallets" => (ui::SIGNALS, "mallet"),
        "Synth" => ("M2 16V7h7v10h6V7h7", "synthesizer"),
        "Pads" => (WAVE, "pad"),
        "Winds" => (
            "M3 17q6-9 13-9l4-3v11l-4-3c-6 0-6 7-13 4z M8 10l-2-2m6 0-1-3",
            "woodwind",
        ),
        "Drums" => (
            "M3 9c0-4 18-4 18 0S3 13 3 9 M3 9v8c0 4 18 4 18 0V9 M6 18l3-6 3 7 3-7 3 6M13 8l8-6",
            "percussion beat",
        ),
        _ => (ui::SCALE, ""),
    }
}

#[derive(Clone)]
struct Builtin {
    id: &'static str,
    name: &'static str,
    action: Action,
    section: Section,
    category: Option<&'static str>,
    aliases: &'static str,
    description: &'static str,
    glyph: &'static str,
}

// Stable IDs are persisted locally. Order defines the default view, independent
// of search history and the numeric effect order in project files.
impl Builtin {
    fn effect(effect: Effect) -> Self {
        let info = effect.info();
        let glyph = match effect {
            Effect::Eq => "M2 18h3c4 0 4-12 8-12s4 7 9 7 M2 13h3M10 13h3",
            Effect::Flanger => "M2 18h20M3 9c3 0 3-5 6-5s3 8 6 8 3-5 6-5",
            Effect::ThroughZeroFlanger => "M2 12h20M3 12c3 0 3-7 6-7s3 14 6 14 3-7 6-7",
            Effect::AutoFilter => "M2 9h6l3-4 3 4 3 9h5M12 2v3m0 5v12",
            Effect::MultibandDynamics => "M2 13h20M8 3v18m8-18v18M3 16v4m9-14v4m9 6v4",
            Effect::Compressor => "M3 10h18M3 14h18M12 2v5m-3-3 3 3 3-3M12 22v-5m-3 3 3-3 3 3",
            Effect::Gate => "M2 19h6V6h8v13h6M2 12h4m12 0h4",
            Effect::DrumGate => "M2 19h5l4-16 4 11h3l3 5h1M2 11h4m12 0h4",
            Effect::Utility => "M2 5h20M2 12h20M2 19h20M7 2v6m9 1v6m-5 1v6",
            Effect::Phaser => "M2 6h2l3 13 3-13h4l3 13 3-13h2",
            Effect::Saturator => "M2 17L6 6h4l4 12h4l4-11",
            Effect::FrequencyShifter => {
                "M2 18h5m5 0h5M7 6h5m5 0h5M5 14l4-4m-3 0h3v3m6 1 4-4m-3 0h3v3"
            }
            Effect::Bitcrusher => "M2 19h4v-5h5v-5h5V4h6",
            Effect::PitchShifter => "M5 19v-7m-3 3 3-3 3 3M12 19h10M12 12h8M12 5h6",
            Effect::VocalPitchShifter => "M2 12h3L8 4l4 16 4-12 3 4h3",
            Effect::Tremolo => "M2 7c5 0 5 5 10 5s5-5 10-5M2 15c5 0 5 5 10 5s5-5 10-5",
            Effect::AutoPan => "M2 9c5 0 5-6 10-6s5 6 10 6M2 15c5 0 5 6 10 6s5-6 10-6",
            Effect::Vocoder => "M3 16v-5m4 8V7m5 14V3m5 16V9m4 7v-4",
            Effect::Delay
            | Effect::TapeDelay
            | Effect::DiffuseDelay
            | Effect::RhythmDelay
            | Effect::LofiDelay => "M3 4v16M7 18V6M12 8v8M17 9v6M21 11v2",
            _ => ui::SIGNALS,
        };
        Self {
            id: info.id,
            name: info.name,
            action: Action::Node(NodeKind::Effect(effect)),
            section: Section::AudioFx,
            category: Some(info.category),
            aliases: info.aliases,
            description: info.description,
            glyph,
        }
    }
}
const SOURCES: &[Builtin] = &[
    Builtin {
        id: "osc",
        name: "Oscillator",
        action: Action::Node(NodeKind::Oscillator),
        section: Section::Sources,
        category: None,
        aliases: "pattern midi sequencer piano roll",
        description: "Plays notes from a MIDI pattern.",
        glyph: WAVE,
    },
    Builtin {
        id: "lfo",
        name: "LFO",
        action: Action::Node(NodeKind::Lfo),
        section: Section::Sources,
        category: None,
        aliases: "modulation low frequency oscillator tempo cycle",
        description: "Moves connected parameters with a repeating waveform.",
        glyph: ui::LFO_WAVE,
    },
    Builtin {
        id: "arp",
        name: "Arpeggiator",
        action: Action::Node(NodeKind::Arpeggiator),
        section: Section::MidiFx,
        category: None,
        aliases: "arp arpeggio note processor",
        description: "Repeats single notes and chords in rhythmic patterns.",
        glyph: ui::ARP,
    },
    Builtin {
        id: "inst",
        name: "Empty Instrument",
        action: Action::Node(NodeKind::Instrument),
        section: Section::Instruments,
        category: None,
        aliases: "blank sfz",
        description: "Choose a sound later or import SFZ.",
        glyph: KEYS,
    },
    Builtin {
        id: "sampler",
        name: "Sampler",
        action: Action::Sampler,
        section: Section::Instruments,
        category: None,
        aliases: "multisample sample keys velocity layers zones",
        description: "Map recordings across keys and velocities.",
        glyph: KEYS,
    },
];

const ROUTING: &[Builtin] = &[
    Builtin {
        id: "combiner",
        name: "MIDI Combiner",
        action: Action::Node(NodeKind::MidiCombiner),
        section: Section::Routing,
        category: Some("MIDI routing"),
        aliases: "merge join",
        description: "Merges two MIDI streams.",
        glyph: ui::COMBINER,
    },
    Builtin {
        id: "splitter",
        name: "Splitter",
        action: Action::Node(NodeKind::Splitter),
        section: Section::Routing,
        category: Some("Audio routing"),
        aliases: "split MIDI drum groups pitch range key zones remainder",
        description: "Splits audio into A/B or MIDI into note groups and Remainder.",
        glyph: ui::SPLITTER,
    },
    Builtin {
        id: "envelope-follower",
        name: "Envelope Follower",
        action: Action::Node(NodeKind::EnvelopeFollower),
        section: Section::Routing,
        category: Some("Modulation"),
        aliases: "sidechain detector dynamics ducking audio level",
        description: "Turns an audio tap into a Modulation signal.",
        glyph: ui::SIGNALS,
    },
    Builtin {
        id: "blender",
        name: "Blender",
        action: Action::Node(NodeKind::Blender),
        section: Section::Routing,
        category: Some("Audio routing"),
        aliases: "mix mixer sum",
        description: "Sums audio from several inputs.",
        glyph: ui::BLENDER,
    },
    Builtin {
        id: "audio-player",
        name: "Audio Player",
        action: Action::Node(NodeKind::AudioPlayer),
        section: Section::Sources,
        category: None,
        aliases: "wav flac waveform recording playback",
        description: "Plays recordings from its timeline row.",
        glyph: ui::SIGNALS,
    },
];
