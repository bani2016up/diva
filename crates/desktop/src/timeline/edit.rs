//! Row gestures read the committed revision for every delta. Only release can publish a candidate.

use super::Axis;
use crate::{Workspace, menu::Menu, ui::*};
use diva_domain::{Command, Id, Time};
use rune::{Drag, El, Key, KeyEvent, Phase, Tx, el};

pub(super) struct Range {
    pub oscillator: Id,
    pub start: Time,
    pub end: Time,
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Edit {
    Start,
    End,
    Copy,
    Move,
}

// Use the full gap when the pattern is longer. Otherwise try the requested
// interval before evaluating an unneeded, potentially unrepresentable bound.
fn fit_gap(
    origin: Time,
    length: Time,
    left: Time,
    right: Time,
) -> Result<(Time, Time), diva_domain::TimeError> {
    if right.checked_sub(left).is_ok_and(|space| space <= length) {
        return Ok((left, right));
    }
    let start = origin.max(left);
    if let Ok(end) = start.checked_add(length)
        && end <= right
    {
        return Ok((start, end));
    }
    let latest = right.checked_sub(length)?;
    if latest > start {
        return Err(diva_domain::TimeError::Overflow);
    }
    let start = latest.max(left);
    right.checked_sub(start)?;
    Ok((start, right))
}

fn fit_selection(
    start: Time,
    end: Time,
    step: Time,
    left: Time,
    right: Time,
) -> Result<(Time, Time), diva_domain::TimeError> {
    // At a fractional clip boundary one step may overflow even though
    // both selected edges and their full distance are representable.
    if end.checked_sub(start).is_ok_and(|width| width >= step) {
        return Ok((start, end));
    }
    let (start, min_end) = fit_gap(start, step, left, right)?;
    let end = end.max(min_end);
    end.checked_sub(start)?;
    Ok((start, end))
}

fn trim_edges(
    p: &diva_domain::Placement,
    edit: Edit,
    delta: Time,
    step: Time,
) -> Result<Command, diva_domain::TimeError> {
    // Compare the drag against the step before touching a fine-grained
    // duration. Even a very large overshoot must clamp to the final cell.
    let (start, end) = if edit == Edit::Start {
        let start = if delta < Time::ZERO {
            // Clamp the amount revealed, then subtract only that amount.
            // The unclipped source can reach far before the song origin.
            let reveal = Time::ZERO.checked_sub(delta)?.min(p.start);
            let amount = if reveal
                .checked_mul(p.rate)
                .is_ok_and(|source| source <= p.offset)
            {
                reveal
            } else {
                p.offset.checked_div(p.rate)?.min(p.start)
            };
            p.start.checked_sub(amount)?
        } else if step == p.duration || step.checked_add(delta)? >= p.duration {
            p.end().checked_sub(step)?
        } else {
            p.start.checked_add(delta)?
        };
        (start, p.end())
    } else {
        let end = if delta < Time::ZERO
            && (step == p.duration || step.checked_sub(delta)? >= p.duration)
        {
            p.start.checked_add(step)?
        } else {
            p.end().checked_add(delta)?
        };
        (p.start, end)
    };
    Ok(Command::Trim(p.id, start, end))
}

impl Workspace {
    pub fn placement_key(&mut self, event: &KeyEvent) -> bool {
        if self.selected.is_empty() {
            return false;
        }
        if event.is_command('d') {
            self.repeat();
            return true;
        }
        if matches!(event.key, Key::Delete | Key::Backspace) {
            self.remove_selected();
            return true;
        }
        false
    }

    fn remove_selected(&mut self) {
        self.apply(Command::DeletePlacements(self.selected.clone()));
    }

    fn repeat(&mut self) {
        let [id] = self.selected.as_slice() else {
            self.notice = Some("Choose one placement to repeat.".into());
            return;
        };
        if self.apply(Command::Repeat(*id))
            && let Some(p) = self.project().placements.last()
        {
            self.select_placement(p.id);
        }
    }

    pub(super) fn remove_control(&self, x: f32) -> El {
        tool("remove-clip", "Delete selected placements", TRASH, false)
            .absolute(x, 4.)
            .on_press(|s: &mut Workspace, tx: &mut Tx| {
                tx.instant();
                s.remove_selected();
            })
    }

    pub(super) fn edit_controls(&self, id: Id, rate: Time, x: f32, wide: bool) -> El {
        let w = if wide { 164. } else { 105. };
        let rate_name = |value: Time| format!("{}×", value.as_f64());
        el().key("placement-actions")
            .absolute(x, 0.)
            .size(w + 140., 36.)
            .child(label("Rate").absolute(0., 10.).color(rgb(MUTED)))
            .child(
                dropdown("rate", "Playback rate", rate_name(rate), 55.)
                    .absolute(32., 4.)
                    .on_press(move |s: &mut Workspace, tx: &mut Tx| {
                        let mut menu = Menu::new("Playback rate");
                        for (suffix, value) in [
                            ("half", Time::new(1, 2)),
                            ("normal", Time::ONE),
                            ("double", Time::bars(2)),
                        ] {
                            menu = menu.item(
                                format!("rate-{suffix}"),
                                rate_name(value),
                                value == rate,
                                move |s, _| {
                                    s.apply(Command::SetRate(id, value));
                                },
                            );
                        }
                        menu.show(s, tx);
                    }),
            )
            .child(
                button("duplicate", "Repeat placement (⌘D)")
                    .absolute(94., 4.)
                    .size(w, 28.)
                    .fill(rgb(RAISED))
                    .child(label(if wide {
                        "Repeat placement   ⌘D"
                    } else {
                        "Repeat   ⌘D"
                    }))
                    .on_press(|s: &mut Workspace, tx: &mut Tx| {
                        tx.instant();
                        s.repeat();
                    }),
            )
            .child(self.remove_control(100. + w))
    }

