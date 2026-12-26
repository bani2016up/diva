//! Every visible copy of a project control reads and writes the same target.

mod timing;
mod write;
pub(crate) use write::AutomationWrite;

use crate::{Workspace, ui::*};
use diva_domain::{Command, Division, Id, Param, Target};
use rune::{El, Tx};

impl Workspace {
    fn control_value(&self, target: Target) -> f64 {
        diva_engine::control_value_at(
            self.project(),
            target,
            self.transport.cursor,
            self.playback_rate(),
        )
        .unwrap_or_default()
    }

    fn control_division(&self, target: Target) -> Option<Division> {
        if self.project().synced(target) {
            target.param().sync_division(self.control_value(target))
        } else {
            None
        }
    }

    pub fn value(&self, target: Target) -> f64 {
        target
            .param()
            .physical(
                self.control_value(target),
                self.project().synced(target),
                self.project().bpm,
            )
            .unwrap_or_default()
    }

    pub fn toggle(&mut self, target: Target) {
        self.apply(Command::SetValue(
            target,
            if self.value(target) > 0. { 0. } else { 1. },
        ));
    }

    pub(super) fn active_flags(&self, parameter: Param) -> impl Iterator<Item = Target> + '_ {
        self.project()
            .nodes
            .iter()
            .filter(move |node| node.controls.contains_key(&parameter))
            .map(move |node| Target::Node(node.id, parameter))
            .filter(|&target| self.value(target) > 0.)
    }

    fn solo_only(&mut self, target: Target) {
        let mut edits: Vec<_> = self
            .active_flags(Param::Solo)
            .filter(|&other| other != target)
            .map(|other| Command::SetValue(other, 0.))
            .collect();
        if edits.is_empty() {
            self.toggle(target);
            return;
        }
        // Leave an already active Solo under automation when narrowing a set.
        if self.value(target) == 0. {
            edits.push(Command::SetValue(target, 1.));
        }
        self.apply(Command::Compound(edits));
    }

    pub fn curve_mark(&self, target: Target) -> El {
        let marker = el().inert();
        if self.project().curve(target).is_none() {
            return marker;
        }
        marker
            .key(control_id("linked", target))
            .size(11., 11.)
            .fill(rgb(WELL))
            .radius(2.)
            .child(icon(CURVE, 11., self.target_tint(target)))
    }

    pub fn flag(&self, scope: &str, id: Id, parameter: Param) -> El {
        let target = Target::Node(id, parameter);
        let letter = if parameter == Param::Mute { "M" } else { "S" };
        let on = self.value(target) > 0.;
        let tint = tint(self.project().branch_color(id));
        let key = format!("{scope}-{parameter:?}-{id}");
        let title = parameter.spec().name;
        let switch = if on {
            bright_button(key, title, tint)
        } else {
            button(key, title).fill(rgb(RAISED))
        };
        let switch = switch
            .size(24., 24.)
            .child(label(letter).color(rgb(if on { WELL } else { TEXT })))
            .child(self.curve_mark(target).absolute(14., 14.))
            .on_secondary_press(move |s: &mut Workspace, _, tx| s.add_curve(target, tx));
        let toggle = move |s: &mut Workspace, tx: &mut Tx| {
            tx.instant();
            s.toggle(target);
        };
        if parameter == Param::Solo {
            switch
                .help("Solo · ⌘-click to add or remove one source")
                .on_press_with(rune::Mods::CMD, toggle)
                .on_press(move |s: &mut Workspace, tx: &mut Tx| {
                    tx.instant();
                    s.solo_only(target);
                })
        } else {
            switch.on_press(toggle)
        }
    }
}

use diva_domain::Spec;
use rune::{Cursor, Drag, Key, LineCap, Phase, Shape, TextStyle, canvas, el};

