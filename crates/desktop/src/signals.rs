//! Signal displays read immutable engine snapshots. Master controls edit the project.

mod display;
mod inspector;
mod limiter;
pub(crate) mod master;

use crate::{Workspace, ui::*};
use diva_domain::{Connection, Id, Param, Target};
use diva_engine::MeterReading;
use rune::{Color, El, Shape, TextStyle, Tx, canvas, el};

pub fn peak(reading: &MeterReading) -> f32 {
    reading.peak_db[0].max(reading.peak_db[1])
}

pub fn db(value: f32) -> String {
    if value == f32::NEG_INFINITY {
        "−∞ dB".into()
    } else if value.is_finite() {
        format!("{value:.1} dB")
    } else {
        "—".into()
    }
}

pub fn trace(data: &[f32], width: f32, height: f32, color: Color, scale: f32) -> El {
    let panel = el().size(width, height).clip_soft(2.).fill(rgb(WELL));
    let mut shape = Shape::new();
    for x in 1..8 {
        shape = shape.rect([x as f32 * width / 8., 0., 0.7, height], rgb(0x24252a));
    }
    for y in 1..4 {
        shape = shape.rect([0., y as f32 * height / 4., width, 0.7], rgb(0x24252a));
    }
    let mut panel = panel;
    if data.is_empty() {
        panel = panel.center().child(mono("—").color(rgb(MUTED)));
    } else {
        let bins = (width * 1.5).ceil() as usize;
        let y = |v: f32| height * (0.5 - 0.44 * (v / scale).clamp(-1., 1.));
        let mut line = Vec::with_capacity(bins * 2);
        // Preserve transients under horizontal compression by keeping each bucket's min and max.
        for n in 0..bins {
            let start = n * data.len() / bins;
            let end = ((n + 1) * data.len() / bins).max(start + 1);
            let slice = &data[start..end];
            let x = (n as f32 + 0.5) * width / bins as f32;
            let min = slice.iter().copied().fold(f32::INFINITY, f32::min);
            let max = slice.iter().copied().fold(f32::NEG_INFINITY, f32::max);
            line.push([x, y(min)]);
            if min != max {
                line.push([x, y(max)]);
            }
        }
        shape = shape.stroke(line, 1., color);
    }
    panel.child(canvas(shape).absolute(0., 0.).size(width, height))
}

fn spectrum(reading: Option<&MeterReading>, w: f32, h: f32, color: Color, detailed: bool) -> El {
    let labels = detailed || w > 140.;
    let footer = if labels { 15. } else { 0. };
    let inset = if detailed { 28. } else { 0. };
    let width = w - inset;
    let height = h - footer;
    let mut plot = el().size(w, h).clip_soft(2.).fill(rgb(WELL));
    let mut shape = Shape::new();
    let x = |frequency: f32| inset + width * (frequency / 20.).log10() / 3.;
    let y = |db: f32| height * (1. - ((db + 90.) / 96.).clamp(0., 1.));
    let legend = |v: &str| {
        mono(v)
            .font(TextStyle::new(9., 500.).mono())
            .color(rgb(MUTED))
    };
    for (hz, name) in [
        (20., "20"),
        (100., "100"),
        (1000., "1k"),
        (10000., "10k"),
        (20000., "20k"),
    ] {
        shape = shape.rect([x(hz), 0., 0.8, height], rgb(0x33343a));
        if labels {
            // Reserve the right-aligned 20 kHz label even at Master width.
            let right = if name == "10k" { w - 40. } else { w - 18. };
            let label_x = (x(hz) - 8.).clamp(inset, right);
            let prefix = if detailed { "inspection" } else { "master" };
            plot = plot.child(
                legend(name)
                    .key(format!("{prefix}-frequency-{name}"))
                    .absolute(label_x, h - 13.),
            );
        }
    }
    for value in [0., -24., -48., -72.] {
        shape = shape.rect([inset, y(value), width, 0.7], rgb(0x33343a));
        if detailed {
            plot = plot.child(legend(&format!("{value:.0}")).absolute(3., y(value) - 4.));
        }
    }
    if let Some(data) = reading
        .map(|r| &r.spectrum_db)
        .filter(|data| data.len() > 1)
    {
        let curve: Vec<_> = data
            .iter()
            .enumerate()
            .map(|(i, db)| [inset + i as f32 * width / (data.len() - 1) as f32, y(*db)])
            .collect();
        let mut fill = curve.clone();
        fill.extend([[w, height], [inset, height]]);
        shape = shape
            .fill(fill, color.alpha(0.23))
            .stroke(curve, 1.3, color);
    } else {
        plot = plot.center().child(legend(if detailed {
            "Spectrum unavailable"
        } else {
            "—"
        }));
    }
    plot.child(canvas(shape).absolute(0., 0.).size(w, h))
}

