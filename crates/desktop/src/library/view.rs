//! A canvas-sized popover. Rows are mounted only around the visible scroll window.
mod sidebar;
use super::{Browser, Mode, Pin, RESULTS, SEARCH as INPUT, Scope, Section, Sort};
use crate::{
    Workspace,
    layout::{Layout, TOOLBAR},
    ui::*,
};
use rune::{El, GrowthSpec, ScrollSpec, TextStyle, Tx, col, el, row};

const WIDTH: f32 = 612.;
const SIDE: f32 = 170.;
const MAIN: f32 = WIDTH - SIDE;
const SUB: u32 = 0x1d1e22;
const STAR: &str = "M12 2l3 6.4 7 1-5.1 4.9 1.2 7-6.1-3.4-6.1 3.4 1.2-7L2 9.4l7-1z";
const SCROLL: ScrollSpec = ScrollSpec {
    stick_bottom: false,
};

fn small(text: impl Into<String>) -> El {
    label(text)
        .font(TextStyle::new(11.5, 500.))
        .color(rgb(MUTED))
}

fn rule(w: f32) -> El {
    el().size(w, 1.).fill(rgb(LINE)).inert()
}

fn control(key: impl Into<String>, title: impl Into<String>) -> El {
    button(key, title)
        .press_on_return()
        .focus_ring(2., -2., rgb(ACCENT))
}

fn pin_button(s: &Workspace, key: String, name: &str, pin: Pin, height: f32) -> El {
    let active = s.library_history.pins.contains(&pin);
    let verb = if active { "Unpin" } else { "Pin" };
    let star = if active {
        rune::canvas(rune::Shape::new().fill_svg(STAR, rgb(ACCENT)))
            .size(24., 24.)
            .scale(0.65)
    } else {
        icon(STAR, 14., rgb(MUTED))
    };
    control(key, format!("{verb} {name}"))
        .checked(active)
        .size(29., height)
        .child(star)
        .on_press(move |s: &mut Workspace, tx: &mut Tx| s.toggle_pin(pin.clone(), tx))
}

impl Browser {
    pub(crate) fn view(&self, s: &Workspace, layout: Layout) -> El {
        let height = (layout.canvas_height() - 16.).min(504.);
        let tight = height < 300.;
        let header = if tight { 36. } else { 52. };
        // Keep six section shortcuts and two filter rows visible above a raised timeline.
        let footer = if height < 210. {
            0.
        } else if tight {
            24.
        } else {
            36.
        };
        let body = height - header - footer;
        let heading = if tight { 26. } else { 36. };
        let x = self.point[0].clamp(8., layout.width - WIDTH - 8.);
        let y = self.point[1].clamp(TOOLBAR + 8., layout.transport_y - height - 8.);
        let (key, title) = match self.mode {
            Mode::Add(_) => ("menu", "Add node"),
            Mode::Replace(_) => ("menu", "Choose sound"),
            Mode::ReplaceVst(..) => ("vst-replacement-library", "Replace VST3"),
            Mode::Grooves { .. } => ("groove-library", "Choose Groove"),
        };
        let mut panel = el()
            .key(key)
            .role("dialog")
            .label(title)
            .absolute(x, y)
            .size(WIDTH, height)
            .radius(7.)
            .fill(rgb(BAR))
            .border(1., rgb(0x505158))
            .shadow(8., 22., rune::Color::BLACK.alpha(0.55))
            .modal_tx(true, Workspace::close_library)
            .on_escape(Workspace::close_library)
            .child(self.header(s, title, header))
            .child(self.sidebar(s, body).absolute(1., header))
            .child(
                el().absolute(SIDE - 1., header)
                    .size(1., body)
                    .fill(rgb(LINE)),
            )
            .child(self.heading(s, heading).absolute(SIDE, header));
        if footer > 0. {
            panel = panel.child(self.footer(s, footer).absolute(1., height - footer));
        }
        let mut top = header + heading;
        if let Some(section) = self.filter.section {
            let categories = s.files.registry.categories(section);
            if !categories.is_empty() && !matches!(self.mode, Mode::ReplaceVst(..)) {
                let (filters, h) = self.filters(section, categories, tight);
                panel = panel.child(filters.absolute(SIDE, top));
                top += h;
            }
        }
        let rows_height = height - footer - top;
        let row_height = if tight { 25. } else { 31. };
        // Avoid exposing a clipped line of text below the last full result.
        let row_height = (rows_height / (rows_height / row_height).floor().max(1.)).floor();
        panel.child(self.list(s, rows_height, row_height).absolute(SIDE, top))
    }

