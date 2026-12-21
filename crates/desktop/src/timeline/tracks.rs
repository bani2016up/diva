use super::Axis;
use crate::{Workspace, transport::position, ui::*};
use diva_domain::{Node, Note, Param, Placement};
use std::hash::{Hash, Hasher};

struct Miniature<'a>(&'a [Note]);

impl Hash for Miniature<'_> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        for n in self.0 {
            (n.pitch, n.start, n.duration).hash(state);
        }
    }
}
use rune::{Cursor, El, Shape, TextStyle, Tx, canvas, el};

impl Axis {
    pub(super) fn lane_grid(self, height: f32) -> El {
        let mut shape = Shape::new();
        let stride = self.bar_stride();
        let w = self.x(diva_domain::Time::bars(stride));
        for (i, bar) in (0..self.length.floor())
            .step_by(stride as usize)
            .enumerate()
        {
            let x = self.x(diva_domain::Time::bars(bar));
            if i % 8 == 0 {
                shape = shape.rect([x, 0., 4. * w, height], rgb(0x17181a));
            }
            shape = shape.rect([x, 0., 1., height], rgb(0x28292e));
        }
        canvas(shape).absolute(0., 0.).size(self.width, height)
    }
}

impl Workspace {
    pub(super) fn lane(&self, axis: Axis, node: &Node, h: f32) -> El {
        let id = node.id;
        let tint = tint(self.project().branch_color(id));
        let active = self.project().audible(id, self.transport.cursor);
        let mut row = el()
            .key(format!("lane-{id}"))
            .absolute(axis.sidebar, 0.)
            .size(axis.width, h - 1.)
            .clip_soft(0.)
            .fill(rgb(WELL))
            .child(axis.lane_grid(h))
            .cursor(Cursor::Crosshair)
            .on_drag(move |s: &mut Workspace, d, tx| s.empty_drag(axis, id, d, tx))
            .opacity(if active { 1. } else { 0.38 });
        for p in self
            .project()
            .placements
            .iter()
            .filter(|p| p.oscillator == id)
        {
            row = row.child(self.clip(axis, p, h));
        }
        if let Some(range) = self.timeline.range.as_ref().filter(|r| r.oscillator == id) {
            row = row.child(
                el().absolute(axis.x(range.start), 2.)
                    .size(axis.x(range.end - range.start), h - 5.)
                    .border(1., tint)
                    .fill(tint.alpha(0.18)),
            );
        }
        el().size(axis.width + axis.sidebar, h)
            .fill(rgb(0x2b2c31))
            .child(
                el().absolute(0., 0.)
                    .size(axis.sidebar - 1., h - 1.)
                    .fill(rgb(SURFACE))
                    .child(el().absolute(0., 0.).size(4., h - 1.).fill(tint))
                    .child(
                        button(format!("lane-title-{id}"), &node.name)
                            .absolute(10., (h - 28.) / 2.)
                            .size(axis.sidebar - 74., 28.)
                            .child(label(&node.name).absolute(4., 6.).w(axis.sidebar - 82.))
                            .on_press(move |s: &mut Workspace, tx: &mut Tx| {
                                tx.instant();
                                s.focus_node(id);
                            }),
                    )
                    .child(
                        self.flag("lane", id, Param::Mute)
                            .absolute(axis.sidebar - 61., (h - 24.) / 2.),
                    )
                    .child(
                        self.flag("lane", id, Param::Solo)
                            .absolute(axis.sidebar - 33., (h - 24.) / 2.),
                    ),
            )
            .child(row)
    }