pub fn parameter_value(param: Param, value: f64) -> String {
    let spec = param.spec();
    if value == 0.
        && (param.is_delay_cut()
            || matches!(
                param,
                Param::CrusherPreFilter
                    | Param::CrusherPostFilter
                    | Param::ClassicChorusLowCut
                    | Param::EnsembleChorusLowCut
            ))
    {
        return "Off".into();
    }
    if let Some(choice) = spec.choices.get(value.round() as usize) {
        return (*choice).to_owned();
    }
    if param == Param::ArpRepeats && value.round() == 0. {
        return "∞".into();
    }
    if param == Param::Depth {
        return format!("{:+.0}%", value * 100.);
    }
    if param == Param::UtilityGain && value == spec.min {
        return "−∞ dB".into();
    }
    if param == Param::UtilityMidSide {
        let side = if value < 0. { "M" } else { "S" };
        return if value.abs() < 0.5 {
            "Equal".into()
        } else {
            format!("{:.0} {side}", value.abs())
        };
    }
    if matches!(param, Param::Pan | Param::UtilityBalance) {
        let side = if value < 0. { "L" } else { "R" };
        return if value.abs() < 0.5 {
            "Center".into()
        } else {
            format!("{:.0} {side}", value.abs())
        };
    }
    let digits = usize::from(spec.precision);
    let reading = format!("{value:.digits$}");
    let reading = if digits > 0 {
        reading.trim_end_matches('0').trim_end_matches('.')
    } else {
        &reading
    };
    let gap = if matches!(spec.units, "%" | ":1" | "") {
        ""
    } else {
        " "
    };
    let plus = if value > 0.
        && matches!(
            param,
            Param::ShiftHz | Param::ShiftFine | Param::ShiftStereo
        ) {
        "+"
    } else {
        ""
    };
    format!("{plus}{reading}{gap}{}", spec.units)
}

/// The graph and curve editor share equal spacing for each musical choice.
/// A curve keeps its own scale even when its override uses a different mode.
#[derive(Clone, Copy)]
pub struct ControlScale {
    spec: Spec,
    synced: bool,
    divisions: &'static [Division],
    steps: u32,
    logarithmic_offset: Option<f64>,
}

impl ControlScale {
    pub fn new(key: Param, synced: bool) -> Self {
        Self {
            spec: key.spec(),
            synced,
            divisions: key.sync_divisions(),
            steps: 0,
            logarithmic_offset: None,
        }
    }

    fn with_steps(mut self, steps: u32) -> Self {
        self.steps = steps;
        self
    }

    pub fn normalized(self, value: f64) -> f32 {
        if self.synced {
            let i = self.divisions.partition_point(|d| d.fraction() < value);
            return i as f32 / (self.divisions.len() - 1) as f32;
        }
        let spec = self.spec;
        if let Some(offset) = self.logarithmic_offset {
            let min = spec.min + offset;
            let value = value.clamp(spec.min, spec.max) + offset;
            return ((value / min).ln() / ((spec.max + offset) / min).ln()) as f32;
        }
        ((value - spec.min) / (spec.max - spec.min)).clamp(0., 1.) as f32
    }

    pub fn scaled(self, ratio: f32) -> f64 {
        let ratio = ratio.clamp(0., 1.);
        if self.synced {
            let index = (ratio * (self.divisions.len() - 1) as f32).round() as usize;
            return self.divisions[index].fraction();
        }
        let spec = self.spec;
        let ratio = f64::from(ratio);
        let raw = if let Some(offset) = self.logarithmic_offset {
            let min = spec.min + offset;
            min * ((spec.max + offset) / min).powf(ratio) - offset
        } else {
            spec.min + ratio * (spec.max - spec.min)
        };
        if self.steps > 0 {
            return diva_domain::VstParameter::snap(raw, self.steps);
        }
        let scale = 10f64.powi(i32::from(spec.precision));
        (raw * scale).round() / scale
    }

    fn nudge(self, value: f64, sign: f64) -> f64 {
        if self.synced {
            return self
                .scaled(self.normalized(value) + sign as f32 / (self.divisions.len() - 1) as f32);
        }
        let spec = self.spec;
        let step = if self.steps == 0 {
            10f64.powi(-i32::from(spec.precision))
        } else {
            1. / f64::from(self.steps)
        };
        (value + sign * step).clamp(spec.min, spec.max)
    }