    fn header(&self, s: &Workspace, title: &str, h: f32) -> El {
        let (glyph, left) = match self.mode {
            Mode::Add(_) => (PLUS, 104.),
            Mode::Replace(_) | Mode::ReplaceVst(..) => (super::registry::KEYS, 122.),
            Mode::Grooves { .. } => (SIGNALS, 128.),
        };
        let scan = self.filter.scope != Scope::Grooves;
        let w = WIDTH - left - if scan { 145. } else { 52. };
        let input_h = (h - 8.).min(34.);
        let placeholder = self
            .filter
            .category
            .as_ref()
            .map(|name| format!("Search {name}"))
            .or_else(|| {
                self.filter
                    .section
                    .map(|section| format!("Search {}", section.label()))
            })
            .unwrap_or_else(|| "Search nodes and sounds".into());
        let mut search = field_view(&s.input, rune::tok::type_::BODY)
            .key(INPUT)
            .label(&placeholder)
            .placeholder(placeholder, rgb(MUTED))
            .absolute(left, (h - input_h) / 2.)
            .size(w, input_h)
            .radius(4.)
            .px(31.)
            .autofocus()
            .on_edit(|s: &mut Workspace| &mut s.input)
            .on_input_change(Workspace::filter_library)
            .on_submit(Workspace::submit_library);
        if let Some(i) = self.active() {
            search = search.active_descendant(&s.files.registry.entries[i].key);
        }
        let mut head = el()
            .size(WIDTH, h)
            .child(icon(glyph, 16., rgb(ACCENT)).absolute(12., h / 2. - 8.))
            .child(label(title).absolute(33., h / 2. - 8.))
            .child(search)
            .child(
                icon(SEARCH, 16., rgb(MUTED))
                    .absolute(left + 9., h / 2. - 8.)
                    .inert(),
            );
        if scan {
            head = head.child(
                control("library-scan-vst3", "Scan installed VST3 plugins")
                    .help("Scan trusted VST3 folders. Native plugin code runs during discovery.")
                    .size(88., 26.)
                    .absolute(WIDTH - 140., h / 2. - 13.)
                    .child(small("Scan VST3").color(rgb(TEXT)))
                    .on_press(Workspace::scan_library),
            );
        }
        head = head
            .child(
                control("library-close", "Close library (Esc)")
                    .size(38., 26.)
                    .absolute(WIDTH - 46., h / 2. - 13.)
                    .child(small("Esc"))
                    .on_press(Workspace::close_library),
            )
            .child(rule(WIDTH - 2.).absolute(1., h - 1.));
        if !s.input.text.is_empty() {
            head = head.child(
                control("library-clear", "Clear search")
                    .absolute(left + w - 29., h / 2. - 12.)
                    .size(26., 24.)
                    .child(icon(CLOSE, 15., rgb(MUTED)))
                    .on_press(Workspace::clear_library_search),
            );
        }
        head
    }

    fn heading(&self, s: &Workspace, h: f32) -> El {
        let name = self
            .filter
            .category
            .as_deref()
            .unwrap_or_else(|| match self.filter.section {
                Some(section) => section.label(),
                None if s.input.text.is_empty() => "All",
                None => "Results",
            });
        let mut title = row()
            .absolute(12., 0.)
            .h(h)
            .w(222.)
            .items_center()
            .gap(7.)
            .child(label(name).shrink_by(1.).help(name))
            .child(small(self.results.len().to_string()).shrink_by(0.));
        if let (Some(section), Some(category)) = (self.filter.section, &self.filter.category) {
            title = title.child(
                pin_button(
                    s,
                    "pin-category".into(),
                    name,
                    Pin::Category(section, category.clone()),
                    24.,
                )
                .shrink_by(0.),
            );
        }
        let mut head = el().size(MAIN, h).child(title);
        let mut x = MAIN - 181.;
        for (sort, id, label, width) in [
            (Sort::Default, "default", "Default", 60.),
            (Sort::Name, "name", "A–Z", 44.),
            (Sort::Recent, "recent", "Recent", 60.),
        ] {
            let selected = self.filter.sort == sort;
            let mut item = control(format!("sort-{id}"), format!("Sort by {label}"))
                .checked(selected)
                .absolute(x, h / 2. - 11.)
                .size(width, 22.)
                .child(small(label).color(rgb(if selected { TEXT } else { MUTED })))
                .on_press(move |s: &mut Workspace, tx: &mut Tx| s.sort_library(sort, tx));
            if selected {
                item = item.fill(rgb(RAISED));
            }
            head = head.child(item);
            x += width + 2.;
        }
        head
    }

