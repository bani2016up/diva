//! Transient, screen-sized popovers. Triggers capture IDs, never indices into mutable projects.

use crate::Workspace;
use crate::layout::{Layout, TOOLBAR};
use crate::ui::*;
use rune::{El, Key, KeyEvent, ScrollSpec, Tx, col, row, tok::type_};
use std::rc::Rc;

type Action = Rc<dyn Fn(&mut Workspace, &mut Tx)>;

struct Item {
    id: String,
    title: String,
    checked: bool,
    run: Action,
}

#[derive(Clone, Copy)]
enum Anchor {
    Window([f32; 2]),
    Canvas([f32; 2]),
}

pub struct Menu {
    heading: String,
    items: Vec<Item>,
    filter: bool,
    anchor: Option<Anchor>,
}

impl Menu {
    pub fn new(heading: impl Into<String>) -> Self {
        Self {
            heading: heading.into(),
            items: Vec::new(),
            filter: false,
            anchor: None,
        }
    }

    pub fn searchable(mut self) -> Self {
        self.filter = true;
        self
    }

    pub fn on_canvas(mut self, point: [f32; 2]) -> Self {
        self.anchor = Some(Anchor::Canvas(point));
        self
    }

    pub fn item(
        mut self,
        id: impl Into<String>,
        title: impl Into<String>,
        checked: bool,
        run: impl Fn(&mut Workspace, &mut Tx) + 'static,
    ) -> Self {
        self.items.push(Item {
            id: id.into(),
            title: title.into(),
            checked,
            run: Rc::new(run),
        });
        self
    }

    pub fn show(mut self, s: &mut Workspace, tx: &mut Tx) {
        if self.anchor.is_none() {
            self.anchor = tx
                .press_point()
                .map(|p| Anchor::Window([p.window().x, p.window().y + 14.]));
        }
        tx.instant();
        if self.filter {
            s.input = field("");
            tx.focus("menu-filter", false);
        }
        s.menu = Some(self);
    }

    fn filtered(&self, query: &str) -> impl Iterator<Item = &Item> {
        let term = if self.filter {
            query.trim().to_lowercase()
        } else {
            String::new()
        };
        self.items
            .iter()
            .filter(move |item| term.is_empty() || item.title.to_lowercase().contains(&term))
    }

    fn submit(s: &mut Workspace, tx: &mut Tx) {
        if let Some(menu) = s.menu.take() {
            let selected = menu.filtered(&s.input.text).next();
            if let Some(item) = selected {
                tx.instant();
                tx.blur();
                (item.run)(s, tx);
                return;
            }
            s.menu = Some(menu);
        }
    }

    pub fn view(&self, s: &Workspace, layout: Layout) -> El {
        let entries: Vec<_> = self.filtered(&s.input.text).collect();
        let width = if self.filter { 300. } else { 260. };
        let chrome = if self.filter { 78. } else { 38. };
        let ([x, y], top, bottom) = match self.anchor {
            Some(Anchor::Canvas([x, y])) => ([x, TOOLBAR + y], TOOLBAR, layout.transport_y),
            Some(Anchor::Window(point)) => (point, 0., layout.height),
            None => ([(layout.width - width) / 2., 64.], 0., layout.height),
        };
        let height = (chrome + entries.len().max(1) as f32 * 28.).min(bottom - top - 24.);
        let mut panel = col()
            .key("menu")
            .role("menu")
            .label(&self.heading)
            .absolute(
                x.clamp(8., layout.width - width - 8.),
                y.clamp(top + 8., bottom - height - 8.),
            )
            .size(width, height)
            .padding(5.)
            .radius(4.)
            .fill(rgb(BAR))
            .border(1., rgb(0x505158))
            .shadow(8., 22., rune::Color::BLACK.alpha(0.55))
            .modal_tx(true, Workspace::dismiss_menu)
            .on_escape(Workspace::dismiss_menu)
            .child(
                row()
                    .w_full()
                    .h(26.)
                    .items_center()
                    .px(7.)
                    .child(label(&self.heading).color(rgb(MUTED)).font(type_::LABEL)),
            );
        if self.filter {
            panel = panel.child(
                field_view(&s.input, type_::BODY)
                    .key("menu-filter")
                    .label("Filter")
                    .placeholder("Search by name", rgb(MUTED))
                    .w_full()
                    .h(32.)
                    .px(8.)
                    .radius(2.)
                    .autofocus()
                    .on_edit(|s: &mut Workspace| &mut s.input)
                    .on_submit(Self::submit),
            );
        }
        let mut list = col()
            .key("menu-items")
            .w_full()
            .h(height - chrome)
            .scroll(ScrollSpec {
                stick_bottom: false,
            })
            .focus_group();
        // Moving through the canvas chooser must never create a node.
        let on_canvas = matches!(self.anchor, Some(Anchor::Canvas(_)));
        if !on_canvas {
            list = list.focus_follows();
        }
        if entries.is_empty() {
            list = list.child(
                label("No matches")
                    .key("menu-empty")
                    .color(rgb(MUTED))
                    .absolute(8., 6.),
            );
        }
        for item in entries {
            let action = item.run.clone();
            let button = button(&item.id, &item.title)
                .role("menuitem")
                .w_full()
                .h(28.)
                .shrink_by(0.)
                .press_on_return()
                .child(label(&item.title).absolute(28., 6.).w(width - 50.))
                .on_press(move |s: &mut Workspace, tx: &mut Tx| {
                    s.dismiss_menu(tx);
                    action(s, tx);
                });
            let button = if on_canvas {
                button.focus_ring(2., -2., rgb(ACCENT))
            } else {
                button
            };
            list = list.child(if item.checked {
                button
                    .fill(rgb(RAISED))
                    .child(icon(CHECK, 15., rgb(ACCENT)).absolute(6., 6.))
            } else {
                button
            });
        }
        panel.child(list)
    }
}

impl Workspace {
    pub fn dismiss_menu(&mut self, tx: &mut Tx) {
        self.menu = None;
        tx.instant();
        tx.blur();
    }

    pub fn search(&mut self, tx: &mut Tx) {
        let mut menu = Menu::new("Find a node").searchable();
        for node in &self.project().nodes {
            let id = node.id;
            menu = menu.item(format!("find-{id}"), &node.name, false, move |s, _| {
                s.focus_node(id)
            });
        }
        menu.show(self, tx);
    }

    pub fn menu_key(&mut self, event: &KeyEvent, tx: &mut Tx) -> bool {
        if event.key == Key::Escape {
            self.dismiss_menu(tx);
            return true;
        }
        false
    }
}