fn level_meter(side: &str, level: Option<f32>, w: f32) -> El {
    let value = level.map(db).unwrap_or_else(|| "—".into());
    let mut shape = Shape::new();
    let total = 24;
    let segment = (w - 84.) / total as f32;
    for i in 0..total {
        let threshold = -60. + i as f32 * 60. / (total - 1) as f32;
        let color = if level.is_some_and(|db| db >= threshold) {
            if threshold > -6. {
                rgb(ACCENT)
            } else {
                rgb(NEUTRAL)
            }
        } else {
            rgb(LINE)
        };
        shape = shape.rect([i as f32 * segment, 0., (segment - 1.).max(1.), 7.], color);
    }
    el().size(w, 16.)
        .child(mono(side).absolute(0., 0.).color(rgb(MUTED)))
        .child(canvas(shape).absolute(16., 4.).size(w - 84., 7.))
        .child(
            mono(value)
                .absolute(w - 63., 1.)
                .font(TextStyle::new(10., 500.).mono()),
        )
}

impl Workspace {
    pub fn clear_clip(&mut self) {
        self.send_audio(crate::audio::Request::ResetClip);
        self.clear_clip_display();
    }

    pub fn clear_clip_display(&mut self) {
        self.status.master.clip = [false; 2];
        for reading in self.status.signals.values_mut() {
            reading.clip = [false; 2];
        }
    }

    fn clip_latch(&self, key: &str, reading: Option<&MeterReading>) -> El {
        let clipped = reading.is_some_and(|r| r.clip.iter().any(|v| *v));
        let title = "Reset clip latch";
        let reset = if clipped {
            bright_button(key, title, rgb(0xff604f))
        } else {
            button(key, title).fill(rgb(RAISED))
        };
        reset
            .size(40., 18.)
            .child(
                label("CLIP")
                    .font(TextStyle::new(10., 600.))
                    .color(rgb(if clipped { WELL } else { MUTED })),
            )
            .on_press(|s: &mut Workspace| s.clear_clip())
    }

    pub fn instrument_trace(&self, id: Id) -> El {
        let cable = self.project().connections.iter().find(|e| e.from == id);
        let reading = cable.and_then(|e| self.status.signals.get(&e.id));
        let signal = reading.map(|r| r.waveform.as_slice()).unwrap_or_default();
        let title = if let Some(edge) = cable {
            format!("Post-send waveform · {}", self.route_title(edge.id))
        } else {
            "Connect an output to monitor its waveform.".into()
        };
        let peak = signal.iter().map(|sample| sample.abs()).fold(0., f32::max);
        // Keep the oscilloscope readable across banks. Never amplify incoming silence or the audio.
        let gain = if peak < 0.001 {
            1
        } else {
            [32, 16, 8, 4, 2]
                .into_iter()
                .find(|factor| peak * *factor as f32 <= 1.)
                .unwrap_or(1)
        };
        let mut view = trace(
            signal,
            242.,
            55.,
            tint(self.project().branch_color(id)),
            1. / gain as f32,
        )
        .help(title);
        if gain > 1 {
            view = view.child(
                el().key(format!("wave-scale-{id}"))
                    .absolute(211., 2.)
                    .size(29., 14.)
                    .fill(rgb(WELL).alpha(0.86))
                    .radius(2.)
                    .center()
                    .help("Waveform display magnification")
                    .child(
                        mono(format!("×{gain}"))
                            .color(rgb(MUTED))
                            .font(TextStyle::new(9., 500.).mono()),
                    ),
            );
        }
        view
    }

    pub fn master_levels(&self, mut body: El, id: Id, w: f32, incoming: &[&Connection]) -> El {
        let reading = self.status.device.as_ref().map(|_| &self.status.master);
        let color = self.target_tint(Target::Node(id, Param::Volume));
        body = body
            .child(
                spectrum(reading, w - 16., 76., color, false)
                    .absolute(8., 34.)
                    .key("open-master-meter")
                    .role("button")
                    .label("Master meters")
                    .help("Log frequency in Hz · magnitude in dBFS · Click for Master meters")
                    .cursor(rune::Cursor::Pointer)
                    .on_press(Self::toggle_meter),
            )
            .child(
                self.clip_latch("master-clip", reading)
                    .absolute(w - 74., 5.),
            );
        for (i, key) in ["L", "R"].iter().enumerate() {
            body = body.child(
                level_meter(key, reading.map(|r| r.peak_db[i]), w - 16.)
                    .absolute(8., 113. + i as f32 * 16.),
            );
        }
        for (i, edge) in incoming.iter().enumerate() {
            let name = crate::canvas::source_title(self.project(), edge.from, edge.port);
            let cable = edge.id;
            let color = tint(self.project().connection_color(cable));
            body = body.child(
                button(format!("master-input-{cable}"), &name)
                    .absolute(7., 185. + i as f32 * 24.)
                    .size(w - 14., 23.)
                    .child(label(name).absolute(4., 4.).w(w - 40.).color(color))
                    .child(icon(NEXT, 14., rgb(MUTED)).absolute(w - 33., 5.))
                    .on_press(move |s: &mut Workspace, tx: &mut Tx| {
                        tx.instant();
                        s.inspect(Some(cable));
                    }),
            );
        }
        body
    }
}