    pub(super) fn empty_drag(&mut self, axis: Axis, id: Id, d: &mut Drag, tx: &mut Tx) {
        tx.instant();
        self.timeline.range = None;
        if d.cancelled() {
            return;
        }
        let at = f64::from(d.start_x / axis.width) * axis.length.as_f64();
        let mut left = Time::ZERO;
        let mut right = axis.length;
        for clip in self
            .session
            .project()
            .placements
            .iter()
            .filter(|p| p.oscillator == id)
        {
            if clip.end().as_f64() <= at {
                left = left.max(clip.end());
            } else if clip.start.as_f64() >= at {
                right = right.min(clip.start);
            } else {
                return;
            }
        }
        if right <= left {
            return;
        }
        if d.phase == Phase::Down {
            self.selected.clear();
            return;
        }
        let step = axis.step();
        if d.dx.abs() < 4. {
            if d.phase != Phase::Up {
                return;
            }
            let origin = Time::new((at * axis.snap as f64).floor() as i64, axis.snap);
            let Some(pattern) = self
                .roll(id)
                .pattern
                .and_then(|pid| self.project().pattern(pid))
            else {
                match fit_selection(origin.max(left), right, step, left, right) {
                    Ok(range) => self.pattern_menu(id, None, Some(range), tx),
                    Err(error) => self.notice = Some(error.to_string()),
                }
                return;
            };
            let (start, end) = match fit_gap(origin, pattern.length, left, right) {
                Ok(range) => range,
                Err(error) => {
                    self.notice = Some(error.to_string());
                    return;
                }
            };
            if self.apply(Command::PlaceRange(id, pattern.id, start, end))
                && let Some(p) = self.project().active_placement(id, start)
            {
                self.select_placement(p.id);
            }
            return;
        }
        let origin = axis.snapped(d.start_x).clamp(left, right);
        let edge = axis.snapped(d.x).clamp(left, right);
        let range = fit_selection(origin.min(edge), origin.max(edge), step, left, right);
        let (start, end) = match range {
            Ok(range) => range,
            Err(error) => {
                if d.phase == Phase::Up {
                    self.notice = Some(error.to_string());
                }
                return;
            }
        };
        if d.phase == Phase::Up {
            self.pattern_menu(id, None, Some((start, end)), tx);
        } else {
            self.timeline.range = Some(Range {
                oscillator: id,
                start,
                end,
            });
        }
    }

    pub(super) fn clip_drag(&mut self, axis: Axis, id: Id, d: &mut Drag, tx: &mut Tx) {
        tx.instant();
        if d.phase == Phase::Down {
            let multi = self.selected.contains(&id) && self.selected.len() > 1;
            let grip = 10_f32.min(d.w * 0.27);
            let edit = if d.press_mods().alt {
                Edit::Copy
            } else if !multi && d.start_x < grip {
                Edit::Start
            } else if !multi && d.w - d.start_x < grip {
                Edit::End
            } else {
                Edit::Move
            };
            self.timeline.edit = Some(edit);
            return;
        }
        if d.cancelled() {
            self.preview = None;
            self.timeline.edit = None;
            return;
        }
        let Some(edit) = self.timeline.edit else {
            return;
        };
        if d.phase == Phase::Up {
            self.timeline.edit = None;
        }
        if d.dx.abs() < 3. {
            self.preview = None;
            if d.phase == Phase::Up {
                if d.press_mods().shift {
                    if let Some(position) = self.selected.iter().position(|v| *v == id) {
                        self.selected.remove(position);
                    } else {
                        self.selected.push(id);
                    }
                    if let [key] = self.selected.as_slice() {
                        self.show_placement(*key);
                    }
                } else {
                    self.select_placement(id);
                }
            }
            return;
        }
        if !self.selected.contains(&id) {
            if d.press_mods().shift {
                self.selected.push(id);
            } else {
                self.select_placement(id);
            }
        }
        let original = self.session.project();
        let Some(p) = original.placement(id) else {
            return;
        };
        let delta = axis.snapped(d.dx);
        let count = original.placements.len();
        let step = axis.step().min(p.duration);
        let command = match edit {
            Edit::Move => Command::MovePlacements(self.selected.clone(), delta),
            Edit::Copy => Command::CopyPlacements(self.selected.clone(), delta),
            Edit::Start | Edit::End => match trim_edges(p, edit, delta, step) {
                Ok(command) => command,
                Err(error) => {
                    self.preview = None;
                    if d.phase == Phase::Up {
                        self.notice = Some(error.to_string());
                    }
                    return;
                }
            },
        };
        if self.gesture(command, d) {
            if edit == Edit::Copy {
                self.selected = self.project().placements[count..]
                    .iter()
                    .map(|p| p.id)
                    .collect();
            }
            if let [key] = self.selected.as_slice() {
                self.show_placement(*key);
            }
        }
    }
}
