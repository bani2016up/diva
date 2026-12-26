//! An editable capture, its measured peaks, and the same controls used by other effects.
use super::small;
use crate::{Workspace, ui::*};
use diva_domain::{Effect, Id, ImpulseResponse, Node, Param, Target};
use diva_storage::RecordingWaveform;
use rune::{El, Shape, Tx, canvas, el};
use std::ops::Range;

const PLOT_HEIGHT: f32 = 88.;

fn peaks_plot(
    wave: &RecordingWaveform,
    response: ImpulseResponse,
    region: Range<u64>,
    width: f32,
    color: rune::Color,
) -> Shape {
    let div = 52.;
    let wave_y = |value: f32| 0.5 * div - 0.46 * div * value.clamp(-1., 1.);
    let mut shape = Shape::new()
        .rect([0., div * 0.5, width, 1.], rgb(LINE))
        .rect([0., div, width, 1.], rgb(LINE));
    for n in 1..4 {
        shape = shape.rect([n as f32 * width * 0.25, 0., 1., PLOT_HEIGHT], rgb(LINE));
    }
    let columns = width.ceil() as usize;
    let step = width / columns as f32;
    let len = region.end - region.start;
    let frames_per_bin = wave.frames_per_bin;
    let mut tail = Vec::with_capacity(columns);
    for column in 0..columns {
        let start = region.start + len * column as u64 / columns as u64;
        let end = region.start + (len * (column + 1) as u64).div_ceil(columns as u64);
        let first = (start / frames_per_bin) as usize;
        let last = (end.div_ceil(frames_per_bin) as usize).min(wave.peaks.len());
        let Some(bins) = wave.peaks.get(first..last) else {
            continue;
        };
        let [lo, hi] = bins
            .iter()
            .enumerate()
            .map(|(i, bin)| {
                let frame = ((first + i) as u64 * frames_per_bin).saturating_sub(region.start);
                let gain = response.decay_gain(frame as f64 / len.saturating_sub(1).max(1) as f64);
                bin.map(|v| v * gain)
            })
            .fold([0f32; 2], |[a, b], [c, d]| [a.min(c), b.max(d)]);
        let x = column as f32 * step;
        shape = shape.rect(
            [x, wave_y(hi), step, (wave_y(lo) - wave_y(hi)).max(1.)],
            color,
        );
        let level = 20. * hi.abs().max(lo.abs()).max(0.0001).log10();
        let db_y = div + 2. + (-level / 80.).clamp(0., 1.) * (PLOT_HEIGHT - div - 4.);
        tail.push([x, db_y]);
    }
    shape.stroke(tail, 1.4, color)
}

#[derive(Clone, Copy)]
enum Field {
    Start,
    End,
    Decay,
}

impl Field {
    fn name(self) -> &'static str {
        match self {
            Self::Start => "Start",
            Self::End => "End",
            Self::Decay => "Decay",
        }
    }

    fn edit(
        self,
        view: &mut Workspace,
        node: Id,
        response: ImpulseResponse,
        rate: u32,
        frames: u64,
        tx: &mut Tx,
    ) {
        let (prompt, initial) = match self {
            Self::Start => (
                "Trim start · seconds",
                format!("{:.7}", response.start as f64 / f64::from(rate)),
            ),
            Self::End => (
                "Trim end · seconds",
                format!(
                    "{:.7}",
                    response.end.unwrap_or(frames) as f64 / f64::from(rate)
                ),
            ),
            Self::Decay => ("Tail attenuation · 0–96 dB", response.decay_db.to_string()),
        };
        view.ask(prompt, initial, tx, move |s, text, _| {
            let Some(value) = text
                .parse::<f64>()
                .ok()
                .filter(|v| v.is_finite() && *v >= 0.)
            else {
                s.notice = Some("Enter a nonnegative number.".into());
                return;
            };
            let at = (value * f64::from(rate)).round() as u64;
            let response = match self {
                Self::Start => ImpulseResponse {
                    start: at,
                    ..response
                },
                Self::End => ImpulseResponse {
                    end: (at != frames).then_some(at),
                    ..response
                },
                Self::Decay => ImpulseResponse {
                    decay_db: value,
                    ..response
                },
            };
            s.edit_impulse(node, response);
        });
    }
}

