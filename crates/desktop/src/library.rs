//! Contextual pickers for nodes, Instrument sounds and Oscillator Grooves.
mod registry;
#[cfg(test)]
mod tests;
mod view;

use crate::{Workspace, canvas::Insertion, files::PatchTarget, layout::TOOLBAR, ui::field};
use diva_domain::{Command, Id, NodeKind, SynthPreset};
use diva_vst3::Role;
use registry::{Action, Filter, Scope, Section, Sort, synth_key};
pub(crate) use registry::{Registry, bank_key};
use rune::{Key, KeyEvent, Tx};
use serde::{Deserialize, Serialize};

const SEARCH: &str = "library-search";
const RESULTS: &str = "library-results";

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
enum Pin {
    Entry(String),
    Category(Section, String),
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct History {
    pins: Vec<Pin>,
    recent: Vec<String>,
}

#[derive(Clone, Copy)]
enum Mode {
    Add(Insertion),
    Replace(Id),
    ReplaceVst(Id, Role),
    Grooves { osc: Id, pattern: Id },
}

impl Mode {
    fn initial_filter(self) -> Filter {
        let scope = match self {
            Self::Add(_) => Scope::Add,
            Self::Replace(_) => Scope::Sounds,
            Self::ReplaceVst(_, Role::Instrument) => Scope::VstInstruments,
            Self::ReplaceVst(_, Role::Effect) => Scope::VstEffects,
            Self::Grooves { .. } => Scope::Grooves,
        };
        Filter {
            section: scope.fixed_section(),
            scope,
            ..Default::default()
        }
    }
}

pub(crate) struct Browser {
    mode: Mode,
    point: [f32; 2],
    filter: Filter,
    // These indices live only as long as this picker and its immutable registry.
    // Pins, recent choices and dispatched events always use stable keys.
    results: Vec<usize>,
    cursor: usize,
    hover: Option<usize>,
    current: Option<String>,
    can_expand: bool,
}

impl Browser {
    fn rebuild(&mut self, registry: &Registry, query: &str, history: &History) {
        self.results = self.filter.results(registry, query, &history.recent);
        self.cursor = 0;
        self.hover = None;
        let initial = self.mode.initial_filter();
        self.can_expand = self.results.is_empty()
            && (self.filter.category.is_some() || self.filter.section != initial.section)
            && !initial.results(registry, query, &[]).is_empty();
    }

    fn active(&self) -> Option<usize> {
        self.results.get(self.cursor).copied()
    }
}

impl Workspace {
    pub(crate) fn open_library(&mut self, point: [f32; 2], tx: &mut Tx) {
        let target = Insertion::new(point, &self.canvas);
        self.show_library(Mode::Add(target), [point[0], point[1] + TOOLBAR], tx);
    }

    pub(crate) fn open_sound_library(&mut self, id: Id, tx: &mut Tx) {
        self.show_library(Mode::Replace(id), picker_point(tx), tx);
    }

    pub(crate) fn open_vst_replacement_library(&mut self, id: Id, role: Role, tx: &mut Tx) {
        self.show_library(Mode::ReplaceVst(id, role), picker_point(tx), tx);
    }

    pub(crate) fn open_groove_library(&mut self, osc: Id, pattern: Id, tx: &mut Tx) {
        self.show_library(Mode::Grooves { osc, pattern }, picker_point(tx), tx);
    }

    fn show_library(&mut self, mode: Mode, point: [f32; 2], tx: &mut Tx) {
        let current = match mode {
            Mode::Add(_) | Mode::ReplaceVst(..) | Mode::Grooves { .. } => None,
            Mode::Replace(id) => self
                .project()
                .node(id)
                .and_then(|node| node.synth)
                .map(synth_key)
                .or_else(|| self.bank(id).map(|sound| bank_key(&sound.id))),
        };
        let mut browser = Browser {
            point,
            mode,
            current,
            filter: mode.initial_filter(),
            results: vec![],
            cursor: 0,
            hover: None,
            can_expand: false,
        };
        self.input = field("");
        browser.rebuild(&self.files.registry, "", &self.library_history);
        self.browser = Some(browser);
        tx.instant();
        tx.focus(SEARCH, false);
    }

