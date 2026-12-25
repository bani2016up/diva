use crate::{ProjectFiles, Result, StorageError, WaveFormat};
use diva_domain::{Id, Project, Time};
use diva_engine::{MasterMeter, Offline, frames_for_range};
use std::fs::File;
use std::io::{Read, Seek, Write};
use std::path::Path;
use tempfile::NamedTempFile;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ExportOptions {
    pub start: Time,
    pub end: Time,
    pub rate: u32,
    pub format: WaveFormat,
    pub tail_seconds: f64,
    pub normalize: bool,
}

impl ExportOptions {
    pub fn defaults(project: &Project, selection: &[Id]) -> Self {
        let range = project.loop_range;
        let (start, end) = project
            .selection_span(selection)
            .or_else(|| range.enabled.then_some((range.start, range.end)))
            .unwrap_or((Time::ZERO, project.length));
        Self {
            start,
            end,
            rate: 48_000,
            format: WaveFormat::Pcm24,
            tail_seconds: 0.,
            normalize: false,
        }
    }

    /// Validate the requested stereo duration and RIFF capacity without preparing a sampler.
    pub fn frames(&self, project: &Project) -> Result<u64> {
        self.layout(project).map(|(frames, _)| frames)
    }

    fn layout(&self, project: &Project) -> Result<(u64, Vec<u8>)> {
        let frames = frames_for_range(project, self.rate, self.start, self.end, self.tail_seconds)?;
        if frames == 0 {
            return Err(StorageError::Invalid(
                "Choose a range of at least one sample frame",
            ));
        }
        Ok((frames, self.format.header(frames, self.rate)?))
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Default)]
pub struct ExportConsent {
    pub replace: bool,
    pub silence: bool,
    pub clipping: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ExportReport {
    pub frames: u64,
    /// Maximum absolute Master sample before optional normalization or PCM saturation.
    pub peak: f32,
    pub gain: f32,
    /// Final WAV, including normalization, integer clipping and quantization.
    pub sample_peak_db: [f32; 2],
    pub true_peak_db: [f32; 2],
    pub integrated_lufs: Option<f32>,
}

type Progress<'a> = &'a mut dyn FnMut(f32) -> bool;

fn update(progress: Progress<'_>, fraction: f32) -> Result<()> {
    progress(fraction)
        .then_some(())
        .ok_or(StorageError::Cancelled)
}

impl ProjectFiles {
    /// Render once, in isolation, using the exact project revision supplied by the editor.
    /// The callback returns false to cancel. No destination is replaced before successful completion.
    pub fn export(
        &self,
        project: &Project,
        target: &Path,
        options: &ExportOptions,
        consent: ExportConsent,
        mut progress: impl FnMut(f32) -> bool,
    ) -> Result<ExportReport> {
        project.validate()?;
        let ExportOptions {
            start,
            end,
            rate,
            format,
            tail_seconds,
            normalize,
        } = *options;
        let (frames, header) = options.layout(project)?;
        let target = self.export_path(target, consent.replace)?;
        let parent = target.parent().expect("absolute export destination");
        update(&mut progress, 0.)?;
        let report = self.check_for(project, diva_vst3::Mode::Offline);
        if let Some(first) = report.issues.first() {
            // An offline restriction must not replace the live dependency report.
            if report.issues.iter().all(|i| i.asset.is_none()) && self.check(project).is_ready() {
                return Err(StorageError::OfflinePlugin(format!(
                    "{} · {}",
                    first.expected, first.reason
                )));
            }
            return Err(StorageError::Unresolved(report.issues));
        }
        let mut renderer = Offline::with_instruments(
            project,
            &report.render_paths(),
            &report.instruments,
            rate,
            start,
            end,
            tail_seconds,
        )?;
        if self.export_parent(parent, true)? != parent {
            return Err(StorageError::UnsafePath(parent.into()));
        }
        let mut output = NamedTempFile::new_in(parent)?;
        output.write_all(&header)?;
        let mut spool = if normalize {
            Some(tempfile::tempfile_in(parent)?)
        } else {
            None
        };
        let raw_format = if normalize {
            WaveFormat::Float32
        } else {
            format
        };
        let destination = spool.as_mut().unwrap_or_else(|| output.as_file_mut());
        let mut meter = MasterMeter::new(rate);
        render(
            &mut renderer,
            (!normalize).then_some(&mut meter),
            destination,
            raw_format,
            if normalize { 0.8 } else { 0.99 },
            &mut progress,
        )?;
        let peak = renderer.peak();
        if peak == 0. && !consent.silence {
            return Err(StorageError::Silent);
        }
        if peak > 1. && !normalize && format != WaveFormat::Float32 && !consent.clipping {
            return Err(StorageError::Clipping(peak));
        }
        let gain = if normalize && peak > 0. {
            10f32.powf(-1. / 20.) / peak
        } else {
            1.
        };
        if let Some(mut raw) = spool {
            normalize_samples(
                &mut raw,
                output.as_file_mut(),
                &mut meter,
                format,
                frames,
                gain,
                &mut progress,
            )?;
        }
        output.as_file().sync_all()?;
        update(&mut progress, 1.)?;
        if self.export_path(&target, consent.replace)? != target {
            return Err(StorageError::UnsafePath(target));
        }
        if consent.replace {
            output.persist(target)?;
        } else {
            output.persist_noclobber(target)?;
        }
        let measured = meter.finish();
        Ok(ExportReport {
            frames,
            peak,
            gain,
            sample_peak_db: measured.sample_peak_db,
            true_peak_db: measured.true_peak_db,
            integrated_lufs: measured.integrated,
        })
    }
}

const CHUNK: usize = 4096;

fn render(
    renderer: &mut Offline,
    mut meter: Option<&mut MasterMeter>,
    destination: &mut File,
    format: WaveFormat,
    weight: f32,
    progress: Progress<'_>,
) -> Result<()> {
    let mut frames = [[0f32; 2]; CHUNK];
    let mut bytes = Vec::with_capacity(CHUNK * 8);
    let mut written = 0u64;
    loop {
        let count = renderer.read(&mut frames)?;
        if count == 0 {
            break;
        }
        format.write(
            destination,
            &mut bytes,
            frames[..count].iter().flatten().copied(),
        )?;
        if let Some(meter) = meter.as_deref_mut() {
            format.meter(&bytes, meter);
        }
        written += count as u64;
        update(progress, weight * written as f32 / renderer.frames() as f32)?;
    }
    if written != renderer.frames() {
        return Err(StorageError::Invalid(
            "The offline render ended before the requested frame count",
        ));
    }
    Ok(())
}

/// Read back the same performance so round-robin and randomized SFZ regions cannot change the peak.
fn normalize_samples(
    raw: &mut File,
    output: &mut File,
    meter: &mut MasterMeter,
    format: WaveFormat,
    frames: u64,
    gain: f32,
    progress: Progress<'_>,
) -> Result<()> {
    raw.rewind()?;
    let mut bytes = [0u8; CHUNK * 8];
    let mut encoded = Vec::with_capacity(CHUNK * 8);
    let mut written = 0;
    while written < frames {
        let count = (frames - written).min(CHUNK as u64);
        let chunk = &mut bytes[..count as usize * 8];
        raw.read_exact(chunk)?;
        let values = chunk
            .as_chunks::<4>()
            .0
            .iter()
            .map(|&sample| f32::from_le_bytes(sample) * gain);
        format.write(output, &mut encoded, values)?;
        format.meter(&encoded, meter);
        written += count;
        update(progress, 0.8 + 0.19 * written as f32 / frames as f32)?;
    }
    Ok(())
}
