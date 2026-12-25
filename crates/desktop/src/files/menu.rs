//! The native File menu and toolbar popover dispatch the same actions.
use super::{Change, Folder, Workspace};
use crate::{layout::Layout, menu::Menu, ui::*};
use diva_domain::Command;
use rune::{El, Key, KeyEvent, MenuItem, Shortcut, Tx};

#[derive(Clone, Copy)]
enum Action {
    New,
    Open,
    Save,
    SaveAs,
    Rename,
    Dependencies,
    Export,
    Demo(&'static str),
}

const ACTIONS: &[(&str, &str, Action, &str)] = &[
    ("project-new", "New Project…", Action::New, "mod+n"),
    ("project-open", "Open Project…", Action::Open, "mod+o"),
    ("project-save", "Save", Action::Save, "mod+s"),
    ("project-save-as", "Save As…", Action::SaveAs, "mod+shift+s"),
    ("project-rename", "Rename Project…", Action::Rename, ""),
    (
        "project-dependencies",
        "Dependencies…",
        Action::Dependencies,
        "",
    ),
    ("project-export", "Export WAV…", Action::Export, "mod+e"),
    (
        "project-night-drive",
        "Night Drive",
        Action::Demo("Night Drive"),
        "",
    ),
    (
        "project-first-light",
        "First Light",
        Action::Demo("First Light"),
        "",
    ),
    (
        "project-blank",
        "Blank canvas",
        Action::Demo("Blank canvas"),
        "",
    ),
];

pub(crate) fn file_items() -> impl Iterator<Item = MenuItem<Workspace>> {
    ACTIONS.iter().map(|&(id, label, action, shortcut)| {
        let mut item = MenuItem::with_action(label, move |s: &mut Workspace, tx: &mut Tx| {
            s.file_action(action, tx)
        })
        .id(id)
        .menu("File");
        if !shortcut.is_empty() {
            item = item.key_equivalent(shortcut.parse::<Shortcut>().expect("valid File shortcut"));
        }
        item
    })
}

impl Workspace {
    pub(crate) fn file_controls(&self, bar: El, _: Layout) -> El {
        let title = format!("Project · {}", self.session.project().name);
        bar.child(
            button("project", title)
                .absolute(7., 6.)
                .size(53., 28.)
                .child(label("Project"))
                .on_press(Self::project_menu),
        )
    }

    fn project_menu(&mut self, tx: &mut Tx) {
        let mut menu = Menu::new(&self.session.project().name);
        for &(id, label, action, _) in ACTIONS {
            menu = menu.item(id, label, false, move |s, tx| s.file_action(action, tx));
        }
        menu.show(self, tx);
    }

    pub(crate) fn file_key(&mut self, event: &KeyEvent, tx: &mut Tx) -> bool {
        if self.files.active_modal() {
            if event.key == Key::Escape {
                self.cancel_file(tx);
                return true;
            }
            return !tx.text_focused();
        }
        if tx.text_focused() || self.menu.is_some() || self.prompt.is_some() {
            return false;
        }
        let action = match &event.key {
            Key::Command('n') => Action::New,
            Key::Command('o') => Action::Open,
            Key::Command('e') => Action::Export,
            Key::Command('s') if event.mods.shift => Action::SaveAs,
            Key::Command('s') => Action::Save,
            Key::Text(letter) if event.mods.shift && letter.eq_ignore_ascii_case("b") => {
                Action::Demo(if self.session.project().name == "Night Drive" {
                    "Blank canvas"
                } else {
                    "Night Drive"
                })
            }
            _ => return false,
        };
        self.file_action(action, tx);
        true
    }

    fn file_action(&mut self, action: Action, tx: &mut Tx) {
        if self.files.active_modal()
            || self.browser.is_some()
            || self.note_preview_open()
            || self.output.active_modal()
            || self.prompt.is_some()
            || tx.text_focused()
        {
            return;
        }
        self.menu = None;
        self.notice = None;
        tx.instant();
        tx.blur();
        match action {
            Action::Export => self.open_export(),
            Action::New => self.choose_parent(Folder::New, tx),
            Action::Open => self.open_project(tx),
            Action::Save => self.save_project(None, tx),
            Action::SaveAs => self.choose_parent(Folder::Save(None), tx),
            Action::Rename => self.ask(
                "Rename project",
                self.session.project().name.clone(),
                tx,
                |s, name, _| {
                    s.apply(Command::RenameProject(name));
                },
            ),
            Action::Demo(name) => self.change(Change::Demo(name), tx),
            Action::Dependencies => self.files.dialog = Some(super::Dialog::Dependencies(None)),
        }
    }
}

#[test]
fn native_file_actions_cannot_stack_above_output_settings() {
    let mut rt = crate::tests::run_workspace();
    rt.update(|s, tx| {
        s.open_output(tx);
        assert!(s.output.active_modal());
        s.file_action(Action::Export, tx);
        assert!(s.files.dialog.is_none());
        s.file_action(Action::Open, tx);
    });
    rt.frame(0.);
    assert!(rt.file_dialog().is_none());
    assert!(rt.find("audio-settings").is_some());
}
