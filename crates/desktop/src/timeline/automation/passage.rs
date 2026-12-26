//! A range and clipboard belong to a song-time lane, independent of MIDI placements.
//! Paste previews keep the prepared revision private until explicit confirmation.
use super::*;
use diva_domain::{Error, Passage, Prepared};
use rune::{Key, KeyEvent, Mods};

#[derive(Clone, Copy)]
struct Range {
    curve: Id,
    target: Target,
    start: Time,
    end: Time,
}

impl Range {
    fn to(self, at: Time, duration: Time) -> Result<Self, Error> {
        Ok(Self {
            start: at,
            end: at.checked_add(duration)?,
            ..self
        })
    }
}

struct Pending {
    range: Range,
    prepared: Prepared,
    paste: bool,
}

#[derive(Default)]
pub(in crate::timeline) struct Passages {
    selected: Option<Range>,
    clipboard: Option<Passage>,
    pending: Option<Pending>,
}

impl Workspace {
    pub(crate) fn clear_passage(&mut self) {
        self.timeline.passages.selected = None;
        self.timeline.passages.pending = None;
    }

    pub(super) fn leave_passage(&mut self, id: Id) {
        if self
            .timeline
            .passages
            .selected
            .is_some_and(|s| s.curve == id)
        {
            self.clear_passage();
        }
    }

    pub(super) fn previewing_passage(&self, id: Id) -> bool {
        self.timeline
            .passages
            .pending
            .as_ref()
            .is_some_and(|p| p.range.curve == id)
    }

    pub(super) fn passage_plot(&self, axis: Axis, curve: &Curve) -> El {
        let state = &self.timeline.passages;
        let mut shape = self.curve_shape(axis, curve, PLOT);
        let Some(range) = state.selected.filter(|s| s.curve == curve.id) else {
            return shape;
        };
        let mut layer = el().absolute(0., 0.).size(axis.width, PLOT).inert();
        let range = if let Some(p) = &state.pending {
            let Some(replacement) = p.prepared.project().curve(curve.target) else {
                return shape;
            };
            layer = layer.child(shape.opacity(0.26));
            shape = self.curve_shape(axis, replacement, PLOT);
            if p.paste {
                let x = if axis.x(p.range.start) > axis.width / 2. {
                    6.
                } else {
                    axis.width - 206.
                };
                layer = layer.child(
                    el().key("passage-preview")
                        .absolute(x, 2.)
                        .size(200., 20.)
                        .fill(rgb(BAR))
                        .radius(3.)
                        .center()
                        .child(
                            label("Return to paste   ·   Esc to cancel")
                                .color(rgb(ACCENT))
                                .font(TextStyle::new(11., 500.)),
                        ),
                );
            }
            p.range
        } else {
            range
        };
        let left = axis.x(range.start);
        let right = axis.x(range.end);
        let tint = self.target_tint(curve.target);
        layer
            .child(
                el().key("passage-range")
                    .absolute(left.min(axis.width - 1.), 0.)
                    .size((right - left).max(1.), PLOT)
                    .fill(tint.alpha(0.15)),
            )
            .child(shape)
            .child(
                el().absolute(left.min(axis.width - 1.), 0.)
                    .size(1., PLOT)
                    .fill(tint),
            )
            .child(
                el().absolute(right.min(axis.width - 1.), 0.)
                    .size(1., PLOT)
                    .fill(tint),
            )
    }

    fn preview_range(
        &mut self,
        source: Range,
        at: Time,
        span: Option<Passage>,
    ) -> Result<(), Error> {
        let paste = span.is_some();
        let (command, duration) = if let Some(clip) = span {
            let duration = clip.duration();
            (Command::PastePassage(source.target, at, clip), duration)
        } else {
            (
                Command::MovePassage(source.target, source.start, source.end, at),
                source.end.checked_sub(source.start)?,
            )
        };
        let prepared = self.session.prepare(command)?;
        self.timeline.passages.pending = Some(Pending {
            prepared,
            range: source.to(at, duration)?,
            paste,
        });
        Ok(())
    }

    fn finish_range(&mut self) {
        if let Some(p) = self.timeline.passages.pending.take()
            && self.commit(p.prepared)
        {
            self.timeline.passages.selected = Some(p.range);
        }
    }

