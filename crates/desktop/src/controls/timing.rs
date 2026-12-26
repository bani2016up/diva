//! Compact node and automation readings open the same native timing menu.
use super::{control_id, parameter_value};
use crate::{Workspace, menu::Menu, ui::*};
use diva_domain::{Command, Division, Param, Target};
use rune::{El, TextStyle, Tx};

pub(super) fn fraction(division: Division) -> String {
    let (num, den) = division.parts();
    format!("{num}/{den}")
}

fn timing_id(division: Option<Division>) -> String {
    let Some(division) = division else {
        return "timing-free".into();
    };
    let (num, den) = division.parts();
    format!("division-{num}-{den}")
}

fn equivalent(key: Param, value: f64) -> String {
    // Preserve the reference times at 128 BPM in ms and seconds.
    let digits = if key.spec().units == "s" { 7 } else { 4 };
    let text = format!("{value:.digits$}");
    format!(
        "{} {}",
        text.trim_end_matches('0').trim_end_matches('.'),
        key.spec().units
    )
}

fn alias(division: Division) -> String {
    match division.parts() {
        (3, den) => format!(" · dotted 1/{}", den / 2),
        (1, den) if den % 3 == 0 => format!(" · 1/{} triplet", den / 3 * 2),
        (2, 3) => " · 1/1 triplet".into(),
        _ => String::new(),
    }
}

impl Workspace {
    pub fn control_description(&self, key: Param, raw: f64, synced: bool) -> String {
        if let Some(timing) = key.timing() {
            if synced && let Some(d) = key.sync_division(raw) {
                let physical = timing.unit.resolve(Some(d), raw, self.project().bpm);
                return format!("Sync {} · {}", fraction(d), equivalent(key, physical));
            }
            return format!("Free · {}", equivalent(key, raw));
        }
        parameter_value(key, raw)
    }

    pub fn timing_reading(&self, scope: &str, target: Target, width: f32) -> El {
        let key = target.param();
        if key.timing().is_none() {
            if matches!(key, Param::ShiftHz | Param::ShiftFine | Param::ShiftStereo) {
                let reading = parameter_value(key, self.value(target));
                return button(
                    control_id(&format!("{scope}-exact"), target),
                    format!("{} · {reading} · Enter Hz", key.spec().name),
                )
                .size(width, 14.)
                .fill(rgb(WELL))
                .child(
                    label(reading)
                        .font(TextStyle::new(10., 550.))
                        .color(self.target_tint(target)),
                )
                .on_secondary_press(move |s: &mut Workspace, _, tx| s.add_curve(target, tx))
                .on_press(move |s: &mut Workspace, tx: &mut Tx| s.parameter_entry(target, "", tx));
            }
            return self.reading(target);
        }
        let division = self.control_division(target);
        let short = if let Some(d) = division {
            format!("Sync {}", fraction(d))
        } else {
            let value = self.value(target);
            let mut short = equivalent(key, value);
            if short.len() > 9 {
                short = parameter_value(key, value);
            }
            short
        };
        let details = self.control_description(key, self.control_value(target), division.is_some());
        button(
            control_id(&format!("{scope}-timing"), target),
            format!("{} · {details} · Choose Sync or Free", key.spec().name),
        )
        .size(width, 14.)
        .fill(rgb(WELL))
        .child(
            label(short)
                .font(TextStyle::new(10., 550.))
                .color(self.target_tint(target)),
        )
        .on_secondary_press(move |s: &mut Workspace, _, tx| s.add_curve(target, tx))
        .on_press(move |s: &mut Workspace, tx: &mut Tx| s.timing_menu(target, tx))
    }

    fn timing_menu(&mut self, target: Target, tx: &mut Tx) {
        let key = target.param();
        let spec = key.spec();
        let Some(timing) = key.timing() else { return };
        let bpm = self.project().bpm;
        let mut menu = Menu::new(format!("{} · Sync at {bpm} BPM", spec.name))
            .checked_item(move |s| timing_id(s.control_division(target)));
        for &division in key.sync_divisions().iter().rev() {
            let physical = timing.unit.resolve(Some(division), spec.default, bpm);
            menu = menu.item(
                timing_id(Some(division)),
                format!(
                    "{} · {}{}",
                    fraction(division),
                    equivalent(key, physical),
                    alias(division)
                ),
                false,
                move |s, _| {
                    s.apply(Command::SetDivision(target, division));
                },
            );
        }
        menu.item(
            timing_id(None),
            "Free · Keep current value",
            false,
            move |s, _| {
                // Capture at click time, including on an active Free curve.
                s.apply(Command::SetValue(target, s.value(target)));
            },
        )
        .item(
            "timing-entry",
            format!("Enter {}…", spec.units),
            false,
            move |s, tx| s.parameter_entry(target, " · Free", tx),
        )
        .show(self, tx);
    }

    fn parameter_entry(&mut self, target: Target, mode: &str, tx: &mut Tx) {
        let spec = target.param().spec();
        let range = format!("{}–{} {}", spec.min, spec.max, spec.units);
        let title = format!("{}{mode} · {range}", spec.name);
        let initial = self.value(target).to_string();
        self.ask(&title, initial, tx, move |s, text, _| {
            if let Ok(value) = text.parse::<f64>()
                && spec.accepts(value)
            {
                s.apply(Command::SetValue(target, value));
            } else {
                s.notice = Some(format!("Enter a value in the range {range}."));
            }
        });
    }
}
