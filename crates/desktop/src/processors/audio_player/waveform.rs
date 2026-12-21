use super::nanos;
use crate::{Workspace, ui::*};
use diva_domain::{AudioPlacement, Command, Id, Node};
use rune::{Cursor, El, Shape, canvas, el};
use std::ops::Range;

impl Workspace {
    /// The node and arrangement project the same immutable min/max envelope.
    /// Keep the end of a window beyond the file blank.
    pub(crate) fn waveform(
        &self,
        key: String,
        take: Id,
        color: Option<u8>,
        size: [f32; 2],
        seconds: Range<f64>,
    ) -> El {
        let [w, h] = size;
        let Some(wave) = self.files.dependencies.waveforms.get(&take) else {
            return el();
        };
        rune::memo(
            key,
            (
                take,
                color,
                w.to_bits(),
                h.to_bits(),
                seconds.start.to_bits(),
                seconds.end.to_bits(),
            ),
            || {
                let rate = f64::from(wave.info.sample_rate);
                let bin = wave.frames_per_bin as f64;
                let first = (seconds.start * rate / bin) as usize;
                let length = seconds.end - seconds.start;
                let x = |time: f64| (((time - seconds.start) / length).clamp(0., 1.) as f32) * w;
                let y = |sample: f32| h * 0.5 - sample.clamp(-1., 1.) * (h * 0.46);
                let mut shape = Shape::new();
                for (i, &[lo, hi]) in wave.peaks.iter().enumerate().skip(first) {
                    let start = (i as f64 * bin / rate).max(seconds.start);
                    if start >= seconds.end {
                        break;
                    }
                    // Compare in seconds before giving a visible bin its minimum width.
                    // Converting an exact EOF offset to frames can round down.
                    let end = ((i + 1) as f64 * bin).min(wave.info.frames as f64) / rate;
                    if end <= start {
                        continue;
                    }
                    let left = x(start);
                    let right = x(end);
                    shape = shape.rect(
                        [left, y(hi), (right - left).max(1.), (y(lo) - y(hi)).max(1.)],
                        tint(color),
                    );
                }
                canvas(shape).absolute(0., 0.).size(w, h).inert()
            },
        )
    }

    pub(super) fn source_region(
        &self,
        node: &Node,
        take: Id,
        p: Option<&AudioPlacement>,
        w: f32,
        seconds: f64,
    ) -> El {
        let id = node.id;
        let color = self.project().branch_color(id);
        let h = 82.;
        let mut view = el()
            .key(format!("waveform-{id}"))
            .size(w, h)
            .fill(rgb(WELL))
            .clip_soft(2.)
            .child(el().absolute(0., h / 2.).size(w, 1.).fill(rgb(LINE)))
            .child(self.waveform(
                format!("source-wave-{id}"),
                take,
                color,
                [w, h],
                0.0..seconds,
            ));
        let Some(p) = p else { return view };
        let placement = p.id;
        let start = p.offset_seconds();
        let end = start + p.duration.as_f64() * self.project().seconds_per_bar();
        let x = |s: f64| w * (s / seconds).clamp(0., 1.) as f32;
        let a = x(start).min(w - 1.);
        let b = x(end);
        let marker = tint(color);
        view = view.child(
            el().key(format!("source-region-{id}"))
                .absolute(a, 0.)
                .size((b - a).max(1.), h)
                .fill(marker.alpha(0.18))
                .border(1., marker)
                .inert(),
        );
        let info = self.files.dependencies.waveforms[&take].info;
        let last = (info.frames - 1) as f64 / f64::from(info.sample_rate);
        view.cursor(Cursor::Crosshair)
            .help("Drag to set the source offset")
            .on_drag(move |s: &mut Workspace, d, tx| {
                tx.instant();
                let offset = (f64::from(d.x / d.w) * seconds).clamp(0., last);
                if let Some(value) = nanos(offset) {
                    s.gesture(Command::SetRecordingOffset(placement, value), d);
                }
            })
    }
}
