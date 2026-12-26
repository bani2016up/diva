//! Live Master analysis and controls share a fixed-size panel above the canvas.
use crate::{Workspace, ui::*};
use diva_engine::MasterReading;
use rune::{El, Shape, TextStyle, Tx, canvas, el};

pub(crate) const WIDTH: f32 = 600.;
pub(crate) const HEIGHT: f32 = 156.;
pub(crate) const MARGIN: f32 = 11.;

pub(crate) fn value(db: Option<f32>, precision: usize) -> String {
    match db {
        Some(f32::NEG_INFINITY) => "−∞".into(),
        Some(v) if v.is_finite() => format!("{v:.precision$}"),
        _ => "—".into(),
    }
}

fn caption(text: impl Into<String>, x: f32, y: f32) -> El {
    label(text)
        .font(TextStyle::new(11., 550.))
        .color(rgb(MUTED))
        .absolute(x, y)
}

fn scope(reading: &MasterReading) -> El {
    let mut shape = Shape::new();
    let ink = rgb(LINE);
    for line in [
        [[3., 54.], [105., 54.]],
        [[54., 3.], [54., 105.]],
        [[17., 17.], [91., 91.]],
        [[17., 91.], [91., 17.]],
    ] {
        shape = shape.stroke(line.to_vec(), 0.8, ink);
    }
    let peak = reading
        .scope
        .iter()
        .flatten()
        .copied()
        .map(f32::abs)
        .fold(0.0001, f32::max);
    for [l, r] in reading.scope {
        if l == 0. && r == 0. {
            continue;
        }
        let (l, r) = (l / peak, r / peak);
        let x = 54. + (r - l) * 24.;
        let y = 54. - (l + r) * 24.;
        shape = shape.rect([x - 1., y - 1., 2., 2.], rgb(ACCENT).alpha(0.8));
    }
    el().key("master-scope").role("img").label("Stereo image")
        .help("Stereo image · Vertical is mono. Horizontal indicates opposite polarity. Display gain follows the signal.")
        .size(108.,108.).fill(rgb(WELL)).radius(2.)
        .child(canvas(shape).absolute(0.,0.).size(108.,108.))
        .child(caption("L",7.,5.))
        .child(caption("R",94.,5.))
}

impl Workspace {
    pub fn toggle_meter(&mut self, tx: &mut Tx) {
        tx.instant();
        self.canvas.meter_open = !self.canvas.meter_open;
        if self.canvas.meter_open {
            self.dismiss_cable_inspector();
        }
    }

    pub fn master_monitor(&self, stage: El, width: f32) -> El {
        const W: f32 = WIDTH;
        let m = &self.status.programme;
        let active = m.frames > 0;
        let detail = match &self.status.device {
            None => "No audio output".to_string(),
            _ if self.status.programme_held => "Preview · resume on a clean pass".to_string(),
            Some(device) => {
                let secs = m.frames / device.rate.max(1) as u64;
                format!(
                    "{:02}:{:02}   ·   {}",
                    secs / 60,
                    secs % 60,
                    if self.status.playing {
                        "Measuring"
                    } else {
                        "Stopped"
                    }
                )
            }
        };
        let mut panel=el().key("master-meter").role("group").label("Live Master")
            .absolute(width-W-MARGIN,MARGIN).size(W,HEIGHT).fill(rgb(BAR)).radius(4.)
            .border(1.,rgb(0x505158)).shadow(6.,16.,rune::Color::BLACK.alpha(0.55))
            .on_drag(|_:&mut Workspace,_,_:&mut Tx|{})
            .child(icon(SIGNALS,16.,rgb(ACCENT)).absolute(12.,10.))
            .child(label("Live Master").absolute(35.,10.))
            .child(caption(detail,130.,11.).help("Metronome and audition are excluded. After previewing during playback, seek or restart for a clean measurement."))
            .child(button("meter-reset","Reset Master measurement").absolute(W-105.,5.).size(61.,25.)
                .fill(rgb(RAISED)).child(label("Reset")).on_press(|s:&mut Workspace,tx:&mut Tx|{
                    s.status.programme=MasterReading::default();
                    s.send_audio(crate::audio::Request::ResetMeter);
                    tx.instant();
                }))
            .child(tool("meter-close","Close Master meters (Esc)",CLOSE,false).absolute(W-37.,4.)
                .on_press(Self::toggle_meter))
            .child(
                button("master-limiter-tab", if self.canvas.limiter_open { "Show Master metering" } else { "Show Master limiter" })
                    .absolute(W - 197., 5.)
                    .size(84., 25.)
                    .fill(rgb(RAISED))
                    .child(label(if self.canvas.limiter_open { "Meters" } else { "Limiter" }))
                    .on_press(|s: &mut Workspace, tx: &mut Tx| {
                        tx.instant();
                        s.canvas.limiter_open = !s.canvas.limiter_open;
                    }),
            );
        if self.canvas.limiter_open {
            return stage.child(panel.child(self.limiter_page()));
        }
        panel = panel
            .child(scope(m).absolute(W - 120., 36.))
            .child(caption("Loudness", 14., 38.))
            .child(caption("LUFS", 120., 38.))
            .child(caption("Maximum", 182., 38.))
            .child(caption("L", 302., 38.))
            .child(caption("R", 369., 38.))
            .child(el().absolute(167., 38.).size(1., 103.).fill(rgb(LINE)));
        for (i, (name, reading)) in [
            ("Momentary", m.momentary),
            ("Short-term", m.short_term),
            ("Integrated", m.integrated),
        ]
        .into_iter()
        .enumerate()
        {
            let y = 62. + i as f32 * 29.;
            let color = if i == 2 { ACCENT } else { TEXT };
            panel = panel.child(label(name).absolute(14., y)).child(
                mono(value(reading, 1))
                    .absolute(105., y - 1.)
                    .font(TextStyle::new(14., 600.).mono())
                    .color(rgb(color)),
            );
        }
        for (i, (name, unit, values)) in [
            ("True peak", "dBTP", m.true_peak_db),
            ("Sample peak", "dBFS", m.sample_peak_db),
        ]
        .into_iter()
        .enumerate()
        {
            let y = 61. + i as f32 * 23.;
            panel = panel
                .child(label(name).absolute(182., y))
                .child(caption(unit, 417., y + 1.));
            for (j, v) in values.into_iter().enumerate() {
                panel = panel.child(
                    mono(value(active.then_some(v), 2))
                        .absolute(280. + j as f32 * 67., y)
                        .color(rgb(if v > 0. { ACCENT } else { TEXT })),
                );
            }
        }
        let balance = match m.balance {
            Some(v) if v.abs() < 0.005 => "Center".to_owned(),
            Some(v) => format!("{} {:.0}%", if v > 0. { "R" } else { "L" }, v.abs() * 100.),
            None => "—".into(),
        };
        panel = panel
            .child(el().absolute(182., 107.).size(279., 1.).fill(rgb(LINE)))
            .child(caption("Balance", 182., 121.))
            .child(mono(balance).absolute(237., 120.))
            .child(caption("Correlation", 307., 121.))
            .child(
                mono(value(m.correlation, 2))
                    .absolute(392., 120.)
                    .color(rgb(if m.correlation.is_some_and(|v| v < 0.) {
                        ACCENT
                    } else {
                        TEXT
                    })),
            );
        stage.child(panel)
    }
}
