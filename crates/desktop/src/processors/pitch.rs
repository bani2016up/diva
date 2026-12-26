use super::small;
use crate::{Workspace, ui::*};
use rune::{El, col, el};

impl Workspace {
    pub(super) fn pitch_latency(&self, width: f32, height: f32) -> El {
        let rate = self
            .status
            .device
            .as_ref()
            .map(|device| device.rate)
            .filter(|&rate| rate > 0)
            .unwrap_or(48_000);
        let frames = diva_engine::pitch_shifter_latency(rate);
        let milliseconds = frames as f64 * 1000. / f64::from(rate);
        let label = format!(
            "Pitch processing latency · {frames} frames · {milliseconds:.1} ms at {rate} Hz"
        );
        el().size(width, height)
            .fill(rgb(WELL))
            .radius(2.)
            .center()
            .label(&label)
            .help(label)
            .child(
                col()
                    .gap(2.)
                    .child(small("Latency").color(rgb(MUTED)))
                    .child(mono(format!("{milliseconds:.1} ms"))),
            )
    }
}
