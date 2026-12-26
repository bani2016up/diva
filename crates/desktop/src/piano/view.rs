use super::Roll;
use crate::{Workspace, menu::Menu, ui::*};
use diva_domain::{Id, Pattern, Scale};
use rune::{Color, Cursor, El, Phase, Shape, TextStyle, Tx, canvas, el};

pub(super) const W: f32 = 494.;
pub(super) const KEYS: f32 = 52.;
pub(super) const GRID: f32 = W - KEYS;

pub fn pitch_name(pitch: u8) -> String {
    format!(
        "{}{}",
        PITCHES[(pitch % 12) as usize],
        i16::from(pitch / 12) - 1
    )
}

pub(super) fn tiny(value: impl Into<String>) -> El {
    label(value).font(TextStyle::new(10., 500.))
}

fn scale_degree(scale: Scale, pitch: u8) -> Option<u8> {
    let degree = (pitch % 12 + 12 - scale.root) % 12;
    (pitch <= 127 && scale.enabled && scale.mode.intervals().contains(&degree)).then_some(degree)
}

fn scale_rows(note: Color) -> (Color, Color) {
    // Keep at least 3:1 after rasterization without changing the assigned note fill.
    let base = rgb(WELL);
    let limit = (note.luminance() + 0.05) / 3.1 - 0.05;
    let amount = (limit - base.luminance()) / (note.luminance() - base.luminance());
    let root = base.mix(note, amount.clamp(0., 0.20));
    (root, base.mix(root, 0.6))
}

impl Workspace {
    pub fn piano_view(&self, id: Id) -> El {
        let roll = self.roll(id);
        let panel = el()
            .key(format!("piano-{id}"))
            .on_focus_within_change(move |s: &mut Workspace, within, _| {
                // The Notes popup temporarily moves focus outside the panel.
                if !within
                    && s.menu.is_none()
                    && let Some(view) = s.piano.views.get_mut(&id)
                    && !view.select_mode
                {
                    view.cursor = None;
                }
            })
            .absolute(0., 0.)
            .size(W, 308.)
            .child(
                self.pattern_trigger(id, roll.placement, format!("pattern-{id}"), 158.)
                    .absolute(126., 4.),
            );
        let Some(pattern) = roll.pattern.and_then(|key| self.project().pattern(key)) else {
            return panel.child(label("No pattern").absolute(18., 52.));
        };
        let h = if roll.lane { 170. } else { 224. };
        let panel = if roll.lane {
            let lane = match roll.expression {
                Some(lane) => self.expression_lane(id, roll, pattern, lane),
                None => self.velocity_lane(id, roll, pattern),
            };
            panel
                .child(lane)
                .child(self.lane_selector(id, roll, pattern))
        } else {
            panel
        };
        let count = self.piano.selection.count(id, pattern.id);
        let name = match count {
            0 => "Notes".into(),
            1..=99 => format!("{count} sel."),
            _ => count.to_string(),
        };
        panel
            .child(
                tool(
                    &format!("note-select-{id}"),
                    "Select notes (B). Shift-click to add or remove a note.",
                    POINTER,
                    roll.select_mode,
                )
                .absolute(288., 4.)
                .size(26., 24.)
                .on_press(move |s: &mut Workspace, tx: &mut Tx| s.toggle_note_tool(id, tx)),
            )
            .child(
                dropdown(
                    format!("note-menu-{id}"),
                    &format!("Edit notes · {count} selected"),
                    name,
                    60.,
                )
                .absolute(317., 4.)
                .size(60., 24.)
                .on_press(move |s: &mut Workspace, tx: &mut Tx| s.note_menu(id, tx)),
            )
            .child(self.roll_tools(id, roll, pattern))
            .child(self.keyboard(id, roll, h))
            .child(self.roll_grid(id, roll, pattern, h))
    }

    fn resume_selection(&self, id: Id, tx: &mut Tx) {
        if self.roll(id).select_mode {
            tx.focus(format!("roll-{id}"), false);
        }
    }

