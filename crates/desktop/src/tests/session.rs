//! The product brief's first session, using Rune input and real file workers without an audio device.
use super::*;
use diva_domain::{Param, Port, Target, Time};
use rune::{Key, Mods};
use std::fs;
use std::time::{Duration, Instant};

fn wait_for_files(rt: &mut Runtime<Workspace>) {
    rt.frame(0.);
    let deadline = Instant::now() + Duration::from_secs(30);
    while rt.find("file-working").is_some() || rt.find("wave-progress").is_some() {
        assert!(Instant::now() < deadline, "file worker stalled");
        std::thread::sleep(Duration::from_millis(6));
        rt.frame(0.04);
    }
}

fn command(rt: &mut Runtime<Workspace>, letter: char, shift: bool) {
    key(
        rt,
        Key::Command(letter),
        Mods {
            cmd: true,
            shift,
            ..Mods::NONE
        },
    );
}

// Pan the desired world point to the center before opening the library.
fn add_node(rt: &mut Runtime<Workspace>, kind: &str, center: [f32; 2]) -> Id {
    click(rt, "fit-canvas");
    let [x, y] = rt.state.canvas.camera().screen(center);
    let [_, top, w, h] = rt.presented("canvas").unwrap().0;
    let mut pan = rune::WheelEvent::new(w / 2. - x, h / 2. - y);
    pan.x = 20.;
    pan.y = top + 20.;
    rt.wheel_event(pan);
    rt.frame(0.);
    let id = add_at(rt, kind, w / 2., top + h / 2.);
    click(rt, "fit-canvas");
    id
}

fn connect(rt: &mut Runtime<Workspace>, from: Id, port: Port, to: Id, input: u8) -> Id {
    click(rt, &format!("out-{from}-{port:?}"));
    click(rt, &format!("in-{to}-{input}"));
    let cable = rt.state.project().connections.last().unwrap();
    assert_eq!(
        (cable.from, cable.port, cable.to, cable.input),
        (from, port, to, input)
    );
    cable.id
}

fn choose_sound(rt: &mut Runtime<Workspace>, id: Id, category: &str, bank: &str) {
    click(rt, &format!("fit-node-{id}"));
    click(rt, &format!("sound-{id}"));
    click(rt, &format!("sounds-{category}"));
    click(rt, &format!("bank-{bank}"));
    wait_for_files(rt);
    assert!(rt.state.files.ready(), "{:?}", rt.state.notice);
    assert!(rt.state.files.dependencies.paths[&id].is_file());
    click(rt, "fit-canvas");
}

fn draw_note(rt: &mut Runtime<Workspace>, row: Id, semitone: u8, cell: u8, steps: u8) {
    let start = (
        (f32::from(cell) + 0.25) / 16.,
        (11.5 - f32::from(semitone)) / 12.,
    );
    at(
        rt,
        &format!("roll-{row}"),
        start,
        (f32::from(steps - 1) / 16., 0.),
        false,
    );
}

fn arrange_keyboard(rt: &mut Runtime<Workspace>, master: Id, bar: f32) -> Id {
    let chords = add_node(rt, "osc", [252., 192.]);
    let intro = rt.state.project().placements[0].id;
    click(rt, &format!("fit-node-{chords}"));
    for semitone in [0, 4, 7] {
        draw_note(rt, chords, semitone, 0, 4);
    }
    let original = rt.state.project().patterns[0].clone();
    assert_eq!(original.notes.len(), 3);
    click(rt, &format!("clip-{intro}"));
    command(rt, 'd', false);
    assert_eq!(rt.state.project().uses(original.id), 2);
    let keys = add_node(rt, "inst", [1032., 192.]);
    let midi = connect(rt, chords, Port::Out, keys, 0);
    let audio = connect(rt, keys, Port::Out, master, 0);
    choose_sound(rt, keys, "Keys", "fm-piano");
    click(rt, "play");
    assert!(rt.state.status.playing);
    click(rt, "stop");
    for cable in [midi, audio] {
        click(rt, &format!("wire-{cable}"));
        click(rt, "disconnect");
        assert!(rt.state.project().connection(cable).is_none());
    }

    let fill = add_node(rt, "osc", [252., 540.]);
    let placement = rt.state.project().placements.last().unwrap().id;
    click(rt, &format!("clip-{placement}"));
    click(rt, "selected-pattern");
    click(rt, &format!("choose-{}", original.id));
    assert_eq!(rt.state.project().uses(original.id), 3);
    click(rt, "selected-pattern");
    click(rt, "independent");
    let copy = rt.state.project().placement(placement).unwrap().pattern;
    click(rt, "edit-pattern");
    draw_note(rt, fill, 9, 8, 2);
    assert_eq!(rt.state.project().pattern(original.id), Some(&original));
    assert_eq!(rt.state.project().pattern(copy).unwrap().notes.len(), 4);
    drag(rt, &format!("clip-{placement}"), 2. * bar, 0., false);
    assert_eq!(
        rt.state.project().placement(placement).unwrap().start,
        Time::bars(2)
    );
    let join = add_node(rt, "combiner", [720., 192.]);
    connect(rt, chords, Port::Out, join, 0);
    connect(rt, fill, Port::Out, join, 1);
    connect(rt, join, Port::Out, keys, 0);
    keys
}

