use super::nanos;
use crate::{Workspace, ui::*};
use diva_domain::{AudioPlacement, Command, Id, Node};
use rune::{Cursor, El, Shape, canvas, el};
use std::ops::Range;

fn waveform_shape(
    wave: &diva_storage::RecordingWaveform,
    color: Option<u8>,
    [w, h]: [f32; 2],
    seconds: Range<f64>,
) -> Shape {
    let rate = f64::from(wave.info.sample_rate);
    // Compare the exclusive end in seconds before converting to bins.
    // The exact end of a 216-frame file at 24 kHz rounds down in frames.
    let end = seconds.end.min(wave.info.frames as f64 / rate);
    if end <= seconds.start || w <= 0. {
        return Shape::new();
    }
    let bin = wave.frames_per_bin as f64;
    let position = |time: f64| {
        let raw = time * rate / bin;
        // Restore an exact boundary only if it round-trips to the same time.
        let nearest = raw.round();
        let value = if nearest * bin / rate == time {
            nearest
        } else {
            raw
        };
        value.min(wave.peaks.len() as f64)
    };
    let first = position(seconds.start);
    let last = position(end);
    if first >= last {
        return Shape::new();
    }
    let width = (end - seconds.start) / (seconds.end - seconds.start) * f64::from(w);
    let step = (last - first) / width;
    let columns = width.ceil() as usize;
    let bins = last.ceil() as usize - first as usize;
    let mut shape = Shape::with_capacity(columns.min(bins));
    let y = |sample: f32| h * 0.5 - sample.clamp(-1., 1.) * (h * 0.46);
    let tint = tint(color);
    for i in 0..columns.min(bins) {
        let (left, width, [lo, hi]) = if bins > columns {
            // Compress every bin touching this column, including short transients
            // and bins straddling a column boundary.
            let start = (first + i as f64 * step).min(last) as usize;
            let stop = if i + 1 == columns {
                last.ceil() as usize
            } else {
                (first + (i + 1) as f64 * step).min(last).ceil() as usize
            };
            let peaks = &wave.peaks[start..stop];
            let peak = peaks
                .iter()
                .copied()
                .reduce(|[a, b], [c, d]| [a.min(c), b.max(d)]);
            let Some(peak) = peak else { break };
            (i as f32, (w - i as f32).min(1.), peak)
        } else {
            // At high zoom retain the original width and position of each bin.
            let index = first as usize + i;
            let left = ((index as f64 - first) / step).max(0.) as f32;
            let right = (((index + 1) as f64).min(last) - first) / step;
            (left, (right as f32 - left).max(1.), wave.peaks[index])
        };
        shape = shape.rect([left, y(hi), width, (y(lo) - y(hi)).max(1.)], tint);
    }
    shape
}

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
                let shape = waveform_shape(wave, color, size, seconds);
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
