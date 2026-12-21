//! Render a committed stereo Master without touching the live playback plan.
mod range;
mod view;

use super::{Dialog, Task, Workspace};
use crate::ui::{count_label, field};
use diva_domain::{Project, Time};
use diva_storage::{
    DependencyReport, ExportConsent, ExportOptions, ExportReport, StorageError, WaveFormat,
};
use range::{Range, bar, parse};
use rune::{FileDialogOptions, TextEdit, Tx};
use std::path::PathBuf;
use std::sync::Arc;
pub(super) use view::progress_panel;

pub(super) struct Wave {
    range: Range,
    full: (Time, Time),
    loop_bounds: (Time, Time),
    selection: Option<(Time, Time)>,
    fields: [TextEdit; 3],
    format: WaveFormat,
    rate: u32,
    normalize: bool,
    target: PathBuf,
    error: Option<String>,
    warning: Option<String>,
    consent: ExportConsent,
}

impl Wave {
    fn new(s: &Workspace) -> Self {
        let project = s.session.project();
        let selection = project.selection_span(&s.selected);
        let options = ExportOptions::defaults(project, &s.selected);
        let loop_range = project.loop_range;
        Self {
            range: if selection.is_some() {
                Range::Selection
            } else if loop_range.enabled {
                Range::Loop
            } else {
                Range::Full
            },
            full: (Time::ZERO, project.length),
            loop_bounds: (loop_range.start, loop_range.end),
            selection,
            fields: [
                field(bar(options.start)),
                field(bar(options.end)),
                field("0"),
            ],
            rate: options.rate,
            format: options.format,
            normalize: options.normalize,
            target: s.files.project.suggested_wav(project),
            error: None,
            warning: None,
            consent: ExportConsent::default(),
        }
    }

    fn options(&self) -> Result<ExportOptions, &'static str> {
        let [start, end, tail] = &self.fields;
        let start = parse(&start.text).ok_or("Enter a start bar of at least 1.")?;
        let end = parse(&end.text).ok_or("Enter a valid exclusive end bar.")?;
        if end <= start || end > self.full.1 {
            return Err("Choose a later end bar inside the song.");
        }
        let tail_seconds = tail
            .text
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|value| (0.0..=30.0).contains(value))
            .ok_or("Tail must be 0 to 30 seconds.")?;
        Ok(ExportOptions {
            start,
            end,
            tail_seconds,
            format: self.format,
            rate: self.rate,
            normalize: self.normalize,
        })
    }

    fn validated(&self, project: &Project) -> Result<(ExportOptions, u64), String> {
        let options = self.options()?;
        let frames = options.frames(project).map_err(|error| error.to_string())?;
        Ok((options, frames))
    }

    fn estimate(&self, project: &Project) -> Result<String, String> {
        let (_, frames) = self.validated(project)?;
        let seconds = frames as f64 / f64::from(self.rate);
        let mb = frames as f64 * f64::from(self.format.bits()) / 4_000_000.;
        Ok(format!(
            "{seconds:.3} s · {} · {mb:.1} MB",
            count_label(frames, "frame", "frames")
        ))
    }

    fn ask_consent(&mut self, reason: &StorageError) {
        self.warning = Some(match reason {
            StorageError::NeedsReplacement => {
                self.consent.replace = true;
                "Replace the existing WAV file?".into()
            }
            StorageError::Silent => {
                self.consent.silence = true;
                "The Master is silent. Export silence?".into()
            }
            StorageError::Clipping(peak) => {
                self.consent.clipping = true;
                format!(
                    "Master peak {:.2} dBFS. Export clipped PCM?",
                    20. * peak.log10()
                )
            }
            _ => return,
        });
    }
}

impl Workspace {
    pub(super) fn open_export(&mut self) {
        if !self.files.ready() {
            self.files.dialog = Some(Dialog::Dependencies(None));
            return;
        }
        self.pause();
        self.files.dialog = Some(Dialog::Export(Box::new(Wave::new(self))));
    }

    fn wave_mut(&mut self) -> Option<&mut Wave> {
        match self.files.dialog.as_mut()? {
            Dialog::Export(editor) => Some(editor),
            _ => None,
        }
    }

