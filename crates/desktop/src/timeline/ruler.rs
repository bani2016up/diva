use super::{Axis, RULER, TOOLS};
use crate::{Workspace, menu::Menu, transport::pulses, ui::*};
use diva_domain::{Command, NodeKind, Rhythm, Time};
use rune::{Cursor, Drag, El, Key, Phase, Shape, TextStyle, Tx, canvas, el};

#[derive(Clone, Copy)]
enum Brace {
    Start,
    Move,
    End,
}

fn division_label(snap: u8) -> String {
    if snap == 1 {
        "1 bar".into()
    } else {
        format!("1/{snap}")
    }
}

impl Workspace {
    pub(super) fn snap_control(&self, width: f32) -> El {
        let snap = self.timeline.snap;
        el().key("snap-controls")
            .absolute(width - 104., 4.)
            .size(96., 28.)
            .child(icon(MAGNET, 15., rgb(MUTED)).absolute(6., 6.))
            .child(
                dropdown("snap", "Timeline snap", division_label(snap), 64.)
                    .absolute(30., 0.)
                    .on_press(move |s: &mut Workspace, tx: &mut Tx| {
                        let mut menu = Menu::new("Timeline snap");
                        for n in [1, 2, 4, 8] {
                            menu = menu.item(
                                format!("snap-{n}"),
                                division_label(n),
                                snap == n,
                                move |s, _| s.timeline.snap = n,
                            );
                        }
                        menu.show(s, tx);
                    }),
            )
    }

    fn scrubber(&self, axis: Axis, id: &str) -> El {
        let ticks = pulses(self.project().meter, Rhythm::Sixteenths) as i64;
        el().key(id)
            .role("slider")
            .label("Seek within song")
            .size(axis.width, RULER)
            .focusable(true)
            .cursor(Cursor::Crosshair)
            .on_drag(move |s: &mut Workspace, d, tx| {
                tx.instant();
                if d.phase == Phase::Down {
                    s.timeline.seek_origin = Some(s.transport.cursor);
                }
                if d.cancelled() {
                    if let Some(origin) = s.timeline.seek_origin.take() {
                        s.seek(origin);
                    }
                    return;
                }
                let end = axis
                    .length
                    .checked_sub(Time::new(1, ticks))
                    .unwrap_or(axis.length);
                s.seek(axis.quantize(d.x, ticks).clamp(Time::ZERO, end));
                if d.phase == Phase::Up {
                    s.timeline.seek_origin = None;
                }
            })
            .on_key(move |s: &mut Workspace, event, tx| {
                let delta = match event.key {
                    Key::Left => -1,
                    Key::Right => 1,
                    _ => return false,
                };
                tx.instant();
                let next = s
                    .transport
                    .cursor
                    .checked_add(Time::new(delta, ticks))
                    .unwrap_or(axis.length);
                s.seek(next);
                true
            })
    }

    pub(super) fn overview(&self, mut axis: Axis) -> El {
        axis.width -= 120.;
        let rows: Vec<_> = self
            .project()
            .nodes
            .iter()
            .filter(|n| n.kind == NodeKind::Oscillator)
            .collect();
        let h = 24. / rows.len().max(1) as f32;
        let mut preview = Shape::new();
        for (i, node) in rows.iter().enumerate() {
            let color = tint(self.project().branch_color(node.id)).alpha(0.68);
            for p in self
                .project()
                .placements
                .iter()
                .filter(|p| p.oscillator == node.id)
            {
                preview = preview.rect(
                    [
                        axis.x(p.start),
                        i as f32 * h,
                        (axis.x(p.duration) - 1.).max(1.),
                        (h - 1.).max(1.),
                    ],
                    color,
                );
            }
        }
        let range = self.project().loop_range;
        if range.enabled {
            preview = preview.rect(
                [
                    axis.x(range.start),
                    0.,
                    axis.x(range.end - range.start),
                    24.,
                ],
                rgb(ACCENT).alpha(0.16),
            );
            for x in [axis.x(range.start), axis.x(range.end) - 1.] {
                preview = preview.rect([x, 0., 1., 24.], rgb(ACCENT));
            }
        }
        preview = preview.rect([axis.x(self.transport.cursor), 0., 2., 24.], rgb(ACCENT));
        self.scrubber(axis, "mini")
            .absolute(axis.sidebar, 6.)
            .fill(rgb(WELL))
            .child(canvas(preview).absolute(0., 0.).size(axis.width, 24.))
    }