impl Workspace {
    pub(super) fn convolution_panel(&self, node: &Node, width: f32) -> El {
        let id = node.id;
        let w = width - 16.;
        let response = node.impulse_response;
        let asset = response.and_then(|ir| {
            self.project()
                .assets
                .iter()
                .find(|asset| asset.id == ir.recording)
        });
        let name = asset
            .and_then(|asset| asset.path.rsplit('/').next())
            .unwrap_or("No impulse response");
        let caption = if response.is_some() {
            "Replace…"
        } else {
            "Load IR…"
        };
        let wave = response.and_then(|ir| self.files.dependencies.waveforms.get(&ir.recording));
        let ready = response
            .zip(wave)
            .and_then(|(ir, wave)| ir.region(wave.info.frames, wave.info.sample_rate).ok());
        let mut panel = el()
            .size(width, 230.)
            .child(label(name).absolute(8., 7.).w(w - 194.).help(name))
            .child(
                button(format!("import-impulse-{id}"), caption)
                    .size(88., 26.)
                    .absolute(width - 186., 0.)
                    .fill(rgb(RAISED))
                    .child(small(caption))
                    .on_press(move |s: &mut Workspace, tx: &mut Tx| s.import_impulse(id, tx)),
            );
        if let (Some(ir), None) = (response, wave) {
            panel = panel.child(
                button(format!("locate-impulse-{id}"), "Locate original IR")
                    .size(86., 26.)
                    .absolute(width - 94., 0.)
                    .fill(rgb(RAISED))
                    .child(small("Locate…"))
                    .on_press(move |s: &mut Workspace, tx: &mut Tx| {
                        s.choose_replacement(ir.recording, tx)
                    }),
            );
        } else {
            panel = panel.child(
                button(
                    format!("audition-impulse-{id}"),
                    "Audition the trimmed and shaped response",
                )
                .size(86., 26.)
                .absolute(width - 94., 0.)
                .fill(rgb(RAISED))
                .disabled(ready.is_none())
                .opacity(if ready.is_none() { 0.45 } else { 1. })
                .child(small("Audition IR"))
                .on_press(move |s: &mut Workspace, tx: &mut Tx| {
                    tx.instant();
                    s.audition_impulse(id);
                }),
            );
        }

        let mut graph = el()
            .absolute(8., 34.)
            .size(w, PLOT_HEIGHT)
            .fill(rgb(WELL))
            .clip_soft(2.);
        if let (Some(ir), Some(wave)) = (response, wave) {
            let rate = wave.info.sample_rate;
            let frames = wave.info.frames;
            if let Some(region) = ready {
                let retained = (region.end - region.start) as f64 / f64::from(rate);
                let color = self.target_tint(Target::Node(id, Param::ConvolutionMix));
                let title = format!("Impulse response · {retained:.3} s");
                let key = format!("impulse-response-{id}");
                let plot = rune::memo(
                    format!("impulse-shape-{id}"),
                    (
                        ir.recording,
                        region.start,
                        region.end,
                        ir.decay_db.to_bits(),
                        w.to_bits(),
                        self.project().branch_color(id),
                    ),
                    || {
                        canvas(peaks_plot(wave, ir, region, w, color))
                            .size(w, PLOT_HEIGHT)
                            .inert()
                    },
                );
                graph = graph
                    .key(key)
                    .role("img")
                    .label(&title)
                    .help("Captured peaks and decay-shaped tail, 0 to −80 dBFS")
                    .child(plot);
                let layout = match wave.info.layout {
                    diva_engine::Layout::Mono => "Mono",
                    diva_engine::Layout::Stereo => "Stereo",
                };
                panel = panel.child(
                    small(format!("{retained:.3} s response · {layout} · {rate} Hz"))
                        .absolute(8., 126.)
                        .color(rgb(MUTED)),
                );
            } else {
                graph = graph.center().child(small("Adjust the response region"));
            }
            let length = f64::from(rate);
            let readings = [
                (Field::Start, format!("{:.4} s", ir.start as f64 / length)),
                (
                    Field::End,
                    format!("{:.4} s", ir.end.unwrap_or(frames) as f64 / length),
                ),
                (Field::Decay, format!("−{:.1} dB", ir.decay_db)),
            ];
            let step = w / 3.;
            for (i, (field, reading)) in readings.into_iter().enumerate() {
                let name = field.name();
                let text = format!("{name} · {reading}");
                panel = panel.child(
                    button(format!("impulse-{name}-{id}"), &text)
                        .size(step - 5., 25.)
                        .absolute(8. + step * i as f32, 146.)
                        .fill(rgb(RAISED))
                        .child(small(text))
                        .on_press(move |s: &mut Workspace, tx: &mut Tx| {
                            field.edit(s, id, ir, rate, frames, tx)
                        }),
                );
            }
        } else {
            let text = if asset.is_some() {
                "Impulse response unavailable"
            } else {
                "Load a mono or stereo WAV or FLAC"
            };
            graph = graph.center().child(small(text).color(rgb(MUTED)));
        }
        let latency = self.status.device.as_ref().map_or_else(
            || "128 frames latency".into(),
            |device| format!("128 frames · {:.2} ms", 128_000. / f64::from(device.rate)),
        );
        panel = panel
            .child(
                small(latency)
                    .absolute(width - 130., 126.)
                    .color(rgb(MUTED)),
            )
            .child(graph);
        let step = w / Effect::ConvolutionReverb.params().len() as f32;
        for (i, &key) in Effect::ConvolutionReverb.params().iter().enumerate() {
            panel = panel.child(
                self.dial(Target::Node(id, key), step - 3.)
                    .absolute(8. + i as f32 * step, 177.),
            );
        }
        panel
    }
}
