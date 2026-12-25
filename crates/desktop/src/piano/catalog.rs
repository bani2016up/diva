//! Pattern menus bind their target at open time, so playback can advance while a menu is visible.

use super::{Piano, Roll, view::tiny};
use crate::{
    Workspace,
    menu::Menu,
    transport::{decimal, position},
    ui::*,
};
use diva_domain::{Command, Id, NodeKind, Pattern, Placement, Project, Time};
use rune::{El, Tx};

fn usage_count(uses: usize) -> String {
    count_label(uses, "use", "uses")
}

fn bar_count(length: Time) -> String {
    format!(
        "{} {}",
        decimal(length),
        if length == Time::ONE { "bar" } else { "bars" }
    )
}

impl Piano {
    pub fn new(project: &Project) -> Self {
        let mut piano = Self::default();
        piano.reconcile(project, Time::ZERO);
        piano
    }

    pub fn reconcile(&mut self, project: &Project, time: Time) {
        self.views.retain(|id, _| project.node(*id).is_some());
        self.selection.reconcile(project);
        for node in project
            .nodes
            .iter()
            .filter(|n| n.kind == NodeKind::Oscillator)
        {
            self.views
                .entry(node.id)
                .or_default()
                .normalize(project, node.id, time);
        }
    }

    pub fn reveal(&mut self, project: &Project, time: Time) {
        for (id, view) in &mut self.views {
            if let Some(placement) = project.active_placement(*id, time) {
                view.reveal(project, placement, time);
            }
        }
    }
}

impl Roll {
    fn reveal(&mut self, project: &Project, placement: &Placement, time: Time) {
        self.placement = Some(placement.id);
        self.normalize(project, placement.oscillator, time);
        self.page = super::source_cursor(placement, time).floor().min(
            project
                .pattern(placement.pattern)
                .map_or(0, |p| p.length.ceil() - 1),
        );
    }
}

impl Workspace {
    pub fn show_placement(&mut self, id: Id) {
        if self.status.playing {
            return;
        }
        let project = self.session.project();
        if let Some(placement) = project.placement(id) {
            let view = self.piano.views.entry(placement.oscillator).or_default();
            view.reveal(project, placement, placement.start);
        }
    }

    pub fn select_placement(&mut self, id: Id) {
        self.selected = vec![id];
        self.show_placement(id);
    }

    pub fn pattern_trigger(
        &self,
        oscillator: Id,
        target: Option<Id>,
        key: impl Into<String>,
        width: f32,
    ) -> El {
        let placement = target.and_then(|id| self.project().placement(id));
        let current = placement
            .map(|p| p.pattern)
            .or_else(|| self.roll(oscillator).pattern);
        let pattern = current.and_then(|id| self.project().pattern(id));
        let name = pattern.map(|p| p.name.as_str()).unwrap_or("Choose pattern");
        let usage = pattern
            .map(|p| usage_count(self.project().uses(p.id)))
            .unwrap_or_default();
        let tint = tint(self.project().branch_color(oscillator));
        let mut trigger = button(key, format!("Project patterns · {name}"))
            .size(width, 24.)
            .fill(rgb(WELL))
            .child(label(name).absolute(6., 4.).w((width - 66.).max(60.)))
            .child(icon(DOWN, 12., rgb(MUTED)).absolute(width - 15., 6.))
            .on_press(move |s: &mut Workspace, tx: &mut Tx| {
                s.pattern_menu(oscillator, target, None, tx)
            });
        if width > 124. {
            trigger = trigger.child(tiny(usage).absolute(width - 60., 6.).color(tint));
        }
        trigger
    }

