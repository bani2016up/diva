//! Prepare a collected patch or recording before the one global editing command becomes visible.
mod convolution;
mod sampler;

use super::{Dialog, Files, Task, Workspace};
use diva_domain::{Command, Id, Node, Project, Session};
use diva_storage::{DependencyIssue, DependencyReport, ProjectFiles, StorageError};
use rune::{FileDialogOptions, Tx};
use std::path::PathBuf;
use std::sync::Arc;

/// A new Instrument stays off the canvas until its collected patch is usable.
pub(crate) enum PatchTarget {
    Existing(Id),
    New(Box<Node>),
}

impl PatchTarget {
    fn id(&self) -> Id {
        match self {
            Self::Existing(id) => *id,
            Self::New(node) => node.id,
        }
    }
}

fn bindings(p: &Project) -> impl Iterator<Item = (Id, Id)> + '_ {
    p.nodes.iter().flat_map(|node| {
        node.patch
            .iter()
            .map(|patch| patch.id)
            .chain(node.recording_ids())
            .map(move |resource| (node.id, resource))
    })
}

// The dependency dialog also names layers with a region past EOF.
// A marker drag within the verified file never needs a new decode.
fn invalid_regions<'a>(
    project: &'a Project,
    report: &'a DependencyReport,
) -> impl Iterator<Item = (Id, usize)> + 'a {
    project.nodes.iter().flat_map(move |node| {
        node.layers()
            .iter()
            .enumerate()
            .filter_map(move |(i, layer)| {
                let wave = report.waveforms.get(&layer.recording)?;
                (!layer.valid_region(wave.info.frames)).then_some((node.id, i))
            })
    })
}

fn same_bindings(before: &Project, after: &Project, report: &DependencyReport) -> bool {
    fn plugins(
        project: &Project,
    ) -> impl Iterator<
        Item = (
            Id,
            Option<&diva_domain::VstInstrument>,
            Option<&diva_domain::VstEffect>,
            bool,
        ),
    > {
        project.nodes.iter().filter(|n| n.is_vst_hosted()).map(|n| {
            (
                n.id,
                n.vst_instrument.as_ref(),
                n.vst_effect.as_deref(),
                n.disabled,
            )
        })
    }
    diva_vst3::same_processing_state(&before.requirements, &after.requirements)
        && bindings(before).eq(bindings(after))
        && plugins(before).eq(plugins(after))
        && invalid_regions(before, report).eq(invalid_regions(after, report))
        && convolution::invalid_regions(before, report)
            .eq(convolution::invalid_regions(after, report))
}

impl Files {
    pub(crate) fn ready(&self) -> bool {
        self.pending_check.is_none()
            && !self
                .worker
                .as_ref()
                .is_some_and(|w| matches!(w.task, Task::Check))
            && self.dependencies.is_ready()
    }

    fn current(&self, project: &Project) -> bool {
        self.verified.as_ref().map_or_else(
            || {
                project
                    .requirements
                    .iter()
                    .all(|r| project.vst_node(r).is_some_and(|node| node.disabled))
                    && bindings(project).next().is_none()
            },
            |known| same_bindings(known, project, &self.dependencies),
        )
    }
}

impl Workspace {
    pub(crate) fn file_changed(&mut self) {
        if self.files.current(self.session.project()) {
            self.refresh_audio();
        } else {
            self.check_dependencies(false);
        }
    }

    pub(super) fn check_dependencies(&mut self, explicit: bool) {
        self.files.pending_check = Some(explicit || self.files.pending_check == Some(true));
        self.refresh_audio();
        self.run_check();
    }

    pub(super) fn run_check(&mut self) {
        if self.files.worker.is_some() {
            return;
        }
        let Some(explicit) = self.files.pending_check.take() else {
            return;
        };
        let project = self.session.snapshot();
        let base = Arc::clone(&project);
        let files = self.files.project.clone();
        self.work(
            Task::Check,
            move |_| files.check(&project),
            move |s, report, _| {
                s.verified(base, report, explicit);
            },
        );
    }

