//! Coordinate transforms and camera gestures shared by nodes, groups and connections.

mod alignment;
mod geometry;
mod graph;
mod groups;
mod insert;
mod nodes;
mod palette;
mod routing;
use crate::Workspace;
use crate::layout::{Dock, Layout};
use crate::ui::*;
use geometry::{Geometry, Rect};
pub(crate) use geometry::{MIDI_FIRST, MIDI_STEP, align_positions, vst_row};
pub(crate) use insert::Insertion;
pub use routing::source_title;
use rune::{Cursor, El, Key, Phase, Shape, Tx, canvas};
use std::cell::Cell;

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Camera {
    pub x: f32,
    pub y: f32,
    pub zoom: f32,
}

impl Camera {
    pub fn screen(self, [x, y]: [f32; 2]) -> [f32; 2] {
        [self.x + x * self.zoom, self.y + y * self.zoom]
    }

    pub fn world(self, [x, y]: [f32; 2]) -> [f32; 2] {
        [(x - self.x) / self.zoom, (y - self.y) / self.zoom]
    }

    fn translated(self, dx: f32, dy: f32) -> Self {
        Self {
            x: self.x + dx,
            y: self.y + dy,
            ..self
        }
    }

    fn zoomed(self, anchor: [f32; 2], ratio: f32) -> Self {
        let zoom = (self.zoom * ratio).clamp(f32::EPSILON, 12.);
        let camera = Self { zoom, ..self };
        let [x, y] = camera.screen(self.world(anchor));
        camera.translated(anchor[0] - x, anchor[1] - y)
    }
}

impl Default for Camera {
    fn default() -> Self {
        Self {
            x: 0.,
            y: 0.,
            zoom: 1.,
        }
    }
}

#[derive(Default)]
pub struct Canvas {
    size: Cell<[f32; 2]>,
    window_height: Cell<f32>,
    // Only explicit Sampler Fit can temporarily use the timeline space.
    // The user's actual dock size and fold preference remain untouched.
    sampler_fit: Option<diva_domain::Id>,
    fitted: Cell<Camera>,
    focused: bool,
    pub pan_tool: bool,
    pub meter_open: bool,
    pub(crate) limiter_open: bool,
    pub manual: Option<Camera>,
    previous: Option<Camera>,
    pan_start: Option<Camera>,
    pointer: Option<[f32; 2]>,
    members: Vec<diva_domain::Id>,
    modified_click: bool,
    movement: Option<alignment::Movement>,
    palette: Option<palette::Palette>,
    routing: routing::Routing,
}

impl Workspace {
    pub(crate) fn visible_dock(&self) -> Dock {
        let mut dock = self.dock;
        dock.folded |= self.canvas.sampler_fit.is_some();
        dock
    }
}

impl Canvas {
    pub(crate) fn leave_sampler_fit(&mut self) {
        if self.sampler_fit.is_some() {
            self.back();
        }
    }

    pub(crate) fn shows_master(&self, layout: Layout) -> bool {
        self.meter_open
            && !self.routing.connecting()
            && (!self.routing.inspecting() || layout.canvas_height() >= 350.)
    }

    pub fn camera(&self) -> Camera {
        self.manual.unwrap_or_else(|| self.fitted.get())
    }

    fn zoom(&mut self, anchor: [f32; 2], factor: f32) {
        let current = self.camera();
        let next = current.zoomed(anchor, factor);
        if next.zoom > current.zoom {
            self.previous.get_or_insert(current);
        }
        if self.previous.is_some_and(|p| p.zoom >= next.zoom) {
            self.previous = None;
            self.sampler_fit = None;
        }
        self.manual = Some(next);
        self.focused = false;
    }

    fn back(&mut self) -> bool {
        self.sampler_fit = None;
        if let Some(camera) = self.previous.take() {
            self.manual = (self.fitted.get() != camera).then_some(camera);
            self.focused = false;
            return true;
        }
        false
    }

    fn fit(&mut self) {
        self.sampler_fit = None;
        self.manual = None;
        self.focused = false;
        self.previous = None;
    }

    pub fn shortcut(&mut self, key: &Key) -> bool {
        match key {
            Key::Text(s) if s.eq_ignore_ascii_case("v") => self.pan_tool = false,
            Key::Text(s) if s.eq_ignore_ascii_case("h") => self.pan_tool = true,
            Key::Text(s) if s.eq_ignore_ascii_case("f") => self.fit(),
            Key::Escape => return self.back(),
            _ => return false,
        }
        true
    }

