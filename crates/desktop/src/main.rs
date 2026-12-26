#![forbid(unsafe_code)]

mod audio;
mod canvas;
mod controls;
mod editor;
mod files;
mod layout;
mod library;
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
    snap_to_nodes: bool,
    menu_handle: Option<rune::AppHandle<Workspace>>,
    comparisons: processors::Comparisons,
    vst_editors: std::collections::BTreeMap<Id, processors::HostedEditor>,
    vst_controls: Option<Id>,
    vst_preview: bool,
    samplers: std::collections::BTreeMap<Id, processors::SamplerEditor>,
    effect_listen: Option<diva_engine::EffectListen>,
    eq: processors::eq::Editor,
    effect_pages: std::collections::BTreeMap<Id, diva_domain::Target>,
    status: diva_engine::AudioStatus,
    audio: Option<audio::Bridge>,
    preflight: audio::Preflight,
    output: audio::Output,
    scheduled: diva_engine::MidiPreview,
    selected: Vec<Id>,
    notice: Option<String>,
    transport: transport::Transport,
    menu: Option<menu::Menu>,
    browser: Option<library::Browser>,
    library_history: library::History,
    input: rune::TextEdit,
    dock: Dock,
    timeline: timeline::Timeline,
    writing: controls::AutomationWrite,
    canvas: canvas::Canvas,
    pointer_held: std::rc::Rc<std::cell::Cell<bool>>,
}

impl Default for Workspace {
    fn default() -> Self {
        Self::for_project(Project::new("Untitled"))
    }
}