    pub(super) fn verified(
        &mut self,
        snapshot: Arc<Project>,
        mut report: DependencyReport,
        explicit: bool,
    ) {
        if !same_bindings(&snapshot, self.session.project(), &report) {
            self.check_dependencies(explicit);
            return;
        }
        if explicit
            || !report.is_ready()
            || !self.files.current(&snapshot)
            || report.instruments != self.files.dependencies.instruments
        {
            report.verify_instruments(&snapshot, self.instrument_rate());
        }
        self.accept_report(snapshot, report, explicit);
    }

    pub(super) fn accept_report(
        &mut self,
        snapshot: Arc<Project>,
        report: DependencyReport,
        explicit: bool,
    ) {
        self.files.verified = Some(snapshot);
        self.files.dependencies = report;
        self.files.pending_check = None;
        if !self.files.dependencies.is_ready() {
            self.files.dialog = Some(Dialog::Dependencies(None));
        } else if explicit {
            if self
                .session
                .project()
                .nodes
                .iter()
                .any(|node| node.disabled)
            {
                self.return_to_dependencies();
                self.notice = Some("All enabled project resources are available".into());
            } else {
                self.files.dialog = None;
                self.notice = Some("All project resources are available".into());
            }
        }
        self.refresh_audio();
    }

    pub(crate) fn assign_sound(&mut self, target: PatchTarget, sound_id: &str) {
        let Some(sound) = self.files.registry.sound(sound_id) else {
            self.notice = Some("That sound is unavailable in the local library".into());
            return;
        };
        self.prepare_patch(
            target,
            sound.sfz.clone(),
            sound.name.clone(),
            Some(sound.version.clone()),
            Some(crate::library::bank_key(sound_id)),
        );
    }

    pub(crate) fn import_sfz(&mut self, id: Id, tx: &mut Tx) {
        let options = FileDialogOptions {
            title: "Import SFZ".into(),
            message: Some(
                "Diva will collect the definition, includes and samples for this project.".into(),
            ),
            confirm_label: Some("Import".into()),
            ..Default::default()
        }
        .filter("SFZ instrument", &["sfz"]);
        tx.open_file(
            options,
            move |s: &mut Workspace, result, _: &mut Tx| match result {
                Ok(Some(path)) => {
                    let name = path
                        .file_stem()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .to_string();
                    s.prepare_patch(PatchTarget::Existing(id), path, name, None, None);
                }
                Ok(None) => (),
                Err(error) => s.notice = Some(error.to_string()),
            },
        );
    }

    fn prepare_patch(
        &mut self,
        target: PatchTarget,
        path: PathBuf,
        bank: String,
        version: Option<String>,
        recent: Option<String>,
    ) {
        let inserted = matches!(target, PatchTarget::New(_)).then(|| target.id());
        self.prepare_import(
            Task::CollectInstrument,
            move |files, project| Candidate::prepare(files, project, target, path, bank, version),
            move |s, tx| {
                if let Some(id) = inserted {
                    s.finish_insert(id, tx);
                }
                if let Some(key) = recent {
                    s.record_recent(key);
                }
            },
        );
    }

    pub(crate) fn import_recording(&mut self, player: Id, tx: &mut Tx) {
        let options = FileDialogOptions {
            title: "Import recording".into(),
            message: Some("Diva will copy this recording into the project.".into()),
            confirm_label: Some("Import".into()),
            ..Default::default()
        }
        .filter("Audio recordings", &["wav", "flac"]);
        tx.open_file(
            options,
            move |s: &mut Workspace, result, _: &mut Tx| match result {
                Ok(Some(path)) => s.prepare_import(
                    Task::CollectRecording,
                    move |mut files, project| {
                        let mut loaded = project
                            .node(player)
                            .ok_or(StorageError::Invalid("Audio Player was removed"))?
                            .recordings
                            .clone();
                        let recording = files.collect_recording(&path)?;
                        let id = recording.id;
                        loaded.push(id);
                        let command = Command::SetRecordings(player, loaded, vec![recording]);
                        Candidate::check(files, project, path, command, |issue| {
                            issue.asset == Some(id)
                        })
                    },
                    move |s, _| {
                        s.timeline.recording.remove(&player);
                    },
                ),
                Ok(None) => (),
                Err(error) => s.notice = Some(error.to_string()),
            },
        );
    }