    fn filters(&self, section: Section, categories: &[String], tight: bool) -> (El, f32) {
        let columns = if categories.iter().any(|c| c.chars().count() > 10) {
            4
        } else {
            5
        };
        let stride = if tight { 22. } else { 28. };
        let lines = (categories.len() + 1).div_ceil(columns);
        let height = stride * lines.min(2) as f32;
        let gutter = if lines > 2 { 26. } else { 0. };
        let width = ((MAIN - 22. - gutter) / columns as f32).floor();
        let filter_key = format!("library-filters-{section:?}");
        let mut chips = col()
            .key(&filter_key)
            .size(MAIN - 2. - gutter, height)
            .scroll(SCROLL);
        let mut line = row();
        for (i, category) in std::iter::once(None)
            .chain(categories.iter().cloned().map(Some))
            .enumerate()
        {
            if i % columns == 0 {
                line = row().w_full().h(stride).shrink_by(0.).px(10.).gap(4.);
            }
            let active = self.filter.category == category;
            let name = category.as_deref().unwrap_or("All");
            let id = if category.is_some() {
                format!("sounds-{name}")
            } else {
                "library-all-categories".into()
            };
            let mut chip = control(id, format!("Show {name}"))
                .checked(active)
                .size(width - 4., stride - 4.)
                .help(name)
                .child(
                    small(name)
                        .w(width - 12.)
                        .align(rune::Align::Center)
                        .color(rgb(if active { ACCENT } else { NEUTRAL })),
                )
                .on_press(move |s: &mut Workspace, tx: &mut Tx| {
                    s.browse(Some(section), category.clone(), tx)
                });
            if active {
                chip = chip.fill(rgb(ACTIVE)).border(1., rgb(ACCENT));
            } else {
                chip = chip.fill(rgb(SUB)).border(1., rgb(LINE));
            }
            line = line.child(chip);
            if i % columns == columns - 1 || i == categories.len() {
                chips = chips.child(std::mem::replace(&mut line, row()));
            }
        }
        if lines <= 2 {
            return (chips, height + 3.);
        }
        let mut filters = el().size(MAIN - 2., height).child(chips);
        for (page, id, label, glyph, y) in [
            (
                -1,
                "previous-categories",
                "Previous categories",
                "M6 15l6-6 6 6",
                0.,
            ),
            (1, "next-categories", "More categories", DOWN, stride),
        ] {
            let key = filter_key.clone();
            filters = filters.child(
                control(id, label)
                    .absolute(MAIN - 35., y)
                    .size(25., stride - 4.)
                    .child(icon(glyph, 16., rgb(MUTED)))
                    .on_press(move |_: &mut Workspace, tx: &mut Tx| {
                        tx.scroll_page(&key, page);
                        tx.focus(INPUT, false);
                    }),
            );
        }
        (filters, height + 3.)
    }

