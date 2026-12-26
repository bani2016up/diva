//! Prepare a whole selection of recordings before publishing any layer.
use super::{Candidate, Task};
use crate::Workspace;
use diva_domain::{Command, Id, MAX_SAMPLE_LAYERS, SampleLayer};
use diva_storage::StorageError;
use rune::{FileDialogOptions, Tx};
use std::{collections::BTreeMap, path::PathBuf};

enum Source {
    File(PathBuf),
    Existing { recording: Id, frames: u64 },
}

impl Workspace {
    pub(crate) fn import_layers(&mut self, node: Id, replace: Option<Id>, tx: &mut Tx) {
        let options = FileDialogOptions {
            title: if replace.is_some() {
                "Replace layer recording"
            } else {
                "Import Sampler layers"
            }
            .into(),
            message: Some("Diva will copy the selected recordings into the project.".into()),
            confirm_label: Some("Import".into()),
            ..Default::default()
        }
        .filter("Audio recordings", &["wav", "flac"]);
        if replace.is_some() {
            tx.open_file(options, move |s: &mut Workspace, result, _| match result {
                Ok(Some(file)) => s.prepare_layers(node, replace, vec![Source::File(file)]),
                Ok(None) => (),
                Err(error) => s.notice = Some(error.to_string()),
            });
        } else {
            tx.open_files(options, move |s: &mut Workspace, result, _| match result {
                Ok(Some(files)) => {
                    s.prepare_layers(node, None, files.into_iter().map(Source::File).collect())
                }
                Ok(None) => (),
                Err(error) => s.notice = Some(error.to_string()),
            });
        }
    }

    pub(crate) fn use_layer_recording(&mut self, node: Id, replace: Option<Id>, recording: Id) {
        let Some(wave) = self.files.dependencies.waveforms.get(&recording) else {
            self.notice = Some("Locate the recording in Dependencies first.".into());
            return;
        };
        self.prepare_layers(
            node,
            replace,
            vec![Source::Existing {
                recording,
                frames: wave.info.frames,
            }],
        );
    }

    fn prepare_layers(&mut self, node: Id, replace: Option<Id>, sources: Vec<Source>) {
        if sources.is_empty() {
            return;
        }
        self.prepare_import(
            Task::CollectRecording,
            move |mut files, project| {
                let sampler = project
                    .node(node)
                    .ok_or(StorageError::Invalid("Sampler was removed"))?;
                if replace.is_none() && sampler.layers().len() + sources.len() > MAX_SAMPLE_LAYERS {
                    return Err(StorageError::Invalid("A Sampler can hold up to 64 layers"));
                }
                let mut edits = Vec::with_capacity(sources.len());
                let mut recordings = BTreeMap::new();
                for source in sources {
                    let (recording, frames, asset, path) = match source {
                        Source::File(file) => {
                            let (asset, info) = files.collect_recording_with_info(&file)?;
                            (asset.id, info.frames, Some(asset), file)
                        }
                        Source::Existing { recording, frames } => {
                            let asset = project
                                .assets
                                .iter()
                                .find(|a| a.id == recording)
                                .ok_or(StorageError::Invalid("Recording was removed"))?;
                            (recording, frames, None, PathBuf::from(&asset.path))
                        }
                    };
                    recordings.insert(recording, path);
                    edits.push(if let Some(id) = replace {
                        let mut layer = sampler
                            .layer(id)
                            .ok_or(StorageError::Invalid("Layer was removed"))?
                            .clone();
                        layer.retarget(recording, frames);
                        Command::EditSampleLayer(node, layer, asset)
                    } else {
                        Command::AddSampleLayer(node, SampleLayer::new(recording, frames), asset)
                    });
                }
                Candidate::validate(files, project, Command::Compound(edits), |issue| {
                    recordings.get(&issue.asset?).cloned()
                })
            },
            move |s, _| s.select_sample_layer(node, replace),
        );
    }
}
