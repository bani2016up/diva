//! Pattern expression shares the piano roll's bar and snap grid.
use super::{
    Roll,
    view::{GRID, KEYS, W, pitch_name, tiny},
};
use crate::{Workspace, menu::Menu, ui::*};
use diva_domain::{Command, ExpressionLane as Lane, ExpressionPoint, Id, Pattern, Time};
use rune::{Cursor, El, Key, KeyEvent, Phase, Shape, Tx, canvas, el};

const H: f32 = 54.;
const TOP: f32 = 5.;
const BOTTOM: f32 = H - 5.;

fn name(lane: Lane) -> String {
    match lane {
        Lane::Sustain => "Sustain (CC64)".into(),
        Lane::PitchBend => "Pitch bend".into(),
        Lane::Modulation => "Modulation (CC1)".into(),
        Lane::ChannelPressure => "Channel pressure".into(),
        Lane::NotePressure(pitch) => format!("Note pressure · {}", pitch_name(pitch)),
    }
}

fn display(lane: Lane, value: u16) -> String {
    match lane {
        Lane::Sustain => if value == 0 { "Up" } else { "Down" }.into(),
        Lane::PitchBend if value == Lane::BEND_CENTER => "Center (0)".into(),
        Lane::PitchBend => format!("{:+}", i32::from(value) - i32::from(Lane::BEND_CENTER)),
        _ => value.to_string(),
    }
}

fn height(lane: Lane, value: u16) -> f32 {
    BOTTOM - (BOTTOM - TOP) * f32::from(value) / f32::from(lane.maximum())
}

impl Workspace {
    pub(super) fn lane_selector(&self, id: Id, roll: Roll) -> El {
        let short = match roll.expression {
            None => "Vel".into(),
            Some(Lane::Sustain) => "CC64".into(),
            Some(Lane::PitchBend) => "Bend".into(),
            Some(Lane::Modulation) => "CC1".into(),
            Some(Lane::ChannelPressure) => "Ch Pr".into(),
            Some(Lane::NotePressure(pitch)) => pitch_name(pitch),
        };
        let long = roll.expression.map_or_else(|| "Velocity".into(), name);
        let help = match roll.expression {
            None => "Choose velocity or MIDI expression.",
            Some(Lane::Sustain) => "Top is pedal down. Bottom is pedal up.",
            Some(Lane::PitchBend) => {
                "Center restores pitch. Sampler uses ±2 semitones. SFZ and VST3 patches can set a different range."
            }
            Some(Lane::Modulation | Lane::ChannelPressure | Lane::NotePressure(_)) => {
                "Values run from 0 to 127. SFZ and VST3 patches choose a response. Sampler has no mapping."
            }
        };
        let mut selector = el().absolute(0., 254.).size(KEYS, H).child(
            button(
                format!("performance-lane-{id}"),
                format!("Performance lane · {long}"),
            )
            .help(help)
            .absolute(3., 16.)
            .size(45., 23.)
            .child(tiny(short).absolute(5., 5.))
            .child(icon("M4 6l4 4 4-4", 12., rgb(MUTED)).absolute(31., 6.))
            .on_press(move |s: &mut Workspace, tx: &mut Tx| s.choose_expression_lane(id, roll, tx)),
        );
        if let Some(lane) = roll.expression {
            let (top, bottom) = match lane {
                Lane::Sustain => ("Down", "Up"),
                Lane::PitchBend => ("+8191", "−8192"),
                _ => ("127", "0"),
            };
            selector = selector
                .child(tiny(top).absolute(5., 2.).color(rgb(MUTED)))
                .child(tiny(bottom).absolute(5., 40.).color(rgb(MUTED)));
        }
        selector
    }

