//! All workspace dimensions are logical points. Only canvas content scales with the camera.

use crate::{Workspace, ui::*};
use rune::{Cursor, El, Key, KeyEvent, Phase, Tx, el, row};

pub const TOOLBAR: f32 = 40.;
const TRANSPORT: f32 = 44.;
// Keep the full audio inspector and its two 11-point margins visible.
const RESERVED: f32 = TOOLBAR + TRANSPORT + 156. + 22.;

#[derive(Default, Clone, Copy)]
pub struct Dock {
    pub folded: bool,
    height: Option<f32>,
    previous: Option<(bool, Option<f32>)>,
}

impl Dock {
    fn height(self, window_height: f32) -> f32 {
        if self.folded {
            return 37.;
        }
        let default = (0.26 * window_height).round().clamp(236., 312.);
        self.height.unwrap_or(default).min(window_height - RESERVED)
    }

    fn set(&mut self, height: f32, window_height: f32) {
        self.folded = height < 95.;
        if !self.folded {
            self.height = Some(height.clamp(120., (window_height - RESERVED).max(120.)));
        }
    }
}

#[derive(Clone, Copy)]
pub struct Layout {
    pub width: f32,
    pub height: f32,
    pub dock: f32,
    pub transport_y: f32,
}

impl Layout {
    pub fn new((width, height): (f32, f32), dock: Dock) -> Self {
        let dock = dock.height(height);
        Self {
            width,
            height,
            dock,
            transport_y: height - dock - TRANSPORT,
        }
    }

    pub fn canvas_height(self) -> f32 {
        self.transport_y - TOOLBAR
    }

    pub fn canvas(self) -> El {
        el().key("canvas")
            .absolute(0., TOOLBAR)
            .size(self.width, self.transport_y - TOOLBAR)
            .clip_soft(0.)
    }

    pub fn toolbar(self) -> El {
        el().key("toolbar")
            .absolute(0., 0.)
            .size(self.width, TOOLBAR)
            .fill(rgb(BAR))
    }

    pub fn transport(self) -> El {
        el().key("transport")
            .absolute(0., self.transport_y)
            .size(self.width, TRANSPORT)
            .fill(rgb(BAR))
    }

    pub fn timeline(self, dock: Dock) -> El {
        el().key("timeline")
            .absolute(0., self.height - self.dock)
            .size(self.width, self.dock)
            .fill(rgb(SURFACE))
            .child(
                button("toggle-timeline", "Toggle timeline")
                    .absolute(8., 4.)
                    .size(88., 28.)
                    .child(
                        row()
                            .items_center()
                            .gap(4.)
                            .child(icon(if dock.folded { NEXT } else { DOWN }, 16., rgb(MUTED)))
                            .child(label("Timeline")),
                    )
                    .on_press(move |s: &mut Workspace, tx: &mut Tx| {
                        tx.instant();
                        s.canvas.leave_sampler_fit();
                        s.dock.folded = !dock.folded;
                    }),
            )
    }

    pub fn resize_handle(self) -> El {
        el().key("resize-timeline")
            .role("separator")
            .label("Resize timeline")
            .absolute(0., self.transport_y - 5.)
            .size(self.width, 10.)
            .center()
            .focusable(true)
            .cursor(Cursor::ResizeNs)
            .child(el().size(44., 2.).radius(1.).fill(rgb(0x686970)))
            .on_drag(move |s: &mut Workspace, d, tx| {
                tx.instant();
                match d.phase {
                    Phase::Down => {
                        d.data = self.dock;
                        s.dock.previous = Some((s.dock.folded, s.dock.height));
                    }
                    Phase::Move | Phase::Up => {
                        let Some(original) = s.dock.previous else {
                            return;
                        };
                        if d.phase == Phase::Up {
                            s.dock.previous = None;
                        }
                        // A click must never persist the temporary height used by Sampler Fit.
                        if d.cancelled() || d.dy == 0. {
                            (s.dock.folded, s.dock.height) = original;
                        } else {
                            s.canvas.leave_sampler_fit();
                            s.dock.set(d.data - d.dy, self.height);
                        }
                    }
                }
            })
            .on_key(move |s: &mut Workspace, key: &KeyEvent, tx: &mut Tx| {
                let delta = match key.key {
                    Key::Up => 60.,
                    Key::Down => -60.,
                    _ => return false,
                };
                tx.instant();
                s.canvas.leave_sampler_fit();
                s.dock.set(self.dock + delta, self.height);
                true
            })
    }
}
