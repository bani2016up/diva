use crate::{Workspace, controls::control_id, menu::Menu, ui::*};
use diva_domain::{Command, Effect, Id, NodeKind, Target};
use rune::{El, Tx};

impl Workspace {
    pub fn target_name(&self, target: Target) -> String {
        match target {
            Target::Node(id, _)
            | Target::Band(id, _, _)
            | Target::Layer(id, _, _)
            | Target::Vst3(id, _) => self
                .project()
                .node(id)
                .map(|n| n.name.clone())
                .unwrap_or_default(),
            Target::Connection(id, _) => self.route_title(id),
        }
    }

    pub fn parameter_button(&self) -> El {
        button("add-parameter", "Add parameter")
            .absolute(181., 4.)
            .size(96., 28.)
            .fill(rgb(RAISED))
            .child(icon(PLUS, 14., rgb(TEXT)).absolute(7., 7.))
            .child(label("Parameter").absolute(29., 6.))
            .on_press(Self::parameter_owners)
    }

    fn parameter_owners(&mut self, tx: &mut Tx) {
        let mut menu = Menu::new("Automate a parameter");
        let p = self.project();
        for n in p.nodes.iter().filter(|n| !n.controls.is_empty()) {
            let id = n.id;
            menu = menu.item(
                format!("parameter-owner-{id}"),
                &n.name,
                false,
                move |s, tx| s.parameter_menu(id, tx),
            );
        }
        for edge in p.connections.iter().filter(|e| !e.controls.is_empty()) {
            let id = edge.id;
            menu = menu.item(
                format!("parameter-owner-{id}"),
                self.route_title(id),
                false,
                move |s, tx| s.parameter_menu(id, tx),
            );
        }
        if p.nodes.len() + p.connections.len() > 16 {
            menu = menu.searchable();
        }
        menu.show(self, tx);
    }

    fn parameter_menu(&mut self, id: Id, tx: &mut Tx) {
        let p = self.project();
        let mut choices = Vec::new();
        if let Some(node) = p.node(id) {
            choices.extend(node.targets());
        } else if let Some(cable) = p.connection(id) {
            for param in cable.controls.keys() {
                choices.push(Target::Connection(id, *param));
            }
        }
        let Some(&first) = choices.first() else {
            return;
        };
        let mut menu = Menu::new(self.target_name(first));
        for target in choices {
            let title = self.full_parameter_name(target);
            menu = menu
                .item(
                    control_id("add", target),
                    title,
                    p.curve(target).is_some(),
                    move |s, tx| s.add_curve(target, tx),
                )
                .describe_last(self.parameter_details(target));
        }
        menu.show(self, tx);
    }

    pub fn full_parameter_name(&self, target: Target) -> String {
        if let Some(parameter) = self.project().vst_parameter(target) {
            return if self.vst_parameter_available(target) {
                parameter.name.clone()
            } else {
                format!("{} · Unavailable", parameter.name)
            };
        }
        let mut name = target.param().spec().name.to_owned();
        if let Some(band) = target.param().multiband_band() {
            name = format!("{} · {name}", band.name());
        }
        if let Some(node) = self.project().node(target.owner()) {
            if let Target::Layer(_, layer, _) = target
                && let Some(index) = node.layers().iter().position(|l| l.id == layer)
            {
                name = format!("Layer {} · {name}", index + 1);
            }
            if let Target::Band(_, band, _) = target
                && let Some(index) = node.bands.iter().position(|b| b.id == band)
            {
                name = format!("Band {} · {name}", index + 1);
            }
            if node.kind == NodeKind::Splitter
                && let Some(fx) = Effect::SPLITTER.iter().find(|fx| fx.owns(target))
            {
                name = format!("{} · {name}", fx.info().name);
            }
        }
        name
    }

    pub(super) fn row_menu(&mut self, target: Target, tx: &mut Tx) {
        let Some(curve) = self.project().curve(target) else {
            return;
        };
        let mut menu = Menu::new(format!(
            "{} · {}",
            self.target_name(target),
            self.full_parameter_name(target)
        ));
        if curve.points.windows(2).any(|p| p[0].time == p[1].time) {
            menu = menu.item(
                "jump-endpoints",
                "Jump endpoints…",
                false,
                move |s, tx| s.jump_endpoints(target, tx),
            );
        }
        if curve.override_value.is_some() {
            menu = menu.item(
                "resume-curve",
                "Re-enable automation",
                false,
                move |s, _| {
                    s.apply(Command::ResumeAutomation(Some(target)));
                },
            );
        }
        menu.item("hide-curve", "Hide row", false, move |s, _| {
            s.apply(Command::SetCurveVisible(target, false));
        })
        .item("remove-curve", "Remove curve", false, move |s, _| {
            s.apply(Command::RemoveCurve(target));
        })
        .show(self, tx);
    }