    fn choose_expression_lane(&mut self, id: Id, roll: Roll, tx: &mut Tx) {
        let selected = roll
            .pattern
            .and_then(|pid| self.project().pattern(pid))
            .filter(|pattern| self.piano.selection.count(id, pattern.id) == 1)
            .and_then(|pattern| {
                self.piano
                    .selected_notes(id, pattern)
                    .first()
                    .map(|note| note.pitch)
            });
        let mut menu = Menu::new("Performance lane").item(
            "lane-velocity",
            "Velocity",
            roll.expression.is_none(),
            move |s, tx| s.select_expression_lane(id, None, tx),
        );
        for (key, lane, help) in [
            ("lane-sustain", Lane::Sustain, "Pedal down or up"),
            (
                "lane-bend",
                Lane::PitchBend,
                "Center 0. Default ±2 semitones, with patch-dependent range.",
            ),
            (
                "lane-modulation",
                Lane::Modulation,
                "Values 0–127. The patch controls how modulation sounds.",
            ),
            (
                "lane-channel-pressure",
                Lane::ChannelPressure,
                "Aftertouch for the whole MIDI channel.",
            ),
        ] {
            menu = menu
                .item(
                    key,
                    name(lane),
                    roll.expression == Some(lane),
                    move |s, tx| s.select_expression_lane(id, Some(lane), tx),
                )
                .describe_last(help.into());
        }
        if let Some(pitch) = selected {
            let lane = Lane::NotePressure(pitch);
            menu = menu.item(
                "lane-selected-pressure",
                name(lane),
                roll.expression == Some(lane),
                move |s, tx| s.select_expression_lane(id, Some(lane), tx),
            );
        }
        menu.item(
            "lane-note-pressure",
            "Note pressure…",
            matches!(roll.expression, Some(Lane::NotePressure(_))),
            move |s, tx| {
                let mut pitches = Menu::new("Note pressure by pitch");
                for pitch in roll.base()..=(roll.base() + 11).min(127) {
                    let lane = Lane::NotePressure(pitch);
                    pitches = pitches.item(
                        format!("pressure-pitch-{pitch}"),
                        pitch_name(pitch),
                        roll.expression == Some(lane),
                        move |s, tx| s.select_expression_lane(id, Some(lane), tx),
                    );
                }
                pitches.show(s, tx);
            },
        )
        .show(self, tx);
    }

    fn select_expression_lane(&mut self, id: Id, lane: Option<Lane>, tx: &mut Tx) {
        self.change_roll(id, |roll| roll.expression = lane);
        tx.focus(format!("performance-lane-{id}"), false);
    }

    pub(super) fn expression_lane(&self, id: Id, roll: Roll, pattern: &Pattern, lane: Lane) -> El {
        let steps = roll.steps(self.project().meter);
        let width = GRID / steps as f32;
        let start = roll.page_start();
        let end = pattern.length.min(roll.page_end());
        let points = pattern.expression.iter().filter(|point| point.lane == lane);
        let initial = points
            .clone()
            .filter(|point| point.time < start)
            .max_by_key(|point| point.time)
            .map_or(lane.neutral(), |point| point.value);
        let mut current = initial;
        let mut left = KEYS;
        let tint = tint(self.project().branch_color(id));
        let mut picture = Shape::new().rect([0., 0., W, 1.], rgb(0x494b52));
        for n in 0..steps {
            picture = picture.rect([KEYS + width * n as f32, 1., 1., H - 1.], rgb(RAISED));
        }
        if lane == Lane::PitchBend {
            picture = picture.rect(
                [KEYS, height(lane, Lane::BEND_CENTER), GRID, 1.],
                rgb(MUTED),
            );
        }
        let mut points = points
            .filter(|point| (start..end).contains(&point.time))
            .collect::<Vec<_>>();
        points.sort_unstable_by_key(|point| point.time);
        for point in &points {
            let x = KEYS + (roll.fraction(point.time) * f64::from(GRID)) as f32;
            let y = height(lane, current);
            let next_y = height(lane, point.value);
            picture = picture
                .rect([left, y, x - left, 1.5], tint)
                .rect([x, y.min(next_y), 1.5, (next_y - y).abs()], tint)
                .rect([x - 2., next_y - 2., 4., 4.], tint);
            left = x;
            current = point.value;
        }
        let right = KEYS + (roll.fraction(end) * f64::from(GRID)) as f32;
        picture = picture.rect([left, height(lane, current), right - left, 1.5], tint);
        let mut view = el()
            .key(format!("expression-lane-{id}"))
            .absolute(0., 254.)
            .size(W, H)
            .child(canvas(picture).absolute(0., 0.).size(W, H));
        for step in 0..steps {
            let Ok(time) = start.checked_add(Time::new(step, steps)) else {
                continue;
            };
            if time >= end {
                break;
            }
            let point = points
                .binary_search_by_key(&time, |point| point.time)
                .ok()
                .map(|index| *points[index]);
            let location = ExpressionPoint {
                lane,
                time,
                value: point.map_or(lane.neutral(), |p| p.value),
            };
            view = view.child(Self::expression_target(
                id,
                pattern.id,
                location,
                (KEYS + step as f32 * width, width),
                format!("expression-cell-{id}-{step}"),
                point.is_some(),
            ));
        }
        for point in points {
            let fraction = point.time - start;
            if fraction
                .checked_mul(Time::bars(steps))
                .is_ok_and(|steps| steps.den() == 1)
            {
                continue;
            }
            let x = KEYS + (roll.fraction(point.time) * f64::from(GRID)) as f32;
            view = view.child(Self::expression_target(
                id,
                pattern.id,
                *point,
                (x - 3., 7.),
                format!(
                    "expression-point-{id}-{}-{}",
                    point.time.num(),
                    point.time.den()
                ),
                true,
            ));
        }
        view
    }

