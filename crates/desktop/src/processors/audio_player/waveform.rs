use super::{WAVE_HEIGHT, nanos};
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
    pub(crate) fn recording_span(&self, node: &Node, clip: &AudioPlacement) -> f64 {
        let (num, den) = self
            .project()
            .recording_bar_ratio(node, clip.recording)
            .expect("validated recording tempo");
        clip.duration.as_f64() * (num as f64 / den as f64)
    }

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

    /// The timeline samples the peak bins for the loop, starting at the
    /// placement phase. A pixel covering many turns needs just one summary.
    pub(crate) fn loop_waveform(
        &self,
        key: String,
        take: Id,
        color: Option<u8>,
        [w, h]: [f32; 2],
        seconds: Range<f64>,
        cycle: diva_domain::AudioLoop,
    ) -> El {
        let Some(wave) = self.files.dependencies.waveforms.get(&take) else {
            return el();
        };
        if cycle.end > wave.info.frames
            || cycle.start >= cycle.end
            || w <= 0.
            || seconds.end <= seconds.start
        {
            return el();
        }
        rune::memo(
            key,
            (
                take,
                color,
                w.to_bits(),
                h.to_bits(),
                seconds.start.to_bits(),
                seconds.end.to_bits(),
                (cycle.start, cycle.end),
            ),
            || {
                let rate = f64::from(wave.info.sample_rate);
                let bin = wave.frames_per_bin as f64;
                let period = (cycle.end - cycle.start) as f64;
                let origin = cycle.start as f64;
                let columns = w.ceil().min(32768.) as usize;
                let stride = w / columns as f32;
                let step = (seconds.end - seconds.start) * rate / columns as f64;
                let phase = (seconds.start * rate).rem_euclid(period);
                let tint = tint(color);
                let y = |sample: f32| h * 0.5 - sample.clamp(-1., 1.) * (h * 0.46);
                let merge = |[a, b]: [f32; 2], [c, d]: [f32; 2]| [a.min(c), b.max(d)];
                let peaks = |a: f64, b: f64| {
                    let first = ((origin + a) / bin).floor() as usize;
                    let last = (((origin + b) / bin).ceil() as usize).min(wave.peaks.len());
                    wave.peaks
                        .get(first..last)
                        .and_then(|s| s.iter().copied().reduce(merge))
                        .unwrap_or([0.; 2])
                };
                let full = (step >= period).then(|| peaks(0., period));
                let mut shape = Shape::with_capacity(columns);
                for i in 0..columns {
                    let a = (phase + i as f64 * step).rem_euclid(period);
                    let b = a + step;
                    let [lo, hi] = full.unwrap_or_else(|| {
                        if b > period {
                            merge(peaks(a, period), peaks(0., b - period))
                        } else {
                            peaks(a, b)
                        }
                    });
                    if b >= period && period >= step * 6. {
                        shape = shape.rect([i as f32 * stride, 0., 1., h], tint.alpha(0.45));
                    }
                    shape = shape.rect(
                        [i as f32 * stride, y(hi), stride, (y(lo) - y(hi)).max(1.)],
                        tint,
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
        let h = WAVE_HEIGHT;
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
        let info = self.files.dependencies.waveforms[&take].info;
        let rate = f64::from(info.sample_rate);
        let x = |s: f64| w * (s / seconds).clamp(0., 1.) as f32;
        let cycle = node.active_loop(take).filter(|r| r.end <= info.frames);
        let mut origin = cycle.map_or(0., |r| r.start as f64 / rate);
        if let Some(warp) = node.active_warp(take) {
            origin = warp.first_frame(cycle) as f64 / rate;
            let marker = warp.first_beat as f64 / rate;
            view = view.child(
                el().key(format!("warp-marker-{id}"))
                    .absolute(x(marker).min(w - 2.), 0.)
                    .size(2., h)
                    .fill(rgb(ACCENT))
                    .inert(),
            );
        }
        let (start, end, key) = if let Some(r) = cycle {
            (r.start as f64 / rate, r.end as f64 / rate, "loop-region")
        } else if let Some(p) = p {
            let start = origin + p.offset_seconds();
            (start, start + self.recording_span(node, p), "source-region")
        } else {
            return view;
        };
        let a = x(start).min(w - 1.);
        let b = x(end);
        let marker = tint(color);
        view = view.child(
            el().key(format!("{key}-{id}"))
                .absolute(a, 0.)
                .size((b - a).max(1.), h)
                .fill(marker.alpha(0.18))
                .border(1., marker)
                .inert(),
        );
        let Some(p) = p else {
            return view;
        };
        let placement = p.id;
        let (left, right) = if cycle.is_some() {
            let phase = (origin - start + p.offset_seconds()).rem_euclid(end - start);
            view = view.child(
                el().key(format!("loop-phase-{id}"))
                    .absolute(x(start + phase).min(w - 1.), 0.)
                    .size(1., h)
                    .fill(rgb(TEXT))
                    .inert(),
            );
            (start, (end - 1. / rate).max(start))
        } else {
            (origin, ((info.frames - 1) as f64 / rate).max(origin))
        };
        view.cursor(Cursor::Crosshair)
            .help("Drag to set the source offset")
            .on_drag(move |s: &mut Workspace, d, tx| {
                tx.instant();
                let offset = (f64::from(d.x / d.w) * seconds).clamp(left, right) - origin;
                let offset = if offset < 0. {
                    offset + end - start
                } else {
                    offset
                };
                if let Some(value) = nanos(offset) {
                    s.gesture(Command::SetRecordingOffset(placement, value), d);
                }
            })
    }
}