    fn list(&self, s: &Workspace, h: f32, row_h: f32) -> El {
        let mut list = col()
            .key(RESULTS)
            .role("listbox")
            .label("Library results")
            .size(MAIN - 2., h)
            .scroll(SCROLL);
        if self.results.is_empty() {
            let mut empty = row()
                .size(MAIN - 2., h)
                .center()
                .gap(10.)
                .child(small("No matches"));
            if self.can_expand {
                let title = if self.filter.scope == Scope::Sounds {
                    "Search all instruments"
                } else {
                    "Search all sections"
                };
                empty = empty.child(
                    control("library-expand", title)
                        .size(158., 24.)
                        .child(label(title).color(rgb(ACCENT)))
                        .on_press(|s: &mut Workspace, tx: &mut Tx| s.browse(None, None, tx)),
                );
            } else if !s.input.text.is_empty() {
                empty = empty.child(
                    control("library-reset", "Clear search")
                        .size(100., 24.)
                        .child(label("Clear search").color(rgb(ACCENT)))
                        .on_press(Workspace::clear_library_search),
                );
            }
            return list.child(empty);
        }
        let selected = self
            .active()
            .map(|i| format!("row-{}", s.files.registry.entries[i].key));
        list = list.child(
            col()
                .key("library-rows")
                .w_full()
                .growth(GrowthSpec::default())
                .virtual_rows(
                    self.results.len(),
                    row_h,
                    |s: &Workspace, i| format!("row-{}", s.library_row_key(i)).into(),
                    move |s: &Workspace, i| s.library_row(i, row_h),
                )
                .virtual_rows_version((&self.filter, &s.input.text))
                .reveal_selected(true)
                .virtual_selected_row(selected.as_deref()),
        );
        list
    }

    fn footer(&self, s: &Workspace, h: f32) -> El {
        let mut footer = el()
            .size(WIDTH - 2., h - 1.)
            .fill(rgb(SUB))
            .child(rule(WIDTH - 2.));
        if self.results.is_empty() {
            return footer;
        }
        if let Some(i) = self.hover.or_else(|| self.active()) {
            let item = &s.files.registry.entries[i];
            footer = footer
                .child(
                    small(&item.description)
                        .absolute(12., h / 2. - 8.)
                        .w(315.)
                        .help(&item.description),
                )
                .child(
                    small(item.detail())
                        .absolute(335., h / 2. - 8.)
                        .color(rgb(ACCENT)),
                );
        }
        let verb = match self.mode {
            Mode::Add(_) => "Add",
            Mode::Replace(_) => "Choose",
            Mode::Grooves { .. } | Mode::ReplaceVst(..) => "Preview",
        };
        footer.child(
            small(format!("↑ ↓  Select     ↵  {verb}"))
                .absolute(444., h / 2. - 8.)
                .w(WIDTH - 462.)
                .align(rune::Align::End),
        )
    }
}

impl Workspace {
    fn library_row_key(&self, i: usize) -> &str {
        let b = self.browser.as_ref().expect("mounted library");
        &self.files.registry.entries[b.results[i]].key
    }

    fn library_row(&self, i: usize, h: f32) -> El {
        let b = self.browser.as_ref().expect("mounted library");
        let index = b.results[i];
        let item = &self.files.registry.entries[index];
        let key = item.key.clone();
        let active = b.cursor == i;
        let current = b.current.as_ref() == Some(&key);
        let meta = item.category.as_deref().unwrap_or_else(|| item.detail());
        let mut choose = control(&key, &item.name)
            .role("option")
            .checked(current)
            .absolute(6., 0.)
            .size(MAIN - 47., h - 1.)
            .child(
                icon(
                    if current { CHECK } else { item.glyph },
                    16.,
                    rgb(if active || current { ACCENT } else { MUTED }),
                )
                .absolute(9., (h - 17.) / 2.),
            )
            .child(label(&item.name).absolute(34., (h - 17.) / 2.).w(220.))
            .child(
                small(meta)
                    .absolute(MAIN - 180., (h - 16.) / 2.)
                    .w(124.)
                    .align(rune::Align::End),
            )
            .on_hover_change(move |s: &mut Workspace, inside, tx| {
                if let Some(b) = &mut s.browser {
                    if inside {
                        b.hover = Some(index);
                    } else if b.hover == Some(index) {
                        b.hover = None;
                    }
                    tx.instant();
                }
            })
            .on_press(move |s: &mut Workspace, tx: &mut Tx| s.choose_entry(&key, tx));
        if active {
            choose = choose.fill(rgb(ACTIVE)).child(
                el().absolute(0., 2.)
                    .size(2., h - 5.)
                    .radius(1.)
                    .fill(rgb(ACCENT)),
            );
        }
        el().w_full()
            .h(h)
            .shrink_by(0.)
            .focus_selected(active)
            .child(choose)
            .child(
                pin_button(
                    self,
                    format!("pin-{}", item.key),
                    &item.name,
                    Pin::Entry(item.key.clone()),
                    h - 1.,
                )
                .absolute(MAIN - 39., 0.),
            )
    }
}
