use super::{Candidate, Workspace};
use crate::audio::Request;
use diva_domain::{Command, Id, ImpulseResponse, Project};
use diva_storage::{DependencyReport, StorageError};
use rune::{FileDialogOptions, Tx};
use std::collections::BTreeSet;

pub(super) fn invalid_regions<'a>(
    project: &'a Project,
    report: &'a DependencyReport,
) -> impl Iterator<Item = Id> + 'a {
    project.nodes.iter().filter_map(move |node| {
        let response = node.impulse_response?;
        let info = report.waveforms.get(&response.recording)?.info;
        response
            .region(info.frames, info.sample_rate)
            .is_err()
            .then_some(node.id)
    })
}

fn reaches_master(project: &Project, node: Id) -> bool {
    let mut pending = vec![node];
    let mut visited = BTreeSet::new();
    while let Some(id) = pending.pop() {
        if id == project.master().id {
            return true;
        }
        if visited.insert(id) {
            pending.extend(
                project
                    .connections
                    .iter()
                    .filter_map(|edge| (edge.from == id).then_some(edge.to)),
            );
        }
    }
    false
}

impl Workspace {
    pub(crate) fn import_impulse(&mut self, node: Id, tx: &mut Tx) {
        let options = FileDialogOptions {
            title: "Load impulse response".into(),
            message: Some("Diva will collect a copy of the response in this project.".into()),
            confirm_label: Some("Load".into()),
            ..Default::default()
        }
        .filter("Impulse response", &["wav", "flac"]);
        tx.open_file(
            options,
            move |session: &mut Workspace, result, _: &mut Tx| match result {
                Ok(Some(path)) => {
                    let rate = session.instrument_rate();
                    session.prepare_import(
                        super::Task::CollectImpulse,
                        move |mut files, project| {
                            let (asset, info) = files.collect_recording_with_info(&path)?;
                            let mut response = ImpulseResponse::new(asset.id);
                            let limit = u64::from(info.sample_rate)
                                * u64::from(ImpulseResponse::MAX_SECONDS);
                            if info.frames > limit {
                                response.end = Some(limit);
                            }
                            let candidate = Candidate::check(
                                files,
                                project,
                                path,
                                Command::SetImpulseResponse(node, Some(response), Some(asset)),
                                |issue| {
                                    issue.asset == Some(response.recording)
                                        || (issue.asset.is_none() && issue.nodes.contains(&node))
                                },
                            )?;
                            check_memory(&candidate.project, &candidate.report, rate)?;
                            Ok(candidate)
                        },
                        |_, _| {},
                    );
                }
                Ok(None) => (),
                Err(error) => session.notice = Some(error.to_string()),
            },
        );
    }

    pub(crate) fn edit_impulse(&mut self, node: Id, response: ImpulseResponse) {
        let active = self
            .session
            .project()
            .node(node)
            .and_then(|n| n.impulse_response);
        if active.is_none_or(|active| active.recording != response.recording) {
            return;
        }
        let Some(info) = self
            .files
            .dependencies
            .waveforms
            .get(&response.recording)
            .map(|w| w.info)
        else {
            return;
        };
        let result = response
            .region(info.frames, info.sample_rate)
            .map_err(StorageError::Invalid)
            .and_then(|_| {
                let draft = self.session.prepare(Command::SetImpulseResponse(
                    node,
                    Some(response),
                    None,
                ))?;
                check_memory(
                    &draft.snapshot(),
                    &self.files.dependencies,
                    self.instrument_rate(),
                )?;
                Ok(draft)
            });
        match result {
            Ok(draft) => {
                self.commit(draft);
            }
            Err(error) => self.notice = Some(error.to_string()),
        }
    }

    pub(crate) fn audition_impulse(&mut self, node: Id) {
        if self.status.playing {
            self.notice = Some("Pause playback to audition the impulse response.".into());
        } else if !reaches_master(self.project(), node) {
            self.notice =
                Some("Connect Convolution Reverb to Master to audition its response.".into());
        } else if self.files.ready() && self.recover_audio() {
            self.send_audio(Request::AuditionImpulse(node));
        }
    }
}

fn check_memory(
    project: &Project,
    report: &DependencyReport,
    rate: u32,
) -> Result<(), StorageError> {
    diva_engine::validate_convolution_memory(project, rate, |id| {
        report.waveforms.get(&id).map(|wave| wave.info)
    })
    .map_err(StorageError::from)
}
