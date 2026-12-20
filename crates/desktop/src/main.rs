#![forbid(unsafe_code)]

mod layout;
#[cfg(test)]
mod tests;

use layout::{Dock, Layout};
use rune::{AppSpec, Color, Cx, El, el};

#[derive(Default)]
struct Workspace {
    dock: Dock,
}

fn view(s: &Workspace, cx: &mut Cx<Workspace>) -> El {
    let layout = Layout::new(cx.window_size(), s.dock);
    el().w_full()
        .h_full()
        .fill(Color::BLACK)
        .child(layout.canvas())
        .child(layout.toolbar())
        .child(layout.transport())
        .child(layout.timeline(s.dock))
        .child(layout.resize_handle())
}

fn main() {
    rune::run(AppSpec {
        min_size: Some((960., 520.)),
        ..AppSpec::new("Diva", (1512., 982.), Workspace::default, view)
    });
}
