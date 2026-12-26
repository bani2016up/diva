use super::{
    Dialog, Workspace,
    dialogs::{action, panel},
};
use crate::{layout::Layout, ui::*};
use diva_domain::{Command, Id, Prepared, Project, Target, VstEffectBus};
use diva_vst3::{Mode, Role};
use rune::{El, ScrollSpec, Tx, col};
use std::{
    collections::{BTreeMap, HashSet},
    sync::Arc,
};

pub(super) struct Replacement {
    node: Id,
    base: Arc<Project>,
    prepared: Prepared,
    details: Vec<String>,
    recent: String,
}

impl Workspace {
    pub(crate) fn return_to_dependencies(&mut self) {
        self.files.dialog = Some(Dialog::Dependencies(None));
    }

    pub(crate) fn preview_vst_replacement(&mut self, id: Id, key: &str, product: &str) {
        let base = self.session.snapshot();
        let Some(node) = base.node(id).filter(|node| node.is_vst_hosted()) else {
            return;
        };
        let scan = self.files.vst_scan();
        let rate = self.instrument_rate();
        let bind = if node.vst_effect.is_some() {
            scan.bind_effect_with_parameters(product, id, rate, diva_engine::BLOCK)
        } else {
            scan.bind_instrument_with_parameters(product, id, rate, diva_engine::BLOCK)
        };
        let prepared = bind.and_then(|(binding, parameters)| {
            self.session
                .prepare(Command::ReplaceVst(Box::new(binding), parameters))
                .map_err(|error| error.to_string())
        });
        self.files.dialog = Some(match prepared {
            Ok(prepared) => Dialog::VstReplacement(Box::new(Replacement {
                details: mapping_details(&base, prepared.project(), id),
                node: id,
                base,
                prepared,
                recent: key.to_owned(),
            })),
            Err(reason) => {
                Dialog::Dependencies(Some(format!("Cannot replace {}. {reason}", node.name)))
            }
        });
    }

    fn confirm_vst_replacement(&mut self, tx: &mut Tx) {
        let Some(Dialog::VstReplacement(pending)) = self.files.dialog.take() else {
            return;
        };
        self.return_to_dependencies();
        tx.instant();
        tx.blur();
        if !Arc::ptr_eq(&pending.base, &self.session.snapshot()) {
            self.files.dialog = Some(Dialog::Dependencies(Some(
                "The project changed. Choose the replacement again.".into(),
            )));
            return;
        }
        let node = pending.prepared.project().node(pending.node).unwrap();
        let requirement = pending
            .prepared
            .project()
            .vst_requirement(pending.node)
            .unwrap();
        let restored = self
            .files
            .vst_scan()
            .resolve(requirement)
            .and_then(|installed| {
                installed.restore_node(
                    node,
                    requirement,
                    Mode::Live,
                    self.instrument_rate(),
                    diva_engine::BLOCK,
                )
            });
        if let Err(reason) = restored {
            self.files.dialog = Some(Dialog::Dependencies(Some(format!(
                "Cannot replace {}. {reason} Check the installation and scan VST3 again.",
                node.name
            ))));
            return;
        }
        self.preview = None;
        if self.commit(pending.prepared) {
            self.record_recent(pending.recent);
        } else if let Some(reason) = &self.notice {
            self.files.dialog = Some(Dialog::Dependencies(Some(reason.clone())));
        }
    }

    pub(crate) fn begin_vst_replacement(&mut self, id: Id, tx: &mut Tx) {
        let Some(node) = self.project().node(id).filter(|node| node.is_vst_hosted()) else {
            return;
        };
        let role = if node.vst_effect.is_some() {
            Role::Effect
        } else {
            Role::Instrument
        };
        self.files.dialog = None;
        self.open_vst_replacement_library(id, role, tx);
    }