    fn scan_library(&mut self, tx: &mut Tx) {
        let Some(browser) = &self.browser else { return };
        let (mode, point, section) = (browser.mode, browser.point, browser.filter.section);
        if matches!(mode, Mode::Grooves { .. }) {
            return;
        }
        self.close_library(tx);
        self.scan_vst3(move |s, tx, count| {
            if let Mode::ReplaceVst(id, _) = mode {
                s.begin_vst_replacement(id, tx);
                return;
            }
            if !s.files.ready() {
                return;
            }
            s.show_library(mode, point, tx);
            if count != 0 {
                let instruments = s
                    .files
                    .registry
                    .categories(Section::Instruments)
                    .iter()
                    .any(|cat| cat == "VST3");
                let effects = s
                    .files
                    .registry
                    .categories(Section::AudioFx)
                    .iter()
                    .any(|cat| cat == "VST3");
                if effects
                    && (section == Some(Section::AudioFx) || !instruments)
                    && matches!(mode, Mode::Add(_))
                {
                    s.browse(Some(Section::AudioFx), Some("VST3".into()), tx);
                } else if instruments {
                    s.browse(Some(Section::Instruments), Some("VST3".into()), tx);
                }
            }
        });
    }

    fn close_library(&mut self, tx: &mut Tx) {
        let mode = self.browser.take().map(|b| b.mode);
        tx.instant();
        match mode {
            Some(Mode::Grooves { osc, .. }) => tx.focus(format!("roll-{osc}"), false),
            Some(Mode::ReplaceVst(..)) => {
                self.return_to_dependencies();
                tx.blur();
            }
            _ => tx.blur(),
        }
    }

    fn clear_library_search(&mut self, tx: &mut Tx) {
        self.input = field("");
        self.filter_library(tx);
    }

    fn filter_library(&mut self, tx: &mut Tx) {
        if let Some(b) = &mut self.browser {
            b.rebuild(
                &self.files.registry,
                &self.input.text,
                &self.library_history,
            );
            tx.instant();
            tx.scroll_to_instant(RESULTS, 0., 0.);
            tx.focus(SEARCH, false);
        }
    }

    fn browse(&mut self, section: Option<Section>, category: Option<String>, tx: &mut Tx) {
        if let Some(b) = &mut self.browser {
            let scope = b.filter.scope;
            if section.is_some() && !scope.shows_section(section) {
                return;
            }
            b.filter.section = scope.fixed_section().or(section);
            if let Some(section) = b.filter.section {
                let viewport = format!("library-filters-{section:?}");
                if let Some(name) = &category {
                    tx.scroll_into_view_in(viewport, format!("sounds-{name}"));
                } else {
                    tx.scroll_to_instant(viewport, 0., 0.);
                }
            }
            b.filter.category = category;
            self.filter_library(tx);
        }
    }

    fn sort_library(&mut self, sort: Sort, tx: &mut Tx) {
        if let Some(b) = &mut self.browser {
            b.filter.sort = sort;
            self.filter_library(tx);
        }
    }

    fn toggle_pin(&mut self, pin: Pin, tx: &mut Tx) {
        let pins = &mut self.library_history.pins;
        if let Some(index) = pins.iter().position(|p| p == &pin) {
            pins.remove(index);
        } else {
            pins.push(pin);
        }
        tx.instant();
        tx.focus(SEARCH, false);
        self.persist_preferences();
    }

    pub(crate) fn record_recent(&mut self, key: String) {
        let recent = &mut self.library_history.recent;
        if recent.first() == Some(&key) {
            return;
        }
        recent.retain(|id| id != &key);
        recent.insert(0, key);
        recent.truncate(32);
        self.persist_preferences();
    }

    fn submit_library(&mut self, tx: &mut Tx) {
        if let Some(i) = self.browser.as_ref().and_then(Browser::active) {
            let key = self.files.registry.entries[i].key.clone();
            self.choose_entry(&key, tx);
        }
    }

