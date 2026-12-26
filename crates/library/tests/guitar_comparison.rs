use diva_domain::*;
use diva_engine::Offline;
use diva_library::Library;
use diva_storage::ProjectFiles;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::time::Instant;

const RATE: u32 = 48_000;
fn end() -> Time {
    Time::new(4, 1)
}

#[derive(Clone, Copy)]
enum Part {
    Guitar,
    Bass,
    Kit,
}

fn exercise(part: Part) -> Pattern {
    let mut pattern = Pattern::new("Picking exercise", end());
    let mut note = |pitch, at, duration, velocity| {
        pattern.notes.push(Note::new(
            pitch,
            Time::new(at, 128),
            Time::new(duration, 128),
            velocity,
        ));
    };
    match part {
        Part::Guitar => {
            // Short gates imitate a muted attack. Includes a sustained low
            // string, repeated picked notes, staggered chords and high notes.
            for (i, velocity) in [95, 55, 96, 62, 96, 55, 96, 60].into_iter().enumerate() {
                note(if i == 6 { 43 } else { 40 }, i as i64 * 8, 3, velocity);
            }
            for at in [72, 80, 88, 96] {
                note(52, at, 4, 104);
            }
            for (at, chord) in [
                (140, [45, 52, 57, 60]),
                (192, [43, 50, 55, 59]),
                (244, [48, 55, 60, 64]),
            ] {
                for (i, pitch) in chord.into_iter().enumerate() {
                    note(pitch, at + i as i64 * 2, 32, 83 + i as u8 * 4);
                }
            }
            for (key, at, gate, velocity) in [
                (64, 305, 22, 75),
                (67, 333, 22, 82),
                (69, 361, 32, 96),
                (72, 402, 25, 82),
                (76, 434, 63, 105),
            ] {
                note(key, at, gate, velocity);
            }
        }
        Part::Bass => {
            for (i, pitch) in [40, 40, 45, 43, 36, 36, 40, 40].into_iter().enumerate() {
                note(pitch, i as i64 * 64, 35, 91);
            }
        }
        Part::Kit => {
            for i in 0..32 {
                if i % 4 == 0 {
                    note(61, i * 16, 8, 96);
                }
                if i % 4 == 2 {
                    note(64, i * 16, 8, 86);
                }
                note(66, i * 16 + 1, 5, if i % 2 == 0 { 70 } else { 52 });
            }
        }
    }
    pattern
}

fn comparison_render(path: &Path, part: Part, chain: Option<(f64, f64)>) -> (Vec<[f32; 2]>, u64) {
    let mut project = Project::new("Guitar listening exercise");
    project.bpm = 120.;
    let source = Node::new(NodeKind::Oscillator, "Picks", 0., 0.);
    let mut instrument = Node::new(NodeKind::Instrument, "Instrument", 200., 30.);
    instrument.sync.clear();
    instrument.controls.insert(Param::Attack, 0.);
    instrument.controls.insert(
        Param::Release,
        if matches!(part, Part::Guitar) {
            40.
        } else {
            90.
        },
    );
    let instrument_id = instrument.id;
    let pattern = exercise(part);
    project
        .placements
        .push(Placement::new(source.id, &pattern, Time::ZERO));
    project.patterns.push(pattern);
    project
        .connections
        .push(Connection::new(&source, Port::Out, &instrument, 0));
    if let Some((amp_mode, cabinet_voicing)) = chain {
        let mut amp = Node::new(NodeKind::Effect(Effect::GuitarAmp), "Amp", 400., 30.);
        let mut cab = Node::new(
            NodeKind::Effect(Effect::GuitarCabinet),
            "Cabinet",
            600.,
            30.,
        );
        amp.controls.insert(Param::GuitarAmpMode, amp_mode);
        cab.controls
            .insert(Param::GuitarCabinetVoicing, cabinet_voicing);
        project.connections.extend([
            Connection::new(&instrument, Port::Out, &amp, 0),
            Connection::new(&amp, Port::Out, &cab, 0),
            Connection::new(&cab, Port::Out, project.master(), 0),
        ]);
        project.nodes.extend([amp, cab]);
    } else {
        project
            .connections
            .push(Connection::new(&instrument, Port::Out, project.master(), 0));
    }
    project.nodes.extend([source, instrument]);
    let mut files = ProjectFiles::scratch();
    let (patch, assets) = files
        .collect(path, "Guitar comparison", "exercise")
        .unwrap();
    let bytes = assets.iter().map(|asset| asset.bytes).sum::<u64>();
    let mut session = Session::new(project).unwrap();
    session
        .execute(Command::SetPatch(instrument_id, patch, assets))
        .unwrap();
    let report = files.check(session.project());
    assert!(report.is_ready(), "{:?}", report.issues);
    let t = Instant::now();
    let mut render = Offline::new(
        session.project(),
        &report.render_paths(),
        RATE,
        Time::ZERO,
        end(),
        0.1,
    )
    .unwrap();
    let prepare = t.elapsed().as_secs_f64();
    let mut audio = vec![[0.; 2]; render.frames() as usize];
    let t = Instant::now();
    assert_eq!(render.read(&mut audio).unwrap(), audio.len());
    println!(
        "PREPARE {prepare:.3}s RENDER {:.3}s PEAK {:.5}",
        t.elapsed().as_secs_f64(),
        render.peak()
    );
    (audio, bytes)
}