    pub(super) fn vst_replacement_panel(&self, layout: Layout, replacement: &Replacement) -> El {
        let Replacement {
            base,
            prepared,
            node: id,
            details,
            ..
        } = replacement;
        let before = base.vst_requirement(*id).unwrap();
        let after = prepared.project().vst_requirement(*id).unwrap();
        let title = format!("Replace {}", base.node(*id).unwrap().name);
        let product = format!(
            "{} · {} {} → {} · {} {}",
            before.name, before.vendor, before.version, after.name, after.vendor, after.version
        );
        let scroll_height = (27. * details.len() as f32).min((layout.height - 185.).max(60.));
        let height = scroll_height + 145.;
        let mut list = col()
            .key("vst-replacement-mapping")
            .absolute(16., 86.)
            .size(728., scroll_height)
            .scroll(ScrollSpec {
                stick_bottom: false,
            });
        for (index, detail) in details.iter().enumerate() {
            list = list.child(
                label(detail)
                    .key(format!("vst-mapping-{index}"))
                    .w_full()
                    .h(26.)
                    .shrink_by(0.)
                    .help(detail),
            );
        }
        panel(layout, "vst-replacement-preview", &title, 760., height)
            .child(label(&product).absolute(16., 42.).w(728.).help(product))
            .child(
                label("The replacement opens with its own plugin state. Undo restores the previous instance.")
                    .absolute(16., 63.)
                    .color(rgb(MUTED)),
            )
            .child(list)
            .child(
                action("vst-replacement-cancel", "Cancel", 538., height - 46., false)
                    .on_press(Self::cancel_file),
            )
            .child(
                action("vst-replacement-confirm", "Replace", 646., height - 46., true)
                    .on_press(Self::confirm_vst_replacement),
            )
    }
}