    fn choose_entry(&mut self, key: &str, tx: &mut Tx) {
        let Some(b) = &self.browser else { return };
        let mode = b.mode;
        let scope = b.filter.scope;
        let current = b.current.as_deref() == Some(key);
        self.close_library(tx);
        if current {
            return;
        }
        let Some(entry) = self
            .files
            .registry
            .get(key)
            .filter(|entry| scope.includes(entry))
        else {
            return;
        };
        match (&entry.action, mode) {
            (Action::Node(kind), Mode::Add(at)) => {
                let name = if *kind == NodeKind::Instrument {
                    "Instrument"
                } else {
                    &entry.name
                };
                let node = self.node_at(*kind, name, at);
                if self.insert_node(node, tx) {
                    self.record_recent(key.to_owned());
                }
            }
            (Action::Sampler, Mode::Add(at)) => {
                if self.insert_node(self.sampler_at(at), tx) {
                    self.record_recent(key.to_owned());
                }
            }
            (Action::Sound(sound), Mode::Add(at)) => {
                let node = self.node_at(NodeKind::Instrument, &sound.name, at);
                let sound_id = sound.id.clone();
                self.assign_sound(PatchTarget::New(Box::new(node)), &sound_id);
            }
            (Action::Sound(sound), Mode::Replace(id)) => {
                let sound_id = sound.id.clone();
                self.assign_sound(PatchTarget::Existing(id), &sound_id);
            }
            (Action::Groove(groove), Mode::Grooves { osc, pattern }) => {
                if self.open_groove_preview(osc, pattern, *groove, tx) {
                    self.record_recent(key.to_owned());
                }
            }
            (Action::Synth(preset), mode) => self.choose_synth(*preset, mode, key, tx),
            (
                Action::VstInstrument(product) | Action::VstEffect(product),
                Mode::ReplaceVst(id, _),
            ) => {
                let product = product.clone();
                self.preview_vst_replacement(id, key, &product);
            }
            (Action::VstInstrument(product), mode) => {
                let id = match mode {
                    Mode::Add(_) => Id::new(),
                    Mode::Replace(id) => id,
                    Mode::Grooves { .. } | Mode::ReplaceVst(..) => return,
                };
                let rate = self.instrument_rate();
                let name = entry.name.clone();
                let result = self.files.vst_scan().bind_instrument_with_parameters(
                    product,
                    id,
                    rate,
                    diva_engine::BLOCK,
                );
                match result {
                    Ok((bind, parameters)) => {
                        self.finish_vst_instrument(mode, key, &name, bind, parameters, tx)
                    }
                    Err(reason) => self.notice = Some(format!("Cannot load {name}. {reason}")),
                }
            }
            (Action::VstEffect(product), Mode::Add(at)) => {
                let name = entry.name.clone();
                let node = self.node_at(NodeKind::VstEffect, &name, at);
                let id = node.id;
                match self.files.vst_scan().bind_effect_with_parameters(
                    product,
                    id,
                    self.instrument_rate(),
                    diva_engine::BLOCK,
                ) {
                    Ok((bind, parameters)) => {
                        if self.apply(Command::Compound(vec![
                            Command::AddNode(node),
                            bind,
                            Command::ConfigureVstParameters(id, parameters),
                        ])) {
                            self.finish_insert(id, tx);
                            self.record_recent(key.to_owned());
                        }
                    }
                    Err(reason) => self.notice = Some(format!("Cannot load {name}. {reason}")),
                }
            }
            _ => (),
        }
    }

    fn choose_synth(&mut self, preset: SynthPreset, mode: Mode, key: &str, tx: &mut Tx) {
        if let Err(error) = diva_engine::inspect_synth(preset, self.instrument_rate()) {
            self.notice = Some(error.to_string());
            return;
        }
        let changed = match mode {
            Mode::Add(at) => self.insert_node(self.synth_at(preset, at), tx),
            Mode::Replace(id) => self.apply(Command::SetSynth(id, preset)),
            Mode::ReplaceVst(..) | Mode::Grooves { .. } => false,
        };
        if changed {
            self.record_recent(key.to_owned());
        }
    }

    fn finish_vst_instrument(
        &mut self,
        mode: Mode,
        key: &str,
        name: &str,
        bind: Command,
        parameters: std::collections::BTreeMap<u32, diva_domain::VstParameter>,
        tx: &mut Tx,
    ) {
        let Command::BindVstInstrument(id, ref layout, _) = bind else {
            return;
        };
        let configure = Command::ConfigureVstParameters(id, parameters);
        let edits = match mode {
            Mode::Add(at) => {
                let node = self.vst_node_at(id, name, at, layout);
                vec![Command::AddNode(node), bind, configure]
            }
            Mode::Replace(_) => vec![bind, configure],
            Mode::Grooves { .. } | Mode::ReplaceVst(..) => return,
        };
        if self.apply(Command::Compound(edits)) {
            if matches!(mode, Mode::Add(_)) {
                self.finish_insert(id, tx);
            }
            self.record_recent(key.to_owned());
        }
    }

    pub(crate) fn library_key(&mut self, event: &KeyEvent, tx: &mut Tx) -> bool {
        let Some(b) = &mut self.browser else {
            return false;
        };
        match &event.key {
            Key::Escape => self.close_library(tx),
            Key::Command('0') => self.browse(None, None, tx),
            Key::Command(c @ '1'..='6') => {
                let section = Section::ALL[*c as usize - '1' as usize];
                self.browse(Some(section), None, tx);
            }
            Key::Up | Key::Down if tx.text_focused() => {
                if event.key == Key::Down {
                    b.cursor = (b.cursor + 1).min(b.results.len().saturating_sub(1));
                } else {
                    b.cursor = b.cursor.saturating_sub(1);
                }
                b.hover = None;
                tx.instant();
            }
            _ => return false,
        }
        true
    }
}

fn picker_point(tx: &Tx) -> [f32; 2] {
    tx.press_point()
        .map(|p| [p.window().x, p.window().y + 14.])
        .unwrap_or([32., TOOLBAR + 8.])
}