    fn roll_tools(&self, id: Id, roll: Roll, pattern: &Pattern) -> El {
        let pages = pattern.length.ceil();
        let meter = self.project().meter;
        let mut tools = el()
            .absolute(0., 32.)
            .size(W, 52.)
            .child(
                tool(
                    &format!("audition-{id}"),
                    "Audition on note entry",
                    MASTER,
                    roll.audition,
                )
                .absolute(150., 3.)
                .size(28., 24.)
                .on_press(move |s: &mut Workspace, tx: &mut Tx| {
                    s.change_roll(id, |v| v.audition = !v.audition);
                    s.resume_selection(id, tx);
                }),
            )
            .child(
                tool(
                    &format!("velocity-{id}"),
                    "Show or hide performance lane",
                    SIGNALS,
                    roll.lane,
                )
                .absolute(286., 3.)
                .size(28., 24.)
                .on_press(move |s: &mut Workspace, tx: &mut Tx| {
                    tx.instant();
                    s.change_roll(id, |v| v.lane = !v.lane);
                    s.resume_selection(id, tx);
                }),
            )
            .child(
                dropdown(
                    format!("octave-{id}"),
                    "Octave",
                    format!("C{}", roll.octave),
                    46.,
                )
                .absolute(182., 3.)
                .size(46., 24.)
                .on_press(move |s: &mut Workspace, tx: &mut Tx| {
                    let mut menu = Menu::new("Octave");
                    for octave in -1..=9 {
                        menu = menu.item(
                            format!("octave-{octave}"),
                            format!("C{octave}"),
                            roll.octave == octave,
                            move |s, tx| {
                                s.change_roll(id, |v| {
                                    v.octave = octave;
                                    v.manual_octave = true;
                                    v.cursor = None;
                                });
                                s.resume_selection(id, tx);
                            },
                        );
                    }
                    menu.show(s, tx);
                }),
            )
            .child(
                dropdown(
                    format!("division-{id}"),
                    "Note grid",
                    format!("1/{}", roll.division),
                    50.,
                )
                .absolute(232., 3.)
                .size(50., 24.)
                .on_press(move |s: &mut Workspace, tx: &mut Tx| {
                    let mut menu = Menu::new("Note grid");
                    for division in [8, 16, 32] {
                        menu = menu.item(
                            format!("division-{division}"),
                            format!("1/{division}"),
                            roll.division == division,
                            move |s, tx| {
                                s.change_roll(id, |v| {
                                    v.division = division;
                                    v.cursor = None;
                                });
                                s.resume_selection(id, tx);
                            },
                        );
                    }
                    menu.show(s, tx);
                }),
            )
            .child(
                self.roll_status(id, pattern.notes.len())
                    .absolute(317., 10.)
                    .w(65.),
            )
            .child(
                el().absolute(402., 3.)
                    .size(65., 24.)
                    .center()
                    .child(mono(format!("{}/{pages}", roll.page + 1))),
            )
            .child(
                mono(format!("{}/{}", meter.beats, meter.denominator))
                    .color(rgb(MUTED))
                    .absolute(12., 34.),
            );
        for (prefix, delta, x, glyph, enabled) in [
            ("previous", -1, 382., "M15 5l-7 7 7 7", roll.page > 0),
            ("next", 1, 466., NEXT, roll.page + 1 < pages),
        ] {
            tools = tools.child(
                button(format!("{prefix}-page-{id}"), format!("{prefix} bar"))
                    .absolute(x, 3.)
                    .size(20., 24.)
                    .disabled(!enabled)
                    .opacity(if enabled { 1. } else { 0.4 })
                    .child(icon(glyph, 14., rgb(TEXT)))
                    .on_press(move |s: &mut Workspace, tx: &mut Tx| {
                        tx.instant();
                        s.change_roll(id, |r| {
                            r.page += delta;
                            r.cursor = None;
                        });
                        s.resume_selection(id, tx);
                    }),
            );
        }
        let beat_width = GRID / f32::from(meter.beats);
        for beat in 0..meter.beats {
            let x = KEYS + beat_width * f32::from(beat);
            tools = tools
                .child(el().absolute(x, 32.).size(1., 20.).fill(rgb(LINE)))
                .child(
                    mono(format!("{}.{}", roll.page + 1, beat + 1))
                        .absolute(x + 4., 34.)
                        .w((beat_width - 4.).max(1.)),
                );
        }
        tools
    }