fn split_and_mix(rt: &mut Runtime<Workspace>, keys: Id, master: Id) {
    let split = add_node(rt, "splitter", [1452., 192.]);
    let mix = add_node(rt, "blender", [1392., 444.]);
    let input = connect(rt, keys, Port::Out, split, 0);
    let a = connect(rt, split, Port::A, mix, 0);
    let b = connect(rt, split, Port::B, mix, 0);
    connect(rt, mix, Port::Out, master, 0);
    click(rt, &format!("fit-node-{split}"));
    click(rt, &format!("split-effect-{split}"));
    click(rt, "split-Eq");
    assert!(rt.find(&format!("matches-{mix}")).is_some());
    at(
        rt,
        &format!("blender-{a}-Send"),
        (0.6, 0.5),
        (0., 0.),
        false,
    );
    assert!(rt.find(&format!("modified-{mix}")).is_some());
    click(rt, &format!("unity-{a}"));
    assert!(rt.find(&format!("matches-{mix}")).is_some());
    click(rt, "fit-canvas");
    for cable in [input, a, b] {
        click(rt, &format!("wire-{cable}"));
        assert!(rt.find(&format!("inspector-{cable}-Send")).is_some());
        click(rt, "close-inspector");
    }
}

fn add_bass(rt: &mut Runtime<Workspace>, master: Id, bar: f32) -> Id {
    let bass = add_node(rt, "osc", [252., 876.]);
    let instrument = add_node(rt, "inst", [1032., 540.]);
    connect(rt, bass, Port::Out, instrument, 0);
    connect(rt, instrument, Port::Out, master, 0);
    choose_sound(rt, instrument, "Bass", "finger-bass");
    click(rt, &format!("fit-node-{instrument}"));
    click(rt, &format!("swatch-{instrument}"));
    click(rt, "color-17");
    assert_eq!(rt.state.project().branch_color(bass), Some(17));
    click(rt, &format!("lane-title-{bass}"));
    assert_eq!(rt.state.roll(bass).octave, 2);
    draw_note(rt, bass, 0, 0, 8);
    let placement = rt.state.project().placements.last().unwrap().id;
    drag(rt, &format!("clip-{placement}"), 3. * bar, 0., false);
    assert_eq!(
        rt.state.project().placement(placement).unwrap().start,
        Time::bars(3)
    );
    click(rt, "fit-canvas");
    placement
}

fn automate_volume(rt: &mut Runtime<Workspace>, keys: Id) {
    click(rt, "add-parameter");
    click(rt, &format!("parameter-owner-{keys}"));
    click(rt, &format!("add-{keys}-Volume"));
    let target = Target::Node(keys, Param::Volume);
    let plot = format!("curve-{}", rt.state.project().curve(target).unwrap().id);
    for point in [(0.001, 0.6), (4. / 32., 1. / 6.)] {
        at(rt, &plot, point, (0., 0.), false);
    }
    let points = &rt.state.project().curve(target).unwrap().points;
    assert_eq!(points.len(), 2);
    assert_eq!(
        (points[0].time, points[1].time),
        (Time::ZERO, Time::bars(4))
    );
    assert!(points[0].value < points[1].value);
    let song = rt.state.session.snapshot();
    command(rt, 'z', false);
    assert_eq!(rt.state.project().curve(target).unwrap().points.len(), 1);
    command(rt, 'z', true);
    assert_eq!(rt.state.session.snapshot(), song);
}