    fn expression_target(
        id: Id,
        pattern: Id,
        point: ExpressionPoint,
        (x, width): (f32, f32),
        key: String,
        exists: bool,
    ) -> El {
        let value = if exists {
            display(point.lane, point.value)
        } else {
            "Add point".into()
        };
        let title = format!("{} · {value}", name(point.lane));
        let focus = key.clone();
        el().key(key)
            .role("slider")
            .label(&title)
            .help(if exists {
                format!("{title}. Drag to adjust. Delete removes this point.")
            } else {
                title
            })
            .absolute(x, 0.)
            .size(width, H)
            .cursor(Cursor::ResizeNs)
            .focusable(true)
            .focus_return(format!("performance-lane-{id}"))
            .focus_border(rgb(ACCENT))
            .hover(rgb(ACCENT).alpha(0.12))
            .on_drag(move |s: &mut Workspace, d, tx| {
                tx.instant();
                if d.phase == Phase::Down {
                    tx.focus(&focus, false);
                    s.piano.lane_edit = Some((id, s.roll(id)));
                }
                let proportion = ((BOTTOM - d.y) / (BOTTOM - TOP)).clamp(0., 1.);
                let value = match point.lane {
                    Lane::Sustain => {
                        if proportion >= 0.5 {
                            127
                        } else {
                            0
                        }
                    }
                    Lane::PitchBend if (proportion - 0.5).abs() <= 0.025 => Lane::BEND_CENTER,
                    lane => (proportion * f32::from(lane.maximum())).round() as u16,
                };
                s.gesture(
                    Command::SetExpressionPoint(pattern, ExpressionPoint { value, ..point }),
                    d,
                );
                if d.phase == Phase::Up {
                    s.piano.lane_edit = None;
                }
            })
            .on_key(move |s: &mut Workspace, event, tx| s.expression_key(pattern, point, event, tx))
    }

    // Let the focused slider handle these keys before transport, note or
    // timeline shortcuts can claim them.
    pub(crate) fn expression_shortcut(event: &KeyEvent, tx: &Tx) -> bool {
        matches!(
            event.key,
            Key::Delete | Key::Backspace | Key::Up | Key::Down | Key::Enter | Key::Home
        ) && tx.focused().is_some_and(|focus| {
            focus.starts_with("expression-cell-") || focus.starts_with("expression-point-")
        })
    }

    fn expression_key(
        &mut self,
        pattern: Id,
        point: ExpressionPoint,
        event: &KeyEvent,
        tx: &mut Tx,
    ) -> bool {
        if self.pointer_held.get()
            || event.mods.cmd
            || event.mods.ctrl
            || event.mods.logo
            || event.mods.alt
        {
            return Self::expression_shortcut(event, tx);
        }
        let command = match event.key {
            Key::Delete | Key::Backspace => {
                Command::DeleteExpressionPoint(pattern, point.lane, point.time)
            }
            Key::Up | Key::Down | Key::Enter | Key::Home => {
                let delta = match point.lane {
                    Lane::Sustain => 127,
                    Lane::PitchBend => {
                        if event.mods.shift {
                            1024
                        } else {
                            128
                        }
                    }
                    _ => {
                        if event.mods.shift {
                            8
                        } else {
                            1
                        }
                    }
                };
                let value = match event.key {
                    Key::Up => (point.value + delta).min(point.lane.maximum()),
                    Key::Down => point.value.saturating_sub(delta),
                    _ => point.lane.neutral(),
                };
                Command::SetExpressionPoint(pattern, ExpressionPoint { value, ..point })
            }
            _ => return false,
        };
        tx.instant();
        self.apply(command);
        true
    }
}
