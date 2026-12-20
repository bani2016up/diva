#![forbid(unsafe_code)]

mod canvas;
mod layout;
#[cfg(test)]
mod tests;
mod ui;

use diva_domain::Project;
use layout::{Dock, Layout};
use rune::{App, AppSpec, Color, Cx, El, KeyEvent, Tx, el};

struct Workspace {
    project: Project,
    dock: Dock,
    canvas: canvas::Canvas,
}

impl Default for Workspace {
    fn default() -> Self {
        Self::for_project(Project::new("Untitled"))
    }
}

impl Workspace {
    fn for_project(project: Project) -> Self {
        Self {
            project,
            dock: Dock::default(),
            canvas: canvas::Canvas::default(),
        }
    }
    fn project(&self) -> &Project {
        &self.project
    }
}

fn view(s: &Workspace, cx: &mut Cx<Workspace>) -> El {
    let layout = Layout::new(cx.window_size(), s.dock);
    el().w_full()
        .h_full()
        .fill(Color::BLACK)
        .child(s.canvas.view(s, layout))
        .child(s.canvas.toolbar(layout))
        .child(layout.transport())
        .child(layout.timeline(s.dock))
        .child(layout.resize_handle())
}

fn shortcut(s: &mut Workspace, event: &KeyEvent, tx: &mut Tx) -> bool {
    if tx.text_focused() {
        return false;
    }
    tx.instant();
    s.canvas.shortcut(&event.key)
}

fn application() -> App<Workspace> {
    App::new(AppSpec {
        min_size: Some((960., 520.)),
        ..AppSpec::new("Diva", (1512., 982.), Workspace::default, view)
    })
    .on_key_capture(shortcut)
}

fn main() {
    application().run();
}
