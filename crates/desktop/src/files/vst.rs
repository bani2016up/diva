//! Discovery runs explicitly. Project data can identify a class but cannot
//! select a local module path or initiate a scan.
use super::{Dialog, Files, Task, Workspace};
use diva_vst3::Scan;
use rune::Tx;
use std::{sync::Arc, time::Duration};

impl Files {
    pub(crate) fn vst_scan(&self) -> &Scan {
        self.project.vst_scan()
    }
}

impl Workspace {
    pub(crate) fn instrument_rate(&self) -> u32 {
        self.status
            .device
            .as_ref()
            .map_or(48_000, |device| device.rate)
    }

    pub(crate) fn toggle_vst_node(&mut self, id: diva_domain::Id) {
        use diva_vst3::Mode;
        let project = self.session.project();
        let Some(node) = project.node(id) else { return };
        let Some(requirement) = project.vst_requirement(id) else {
            return;
        };
        if node.disabled {
            // Recover only this instance. An unrelated dependency failure
            // must not prevent restoring one supported node at a time.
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
                let message = format!(
                    "Cannot enable {}. {reason} Check the installation and scan VST3 again.",
                    node.name
                );
                if let Some(Dialog::Dependencies(error)) = &mut self.files.dialog {
                    *error = Some(message.clone());
                }
                self.notice = Some(message);
                return;
            }
        }
        if self.apply(diva_domain::Command::SetDisabled(id, !node.disabled))
            && let Some(Dialog::Dependencies(error)) = &mut self.files.dialog
        {
            *error = None;
        }
    }

    pub(crate) fn scan_vst3(
        &mut self,
        resume: impl FnOnce(&mut Self, &mut Tx, usize) + Send + 'static,
    ) {
        self.scan_with(
            || diva_vst3::scan(&diva_vst3::installed_roots(), Duration::from_secs(10)),
            resume,
        );
    }

    fn scan_with(
        &mut self,
        discover: impl FnOnce() -> Scan + Send + 'static,
        resume: impl FnOnce(&mut Self, &mut Tx, usize) + Send + 'static,
    ) {
        let mut files = self.files.project.clone();
        let base = self.session.snapshot();
        let project = Arc::clone(&base);
        self.work(
            Task::Scan,
            move |_| {
                let scan = Arc::new(discover());
                files.set_vst_scan(Arc::clone(&scan));
                (scan, files.check(&project))
            },
            move |s, (scan, mut report), tx| {
                if !s.matches_base(&base) {
                    return;
                }
                report.verify_instruments(&base, s.instrument_rate());
                // Treat a rescan as a candidate. Losing a working binding
                // would detach the current plan and silence healthy routes.
                let current = &s.files.dependencies.instruments;
                if s.files.ready()
                    && let Some(first) = report.issues.first()
                    && report.issues.iter().all(|issue| {
                        issue.asset.is_none()
                            && matches!(issue.nodes.as_slice(), [id] if current.contains_key(id))
                    })
                {
                    let detail = scan.failures.first().map_or_else(
                        || first.reason.clone(),
                        |failure| format!("{} · {}", failure.path.display(), failure.reason),
                    );
                    s.notice = Some(format!(
                        "Kept the previous VST3 scan. Could not reload {} · {detail}",
                        first.expected
                    ));
                    return;
                }
                let count = s.files.registry.set_vst_plugins(&scan);
                let status = crate::ui::count_label(count, "VST3 role", "VST3 roles");
                let message = if let Some(first) = scan.failures.first() {
                    format!(
                        "{status} · {} · {} · {}",
                        crate::ui::count_label(scan.failures.len(), "scan issue", "scan issues"),
                        first.path.display(),
                        first.reason
                    )
                } else {
                    format!("Found {status}")
                };
                s.files.project.set_vst_scan(scan);
                s.accept_report(base, report, true);
                s.notice = Some(message);
                resume(s, tx, count);
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use diva_vst3::Scan;
    use std::sync::Arc;

    #[test]
    fn explicit_scan_keeps_the_project_and_reports_incomplete_results() {
        use crate::tests::run_workspace;
        let mut rt = run_workspace();
        let before = rt.state.session.snapshot();
        rt.update(|s, _| {
            s.scan_with(
                || Scan {
                    classes: vec![],
                    failures: vec![diva_vst3::Failure {
                        path: "/missing/Kit.vst3".into(),
                        reason: "probe timed out".into(),
                    }],
                },
                |_, _, count| assert_eq!(count, 0),
            );
        });
        crate::files::tests::drain(&mut rt);
        assert_eq!(rt.state.session.snapshot(), before);
        assert!(!rt.state.session.is_dirty() && rt.state.files.ready());
        let notice = rt.state.notice.as_deref().unwrap();
        assert!(
            notice.contains("1 scan issue · /missing/Kit.vst3 · probe timed out"),
            "{notice}"
        );
    }

    #[test]
    fn a_failed_rescan_preserves_the_working_catalog_plan_and_playback() {
        use crate::{audio::Bridge, tests::run_workspace};
        use diva_domain::{
            Command, Id, Node, NodeKind, Requirement, Session, VstBus, VstInstrument,
        };
        let mut rt = run_workspace();
        let node = Node::new(NodeKind::Instrument, "Keys", 0., 0.);
        let id = node.id;
        let class = diva_vst3::Class {
            id: "11223344556677889900112233445566".into(),
            name: "Keys".into(),
            vendor: "Studio".into(),
            version: "1".into(),
            subcategories: vec![],
            sample32: true,
            buses: vec![],
        };
        let mut session = Session::new(rt.state.project().clone()).unwrap();
        session
            .execute(Command::Compound(vec![
                Command::AddNode(node),
                Command::BindVstInstrument(
                    id,
                    VstInstrument {
                        outputs: vec![VstBus {
                            id: Id::new(),
                            index: 0,
                            name: "Output".into(),
                            channels: 2,
                            arrangement: 3,
                        }],
                    },
                    Box::new(Requirement {
                        kind: "VST3".into(),
                        name: class.name.clone(),
                        vendor: class.vendor.clone(),
                        version: class.version.clone(),
                        product_id: class.id.clone(),
                        nodes: vec![id],
                        state: Some("opaque".into()),
                    }),
                ),
            ]))
            .unwrap();
        let installed = diva_vst3::Installed {
            class,
            module: "/local/Keys.vst3".into(),
        };
        let catalog = Arc::new(Scan {
            classes: vec![installed.clone()],
            failures: vec![],
        });
        rt.state.session = session;
        rt.state.files.verified = Some(rt.state.session.snapshot());
        rt.state.files.project.set_vst_scan(catalog.clone());
        rt.state
            .files
            .dependencies
            .instruments
            .insert(id, installed.clone());
        rt.state.audio = Some(Bridge::default());
        rt.state.status.playing = true;
        rt.update(|s, _| {
            s.scan_with(
                || Scan {
                    classes: vec![],
                    failures: vec![diva_vst3::Failure {
                        path: "/local/Keys.vst3".into(),
                        reason: "timeout".into(),
                    }],
                },
                |_, _, _| panic!("failed scan must not open the new catalog"),
            )
        });
        crate::files::tests::drain(&mut rt);
        assert!(rt.state.files.ready() && rt.state.audio_attached() && rt.state.status.playing);
        assert!(Arc::ptr_eq(&catalog, rt.state.files.project.vst_scan()));
        assert_eq!(
            rt.state.files.dependencies.instruments.get(&id),
            Some(&installed)
        );
        assert!(
            rt.state
                .notice
                .as_deref()
                .is_some_and(|s| s.contains("Keys") && s.contains("timeout"))
        );
    }
}
