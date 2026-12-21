#![forbid(unsafe_code)]

mod audio;
mod canvas;
mod controls;
mod editor;
mod files;
mod layout;
mod menu;
mod piano;
mod processors;
mod prompt;
mod signals;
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
    files: files::Files,
    preview: Option<diva_domain::Prepared>,
    prompt: Option<prompt::Prompt>,
    piano: piano::Piano,
    default_display: diva_domain::SignalDisplay,
    comparisons: processors::Comparisons,
    status: diva_engine::AudioStatus,
    audio: Option<audio::Bridge>,
    preflight: audio::Preflight,
    output: audio::Output,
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
        let display = self.default_display;
        let files = std::mem::take(&mut self.files);
        let audio = self.audio.take();
        let output = std::mem::take(&mut self.output);
        *self = Self::for_project(project);
        self.files = files;
        self.audio = audio;
        self.output = output;
        if self.output.suspended() {
            self.notice = Some(
                "Audio settings could not be loaded. Choose an output in Audio Settings.".into(),
            );
        }
        self.send_audio(audio::Request::Clear);
        self.refresh_audio();
        self.default_display = display;
        self.seek(position);
    }

    fn toolbar(&self, layout: Layout) -> El {
        let bar = self
            .canvas
            .toolbar(layout)
            .child(self.output_status(layout));
        let bar = self.history_controls(bar);
        let bar = self.node_controls(bar);
        let bar = self.display_control(bar, layout.width);
        let bar = self.automation_button(bar, layout.width);
        self.file_controls(bar, layout)
    }

    fn for_project(project: Project) -> Self {
        let piano = piano::Piano::new(&project);
        Self {
            default_display: diva_domain::SignalDisplay::SpectrumPeak,
            comparisons: Default::default(),
            status: Default::default(),
            audio: None,
            preflight: Default::default(),
            output: Default::default(),
            scheduled: diva_engine::midi_preview(&project).unwrap_or_default(),
            files: Default::default(),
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
        .child(s.toolbar(layout))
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
    if let Some(output) = s.output_overlay(layout) {
        surface = surface.child(output);
    }
    if let Some(menu) = &s.menu {
        surface = surface.child(menu.view(s, layout));
    }
    if let Some(overlay) = s.file_overlay(layout) {
        surface = surface.child(overlay);
    }
    surface
}

fn shortcut(s: &mut Workspace, event: &KeyEvent, tx: &mut Tx) -> bool {
    let before = s.session.revision();
    let handled = dispatch_shortcut(s, event, tx);
    if s.session.revision() != before || event.is_command('z') {
        // A captured drag must never commit a delta against a different command revision.
        tx.cancel_pointer();
    }
    handled
}

fn dispatch_shortcut(s: &mut Workspace, event: &KeyEvent, tx: &mut Tx) -> bool {
    if s.output_key(event, tx) {
        return true;
    }
    if s.file_key(event, tx) {
        return true;
    }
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
        poll: Some(|s: &mut Workspace, _, tx| s.poll_files(tx) | s.poll_audio(tx)),
        ..AppSpec::new("Diva", (1512., 982.), Workspace::default, view)
    })
    .chrome(rune::Chrome {
        full_size_content: false,
        ..Default::default()
    })
    .color_scheme(rune::ColorScheme::Dark)
    .menu_item(
        rune::MenuItem::new("Audio Settings…", Workspace::open_output)
            .id("audio-settings")
            .key_equivalent("mod+,".parse().expect("settings shortcut")),
    )
    .on_key_capture(shortcut)
}

fn main() {
    let mut workspace = Workspace::startup();
    if !rune::is_headless() {
        workspace.initialize_output();
    }
    files::file_app(application().with_state(workspace)).run();
}
