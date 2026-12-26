//! All markers are native frame boundaries. The region and loop end at their first excluded frame.
mod fields;
use crate::{Workspace, processors::small, ui::*};
use diva_domain::{Command, Id, SampleLayer, SampleLoop};
use diva_engine::RecordingInfo;
use rune::{Cursor, El, Tx, col, el};

fn set_loop(layer: &mut SampleLayer, start: u64, end: u64) {
    let fade = layer.loop_range.map_or(0, |r| r.crossfade);
    layer.loop_range = Some(SampleLoop {
        start,
        end,
        crossfade: fade.min((end - start) / 2),
    });
}

fn set_region(layer: &mut SampleLayer, start: u64, end: u64) {
    layer.start = start;
    layer.end = end;
    if let Some(r) = layer.loop_range {
        let a = start.max(r.start);
        let b = end.min(r.end);
        if a < b {
            set_loop(layer, a, b)
        } else {
            set_loop(layer, start, end)
        }
    }
}

impl Workspace {
    pub(super) fn region_editor(&self, body: El, id: Id, layer: &SampleLayer, w: f32) -> El {
        let Some(wave) = self.files.dependencies.waveforms.get(&layer.recording) else {
            return body.child(
                col()
                    .key(format!("sampler-missing-{id}"))
                    .absolute(8., 68.)
                    .size(w - 16., 126.)
                    .center()
                    .gap(6.)
                    .fill(rgb(WELL))
                    .child(label("Recording unavailable"))
                    .child(
                        small("Locate it in Dependencies or replace this layer’s recording.")
                            .color(rgb(MUTED)),
                    )
                    .child(
                        small(format!(
                            "Stored region · {}–{} frames",
                            layer.start, layer.end
                        ))
                        .color(rgb(MUTED)),
                    ),
            );
        };
        let info = wave.info;
        let frames = info.frames;
        let layer_id = layer.id;
        let hint = if layer.valid_region(frames) {
            format!(
                "{} Hz · {frames} frames · Drag a region · Shift-drag a loop",
                info.sample_rate
            )
        } else {
            format!("Region outside {frames} frames · Drag or restore Full range")
        };
        let body = body
            .child(small(hint).absolute(8., 69.).w(w - 108.).color(rgb(MUTED)))
            .child(
                button(
                    format!("sampler-full-{id}"),
                    "Restore the full recording region",
                )
                .absolute(w - 96., 66.)
                .size(88., 19.)
                .fill(rgb(RAISED))
                .child(small("Full range"))
                .on_press(move |s: &mut Workspace, tx: &mut Tx| {
                    tx.instant();
                    if let Some(mut draft) = s.sample_layer(id, layer_id) {
                        set_region(&mut draft, 0, frames);
                        s.apply(Command::EditSampleLayer(id, draft, None));
                    }
                }),
            )
            .child(
                self.layer_waveform(id, layer, info, w - 16.)
                    .absolute(8., 89.),
            );
        if layer.valid_region(frames) {
            fields::controls(body, id, layer, frames, w)
        } else {
            body.child(
                small("Choose a valid region to edit the frame markers.")
                    .absolute(8., 169.)
                    .color(rgb(MUTED)),
            )
        }
    }

    fn layer_waveform(&self, id: Id, layer: &SampleLayer, info: RecordingInfo, w: f32) -> El {
        let color = self.project().branch_color(id);
        let frames = info.frames;
        let h = 65.;
        let seconds = frames as f64 / f64::from(info.sample_rate);
        let mut view = el()
            .key(format!("sampler-wave-{id}"))
            .size(w, h)
            .clip_soft(2.)
            .fill(rgb(WELL))
            .child(el().absolute(0., h / 2.).size(w, 1.).fill(rgb(LINE)))
            .child(self.waveform(
                format!("layer-wave-{id}"),
                layer.recording,
                color,
                [w, h],
                0.0..seconds,
            ));
        let x = |frame: u64| w * (frame.min(frames) as f64 / frames as f64) as f32;
        if layer.valid_region(frames) {
            let a = x(layer.start).min(w - 1.);
            let b = x(layer.end);
            let marker = tint(color);
            view = view.child(
                el().key(format!("sampler-region-{id}"))
                    .absolute(a, 0.)
                    .size((b - a).max(1.), h)
                    .fill(marker.alpha(0.16))
                    .border(1., marker)
                    .inert(),
            );
            if let Some(range) = layer.loop_range {
                let a = x(range.start).min(w - 1.);
                let b = x(range.end);
                let mut overlay = el()
                    .key(format!("sampler-loop-range-{id}"))
                    .absolute(a, 5.)
                    .size((b - a).max(1.), h - 10.)
                    .inert()
                    .fill(rgb(ACCENT).alpha(0.13))
                    .border(1., rgb(ACCENT))
                    .clip_soft(0.);
                if range.crossfade > 0 {
                    let width = x(range.crossfade).max(1.);
                    for left in [0., (b - a - width).max(0.)] {
                        overlay = overlay.child(
                            el().absolute(left, 0.)
                                .size(width, h - 10.)
                                .fill(rgb(ACCENT).alpha(0.22)),
                        );
                    }
                }
                view = view.child(overlay);
            }
        }
        let layer_id = layer.id;
        view.cursor(Cursor::Crosshair)
            .help("Drag to select a region. Shift-drag inside it to set a loop.")
            .on_drag(move |s: &mut Workspace, d, tx| {
                tx.instant();
                let Some(mut draft) = s.sample_layer(id, layer_id) else {
                    return;
                };
                if (d.x - d.start_x).abs() > 0.5 {
                    let looping = d.press_mods().shift && draft.valid_region(frames);
                    let (lo, hi) = if looping {
                        (draft.start, draft.end)
                    } else {
                        (0, frames)
                    };
                    let frame = |at: f32| (f64::from(at / d.w) * frames as f64).round() as u64;
                    let a = frame(d.start_x.min(d.x)).clamp(lo, hi - 1);
                    let b = frame(d.start_x.max(d.x)).clamp(a + 1, hi);
                    if looping {
                        set_loop(&mut draft, a, b);
                    } else {
                        set_region(&mut draft, a, b);
                    }
                }
                s.gesture(Command::EditSampleLayer(id, draft, None), d);
            })
    }
}