#[test]
fn compose_from_scratch_move_reopen_and_export_a_four_bar_selection() {
    let dir = tempfile::tempdir().unwrap();
    let mut rt = crate::files::file_app(application().with_state(Workspace::demo("Blank canvas")))
        .headless_runtime(
            (1512., 982.),
            Env {
                system_dark: true,
                scale: 2.,
            },
        );
    rt.frame(0.);
    click(&mut rt, "project");
    click(&mut rt, "project-new");
    rt.resolve_file_dialog(Some(dir.path().to_owned())).unwrap();
    rt.frame(0.);
    enter(&mut rt, "Lighthouse");
    wait_for_files(&mut rt);
    assert_eq!(rt.state.project().name, "Lighthouse");
    assert_eq!(rt.state.project().nodes.len(), 1);
    let master = rt.state.project().master().id;
    let bar = rt.presented("ruler").unwrap().0[2] / 32.;
    let keys = arrange_keyboard(&mut rt, master, bar);
    split_and_mix(&mut rt, keys, master);
    let last = add_bass(&mut rt, master, bar);
    automate_volume(&mut rt, keys);

    let song = rt.state.session.snapshot();
    command(&mut rt, 's', false);
    wait_for_files(&mut rt);
    assert!(!rt.state.session.is_dirty(), "{:?}", rt.state.notice);
    let moved = dir.path().join("Moved");
    fs::rename(dir.path().join("Lighthouse"), &moved).unwrap();
    command(&mut rt, 'o', false);
    rt.resolve_file_dialog(Some(moved.clone())).unwrap();
    wait_for_files(&mut rt);
    assert_eq!(rt.state.session.snapshot(), song);
    assert!(!rt.state.session.can_undo() && rt.state.files.ready());
    let root = moved.canonicalize().unwrap();
    let paths = &rt.state.files.dependencies.paths;
    assert_eq!(paths.len(), 2);
    assert!(paths.values().all(|p| p.starts_with(&root)));

    let first = song.placements[0].id;
    click(&mut rt, &format!("clip-{first}"));
    modifiers(
        &mut rt,
        Mods {
            shift: true,
            ..Mods::NONE
        },
    );
    click(&mut rt, &format!("clip-{last}"));
    modifiers(&mut rt, Mods::NONE);
    assert_eq!(rt.state.selected.len(), 2);
    command(&mut rt, 'e', false);
    click(&mut rt, "wave-normalize");
    click(&mut rt, "wave-render");
    wait_for_files(&mut rt);
    let wave = fs::read(root.join("Exports/Lighthouse.wav")).unwrap();
    let frames = (4. * 48_000f64 * 240. / 124.).round() as usize;
    assert_eq!(wave.len(), 44 + 6 * frames);
    assert_eq!(&wave[22..24], &2u16.to_le_bytes());
    assert_eq!(&wave[24..28], &48_000u32.to_le_bytes());
    assert_eq!(&wave[34..36], &24u16.to_le_bytes());
    // Both unselected middle placements must reach the stereo Master too.
    for bar in 0..4 {
        let start = 44 + (bar * frames / 4) * 6;
        let samples = wave[start..start + 48_000 * 6].as_chunks::<6>().0;
        for offset in [0, 3] {
            let peak = samples
                .iter()
                .map(|frame| {
                    let [a, b, c] = frame[offset..offset + 3] else {
                        unreachable!()
                    };
                    (i32::from_le_bytes([0, a, b, c]) >> 8).unsigned_abs()
                })
                .max()
                .unwrap();
            assert!(peak > 8_389, "bar {} has a channel below −60 dBFS", bar + 1);
        }
    }
    assert_eq!(rt.state.session.snapshot(), song);
    assert!(!rt.state.session.is_dirty());
}
