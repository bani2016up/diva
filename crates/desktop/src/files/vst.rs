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