    /// On a dense row individual endpoints can be smaller than the hit area.
    fn jump_endpoints(&mut self, target: Target, tx: &mut Tx) {
        let Some(curve) = self.project().curve(target) else {
            return;
        };
        let mut menu = Menu::new("Jump endpoints");
        let mut count = 0;
        for pair in curve.points.windows(2).filter(|p| p[0].time == p[1].time) {
            count += 1;
            for (p, side) in pair.iter().zip(["Incoming", "Outgoing"]) {
                let (id, at, value) = (p.id, p.time, p.value);
                let title = format!(
                    "{count} · {side} · {} · {}",
                    super::bar_number(at),
                    self.display_parameter(target, value)
                );
                menu = menu.item(
                    format!("endpoint-{id}"),
                    title.clone(),
                    false,
                    move |s, tx| {
                        Menu::new(&title)
                            .item("set-endpoint", "Set value…", false, move |s, tx| {
                                let spec = target.param().spec();
                                let prompt =
                                    format!("{side} · {} to {} {}", spec.min, spec.max, spec.units);
                                s.ask(&prompt, value.to_string(), tx, move |s, raw, _| {
                                    if let Ok(v) = raw.parse::<f64>()
                                        && (spec.min..=spec.max).contains(&v)
                                    {
                                        s.apply(Command::MovePoint(target, id, at, v));
                                    } else {
                                        s.notice = Some(format!(
                                            "Enter a number between {} and {}.",
                                            spec.min, spec.max
                                        ));
                                    }
                                });
                            })
                            .item("remove-endpoint", "Remove endpoint", false, move |s, tx| {
                                s.remove_point(target, id, tx)
                            })
                            .show(s, tx);
                    },
                );
            }
        }
        if count > 6 {
            menu = menu.searchable();
        }
        menu.show(self, tx);
    }

    pub fn automation_button(&self, bar: El, width: f32) -> El {
        let count = self
            .project()
            .curves
            .iter()
            .filter(|c| c.override_value.is_some())
            .count();
        if count == 0 {
            return bar;
        }
        let extended = width >= 1180.;
        let w = if extended { 186. } else { 44. };
        let mut resume = button(
            "resume-all",
            format!(
                "Re-enable automation · {}",
                count_label(count, "override", "overrides")
            ),
        )
        .absolute(width - 292. - w, 6.)
        .size(w, 28.)
        .fill(rgb(ACTIVE))
        .child(icon(CURVE, 18., rgb(ACCENT)).absolute(8., 5.))
        .on_press(|s: &mut Workspace, tx: &mut Tx| {
            tx.instant();
            s.apply(Command::ResumeAutomation(None));
        });
        if extended {
            resume = resume.child(
                label("Re-enable automation")
                    .absolute(33., 6.)
                    .color(rgb(ACCENT)),
            );
        }
        bar.child(resume)
    }
}

#[test]
fn sampler_layer_automation_labels_follow_order_but_targets_follow_identity() {
    use diva_domain::{Asset, AssetKind, Node, Param, Project, SampleLayer};
    let mut project = Project::new("Layers");
    let file = Id::new();
    project.assets.push(Asset {
        id: file,
        kind: AssetKind::Recording,
        path: format!("Assets/{file}/hit.wav"),
        bytes: 48,
        checksum: "a".repeat(64),
        patches: vec![],
    });
    let mut node = Node::sampler("Kit", 0., 0.);
    let first = SampleLayer::new(file, 2);
    let next = SampleLayer::new(file, 2);
    let (a, b) = (first.id, next.id);
    let id = node.id;
    node.sampler.as_mut().unwrap().layers.extend([first, next]);
    project.nodes.push(node);
    let mut ws = Workspace::for_project(project);
    let first = Target::Layer(id, a, Param::Tune);
    let second = Target::Layer(id, b, Param::Tune);
    let key = control_id("add", second);
    assert_ne!(control_id("add", first), key);
    assert_eq!(ws.target_name(second), "Kit");
    assert_eq!(ws.full_parameter_name(second), "Layer 2 · Tune");
    assert!(ws.apply(Command::DeleteSampleLayer(id, a)));
    assert_eq!(ws.full_parameter_name(second), "Layer 1 · Tune");
    assert_eq!(control_id("add", second), key);
}