fn mapping_details(before: &Project, after: &Project, id: Id) -> Vec<String> {
    let old = before.node(id).unwrap();
    let next = after.node(id).unwrap();
    let mut details = Vec::new();
    let before_product = before.vst_requirement(id).unwrap();
    let after_product = after.vst_requirement(id).unwrap();
    let same_class = before_product.product_id == after_product.product_id
        && before_product.vendor == after_product.vendor;
    if let (Some(a), Some(b)) = (&old.vst_instrument, &next.vst_instrument) {
        for bus in &a.outputs {
            let from = bus.label();
            let text = match b.outputs.iter().find(|other| other.id == bus.id) {
                Some(to) => format!("Keep output {from} → {}", to.label()),
                None => format!("No compatible output for {from}"),
            };
            details.push(text);
        }
        for bus in &b.outputs {
            if a.outputs.iter().all(|other| other.id != bus.id) {
                details.push(format!("New output {}", bus.label()));
            }
        }
    }
    if let (Some(a), Some(b)) = (&old.vst_effect, &next.vst_effect) {
        let channel_label = |bus: &VstEffectBus| {
            if bus.channels == 1 { "mono" } else { "stereo" }
        };
        for (name, from, to) in [
            ("input", &a.input, &b.input),
            ("output", &a.output, &b.output),
        ] {
            details.push(format!(
                "Keep main {name} · {} ({}) → {} ({})",
                from.name,
                channel_label(from),
                to.name,
                channel_label(to)
            ));
        }
    }
    let cables = after
        .connections
        .iter()
        .map(|c| c.id)
        .collect::<HashSet<_>>();
    let curves = after
        .curves
        .iter()
        .map(|c| c.target)
        .collect::<HashSet<_>>();
    let removed = before
        .connections
        .iter()
        .filter(|c| !cables.contains(&c.id));
    let mut disconnected = BTreeMap::new();
    for cable in removed {
        let destination = &before.node(cable.to).unwrap().name;
        let route = if let Some(bus) = old.vst_bus(cable.port) {
            format!("{} → {destination}", bus.label())
        } else {
            let source = &before.node(cable.from).unwrap().name;
            if let Some(Target::Connection(send, key)) = cable.target {
                let origin = before
                    .connection(send)
                    .and_then(|route| old.vst_bus(route.port))
                    .map_or_else(String::new, |bus| format!(" from {}", bus.label()));
                format!(
                    "Modulation {source} → {destination} {}{origin}",
                    key.spec().name
                )
            } else {
                format!("{source} → {destination}")
            }
        };
        details.push(format!("Disconnect {route}"));
        disconnected.insert(cable.id, route);
    }
    for curve in &before.curves {
        match curve.target {
            Target::Vst3(owner, parameter) if owner == id => {
                let name = &old.vst_parameters[&parameter].name;
                let mapping = format!("{name} automation (ParamID {parameter})");
                if curves.contains(&curve.target) {
                    details.push(format!("Keep {mapping}"));
                } else {
                    let reason = match next.vst_parameters.get(&parameter) {
                        _ if !same_class => "Different VST3 class",
                        None => "Parameter unavailable",
                        Some(info) if !info.automatable => "Parameter cannot be automated",
                        Some(_) => "Incompatible parameter metadata",
                    };
                    details.push(format!("Remove {mapping} · {reason}"));
                }
            }
            Target::Connection(cable, key) if disconnected.contains_key(&cable) => {
                let route = &disconnected[&cable];
                details.push(format!("Remove {} automation on {route}", key.spec().name));
            }
            _ => (),
        }
    }
    details
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        files::tests::drain,
        tests::{click, run_workspace},
    };
    use diva_domain::{
        Connection, Node, NodeKind, Requirement, VstBus, VstInstrument, VstParameter,
    };

    #[test]
    fn missing_vst_replacement_preview_lists_mappings_and_leaves_the_instance_on_failure() {
        let mut rt = run_workspace();
        let node = Node::new(NodeKind::Instrument, "Affected", 150., 80.);
        let id = node.id;
        let old = VstBus {
            id: Id::new(),
            index: 0,
            name: "Stereo".into(),
            channels: 2,
            arrangement: 3,
        };
        let product = Requirement {
            kind: "VST3".into(),
            name: "Missing".into(),
            product_id: "11223344556677889900112233445566".into(),
            vendor: "Example".into(),
            version: "3.0".into(),
            nodes: vec![id],
            state: Some("saved".into()),
        };
        rt.update(|s, _| {
            let cable = Connection::new(
                &node,
                diva_domain::Port::VstBus(old.id),
                s.project().master(),
                0,
            );
            let parameters = [(
                7,
                VstParameter {
                    name: "Shape".into(),
                    units: String::new(),
                    steps: 0,
                    automatable: true,
                    default: 0.5,
                    value: 0.5,
                },
            )]
            .into();
            #[cfg(feature = "registry-fixtures")]
            let send = Target::Connection(cable.id, diva_domain::Param::Send);
            let edits = vec![
                Command::AddNode(node),
                Command::BindVstInstrument(
                    id,
                    VstInstrument {
                        outputs: vec![old.clone()],
                    },
                    Box::new(product.clone()),
                ),
                Command::ConfigureVstParameters(id, parameters),
                Command::Connect(cable),
                Command::AddCurve(Target::Vst3(id, 7)),
                Command::SetDisabled(id, true),
            ];
            #[cfg(feature = "registry-fixtures")]
            let edits = {
                let source = Node::new(
                    NodeKind::ModulationFixture {
                        audio: false,
                        bipolar: true,
                    },
                    "Control",
                    0.,
                    0.,
                );
                let modulation = Connection::modulation(&source, s.project().master(), send, 0.25);
                let depth = Target::Connection(modulation.id, diva_domain::Param::Depth);
                edits
                    .into_iter()
                    .chain([
                        Command::AddNode(source),
                        Command::Connect(modulation),
                        Command::AddCurve(depth),
                    ])
                    .collect()
            };
            assert!(s.apply(Command::Compound(edits)));
        });
        drain(&mut rt);
        let before = rt.state.session.snapshot();
        let revision = rt.state.session.revision();
        assert!(!rt.state.session.can_redo());
        let next = VstBus {
            id: Id::new(),
            index: 0,
            name: "Mono".into(),
            channels: 1,
            arrangement: 1 << 19,
        };
        let mut new_product = product;
        new_product.product_id = "22334455667788990011223344556677".into();
        new_product.name = "Candidate".into();
        for action in ["vst-replacement-cancel", "vst-replacement-confirm"] {
            rt.update(|s, tx| {
                tx.instant();
                let binding = Command::BindVstInstrument(
                    id,
                    VstInstrument {
                        outputs: vec![next.clone()],
                    },
                    Box::new(new_product.clone()),
                );
                let prepared = s
                    .session
                    .prepare(Command::ReplaceVst(Box::new(binding), BTreeMap::new()))
                    .unwrap();
                let details = mapping_details(&before, prepared.project(), id);
                assert_eq!(
                    details,
                    [
                        "No compatible output for 1 · Stereo",
                        "New output 1 · Mono",
                        "Disconnect 1 · Stereo → Master",
                        #[cfg(feature = "registry-fixtures")]
                        "Disconnect Modulation Control → Master Send from 1 · Stereo",
                        "Remove Shape automation (ParamID 7) · Different VST3 class",
                        #[cfg(feature = "registry-fixtures")]
                        "Remove Depth automation on Modulation Control → Master Send from 1 · Stereo",
                    ],
                );
                s.files.dialog = Some(Dialog::VstReplacement(Box::new(Replacement {
                    node: id,
                    prepared,
                    details,
                    base: before.clone(),
                    recent: "fixture".into(),
                })));
            });
            rt.frame(0.);
            assert!(rt.find("vst-replacement-preview").is_some());
            click(&mut rt, action);
            assert!(rt.find("file-dependencies").is_some());
            assert_eq!(rt.state.session.snapshot(), before);
            assert_eq!(rt.state.session.revision(), revision);
            assert!(!rt.state.session.can_redo());
        }
        assert!(rt.find("file-error").is_some());
    }
}