    fn clip(&self, axis: Axis, p: &Placement, h: f32) -> El {
        let id = p.id;
        let selected = self.selected.contains(&id);
        let shared = !selected
            && self.selected.len() == 1
            && self
                .project()
                .placement(self.selected[0])
                .is_some_and(|s| s.pattern == p.pattern);
        let pattern = self
            .project()
            .pattern(p.pattern)
            .expect("validated placement");
        let w = (axis.x(p.duration) - 1.).max(1.);
        let height = h - 5.;
        let color = self.project().branch_color(p.oscillator);
        let tint = tint(color);
        let glyphs = rune::memo(
            format!("notes-{}", p.id),
            (
                w.to_bits(),
                height.to_bits(),
                color,
                p.duration,
                p.offset,
                p.rate,
                Miniature(&pattern.notes),
            ),
            || {
                let mut shape = Shape::new();
                #[cfg(test)]
                crate::tests::retained::CLIP.set(crate::tests::retained::CLIP.get() + 1);
                let mut pitches = pattern.notes.iter().map(|n| n.pitch);
                let min = pitches.clone().min().unwrap_or(0);
                let max = pitches.by_ref().max().unwrap_or(0);
                let dy = (height - 6.) / f32::from((max - min + 1).max(12));
                for note in &pattern.notes {
                    let start = (note.start.as_f64() - p.offset.as_f64()) / p.rate.as_f64();
                    let end = (note.end().as_f64() - p.offset.as_f64()) / p.rate.as_f64();
                    let x = (start / p.duration.as_f64()) as f32 * w;
                    let y = height - 5. - f32::from(note.pitch - min) * dy;
                    let width = ((end - start) / p.duration.as_f64()) as f32 * w;
                    if start >= 0. && start < p.duration.as_f64() {
                        shape = shape.rect([x, y, width.max(1.4), dy.clamp(1.5, 3.)], tint);
                    }
                }
                canvas(shape).absolute(0., 0.).size(w, height)
            },
        );
        let title = format!(
            "{} · {} · drag to move, Option-drag to copy",
            pattern.name,
            position(p.start, self.project().meter)
        );
        let mut clip = el()
            .key(format!("clip-{id}"))
            .label(&title)
            .help(title)
            .absolute(axis.x(p.start), 2.)
            .size(w, height)
            .radius(2.)
            .clip_soft(2.)
            .cursor(Cursor::Grab)
            .fill(rgb(WELL).mix(tint, if selected { 0.36 } else { 0.2 }))
            .child(glyphs)
            .on_drag(move |s: &mut Workspace, d, tx| s.clip_drag(axis, id, d, tx));
        if self.status.playing
            && p.start <= self.transport.cursor
            && self.transport.cursor < p.end()
        {
            clip = clip.child(
                el().key(format!("current-{id}"))
                    .absolute(0., height - 3.)
                    .size(w, 3.)
                    .fill(rgb(ACCENT))
                    .inert(),
            );
        }
        if w >= 72. {
            clip = clip.child(
                label(&pattern.name)
                    .absolute(4., 2.)
                    .font(TextStyle::new(10., 550.))
                    .w(w - 8.),
            );
        }
        if selected {
            clip = clip.border(2., tint);
            if self.selected.len() == 1 && w > 12. {
                for x in [2., w - 7.] {
                    clip = clip.child(
                        el().absolute(x, height * 0.28)
                            .size(2., height * 0.4)
                            .fill(tint)
                            .inert(),
                    );
                }
            }
        }
        if shared {
            clip = clip.child(
                el().key(format!("shared-{id}"))
                    .absolute(0., 0.)
                    .size(w, 2.)
                    .fill(tint),
            );
        }
        clip
    }

    pub(super) fn selection_controls(&self, mut dock: El, width: f32) -> El {
        let left = 310.;
        if self.selected.len() > 1 {
            return dock
                .child(
                    label(format!(
                        "{} placements  ·  Drag together or Shift-click to toggle",
                        self.selected.len()
                    ))
                    .absolute(left, 10.),
                )
                .child(self.remove_control(left + 330.));
        }
        let [id] = self.selected.as_slice() else {
            return dock.child(
                label("Drag in empty space to choose a pattern")
                    .absolute(left, 10.)
                    .color(rgb(MUTED)),
            );
        };
        let Some(p) = self.project().placement(*id) else {
            return dock;
        };
        let node = self.project().node(p.oscillator).expect("validated source");
        let placement = *id;
        let oscillator = p.oscillator;
        let wide = width >= 1190.;
        let x = if wide { left + 110. } else { left };
        let w = if wide { 160. } else { 115. };
        if wide {
            dock = dock.child(
                label(&node.name)
                    .absolute(left, 10.)
                    .w(98.)
                    .color(tint(self.project().branch_color(node.id))),
            );
        }
        let start = position(p.start, self.project().meter);
        let end = position(p.end(), self.project().meter);
        dock.child(self.edit_controls(placement, p.rate, x + w + 154., wide))
            .child(
                self.pattern_trigger(oscillator, Some(placement), "selected-pattern", w)
                    .absolute(x, 6.),
            )
            .child(
                mono(start)
                    .absolute(x + w + 10., 3.)
                    .font(TextStyle::new(10., 500.).mono()),
            )
            .child(
                mono(end)
                    .absolute(x + w + 10., 17.)
                    .font(TextStyle::new(10., 500.).mono())
                    .color(rgb(MUTED)),
            )
            .child(
                button("edit-pattern", "Edit selected placement")
                    .absolute(x + w + 88., 4.)
                    .size(56., 28.)
                    .fill(rgb(RAISED))
                    .child(label("Edit"))
                    .on_press(move |s: &mut Workspace, tx: &mut Tx| {
                        tx.instant();
                        if s.status.playing
                            && s.project()
                                .active_placement(oscillator, s.transport.cursor)
                                .map(|p| p.id)
                                != Some(placement)
                        {
                            s.pause();
                        }
                        s.show_placement(placement);
                        s.focus_node(oscillator);
                    }),
            )
    }
}