    pub(super) fn ruler(&self, axis: Axis) -> El {
        let mut ticks = self.scrubber(axis, "ruler").absolute(axis.sidebar, 0.);
        let stride = axis.bar_stride();
        let step = axis.x(Time::bars(stride));
        for (index, bar) in (0..axis.length.floor())
            .step_by(stride as usize)
            .enumerate()
        {
            let x = axis.x(Time::bars(bar));
            let even = index % 2 == 0;
            ticks = ticks.child(
                el().absolute(x, if even { 0. } else { 16. })
                    .size(1., if even { 24. } else { 8. })
                    .fill(rgb(if index % 4 == 0 { 0x565860 } else { LINE })),
            );
            if even {
                ticks = ticks.child(
                    mono(format!("{}", bar + 1))
                        .absolute(x + 4., 6.)
                        .font(TextStyle::new(11., 500.).mono())
                        .w(2. * step - 4.)
                        .color(rgb(if index % 4 == 0 { TEXT } else { MUTED })),
                );
            }
        }
        if self.project().loop_range.enabled {
            ticks = ticks.child(self.loop_strip(axis));
        }
        el().key("ruler-bar")
            .absolute(0., TOOLS)
            .size(axis.sidebar + axis.width, RULER)
            .fill(rgb(SURFACE))
            .child(icon(OSC, 15., rgb(MUTED)).absolute(13., 4.))
            .child(label("Oscillators").absolute(34., 5.).color(rgb(MUTED)))
            .child(ticks)
    }

    fn loop_strip(&self, axis: Axis) -> El {
        let range = self.project().loop_range;
        let width = axis.x(range.end - range.start);
        let mut strip = el()
            .absolute(axis.x(range.start), 0.)
            .size(width, 23.)
            .fill(rgb(ACCENT).alpha(0.09))
            .child(
                el().key("brace")
                    .label("Move loop")
                    .absolute(0., 0.)
                    .size(width, 9.)
                    .cursor(Cursor::Grab)
                    .child(el().w_full().h(3.).fill(rgb(ACCENT)))
                    .on_drag(move |s: &mut Workspace, d, tx| s.loop_drag(axis, Brace::Move, d, tx)),
            );
        let edge = 9_f32.min(width * 0.28);
        for (id, kind, x, points) in [
            (
                "loop-left",
                Brace::Start,
                0.,
                vec![[0., 0.], [edge, 0.], [0., 12.]],
            ),
            (
                "loop-right",
                Brace::End,
                width - edge,
                vec![[0., 0.], [edge, 0.], [edge, 12.]],
            ),
        ] {
            strip = strip.child(
                el().key(id)
                    .absolute(x, 0.)
                    .size(edge, 12.)
                    .cursor(Cursor::ResizeEw)
                    .child(canvas(Shape::new().fill(points, rgb(ACCENT))).size(edge, 12.))
                    .on_drag(move |s: &mut Workspace, d, tx| s.loop_drag(axis, kind, d, tx)),
            );
        }
        strip
    }

    fn loop_drag(&mut self, axis: Axis, kind: Brace, d: &mut Drag, tx: &mut Tx) {
        tx.instant();
        let delta = axis.snapped(d.dx);
        let mut range = self.session.project().loop_range;
        let duration = range.end - range.start;
        let step = axis.step().min(duration);
        match kind {
            Brace::Start => range.start = (range.start + delta).clamp(Time::ZERO, range.end - step),
            Brace::End => range.end = (range.end + delta).clamp(range.start + step, axis.length),
            Brace::Move => {
                range.start = (range.start + delta).clamp(Time::ZERO, axis.length - duration);
                range.end = range.start + duration;
            }
        }
        self.gesture(Command::SetLoop(range), d);
    }
}
