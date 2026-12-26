use super::*;
use crate::library::registry::{Entry, KEYS, WAVE};

const ALL: &str = "M3 3h7v7H3z M14 3h7v7h-7z M3 14h7v7H3z M14 14h7v7h-7z";
const FX: &str = "M5 3v9m0 5v4M12 3v4m0 5v9M19 3v11m0 5v2M3 12h4v5H3zM10 7h4v5h-4zM17 14h4v5h-4z";
const FOLDER: &str = "M2.5 5h7l2 2h10v12h-19z";
const CLOCK: &str = "M21 12a9 9 0 1 1-18 0 9 9 0 1 1 18 0 M12 7v5l3 2";

fn section_icon(section: Option<Section>) -> &'static str {
    match section {
        None => ALL,
        Some(Section::Sources) => WAVE,
        Some(Section::MidiFx) => ARP,
        Some(Section::Instruments) => KEYS,
        Some(Section::AudioFx) => FX,
        Some(Section::Routing) => SPLITTER,
        Some(Section::Grooves) => SIGNALS,
    }
}

fn caption(name: &str, glyph: &'static str) -> El {
    el().w_full()
        .h(28.)
        .shrink_by(0.)
        .child(rule(SIDE - 18.).absolute(8., 4.))
        .child(icon(glyph, 13., rgb(MUTED)).absolute(15., 11.))
        .child(
            small(name)
                .font(TextStyle::new(10., 650.))
                .absolute(34., 10.),
        )
}

fn shortcut(key: String, name: &str, glyph: &'static str, color: u32) -> El {
    control(key, name)
        .w(SIDE - 16.)
        .h(28.)
        .shrink_by(0.)
        .child(icon(glyph, 15., rgb(color)).absolute(8., 6.))
        .child(label(name).absolute(30., 6.).w(SIDE - 67.))
}

fn entry_link(entry: &Entry, pinned: bool) -> El {
    let key = entry.key.clone();
    let (prefix, color) = if pinned {
        ("pinned", ACCENT)
    } else {
        ("recent", MUTED)
    };
    shortcut(format!("{prefix}-{key}"), &entry.name, entry.glyph, color)
        .on_press(move |s: &mut Workspace, tx: &mut Tx| s.choose_entry(&key, tx))
}

impl Browser {
    fn jump(&self, registry: &super::super::Registry, pin: &Pin) -> Option<El> {
        match pin {
            Pin::Entry(key) => {
                let item = registry.get(key)?;
                self.filter
                    .scope
                    .includes(item)
                    .then(|| entry_link(item, true))
            }
            Pin::Category(section, name) => {
                if matches!(self.mode, Mode::ReplaceVst(..))
                    || !self.filter.scope.shows_section(Some(*section))
                    || !registry.categories(*section).contains(name)
                {
                    return None;
                }
                let section = *section;
                let name = name.clone();
                Some(
                    shortcut(format!("pinned-{section:?}-{name}"), &name, FOLDER, ACCENT)
                        .child(icon(NEXT, 13., rgb(ACCENT)).absolute(SIDE - 36., 7.))
                        .on_press(move |s: &mut Workspace, tx: &mut Tx| {
                            s.input = field("");
                            s.browse(Some(section), Some(name.clone()), tx);
                        }),
                )
            }
        }
    }

    pub(super) fn sidebar(&self, s: &Workspace, h: f32) -> El {
        let rh = ((h - 6.) / 6.).floor().clamp(20., 31.);
        let nav_height = 6.
            + match self.mode {
                Mode::Add(_) => rh * 6.,
                Mode::Replace(_) => rh + 28.,
                Mode::Grooves { .. } | Mode::ReplaceVst(..) => rh,
            };
        let keep_nav = h - nav_height >= 56.;
        let mut side = col()
            .key("library-sidebar")
            .size(SIDE - 2., h)
            .fill(rgb(SUB))
            .items_center()
            .child(el().h(6.).shrink_by(0.));
        if !keep_nav {
            side = side.scroll(SCROLL);
        }
        for (i, section) in std::iter::once(None)
            .chain(Section::ALL.map(Some))
            .enumerate()
        {
            if !self.filter.scope.shows_section(section) {
                continue;
            }
            let active = section == self.filter.section;
            let name = section.map_or("All", Section::label);
            let ink = if active { ACCENT } else { MUTED };
            let mut item = control(format!("section-{i}"), format!("{name} (⌘{i})"))
                .checked(active)
                .size(SIDE - 16., rh)
                .shrink_by(0.)
                .child(icon(section_icon(section), 16., rgb(ink)).absolute(8., rh / 2. - 8.))
                .child(
                    label(name)
                        .color(rgb(if active { ACCENT } else { TEXT }))
                        .absolute(32., rh / 2. - 8.),
                )
                .child(small(format!("⌘{i}")).absolute(SIDE - 46., rh / 2. - 7.))
                .on_press(move |s: &mut Workspace, tx: &mut Tx| s.browse(section, None, tx));
            if active {
                item = item.fill(rgb(ACTIVE));
            }
            side = side.child(item);
        }
        if let Mode::Replace(id) = self.mode {
            side = side.child(
                shortcut("import-sfz".into(), "Import SFZ…", FOLDER, MUTED).on_press(
                    move |s: &mut Workspace, tx: &mut Tx| {
                        s.close_library(tx);
                        s.import_sfz(id, tx);
                    },
                ),
            );
        }
        let history = &s.library_history;
        let registry = &s.files.registry;
        let mut shortcuts = col()
            .key("library-shortcuts")
            .w_full()
            .items_center()
            .shrink_by(0.);
        if keep_nav {
            shortcuts = shortcuts.h(h - nav_height).scroll(SCROLL);
        }
        let mut pinned = history
            .pins
            .iter()
            .filter_map(|p| self.jump(registry, p))
            .peekable();
        if pinned.peek().is_some() {
            shortcuts = shortcuts.child(caption("PINNED", STAR)).children(pinned);
        }
        let mut recent = history
            .recent
            .iter()
            .filter(|key| {
                !history
                    .pins
                    .iter()
                    .any(|pin| matches!(pin, Pin::Entry(id) if id == *key))
            })
            .filter_map(|key| registry.get(key))
            .filter(|entry| self.filter.scope.includes(entry))
            .take(4)
            .peekable();
        if recent.peek().is_some() {
            shortcuts = shortcuts
                .child(caption("RECENT", CLOCK))
                .children(recent.map(|item| entry_link(item, false)));
        }
        side.child(shortcuts)
    }
}
