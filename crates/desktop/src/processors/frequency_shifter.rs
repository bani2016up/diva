use super::small;
use crate::{Workspace, controls::parameter_value, ui::*};
use diva_domain::{Id, Param, Target, frequency_shift_offsets};
use rune::{El, el};

impl Workspace {
    pub(super) fn shift_response(&self, id: Id, [w, h]: [f32; 2], color: rune::Color) -> El {
        let value = |key| self.value(Target::Node(id, key));
        let [left, right] = frequency_shift_offsets(
            value(Param::ShiftHz),
            value(Param::ShiftFine),
            value(Param::ShiftStereo),
        );
        let label = |hz: f64| {
            let text = parameter_value(Param::ShiftHz, hz);
            if hz > 0. {
                format!("up {text}")
            } else if hz < 0. {
                format!("down {text}")
            } else {
                "unchanged".into()
            }
        };
        let direction = format!("Left {}, right {}", label(left), label(right));
        let entry = |prefix: &str, hz: f64| {
            let reading = parameter_value(Param::ShiftHz, hz);
            small(format!("{prefix} {reading}")).color(color)
        };
        let panel = el()
            .size(w, h)
            .clip_soft(2.)
            .fill(rgb(WELL))
            .label(&direction)
            .help(&direction);
        if left == right {
            let sign = if left > 0. {
                "↑"
            } else if left < 0. {
                "↓"
            } else {
                "="
            };
            panel.center().child(entry(sign, left))
        } else {
            panel
                .child(entry("L", left).absolute(4., h * 0.5 - 13.))
                .child(entry("R", right).absolute(4., h * 0.5 + 2.))
        }
    }
}