    fn command(self, target: Target, value: f64) -> Command {
        if self.synced {
            let division = target
                .param()
                .sync_division(value)
                .expect("a registered division");
            Command::SetDivision(target, division)
        } else {
            Command::SetValue(target, value)
        }
    }
}

fn log_dial_offset(key: Param) -> Option<f64> {
    match key {
        Param::RoomPreDelay
        | Param::HallPreDelay
        | Param::PlatePreDelay
        | Param::ModulatedPreDelay => Some(1.),
        Param::AutoFilterCutoff
        | Param::CrusherRate
        | Param::PhaserCenter
        | Param::PhaserRate
        | Param::RoomModRate
        | Param::HallModRate
        | Param::PlateModRate
        | Param::ModulatedModRate
        | Param::FlangerBaseDelay
        | Param::ThroughZeroFlangerBaseDelay
        | Param::FlangerRate
        | Param::ThroughZeroFlangerRate
        | Param::TremoloRate
        | Param::AutoPanRate => Some(0.),
        _ if key.is_multiband_crossover() => Some(0.),
        _ => None,
    }
}

pub fn control_id(scope: &str, target: Target) -> String {
    match target {
        Target::Vst3(id, key) => format!("{scope}-{id}-vst3-{key}"),
        Target::Band(id, part, key) | Target::Layer(id, part, key) => {
            format!("{scope}-{id}-{part}-{key:?}")
        }
        _ => format!("{scope}-{}-{:?}", target.owner(), target.param()),
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Motion {
    Horizontal,
    Vertical,
}

impl Workspace {
    pub fn target_tint(&self, target: Target) -> rune::Color {
        if target.param() == Param::Depth {
            return rgb(MODULATION);
        }
        tint(match target {
            Target::Node(id, _)
            | Target::Band(id, _, _)
            | Target::Layer(id, _, _)
            | Target::Vst3(id, _) => self.project().branch_color(id),
            Target::Connection(id, _) => self.project().connection_color(id),
        })
    }

    pub fn add_curve(&mut self, target: Target, tx: &mut Tx) {
        tx.instant();
        if !self.vst_parameter_available(target) {
            self.notice = Some("This VST3 parameter is unavailable".into());
            return;
        }
        self.canvas.leave_sampler_fit();
        self.dock.folded = false;
        self.apply(Command::AddCurve(target));
        if let Some(curve) = self.project().curve(target) {
            tx.scroll_into_view(format!("curve-row-{}", curve.id));
        }
    }

    fn control_scale(&self, target: Target) -> ControlScale {
        let key = target.param();
        let mut scale = ControlScale::new(key, self.project().synced(target));
        if !scale.synced {
            scale.logarithmic_offset = log_dial_offset(key);
        }
        scale.with_steps(self.project().vst_parameter(target).map_or(0, |p| p.steps))
    }

    fn control_default(&self, target: Target) -> f64 {
        if let Some(parameter) = self.project().vst_parameter(target) {
            return parameter.default;
        }
        let key = target.param();
        let node = self.project().node(target.owner());
        let synth = node.and_then(|node| node.synth);
        if let Some(timing) = key.timing()
            && self.project().synced(target)
        {
            return synth
                .and_then(|preset| preset.default_division(key))
                .unwrap_or(timing.default)
                .fraction();
        }
        synth
            .and_then(|preset| preset.control_default(key))
            .unwrap_or_else(|| node.map_or(key.spec().default, |n| n.kind.control_default(key)))
    }

    pub fn parameter_details(&self, target: Target) -> String {
        if let Some(parameter) = self.project().vst_parameter(target) {
            let scale = if parameter.steps == 0 {
                "Normalized 0 to 1".into()
            } else {
                format!("{} choices", u64::from(parameter.steps) + 1)
            };
            return if parameter.units.is_empty() {
                scale
            } else {
                format!("{scale} · {}", parameter.units)
            };
        }
        let key = target.param();
        let spec = key.spec();
        if key.timing().is_some() && self.project().synced(target) {
            let division = Division::from_fraction(self.control_default(target))
                .expect("known control division");
            let default = timing::fraction(division);
            let divisions = key.sync_divisions();
            let first = timing::fraction(divisions[0]);
            let last = timing::fraction(divisions[divisions.len() - 1]);
            return format!("Sync · {first} to {last} · Default {default} · Stepped");
        }
        let default = parameter_value(key, self.control_default(target));
        if key.stepped() {
            return format!("{} · Default {default} · Stepped", spec.choices.join(" / "));
        }
        let step = 10f64.powi(-i32::from(spec.precision));
        let precision = if key == Param::Pan {
            step.to_string()
        } else {
            parameter_value(key, step)
        };
        let scale = if log_dial_offset(key).is_some() {
            "Logarithmic dial · Linear automation"
        } else {
            "Linear"
        };
        format!(
            "{} to {} · Default {default} · Step {precision} · {scale}",
            parameter_value(key, spec.min),
            parameter_value(key, spec.max)
        )
    }

    fn set_control(&mut self, target: Target, style: Motion, d: &mut Drag, tx: &mut Tx) {
        let scale = self.control_scale(target);
        tx.instant();
        let stamp = self.capture_stamp();
        let initial = (d.phase == Phase::Down).then(|| {
            let current = stamp
                .and_then(|at| at.control_value(self.session.project(), target))
                .unwrap_or_else(|| self.control_value(target));
            d.data = scale.normalized(current);
            current
        });
        let fine = if d.press_mods().shift || tx.mods().shift {
            0.12
        } else {
            1.
        };
        let reset = d.clicks == 2 && d.dy.hypot(d.dx) < 4.;
        let resting = style == Motion::Vertical && !reset && d.dy.abs() < 0.5;
        let value = if reset {
            self.control_default(target)
        } else if resting && let Some(origin) = initial {
            origin
        } else {
            let ratio = match style {
                Motion::Horizontal if fine < 1. => d.data + fine * (d.x - d.start_x) / d.w,
                Motion::Horizontal => (d.x - 3.) / (d.w - 6.).max(1.),
                Motion::Vertical => d.data - fine * d.dy / 148.,
            };
            scale.scaled(ratio)
        };
        if self.write_control(target, value, resting, d, stamp) {
            return;
        }
        if resting {
            self.preview = None;
            self.refresh_audio();
            return;
        }
        self.gesture(scale.command(target, value), d);
    }

    fn control(&self, scope: &str, target: Target, style: Motion, enabled: bool) -> El {
        let id = control_id(scope, target);
        let title = format!(
            "{} · {} · {} · Right-click for automation",
            self.full_parameter_name(target),
            self.control_description(
                target.param(),
                self.control_value(target),
                self.project().synced(target)
            ),
            self.parameter_details(target)
        );
        let pointer = if style == Motion::Horizontal {
            Cursor::ResizeEw
        } else {
            Cursor::ResizeNs
        };
        let control = el().key(&id).role("slider").label(&title).help(title);
        if !enabled {
            return control.disabled(true).opacity(0.45);
        }
        let control = if scope == "crossover" {
            control
        } else {
            control.hover(rgb(BAR))
        };
        control
            .cursor(pointer)
            .radius(2.)
            .focusable(true)
            .focus_border(self.target_tint(target))
            .on_drag(move |s: &mut Workspace, d, tx| {
                if d.phase == Phase::Down {
                    tx.focus(id.clone(), false);
                }
                s.set_control(target, style, d, tx);
            })
            .on_secondary_press(move |s: &mut Workspace, _, tx| s.add_curve(target, tx))
            .on_key(move |s: &mut Workspace, event, tx| {
                let sign = match event.key {
                    Key::Right | Key::Up => 1.,
                    Key::Left | Key::Down => -1.,
                    _ => return false,
                };
                let scale = s.control_scale(target);
                let value = scale.nudge(s.control_value(target), sign);
                tx.instant();
                s.apply(scale.command(target, value));
                true
            })
    }

    pub(crate) fn crossover_control(&self, target: Target, width: f32) -> El {
        self.control("crossover", target, Motion::Horizontal, true)
            .size(width, 24.)
    }

    pub fn fader(&self, scope: &str, target: Target, width: f32) -> El {
        self.fader_enabled(scope, target, width, true)
    }

    pub(crate) fn fader_enabled(
        &self,
        scope: &str,
        target: Target,
        width: f32,
        enabled: bool,
    ) -> El {
        let scale = self.control_scale(target);
        let spec = scale.spec;
        let ratio = scale.normalized(self.control_value(target));
        let anchor = match target.param() {
            Param::VelocityScale | Param::UtilityWidth => 100.,
            _ => 0_f64.clamp(spec.min, spec.max),
        };
        let x = 3. + ratio * (width - 6.);
        let mark = 3.
            + if scale.synced {
                0.
            } else {
                scale.normalized(anchor) * (width - 6.)
            };
        let tint = self.target_tint(target);
        let mut fader = self
            .control(scope, target, Motion::Horizontal, enabled)
            .size(width, 17.)
            .child(
                el().absolute(3., 7.)
                    .size(width - 6., 3.)
                    .fill(rgb(0x51535c))
                    .radius(1.),
            )
            .child(
                el().absolute(mark.min(x), 7.)
                    .size((x - mark).abs(), 3.)
                    .fill(tint),
            );
        if anchor > spec.min && anchor < spec.max {
            fader = fader.child(el().absolute(mark - 0.5, 4.).size(1., 9.).fill(rgb(MUTED)));
        }
        fader.child(
            el().absolute(x - 2., 2.)
                .size(4., 13.)
                .radius(1.)
                .fill(tint),
        )
    }

    pub fn parameter_label(&self, target: Target, width: f32) -> El {
        let linked = self.project().curve(target).is_some();
        let offset = if linked { 12. } else { 0. };
        let mut name = el().size(width, 14.).child(
            label(self.full_parameter_name(target))
                .absolute(offset, 0.)
                .w(width - offset)
                .color(rgb(NEUTRAL))
                .font(TextStyle::new(10.5, 500.)),
        );
        if linked {
            name = name.child(icon(CURVE, 11., self.target_tint(target)).absolute(0., 1.));
        }
        name
    }

    pub fn reading(&self, target: Target) -> El {
        mono(self.display_parameter(target, self.value(target)))
            .font(TextStyle::new(10.5, 500.).mono())
            .color(self.target_tint(target))
    }

    pub fn dial(&self, target: Target, width: f32) -> El {
        let ratio = self
            .control_scale(target)
            .normalized(self.control_value(target));
        let color = self.target_tint(target);
        let at = |t: f32, r: f32| {
            let angle = (135. + 270. * t).to_radians();
            [14. + r * angle.cos(), 14. + r * angle.sin()]
        };
        let arc = |p: f32| {
            (0..=40)
                .map(|i| at(p * i as f32 / 40., 12.))
                .collect::<Vec<_>>()
        };
        let mut face = Shape::new().stroke(arc(1.), 2., rgb(0x4d5059));
        if ratio > 0. {
            face = face.stroke(arc(ratio), 2., color);
        }
        face = face.line(at(ratio, 2.), at(ratio, 8.5), 2., LineCap::Round, color);
        self.control("node", target, Motion::Vertical, true)
            .size(width, 62.)
            .child(self.parameter_label(target, width - 4.).absolute(3., 1.))
            .child(
                canvas(face)
                    .absolute((width - 28.) / 2., 17.)
                    .size(28., 28.),
            )
            .child(
                el().absolute(0., 46.)
                    .size(width, 14.)
                    .center()
                    .child(self.timing_reading("node", target, width - 4.)),
            )
    }
}