impl Workspace {
    fn replace_project(&mut self, project: Project, position: diva_domain::Time) {
        let display = self.default_display;
        let reset_eq_analysis = self.eq_open();
        let snap_to_nodes = self.snap_to_nodes;
        let history = std::mem::take(&mut self.library_history);
        let menu_handle = self.menu_handle.take();
        let files = std::mem::take(&mut self.files);
        let audio = self.audio.take();
        let output = std::mem::take(&mut self.output);
        let pointer_held = self.pointer_held.clone();
        *self = Self::for_project(project);
        self.pointer_held = pointer_held;
        self.files = files;
        self.audio = audio;
        self.output = output;
        if self.output.suspended() {
            self.notice = Some(
                "Audio settings could not be loaded. Choose an output in Audio Settings.".into(),
            );
        }
        self.send_audio(audio::Request::Clear);
        if reset_eq_analysis {
            self.send_audio(audio::Request::Analysis(diva_engine::Analysis::All));
        }
        self.refresh_audio();
        self.default_display = display;
        self.snap_to_nodes = snap_to_nodes;
        self.library_history = history;
        self.menu_handle = menu_handle;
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

    fn for_project(mut project: Project) -> Self {
        canvas::align_positions(&mut project);
        let piano = piano::Piano::new(&project);
        Self {
            default_display: diva_domain::SignalDisplay::SpectrumPeak,
            snap_to_nodes: true,
            menu_handle: None,
            comparisons: Default::default(),
            vst_editors: Default::default(),
            vst_controls: None,
            vst_preview: false,
            samplers: Default::default(),
            effect_listen: None,
            eq: Default::default(),
            effect_pages: Default::default(),
            status: Default::default(),
            audio: None,
            preflight: Default::default(),
            output: Default::default(),
            scheduled: diva_engine::midi_preview_with_restarts(&project).unwrap_or_default(),
            files: Default::default(),
            session: Session::new(project).expect("new or validated project"),
            preview: None,
            prompt: None,
            piano,
            selected: vec![],
            notice: None,
            transport: transport::Transport::default(),
            menu: None,
            browser: None,
            library_history: Default::default(),
            input: ui::field(""),
            dock: Dock::default(),
            timeline: timeline::Timeline::default(),
            writing: Default::default(),
            canvas: canvas::Canvas::default(),
            pointer_held: Default::default(),
        }
    }
}

fn view(s: &Workspace, cx: &mut Cx<Workspace>) -> El {
    let layout = Layout::new(cx.window_size(), s.visible_dock());
    let mut surface = el()
        .w_full()
        .h_full()
        .fill(Color::BLACK)
        .child(s.canvas.view(s, layout))
        .child(s.toolbar(layout))
        .child(s.transport_bar(layout))
        .child(s.timeline_view(layout))
        .child(layout.resize_handle());
    if let Some(editor) = s.eq_editor(layout) {
        surface = surface.child(editor);
    }
    if let Some(message) = &s.notice {
        use signals::master::{HEIGHT, MARGIN, WIDTH};
        let beside =
            s.canvas.shows_master(layout) && layout.canvas_height() < HEIGHT + 2. * MARGIN + 56.;
        // Leave room for both the Master peak and the normalized WAV results.
        const NOTICE_WIDTH: f32 = 776.;
        let (x, width) = if beside {
            (
                MARGIN,
                (layout.width - WIDTH - 3. * MARGIN).min(NOTICE_WIDTH),
            )
        } else {
            let width = (layout.width - 32.).min(NOTICE_WIDTH);
            ((layout.width - width) / 2., width)
        };
        let rows = if width < NOTICE_WIDTH { 5 } else { 1 };
        let lines = || message.splitn(rows, " · ");
        let height = 38. + 19. * (lines().count() - 1) as f32;
        let mut notice = el()
            .key("notice")
            .role("alert")
            .absolute(x, layout.transport_y - height - 18.)
            .size(width, height)
            .fill(ui::rgb(ui::BAR))
            .border(1., ui::rgb(ui::ACCENT))
            .radius(4.)
            .child(
                ui::tool("dismiss-notice", "Dismiss", ui::CLOSE, false)
                    .absolute(width - 38., 4.)
                    .on_press(|s: &mut Workspace| s.notice = None),
            );
        for (i, line) in lines().enumerate() {
            notice = notice.child(
                ui::label(line)
                    .absolute(12., 11. + 19. * i as f32)
                    .w(width - 58.)
                    .help(message),
            );
        }
        surface = surface.child(notice);
    }
    if let Some(palette) = s.palette_view(layout) {
        surface = surface.child(palette);
    }
    if let Some(panel) = s.vst_parameter_panel(layout) {
        surface = surface.child(panel);
    }
    if let Some(preview) = s.note_preview_view(layout) {
        surface = surface.child(preview);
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
    if let Some(browser) = &s.browser {
        surface = surface.child(browser.view(s, layout));
    }
    if let Some(overlay) = s.file_overlay(layout) {
        surface = surface.child(overlay);
    }
    surface.on_hover_change(|s: &mut Workspace, inside, tx| {
        if !inside {
            s.pointer_held.set(false);
        }
        tx.live_only();
    })
}

fn shortcut(s: &mut Workspace, event: &KeyEvent, tx: &mut Tx) -> bool {
    let before = s.session.revision();
    let sweeping_eq = s
        .effect_listen
        .is_some_and(|target| target.effect == diva_domain::Effect::Eq && target.band.is_some());
    let handled = dispatch_shortcut(s, event, tx);
    if s.session.revision() != before
        || event.is_command('z')
        || (sweeping_eq && s.effect_listen.is_none())
    {
        // Release temporary pointer edits when a command changes their context.
        tx.cancel_pointer();
    }
    handled
}

fn dispatch_shortcut(s: &mut Workspace, event: &KeyEvent, tx: &mut Tx) -> bool {
    if s.note_preview_open() {
        return s.note_preview_key(event, tx);
    }
    if s.browser.is_some() {
        return s.library_key(event, tx);
    }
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
    if s.vst_controls.is_some() && event.key == rune::Key::Escape {
        s.vst_controls = None;
        return true;
    }
    if Workspace::expression_shortcut(event, tx) {
        return false;
    }
    if s.transport_key(event, tx) {
        return true;
    }
    if tx.text_focused() {
        return false;
    }
    tx.instant();
    if event.key == rune::Key::Escape && s.close_eq(tx) {
        return true;
    }
    if matches!(event.key, rune::Key::Delete | rune::Key::Backspace)
        && event.mods == rune::Mods::NONE
        && s.eq_open()
    {
        s.delete_eq_selection();
        return true;
    }
    if s.passage_shortcut(event, tx) {
        return true;
    }
    // Escape may close a route, clear a group, or leave a fitted view. None of
    // these paths may leave an invisible keyboard target behind.
    if event.key == rune::Key::Escape && s.focused_frame(tx).is_some() {
        tx.blur();
    }
    if s.note_shortcut(event, tx) {
        return true;
    }
    if s.close_route(&event.key) || s.group_key(event, tx) || s.add_node_key(event, tx) {
        return true;
    }
    if s.frame_key(event, tx) || s.placement_key(event) {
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

#[cfg(test)]
fn application() -> App<Workspace> {
    application_for(Workspace::default())
}

fn native_items(snap: bool) -> impl Iterator<Item = rune::MenuItem<Workspace>> {
    let audio = rune::MenuItem::new("Audio Settings…", Workspace::open_output)
        .id("audio-settings")
        .key_equivalent("mod+,".parse().expect("settings shortcut"));
    let align = rune::MenuItem::new("Snap to nodes", toggle_alignment)
        .id("snap-to-nodes")
        .menu("View")
        .checked(snap);
    [audio, align].into_iter().chain(files::file_items())
}

fn toggle_alignment(s: &mut Workspace, tx: &mut Tx) {
    let enabled = !s.snap_to_nodes;
    // Rune refreshes native checkmarks by replacing the custom menu snapshot.
    if let Some(handle) = &s.menu_handle
        && let Err(error) = handle.set_menu(native_items(enabled))
    {
        s.notice = Some(format!("Could not update the View menu. {error}"));
        return;
    }
    s.snap_to_nodes = enabled;
    s.persist_preferences();
    tx.instant();
}

fn application_for(mut workspace: Workspace) -> App<Workspace> {
    // Key handlers do not receive Rune's pointer state. Observe the window
    // without taking capture from any control. Losing hover also ends a cancel.
    let held = workspace.pointer_held.clone();
    let mut app = App::new(AppSpec {
        min_size: Some((960., 520.)),
        poll: Some(|s: &mut Workspace, _, tx| {
            s.poll_vst_editors(false) | s.poll_files(tx) | s.poll_audio(tx)
        }),
        ..AppSpec::new("Diva", (1512., 982.), Workspace::default, view)
    });
    for item in native_items(workspace.snap_to_nodes) {
        app = app.menu_item(item);
    }
    workspace.menu_handle = Some(app.handle());
    app.with_state(workspace)
        .on_window_pointer(move |e| match e.kind() {
            rune::WindowPointerKind::Down => held.set(true),
            rune::WindowPointerKind::Up => held.set(false),
            _ => {}
        })
        .chrome(rune::Chrome {
            full_size_content: false,
            ..Default::default()
        })
        .color_scheme(rune::ColorScheme::Dark)
        .on_key_capture(shortcut)
}

fn main() -> std::process::ExitCode {
    if let Some(status) = diva_vst3::command() {
        return status;
    }
    let mut workspace = Workspace::startup();
    if !rune::is_headless() {
        workspace.initialize_output();
    }
    files::file_app(application_for(workspace)).run();
    std::process::ExitCode::SUCCESS
}
