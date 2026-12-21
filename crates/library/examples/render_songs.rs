//! Reproduce the portable D17 fixtures in a fresh output directory.
use diva_domain::Project;
use diva_library::Library;
use diva_storage::{ExportConsent, ExportOptions, ProjectFiles};
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

fn main() -> Result<(), Box<dyn Error>> {
    let output = PathBuf::from(
        std::env::args_os()
            .nth(1)
            .ok_or("Pass a fresh output directory")?,
    );
    fs::create_dir(&output)?;
    let library = Library::bundled()?;
    for (name, compose, tail) in [
        (
            "First Light",
            Library::showcase as fn(&Library, &mut ProjectFiles) -> _,
            1.5,
        ),
        ("Night Drive", Library::night_drive, 2.0),
    ] {
        let mut files = ProjectFiles::scratch();
        let project: Project = compose(&library, &mut files)?;
        assert_eq!(project.name, name);
        files.save_as(&project, &output, name)?;
        drop(files);
        let (portable, reopened) = ProjectFiles::open(&output.join(name))?;
        assert_eq!(project, reopened);
        render(&output, &portable, &reopened, tail)?;
    }
    Ok(())
}

fn render(
    output: &Path,
    files: &ProjectFiles,
    project: &Project,
    tail_seconds: f64,
) -> Result<(), Box<dyn Error>> {
    let options = ExportOptions {
        normalize: true,
        tail_seconds,
        ..ExportOptions::defaults(project, &[])
    };
    let path = output.join(format!("{}.wav", project.name));
    let report = files.export(project, &path, &options, ExportConsent::default(), |_| true)?;
    assert!(report.peak > 0. && report.peak < 1.);
    println!(
        "{} · {} stereo frames · raw {:.2} dBFS · final {:.2} dBFS · {} collected files",
        project.name,
        report.frames,
        20. * report.peak.log10(),
        20. * (report.peak * report.gain).log10(),
        project.assets.len()
    );
    Ok(())
}
