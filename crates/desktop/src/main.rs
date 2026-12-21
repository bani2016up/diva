#![forbid(unsafe_code)]

mod canvas;
mod controls;
mod editor;
mod layout;
mod menu;
mod piano;
mod processors;
mod prompt;
#[cfg(test)]
mod tests;
mod timeline;
mod transport;
mod ui;

use diva_domain::{Id, Project, Session};
use layout::{Dock, Layout};
use rune::{App, AppSpec, Color, Cx, El, KeyEvent, Tx, el};

struct Workspace {
    session: Session,
    preview: Option<diva_domain::Prepared>,
    prompt: Option<prompt::Prompt>,
    piano: piano::Piano,
    scheduled: std::collections::BTreeMap<Id, Vec<diva_engine::MidiGate>>,
    selected: Vec<Id>,
    notice: Option<String>,
    transport: transport::Transport,
    menu: Option<menu::Menu>,
    input: rune::TextEdit,
    dock: Dock,
    timeline: timeline::Timeline,
    canvas: canvas::Canvas,
}

impl Default for Workspace {
    fn default() -> Self {
        Self::for_project(Project::new("Untitled"))
    }
}

impl Workspace {
    fn replace_project(&mut self, project: Project, position: diva_domain::Time) {
        *self = Self::for_project(project);
        self.seek(position);
    }

    fn for_project(project: Project) -> Self {
        let piano = piano::Piano::new(&project);
        Self {
            scheduled: diva_engine::midi_preview(&project).unwrap_or_default(),
            session: Session::new(project).expect("new or validated project"),
            preview: None,
            prompt: None,
            piano,
            selected: vec![],
            notice: None,
            transport: transport::Transport::default(),
            menu: None,
            input: ui::field(""),
            dock: Dock::default(),
            timeline: timeline::Timeline::default(),
            canvas: canvas::Canvas::default(),
        }
    }
}

fn view(s: &Workspace, cx: &mut Cx<Workspace>) -> El {
    let layout = Layout::new(cx.window_size(), s.dock);
    let mut surface = el()
        .w_full()
        .h_full()
        .fill(Color::BLACK)
        .child(s.canvas.view(s, layout))
        .child(s.node_controls(s.history_controls(s.canvas.toolbar(layout))))
        .child(s.transport_bar(layout))
        .child(s.timeline_view(layout))
        .child(layout.resize_handle());
    if let Some(message) = &s.notice {
        let width = (layout.width - 32.).min(700.);
        surface = surface.child(
            el().key("notice")
                .role("alert")
                .absolute((layout.width - width) / 2., layout.transport_y - 56.)
                .size(width, 38.)
                .fill(ui::rgb(ui::BAR))
                .border(1., ui::rgb(ui::ACCENT))
                .radius(4.)
                .child(
                    ui::label(message)
                        .absolute(12., 11.)
                        .w(width - 58.)
                        .help(message),
                )
                .child(
                    ui::tool("dismiss-notice", "Dismiss", ui::CLOSE, false)
                        .absolute(width - 38., 4.)
                        .on_press(|s: &mut Workspace| s.notice = None),
                ),
        );
    }
    if let Some(palette) = s.palette_view(layout) {
        surface = surface.child(palette);
    }
    if let Some(prompt) = s.prompt_view(layout) {
        surface = surface.child(prompt);
    }
    if let Some(menu) = &s.menu {
        surface = surface.child(menu.view(s, layout));
    }
    surface
}

fn shortcut(s: &mut Workspace, event: &KeyEvent, tx: &mut Tx) -> bool {
    if s.prompt.is_some() {
        if event.key == rune::Key::Escape {
            s.cancel_prompt(tx);
            return true;
        }
        return false;
    }
    if s.menu.is_some() {
        return s.menu_key(event, tx);
    }
    if s.palette_view_active() {
        return s.palette_key(event, tx);
    }
    if s.transport_key(event, tx) {
        return true;
    }
    if tx.text_focused() {
        return false;
    }
    tx.instant();
    if s.close_route(&event.key) || s.group_key(event, tx) {
        return true;
    }
    if s.placement_key(event) {
        return true;
    }
    if event.is_command('z') {
        s.history(event.mods.shift);
        return true;
    }
    if event.is_command('f') {
        s.search(tx);
        return true;
    }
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
    let mut state = Workspace::default();
    let mut scratch = diva_storage::ProjectFiles::scratch();
    match diva_library::Library::bundled().and_then(|lib| lib.night_drive(&mut scratch)) {
        Ok(project) => state.replace_project(project, diva_domain::Time::new(17, 2)),
        Err(error) => state.notice = Some(error.to_string()),
    }
    application().with_state(state).run();
}
