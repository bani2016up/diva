//! The arrangement shares one horizontal musical axis across the ruler, rows and overview.

mod automation;
mod edit;
mod ruler;
mod tracks;

use crate::{Workspace, layout::Layout, transport::TransportPosition, ui::*};
use diva_domain::{Id, Time};
use rune::{El, ScrollSpec, col, el};
use std::collections::HashMap;

pub struct Timeline {
    passages: automation::passage::Passages,
    snap: u8,
    bend: Option<automation::Bend>,
    pub(crate) recording: HashMap<Id, Id>,
    seek_origin: Option<TransportPosition>,
    range: Option<edit::Range>,
    edit: Option<edit::Edit>,
}

impl Default for Timeline {
    fn default() -> Self {
        Self {
            passages: Default::default(),
            snap: 4,
            bend: None,
            recording: HashMap::new(),
            seek_origin: None,
            range: None,
            edit: None,
        }
    }
}

const TOOLS: f32 = 36.;
const RULER: f32 = 24.;
const CURVE: f32 = 64.;

#[derive(Clone, Copy)]
struct Axis {
    sidebar: f32,
    width: f32,
    length: Time,
    snap: i64,
}

impl Axis {
    fn x(self, time: Time) -> f32 {
        (time.as_f64() / self.length.as_f64()) as f32 * self.width
    }
    fn quantize(self, x: f32, division: i64) -> Time {
        let bars = f64::from(x / self.width) * self.length.as_f64();
        Time::new((bars * division as f64).round() as i64, division)
    }
    fn snapped(self, x: f32) -> Time {
        self.quantize(x, self.snap)
    }
    fn step(self) -> Time {
        Time::new(1, self.snap)
    }
    fn bar_stride(self) -> i64 {
        (self.length.as_f64() * 18. / f64::from(self.width))
            .ceil()
            .max(1.) as i64
    }
}

impl Workspace {
    pub fn timeline_view(&self, layout: Layout) -> El {
        let width = layout.width;
        let sidebar = (width * 0.14).round().clamp(196., 232.);
        let axis = Axis {
            sidebar,
            width: width - sidebar,
            length: self.session.project().length,
            snap: self.timeline.snap.into(),
        };
        let dock = layout
            .timeline(self.visible_dock())
            .child(el().absolute(103., 8.).size(1., 20.).fill(rgb(LINE)))
            .child(
                label(count_label(axis.length.floor(), "bar", "bars"))
                    .absolute(115., 10.)
                    .color(rgb(MUTED)),
            )
            .child(self.snap_control(width))
            .child(self.automation_arm())
            .child(
                el().absolute(0., TOOLS - 1.)
                    .size(width, 1.)
                    .fill(rgb(LINE)),
            );
        if self.visible_dock().folded {
            return dock.child(self.overview(axis));
        }
        let height = layout.dock - TOOLS - RULER;
        let row_height = ((height - CURVE - 1.) / 3.).clamp(36., 88.);
        let mut rows = col()
            .key("lanes")
            .absolute(0., TOOLS + RULER)
            .size(width, height)
            .fill(rgb(WELL))
            .scroll(ScrollSpec {
                stick_bottom: false,
            });
        for node in self
            .project()
            .nodes
            .iter()
            .filter(|n| n.kind.has_placements())
        {
            rows = rows.child(self.lane(axis, node, row_height).shrink_by(0.));
        }
        for curve in self.project().curves.iter().filter(|c| c.visible) {
            rows = rows.child(self.curve_row(axis, curve));
        }
        let dock = dock.child(self.parameter_button());
        self.selection_controls(dock, width)
            .child(rows)
            .child(self.ruler(axis))
            .child(
                self.playback_markers(axis, layout.dock - TOOLS)
                    .absolute(axis.sidebar, TOOLS),
            )
    }
}