    pub(super) fn passage_drag(
        &mut self,
        axis: Axis,
        target: Target,
        point: Option<Id>,
        d: &mut Drag,
        tx: &mut Tx,
    ) -> bool {
        let Some(curve) = self.session.project().curve(target) else {
            return false;
        };
        let id = curve.id;
        let mods = d.press_mods();
        if d.phase == Phase::Down {
            self.timeline.passages.pending = None;
        }
        if mods.shift && !mods.ctrl && !mods.alt {
            if d.phase == Phase::Down {
                tx.focus(format!("curve-{id}"), false);
            }
            let start = point
                .and_then(|pid| curve.points.iter().find(|p| p.id == pid))
                .map_or(
                    axis.snapped(d.start_x).clamp(Time::ZERO, axis.length),
                    |p| p.time,
                );
            let end = if d.dx.abs() < 1. {
                start
            } else {
                let x = if point.is_some() {
                    axis.x(start) + d.dx
                } else {
                    d.x
                };
                axis.snapped(x).clamp(Time::ZERO, axis.length)
            };
            self.timeline.passages.selected = (!d.cancelled()).then_some(Range {
                curve: id,
                target,
                start: start.min(end),
                end: start.max(end),
            });
            return true;
        }
        if let Some(sel) = self.timeline.passages.selected.filter(|sel| {
            sel.curve == id
                && point.is_none()
                && mods == Mods::NONE
                && (axis.x(sel.start)..axis.x(sel.end)).contains(&d.start_x)
        }) {
            self.timeline.passages.pending = None;
            if d.cancelled() || d.phase == Phase::Down {
                return true;
            }
            let delta = axis.snapped(d.dx);
            if delta == Time::ZERO {
                return true;
            }
            let result = sel
                .start
                .checked_add(delta)
                .map_err(Error::from)
                .and_then(|at| self.preview_range(sel, at, None));
            if d.phase == Phase::Up {
                if let Err(e) = result {
                    self.notice = Some(e.to_string());
                } else {
                    self.finish_range();
                }
            }
            return true;
        }
        self.clear_passage();
        false
    }

    pub(crate) fn passage_shortcut(&mut self, e: &KeyEvent, tx: &mut Tx) -> bool {
        let Some(sel) = self.timeline.passages.selected else {
            return false;
        };
        let Some(curve) = self.session.project().curve(sel.target).filter(|c| {
            c.id == sel.curve && c.visible && tx.focused() == Some(&format!("curve-{}", c.id))
        }) else {
            self.clear_passage();
            return false;
        };
        let pending = self.timeline.passages.pending.as_ref();
        if e.key == Key::Escape {
            if pending.is_none() {
                self.clear_passage();
            } else {
                self.timeline.passages.pending = None;
            }
            return true;
        }
        if let Some(p) = pending {
            if e.key == Key::Enter && p.paste {
                self.finish_range();
                return true;
            }
            return e.is_command('v')
                || e.is_command('d')
                || matches!(e.key, Key::Delete | Key::Backspace);
        }
        let nonempty = sel.end > sel.start;
        if e.is_command('c') && nonempty {
            match curve.copy_passage(sel.start, sel.end) {
                Ok(clip) => self.timeline.passages.clipboard = Some(clip),
                Err(err) => self.notice = Some(err.to_string()),
            }
        } else if e.is_command('v') {
            if let Some(clip) = self.timeline.passages.clipboard.clone()
                && let Err(err) = self.preview_range(sel, sel.start, Some(clip))
            {
                self.notice = Some(err.to_string());
            }
        } else if e.is_command('d') && nonempty {
            let result = curve
                .copy_passage(sel.start, sel.end)
                .and_then(|clip| self.preview_range(sel, sel.end, Some(clip)));
            match result {
                Ok(()) => self.finish_range(),
                Err(err) => self.notice = Some(err.to_string()),
            }
        } else if e.mods == Mods::NONE && nonempty && matches!(e.key, Key::Delete | Key::Backspace)
        {
            self.apply(Command::ClearPassage(sel.target, sel.start, sel.end));
        } else if e.mods == Mods::NONE && matches!(e.key, Key::Left | Key::Right) {
            let step = Time::new(
                if e.key == Key::Right { 1 } else { -1 },
                self.timeline.snap.into(),
            );
            let result = sel
                .start
                .checked_add(step)
                .map_err(Error::from)
                .and_then(|at| {
                    if nonempty {
                        self.preview_range(sel, at, None)?;
                        self.finish_range();
                        Ok(())
                    } else {
                        let pos = at.clamp(Time::ZERO, self.session.project().length);
                        self.timeline.passages.selected = Some(Range {
                            start: pos,
                            end: pos,
                            ..sel
                        });
                        Ok(())
                    }
                });
            if let Err(e) = result {
                self.notice = Some(e.to_string());
            }
        } else {
            return false;
        }
        true
    }
}