    pub fn toolbar(&self, layout: Layout) -> El {
        let x = layout.width - 156.;
        let center = [layout.width / 2., layout.canvas_height() / 2.];
        let mut bar = layout
            .toolbar()
            .child(
                tool("select-tool", "Select (V)", POINTER, !self.pan_tool)
                    .absolute(156., 6.)
                    .on_press(|s: &mut Workspace| s.canvas.pan_tool = false),
            )
            .child(
                tool("pan-tool", "Pan (H)", HAND, self.pan_tool)
                    .absolute(188., 6.)
                    .on_press(|s: &mut Workspace| s.canvas.pan_tool = true),
            )
            .child(
                tool("zoom-out", "Zoom out", MINUS, false)
                    .absolute(x, 6.)
                    .on_press(move |s: &mut Workspace, tx: &mut Tx| {
                        tx.instant();
                        s.canvas.zoom(center, 1. / 1.2);
                    }),
            )
            .child(
                button("zoom-percent", "Reset zoom to 100%")
                    .size(48., 28.)
                    .absolute(x + 32., 6.)
                    .child(mono(if self.camera().zoom < 0.01 {
                        "<1%".into()
                    } else {
                        format!("{:.0}%", self.camera().zoom * 100.)
                    }))
                    .on_press(move |s: &mut Workspace, tx: &mut Tx| {
                        tx.instant();
                        s.canvas.zoom(center, 1. / s.canvas.camera().zoom);
                    }),
            )
            .child(
                tool("zoom-in", "Zoom in", PLUS, false)
                    .absolute(x + 80., 6.)
                    .on_press(move |s: &mut Workspace, tx: &mut Tx| {
                        tx.instant();
                        s.canvas.zoom(center, 1.2);
                    }),
            )
            .child(
                tool("fit-canvas", "Fit graph (F)", FIT, false)
                    .absolute(x + 116., 6.)
                    .on_press(|s: &mut Workspace, tx: &mut Tx| {
                        tx.instant();
                        s.canvas.fit();
                    }),
            );
        bar = bar.child(
            tool("search", "Find a node (⌘F)", SEARCH, false)
                .absolute(226., 6.)
                .on_press(Workspace::search),
        );
        if self.previous.is_some() && self.members.len() < 2 {
            bar = bar.child(
                button("back-to-graph", "Back to graph (Esc)")
                    .size(132., 28.)
                    .absolute(266., 6.)
                    .child(label("Back to graph   Esc"))
                    .on_press(|s: &mut Workspace, tx: &mut Tx| {
                        tx.instant();
                        s.canvas.back();
                    }),
            );
        }
        bar
    }

    pub fn view(&self, ws: &Workspace, layout: Layout) -> El {
        let geometry = Geometry::new(ws.project());
        let size = [layout.width, layout.canvas_height()];
        self.size.set(size);
        self.window_height.set(layout.height);
        if ws.preview.is_none() && self.sampler_fit.is_none() {
            self.fitted.set(geometry.overview(size));
        }
        let pointer = if self.pan_tool {
            Cursor::Grab
        } else {
            Cursor::Default
        };
        let stage = layout
            .canvas()
            .cursor(pointer)
            .child(grid(layout, self.camera()))
            .child(insert::background(size))
            .on_wheel(|s: &mut Workspace, e, tx| {
                tx.instant();
                if e.mods.cmd {
                    s.canvas.zoom([e.x, e.y], (e.dy / 250.).exp());
                } else {
                    s.canvas.manual = Some(s.canvas.camera().translated(e.dx, e.dy));
                }
                true
            })
            .on_magnify(|s: &mut Workspace, e, tx| {
                tx.instant();
                s.canvas.zoom([e.x, e.y], 1. + e.delta);
                true
            })
            .on_drag(|s: &mut Workspace, d, tx| {
                if !s.canvas.pan_tool {
                    if d.phase == Phase::Up && !d.cancelled() && d.dx.hypot(d.dy) < 3. {
                        tx.instant();
                        s.select_route([d.x, d.y]);
                    }
                    return;
                }
                tx.instant();
                if d.phase == Phase::Down {
                    s.canvas.pan_start = Some(s.canvas.camera());
                }
                if let Some(start) = s.canvas.pan_start {
                    s.canvas.manual = Some(if d.cancelled() {
                        start
                    } else {
                        start.translated(d.dx, d.dy)
                    });
                }
                if d.phase == Phase::Up {
                    s.canvas.pan_start = None;
                }
            });
        let stage = graph::render(stage, ws, &geometry, self.camera());
        let stage = match &self.movement {
            Some(movement) if ws.preview.is_some() => movement.overlay(stage, self.camera(), size),
            _ => stage,
        };
        let stage = ws.blank_hint(stage, layout);
        if self.shows_master(layout) {
            ws.master_monitor(stage, layout.width)
        } else {
            stage
        }
    }
}

fn dot_spacing(zoom: f32) -> f32 {
    let mut step = geometry::CELL * zoom;
    while step < 15. {
        step *= 2.;
    }
    step
}

fn grid(layout: Layout, camera: Camera) -> El {
    let w = layout.width;
    let h = layout.canvas_height();
    let step = dot_spacing(camera.zoom);
    // The dot field survives scrolling. One extra row and column cover a whole interval.
    let x = camera.x.rem_euclid(step) - step;
    let y = camera.y.rem_euclid(step) - step;
    rune::el()
        .absolute(x, y)
        .size(w + step, h + step)
        .inert()
        .child(rune::memo(
            "canvas-dots",
            (w.to_bits(), h.to_bits(), step.to_bits()),
            || {
                #[cfg(test)]
                crate::tests::retained::GRID.set(crate::tests::retained::GRID.get() + 1);
                let mut shape = Shape::new();
                let dot = rgb(0x303238);
                let mut x = 0.;
                while x < w + step {
                    let mut y = 0.;
                    while y < h + step {
                        shape = shape.rounded_rect([x - 0.9, y - 0.9, 1.8, 1.8], 0.9, dot);
                        y += step;
                    }
                    x += step;
                }
                canvas(shape).size(w + step, h + step)
            },
        ))
}