    fn prepare_import(
        &mut self,
        task: Task,
        prepare: impl FnOnce(ProjectFiles, &Project) -> Result<Candidate, StorageError> + Send + 'static,
        finish: impl FnOnce(&mut Workspace, &mut Tx) + Send + 'static,
    ) {
        let files = self.files.project.clone();
        let base = self.session.snapshot();
        let before = Arc::clone(&base);
        self.notice = None;
        self.work(
            task,
            move |_| prepare(files, &before),
            move |s, result, tx| match result {
                Ok(mut next) if s.matches_base(&base) => {
                    if !next.report.is_ready()
                        || next.report.instruments != s.files.dependencies.instruments
                    {
                        next.report
                            .verify_instruments(&next.project, s.instrument_rate());
                    }
                    let previous = std::mem::replace(&mut s.files.project, next.files);
                    let old_report = std::mem::replace(&mut s.files.dependencies, next.report);
                    let old_bindings = s.files.verified.replace(next.project);
                    if !s.apply(next.command) {
                        s.files.project = previous;
                        s.files.dependencies = old_report;
                        s.files.verified = old_bindings;
                    } else {
                        finish(s, tx);
                        if !s.files.ready() {
                            s.files.dialog = Some(Dialog::Dependencies(None));
                        }
                    }
                }
                Ok(_) => (),
                Err(error) => s.notice = Some(format!("Import failed. {error}")),
            },
        );
    }
}

/// The provisional session validates the complete snapshot without touching the live Undo stack.
struct Candidate {
    files: ProjectFiles,
    command: Command,
    project: Arc<Project>,
    report: DependencyReport,
}

impl Candidate {
    fn prepare(
        mut files: ProjectFiles,
        project: &Project,
        target: PatchTarget,
        path: PathBuf,
        bank: String,
        version: Option<String>,
    ) -> Result<Self, StorageError> {
        let (mut patch, assets) =
            files.collect(&path, &bank, version.as_deref().unwrap_or("Local"))?;
        if version.is_none() {
            patch.version = format!("SHA-256 {}", &assets[0].checksum[..12]);
        }
        let id = target.id();
        let bind = Command::SetPatch(id, patch, assets);
        let command = match target {
            PatchTarget::Existing(_) => bind,
            PatchTarget::New(node) => Command::Compound(vec![Command::AddNode(*node), bind]),
        };
        Self::check(files, project, path, command, |issue| {
            issue.asset.is_some() && issue.nodes.contains(&id)
        })
    }

    fn check(
        files: ProjectFiles,
        project: &Project,
        path: PathBuf,
        command: Command,
        import_failed: impl Fn(&DependencyIssue) -> bool,
    ) -> Result<Self, StorageError> {
        Self::validate(files, project, command, |issue| {
            import_failed(issue).then(|| path.clone())
        })
    }

    fn validate(
        files: ProjectFiles,
        project: &Project,
        command: Command,
        rejected_source: impl Fn(&DependencyIssue) -> Option<PathBuf>,
    ) -> Result<Self, StorageError> {
        let draft = Session::new(project.clone())?
            .prepare(command.clone())?
            .snapshot();
        let report = files.check(&draft);
        // Preserve the full report. An older missing take can share the same node.
        for issue in &report.issues {
            if let Some(path) = rejected_source(issue) {
                return Err(StorageError::Asset(path, issue.reason.clone()));
            }
        }
        Ok(Self {
            files,
            command,
            project: draft,
            report,
        })
    }
}