    fn keyboard(&self, id: Id, roll: Roll, h: f32) -> El {
        let color = tint(self.project().branch_color(id));
        let scale = self.project().scale;
        let row_height = h / 12.;
        let hint = self.pitch_hints(id);
        let mut keys = el().absolute(0., 84.).size(KEYS, h);
        for row in 0..12u8 {
            let pitch = roll.base() + 11 - row;
            let name = pitch_name(pitch);
            let black = matches!(pitch % 12, 1 | 3 | 6 | 8 | 10);
            let degree = scale_degree(scale, pitch);
            let root = degree == Some(0);
            let white = rgb(0xb8bac1);
            let key = button(format!("key-{id}-{pitch}"), hint(pitch))
                .absolute(0., f32::from(row) * row_height)
                .size(KEYS, row_height - 0.6)
                .radius(0.)
                .disabled(pitch > 127)
                .fill(if root {
                    color
                } else if pitch <= 127 {
                    white
                } else {
                    rgb(LINE)
                })
                .hover(rgb(TEXT))
                .press(rgb(ACCENT))
                .on_drag(move |s: &mut Workspace, d, tx| {
                    tx.instant();
                    if d.phase == Phase::Down {
                        s.resume_selection(id, tx);
                        s.piano.held = Some((id, pitch));
                        s.audition(id, pitch, 100);
                    } else if d.phase == Phase::Up {
                        s.release_key();
                    }
                });
            let mut key = if pitch <= 127 && black && !root {
                key.child(
                    el().absolute(0., 0.)
                        .size(32., row_height - 0.6)
                        .fill(rgb(RAISED)),
                )
            } else {
                key
            };
            let held = self.held_pitch(id, pitch) || self.piano.held == Some((id, pitch));
            if held {
                key = key.child(
                    el().key(format!("held-{id}-{pitch}"))
                        .absolute(0., 0.)
                        .size(KEYS, row_height - 0.6)
                        .fill(rgb(ACCENT).alpha(0.55))
                        .border(1., rgb(ACCENT))
                        .inert(),
                );
            }
            if pitch <= 127 {
                let label_x = match (black, roll.octave) {
                    (true, _) => 4.,
                    (_, -1) => 27.,
                    _ => 31.,
                };
                let ink = match (black && !root, held) {
                    (true, true) => Color::WHITE,
                    (true, false) => rgb(TEXT),
                    _ => rgb(WELL),
                };
                key = key.child(
                    tiny(name)
                        .absolute(label_x, (row_height - 12.) / 2.)
                        .color(ink),
                );
            }
            if degree.is_some() {
                let height = if root { row_height - 4. } else { 3. };
                key = key.child(
                    el().absolute(KEYS - 5.5, (row_height - height) / 2.)
                        .size(3., height)
                        .radius(1.5)
                        .fill(rgb(WELL))
                        .inert(),
                );
            }
            keys = keys.child(key);
        }
        keys
    }