    pub fn pattern_menu(
        &mut self,
        oscillator: Id,
        target: Option<Id>,
        range: Option<(Time, Time)>,
        tx: &mut Tx,
    ) {
        let project = self.project();
        let placement = target.and_then(|id| project.placement(id));
        let current = placement
            .map(|p| p.pattern)
            .or_else(|| self.roll(oscillator).pattern);
        let pattern = current.and_then(|id| project.pattern(id));
        let target_name = placement
            .map(|p| position(p.start, project.meter))
            .unwrap_or_else(|| "no placement".into());
        let uses = pattern.map(|p| project.uses(p.id)).unwrap_or(0);
        let heading = if let Some((start, end)) = range {
            format!(
                "Place at {} · {}",
                position(start, project.meter),
                bar_count(end - start)
            )
        } else {
            format!("Project patterns · {target_name} · {}", usage_count(uses))
        };
        let mut menu = Menu::new(heading);
        for p in &project.patterns {
            let key = p.id;
            let name = format!("{}    ·    {}", p.name, bar_count(p.length));
            menu = menu.item(
                format!("choose-{key}"),
                name,
                range.is_none() && current == Some(key),
                move |s, _| {
                    s.choose_pattern(oscillator, target, range, key, None);
                },
            );
        }
        let bars = range
            .map(|(start, end)| (end - start).ceil())
            .or_else(|| pattern.map(|p| p.length.ceil()))
            .unwrap_or(1);
        menu = menu.item("new-pattern", "New pattern…", false, move |s, tx| {
            let title = format!("{} · Length in bars", s.project().next_pattern_name());
            s.ask(&title, bars.to_string(), tx, move |s, answer, _| {
                let Some(length) = answer.parse::<i64>().ok().filter(|n| *n > 0) else {
                    s.notice = Some("Enter a positive whole number of bars.".into());
                    return;
                };
                let p = Pattern::new(s.project().next_pattern_name(), Time::bars(length));
                s.choose_pattern(
                    oscillator,
                    target,
                    range,
                    p.id,
                    Some(Command::AddPattern(p)),
                );
            });
        });
        if range.is_none() {
            if let Some(id) = target {
                menu = menu.item("independent", "Make independent", false, move |s, _| {
                    if s.apply(Command::MakeIndependent(id)) {
                        s.select_placement(id);
                    }
                });
            }
            if let Some(pattern) = pattern {
                let id = pattern.id;
                let original = pattern.name.clone();
                menu = menu.item(
                    "rename-pattern",
                    "Rename pattern…",
                    false,
                    move |s, tx| {
                        s.ask("Rename pattern", &original, tx, move |s, answer, _| {
                            s.apply(Command::RenamePattern(id, answer));
                        });
                    },
                );
            }
        }
        menu.show(self, tx);
    }

    fn choose_pattern(
        &mut self,
        oscillator: Id,
        target: Option<Id>,
        range: Option<(Time, Time)>,
        key: Id,
        first: Option<Command>,
    ) {
        let mut commands: Vec<_> = first.into_iter().collect();
        if let Some((start, end)) = range {
            commands.push(Command::PlaceRange(oscillator, key, start, end));
        } else if let Some(target) = target {
            commands.push(Command::ReplacePattern(target, key));
        }
        let before = target
            .and_then(|id| self.project().placement(id))
            .map(|p| p.duration);
        if !commands.is_empty() && !self.apply(Command::Compound(commands)) && self.notice.is_some()
        {
            return;
        }
        if let Some((start, end)) = range {
            if let Some(slice) = self.project().active_placement(oscillator, start) {
                self.select_placement(slice.id);
                if self
                    .project()
                    .pattern(key)
                    .is_some_and(|p| p.length > end - start)
                {
                    self.notice = Some(
                        "Placed the part that fits. The full pattern stays in the project.".into(),
                    );
                }
            }
        } else if let Some(id) = target {
            self.select_placement(id);
            if self
                .project()
                .placement(id)
                .is_some_and(|p| Some(p.duration) < before)
            {
                self.notice = Some("Placement shortened to fit the new pattern.".into());
            }
        } else {
            let octave = self
                .project()
                .pattern(key)
                .and_then(super::starting_octave)
                .unwrap_or(4);
            self.change_roll(oscillator, |v| {
                v.pattern = Some(key);
                v.page = 0;
                v.octave = octave;
                v.cursor = None;
            });
        }
    }
}
