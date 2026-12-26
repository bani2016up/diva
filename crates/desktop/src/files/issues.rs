//! Every failure stays visible and actionable, including repeated uses of one patch.
use super::{
    Dialog, Task, Workspace,
    dialogs::{action, panel, with_error},
};
use crate::{layout::Layout, ui::*};
use diva_domain::Id;
use rune::{El, FileDialogOptions, ScrollSpec, Tx, col, el};

impl Workspace {
    pub(super) fn dependency_panel(&self, layout: Layout, error: Option<&str>) -> El {
        let issues = &self.files.dependencies.issues;
        let height = (148. + 95. * issues.len().max(1) as f32).min(layout.height - 40.);
        let title = if issues.is_empty() {
            "All project resources are available".into()
        } else {
            count_label(issues.len(), "resource issue", "resource issues")
        };
        let explanation = if issues.is_empty() {
            format!(
                "{} collected files. Recheck to verify every file on disk.",
                self.session.project().assets.len()
            )
        } else {
            "You can keep editing. Resolve every issue to play, audition or export.".into()
        };
        let mut list = col()
            .key("dependency-list")
            .absolute(16., 74.)
            .size(728., height - 139.)
            .scroll(ScrollSpec {
                stick_bottom: false,
            });
        for (i, issue) in issues.iter().enumerate() {
            let nodes = issue
                .nodes
                .iter()
                .filter_map(|&id| self.session.project().node(id))
                .map(|n| n.name.as_str())
                .collect::<Vec<_>>()
                .join(", ");
            let context = format!("{} · {}", issue.version, nodes);
            let mut row = el()
                .key(format!("dependency-{i}"))
                .w_full()
                .h(92.)
                .shrink_by(0.)
                .border(1., rgb(LINE))
                .fill(rgb(SURFACE))
                .child(
                    label(&issue.expected)
                        .absolute(12., 10.)
                        .w(589.)
                        .help(&issue.expected),
                )
                .child(
                    label(&context)
                        .absolute(12., 35.)
                        .w(589.)
                        .color(rgb(MUTED))
                        .help(context),
                )
                .child(
                    label(&issue.reason)
                        .absolute(12., 60.)
                        .w(700.)
                        .color(rgb(ACCENT))
                        .help(&issue.reason),
                );
            if let Some(id) = issue.asset {
                row = row.child(
                    action(&format!("locate-{id}"), "Locate…", 614., 11., false).on_press(
                        move |s: &mut Workspace, tx: &mut Tx| s.choose_replacement(id, tx),
                    ),
                );
            }
            list = list.child(row);
        }
        let panel = panel(layout, "file-dependencies", &title, 760., height);
        let scan = self
            .project()
            .nodes
            .iter()
            .any(diva_domain::Node::is_vst_hosted);
        let panel = if scan {
            panel.child(
                action("file-scan-vst3", "Scan VST3", 430., height - 46., false)
                    .help("Scan trusted VST3 folders, then check saved classes and bus layouts.")
                    .on_press(|s: &mut Workspace| s.scan_vst3(|_, _, _| {})),
            )
        } else {
            panel
        };
        with_error(panel, error, if scan { 399. } else { 508. }, height - 39.)
            .child(label(explanation).absolute(16., 43.).color(rgb(MUTED)))
            .child(list)
            .child(
                action("file-recheck", "Recheck", 538., height - 46., false)
                    .on_press(|s: &mut Workspace| s.check_dependencies(true)),
            )
            .child(
                action("file-close", "Close", 646., height - 46., true).on_press(Self::cancel_file),
            )
    }

    pub(crate) fn choose_replacement(&self, asset: Id, tx: &mut Tx) {
        let options = FileDialogOptions {
            title: "Locate the original file".into(),
            message: Some(
                "The replacement must match the saved byte length and SHA-256 checksum.".into(),
            ),
            ..Default::default()
        };
        tx.open_file(
            options,
            move |s: &mut Workspace, result, _: &mut Tx| match result {
                Ok(Some(path)) => {
                    let project = s.session.snapshot();
                    let files = s.files.project.clone();
                    let base = project.clone();
                    s.work(
                        Task::Check,
                        move |_| {
                            files
                                .locate(&project, asset, &path)
                                .map(|_| files.check(&project))
                        },
                        move |s, reply, _| match reply {
                            Ok(report) => s.verified(base, report, true),
                            Err(error) => {
                                s.files.dialog = Some(Dialog::Dependencies(Some(format!(
                                    "Could not restore file. {error}"
                                ))))
                            }
                        },
                    );
                }
                Ok(None) => (),
                Err(error) => s.files.dialog = Some(Dialog::Dependencies(Some(error.to_string()))),
            },
        )
    }
}