    fn roll_grid(&self, id: Id, roll: Roll, pattern: &Pattern, h: f32) -> El {
        let steps = roll.steps(self.project().meter);
        let row_height = h / 12.;
        let color = rgb(assigned(self.project().branch_color(id)));
        let scale = self.project().scale;
        let (root, member) = scale_rows(color);
        let mut grid = Shape::new();
        for row in 0..12u8 {
            let pitch = roll.base() + 11 - row;
            let black = matches!(pitch % 12, 1 | 3 | 6 | 8 | 10);
            let shade = match scale_degree(scale, pitch) {
                Some(0) => root,
                Some(_) => member,
                None if pitch > 127 => rgb(WELL),
                None => rgb(if black { 0x191a1d } else { 0x212226 }),
            };
            grid = grid.rect(
                [0., f32::from(row) * row_height, GRID, row_height - 0.8],
                shade,
            );
        }
        let width = GRID / steps as f32;
        for i in 0..steps {
            let beat = i * i64::from(self.project().meter.beats) % steps == 0;
            grid = grid.rect(
                [i as f32 * width, 0., 0.9, h],
                rgb(if beat { 0x494a50 } else { 0x323339 }),
            );
        }
        let hint = if roll.select_mode {
            "Piano roll. Drag to select. Use arrows to move notes, Shift with Left or Right to resize. B switches to Draw."
        } else {
            "Piano roll. Use arrows to move, Enter to toggle and Shift with Left or Right to resize. B switches to Select."
        };
        let mut cells = el()
            .key(format!("roll-{id}"))
            .absolute(KEYS, 84.)
            .size(GRID, h)
            .clip_soft(0.)
            .label(hint)
            .focusable(true)
            .cursor(if roll.select_mode {
                Cursor::Default
            } else {
                Cursor::Crosshair
            })
            .fill(rgb(WELL))
            .child(canvas(grid).absolute(0., 0.).size(GRID, h))
            .on_drag(move |s: &mut Workspace, d, tx| s.note_drag(id, d, tx))
            .on_key(move |s: &mut Workspace, event, tx| s.grid_key(id, event, tx));
        for n in pattern.notes.iter().filter(|n| roll.visible(n)) {
            let begin = roll.fraction(n.start) as f32 * GRID;
            let end = roll.fraction(n.end()) as f32 * GRID;
            let top = f32::from(roll.base() + 11 - n.pitch) * row_height;
            let w = (end - begin).max(1.);
            let paired = self.piano.stem == Some((id, n.id));
            let active = self.active_note(id, roll, n);
            let selected = self.piano.selection.contains(id, pattern.id, n.id);
            let fill = if selected {
                rgb(WELL).mix(color, 0.08)
            } else if active {
                rgb(TEXT)
            } else {
                color
            };
            let mut block = el()
                .key(format!("note-{id}-{}", n.id))
                .absolute(begin, top)
                .size(w, row_height)
                .fill(fill)
                .border(
                    if paired { 1.4 } else { 0.7 },
                    rgb(if paired { TEXT } else { WELL }),
                )
                .radius(2.)
                .center();
            if w >= 18. {
                let ink = if fill.luminance() < 0.18 {
                    Color::WHITE
                } else {
                    rgb(WELL)
                };
                block = block.child(tiny(pitch_name(n.pitch)).color(ink));
            }
            if selected {
                block = block.child(
                    el().key(format!("selected-{id}-{}", n.id))
                        .absolute(0., 0.)
                        .size(w, row_height)
                        .radius(2.)
                        .border(1.4, rgb(TEXT))
                        .inert(),
                );
            }
            if active {
                block = block.border(1., rgb(ACCENT)).child(
                    el().key(format!("sounding-{id}-{}", n.id))
                        .absolute(0., row_height - 2.)
                        .size(w, 2.)
                        .fill(rgb(ACCENT)),
                );
            }
            cells = cells.child(block.inert());
        }
        let marquee = self
            .piano
            .marquee
            .as_ref()
            .filter(|r| r.osc == id)
            .and_then(|r| r.rect);
        if let Some([x, y, w, height]) = marquee {
            cells = cells.child(
                el().key(format!("note-box-{id}"))
                    .absolute(x, y)
                    .size(w, height)
                    .fill(rgb(ACCENT).alpha(0.14))
                    .border(1., rgb(ACCENT))
                    .inert(),
            );
        }
        if let Some(time) = self.roll_time(id, roll)
            && time.floor() == roll.page
        {
            let x = (time - roll.page_start()).as_f64() as f32 * GRID;
            cells = cells.child(
                el().key(format!("page-cursor-{id}"))
                    .absolute(x, 0.)
                    .size(1.5, h)
                    .fill(rgb(ACCENT))
                    .inert(),
            );
        }
        if marquee.is_none()
            && let Some((pitch, step)) = roll.cursor_cell(steps)
            && (roll.base()..roll.base() + 12).contains(&pitch)
        {
            cells = cells.child(
                el().absolute(
                    step as f32 * width,
                    f32::from(roll.base() + 11 - pitch) * row_height,
                )
                .size(width, row_height)
                .border(1.5, rgb(ACCENT))
                .fill(Color::TRANSPARENT)
                .inert(),
            );
        }
        cells
    }
}