fn match_rms(audio: &mut [[f32; 2]], db: f64) -> f64 {
    let power = audio
        .iter()
        .flatten()
        .map(|&x| f64::from(x).powi(2))
        .sum::<f64>()
        / (2 * audio.len()) as f64;
    let measured = 10. * power.log10();
    let gain = 10_f64.powf((db - measured) / 20.);
    for x in audio.iter_mut().flatten() {
        *x *= gain as f32;
    }
    measured
}

fn raw(path: PathBuf, frames: &[[f32; 2]]) {
    let mut output = BufWriter::new(std::fs::File::create(path).unwrap());
    for x in frames.iter().flatten() {
        output.write_all(&x.to_le_bytes()).unwrap();
    }
    output.flush().unwrap();
}

#[test]
#[ignore = "manual guitar comparison with pinned upstream archives"]
fn guitar_comparison_renders() {
    let work = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/guitar-sources");
    let out = work.join("render");
    std::fs::create_dir_all(&out).unwrap();
    let library = Library::bundled().unwrap();
    let stock = |id| library.sound(id).unwrap().sfz.clone();
    let direct = || stock("direct-electric-guitar");
    let acoustic = || stock("archtop-acoustic");
    let full = |bank| {
        work.join(format!(
            "EGuitarFSBS-{bank} SFZ+FLAC-20260807/EGuitarFSBS-{bank} bridge 20260807.sfz"
        ))
    };
    let (mut bass, _) = comparison_render(&stock("finger-bass"), Part::Bass, None);
    let (mut kit, _) = comparison_render(&stock("studio-kit"), Part::Kit, None);
    match_rms(&mut bass, -30.);
    match_rms(&mut kit, -33.);
    for (id, patch, chain) in [
        ("small-clean", stock("clean-guitar"), None),
        ("full-clean", full("clean"), None),
        ("small-jazz", stock("jazz-guitar"), None),
        ("full-jazz", full("jazz"), None),
        (
            "full-direct",
            work.join(
                "EGuitarFSBS-direct SFZ+FLAC-20220911/EGuitarFSBS-direct bridge 20220911.sfz",
            ),
            None,
        ),
        ("direct", direct(), None),
        ("clean", direct(), Some((0., 0.))),
        ("edge", direct(), Some((1., 0.))),
        ("driven-open", direct(), Some((2., 0.))),
        ("driven-closed", direct(), Some((2., 1.))),
        ("nylon", stock("nylon-guitar"), None),
        (
            "steel",
            work.join(
                "FSS-SteelStringGuitar-small-SFZ-20200521/FSS-SteelStringGuitar-small-20200521.sfz",
            ),
            None,
        ),
        ("archtop", acoustic(), None),
    ] {
        print!("{id} ");
        let (mut guitar, bytes) = comparison_render(&patch, Part::Guitar, chain);
        let before = match_rms(&mut guitar, -25.);
        println!("{id} project_asset_bytes={bytes} source_rms={before:.2} dBFS");
        raw(out.join(format!("{id}-solo.f32")), &guitar);
        for ((stereo, b), d) in guitar.iter_mut().zip(&bass).zip(&kit) {
            for i in 0..2 {
                stereo[i] += b[i] + d[i];
            }
        }
        raw(out.join(format!("{id}-mix.f32")), &guitar);
    }
}