    fn choose_wav(&mut self, tx: &mut Tx, render: bool) {
        let Some(editor) = self.wave_mut() else {
            return;
        };
        let options = FileDialogOptions {
            title: "Export WAV".into(),
            file_name: editor
                .target
                .file_name()
                .map(|name| name.to_string_lossy().to_string()),
            directory: editor
                .target
                .parent()
                .filter(|d| !d.as_os_str().is_empty())
                .map(|d| d.to_owned()),
            confirm_label: Some(if render { "Export" } else { "Choose" }.into()),
            ..Default::default()
        }
        .filter("Stereo WAV", &["wav"]);
        tx.save_file(
            options,
            move |s: &mut Workspace, choice, tx: &mut Tx| match choice {
                Ok(Some(path)) => {
                    if let Some(editor) = s.wave_mut() {
                        editor.target = path;
                        editor.error = None;
                        if render {
                            s.start_export(tx);
                        }
                    }
                }
                Ok(None) => (),
                Err(error) => {
                    if let Some(editor) = s.wave_mut() {
                        editor.error = Some(error.to_string());
                    }
                }
            },
        );
    }

    fn start_export(&mut self, tx: &mut Tx) {
        let Some(Dialog::Export(editor)) = &self.files.dialog else {
            return;
        };
        let Ok((options, _)) = editor.validated(self.session.project()) else {
            return;
        };
        tx.blur();
        tx.instant();
        if editor.target.is_relative() {
            self.choose_wav(tx, true);
            return;
        }
        let consent = editor.consent;
        let target = editor.target.clone();
        let files = self.files.project.clone();
        let snapshot = self.session.snapshot();
        let base = Arc::clone(&snapshot);
        self.work(
            Task::Export,
            move |progress| {
                files.export(&snapshot, &target, &options, consent, |fraction| {
                    progress.update(fraction)
                })
            },
            move |s, result, _| s.finish_export(base, result),
        );
    }

    fn finish_export(
        &mut self,
        snapshot: Arc<Project>,
        result: Result<ExportReport, StorageError>,
    ) {
        match result {
            Ok(report) => {
                use crate::signals::master::value;
                let maximum = |[l, r]: [f32; 2]| value(Some(l.max(r)), 2);
                let normalized = if report.gain == 1. {
                    ""
                } else {
                    " (normalized)"
                };
                self.notice = Some(format!(
                    "Exported {} · Master peak {} dBFS · WAV {} LUFS · {} dBTP · {} dBFS{normalized}",
                    count_label(report.frames, "frame", "frames"),
                    value(Some(20. * report.peak.log10()), 2),
                    value(report.integrated_lufs, 1),
                    maximum(report.true_peak_db),
                    maximum(report.sample_peak_db)
                ));
            }
            Err(
                error @ (StorageError::NeedsReplacement
                | StorageError::Silent
                | StorageError::Clipping(_)),
            ) => {
                if let Some(editor) = self.wave_mut() {
                    editor.ask_consent(&error);
                }
                return;
            }
            Err(StorageError::Unresolved(issues)) => {
                self.verified(
                    snapshot,
                    DependencyReport {
                        issues,
                        ..Default::default()
                    },
                    true,
                );
                return;
            }
            Err(StorageError::Cancelled) => self.notice = Some("Export cancelled".into()),
            Err(error) => self.notice = Some(format!("Export failed. {error}")),
        }
        self.files.dialog = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn master_meter_export_keeps_the_original_peak_alongside_the_normalized_file() {
        let mut s = Workspace::default();
        s.finish_export(
            s.session.snapshot(),
            Ok(ExportReport {
                frames: 48000,
                peak: 0.25,
                gain: 3.565,
                sample_peak_db: [-1., -2.],
                true_peak_db: [-0.8, -1.9],
                integrated_lufs: Some(-14.),
            }),
        );
        let message = s.notice.unwrap();
        assert!(message.contains("Master peak -12.04 dBFS"), "{message}");
        assert!(message.contains("-1.00 dBFS") && message.contains("normalized"));
    }
}
