use super::small;
use crate::{Workspace, ui::*};
use diva_domain::{Effect, Id, RhythmParameters, Target};
use diva_engine::rhythm_gains;
use rune::{El, LineCap, Shape, canvas, el};

impl Workspace {
    pub(super) fn rhythm_envelopes(
        &self,
        id: Id,
        effect: Effect,
        keys: RhythmParameters,
        w: f32,
        h: f32,
    ) -> El {
        let value = |key| self.value(Target::Node(id, key));
        let phase = value(keys.phase) / 360.;
        let shape = value(keys.waveform);
        let smoothness = value(keys.smoothness);
        let depth = value(keys.depth);
        let lane = (h - 1.) / 2.;
        let mut panel = el()
            .size(w, h)
            .clip_soft(2.)
            .fill(rgb(WELL))
            .role("group")
            .label("Gain envelopes over one cycle");
        for (i, label, name, color) in [
            (0, "L", "Left channel gain envelope", rgb(ACCENT)),
            (1, "R", "Right channel gain envelope", rgb(MODULATION)),
        ] {
            let top = i as f32 * (lane + 1.);
            let plot_width = w - 19.;
            let scale = (lane - 4.) / std::f32::consts::SQRT_2;
            let unity = lane - 2. - scale;
            let points = (0..=160)
                .map(|n| {
                    let x = f64::from(n) / 160.;
                    let gains = rhythm_gains(effect, phase + x, shape, smoothness, depth);
                    [x as f32 * plot_width, lane - 2. - gains[i] * scale]
                })
                .collect::<Vec<_>>();
            let plot = Shape::new()
                .line(
                    [0., unity],
                    [plot_width, unity],
                    0.6,
                    LineCap::Butt,
                    rgb(LINE),
                )
                .stroke(points, 1.4, color);
            panel = panel
                .child(
                    small(label)
                        .color(color)
                        .absolute(4., top + (lane - 14.) * 0.5),
                )
                .child(
                    canvas(plot)
                        .key(format!("rhythm-envelope-{id}-{label}"))
                        .role("img")
                        .label(name)
                        .help(format!("{name} · one cycle · horizontal line at unity"))
                        .absolute(16., top)
                        .size(plot_width, lane),
                );
        }
        panel
    }
}
