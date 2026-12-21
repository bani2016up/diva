use crate::{Workspace, application, tests::click};
use diva_domain::{Connection, Id, Node, NodeKind, Note, Pattern, Placement, Port, Project, Time};
use rune::{Color, Env, Runtime};

fn oscillator(color: Option<u8>, scale: f32) -> (Runtime<Workspace>, Id) {
    let mut project = Project::new("Studio");
    let osc = Node::new(NodeKind::Oscillator, "Oscillator", 0., 40.);
    let id = osc.id;
    project.scale.enabled = true;
    project.scale.root = 0;
    let mut pattern = Pattern::new("MIDI 1", Time::ONE);
    for pitch in [60, 70] {
        pattern
            .notes
            .push(Note::new(pitch, Time::new(1, 4), Time::new(1, 16), 100));
    }
    project
        .placements
        .push(Placement::new(id, &pattern, Time::ZERO));
    project.patterns.push(pattern);
    if let Some(color) = color {
        let mut instrument = Node::new(NodeKind::Instrument, "Instrument", 620., 110.);
        instrument.color = color;
        project
            .connections
            .push(Connection::new(&osc, Port::Out, &instrument, 0));
        project.nodes.push(instrument);
    }
    project.nodes.push(osc);
    let mut rt = application()
        .with_state(Workspace::for_project(project))
        .headless_runtime((1200., 900.), Env::new(true, scale));
    rt.frame(0.);
    (rt, id)
}

fn sample(rt: &mut Runtime<Workspace>, key: &str) -> impl Fn(f32, f32) -> Color + use<> {
    let image = rt.capture_subtree_pixels(key).unwrap();
    let (w, h) = image.size();
    let pixels = image.rgba();
    move |x, y| {
        let offset = 4 * ((y * h as f32) as u32 * w + (x * w as f32) as u32) as usize;
        Color::srgb_u8(pixels[offset], pixels[offset + 1], pixels[offset + 2])
    }
}

fn contrast(a: Color, b: Color) -> f32 {
    let a = a.luminance() + 0.05;
    let b = b.luminance() + 0.05;
    a.max(b) / a.min(b)
}

#[test]
fn original_note_fills_stand_out_on_scale_and_root_rows() {
    for color in [None, Some(1), Some(24)] {
        let (mut rt, id) = oscillator(color, 2.);
        click(&mut rt, &format!("fit-node-{id}"));
        let roll = sample(&mut rt, &format!("roll-{id}"));
        // A♯4 and C4 start on beat two. Compare the solid fill left of each label
        // with the next empty sixteenth on the same row.
        for row in [1.5, 11.5] {
            let note = roll(0.257, row / 12.);
            let guide = roll(0.33, row / 12.);
            assert_eq!(note.hex(), super::rgb(super::assigned(color)).hex());
            assert!(
                contrast(note, guide) >= 3.,
                "row {row}: {} on {} ({:.2})",
                note.hex(),
                guide.hex(),
                contrast(note, guide)
            );
        }
    }
}

#[test]
fn deep_violet_note_labels_are_legible_before_and_during_playback() {
    let (mut rt, id) = oscillator(Some(24), 2.);
    click(&mut rt, &format!("fit-node-{id}"));
    let note = rt.state.project().patterns[0].notes[0].id;
    for playing in [false, true] {
        if playing {
            rt.update(|s, tx| {
                s.status.playing = true;
                s.seek(Time::new(1, 4));
                s.status.midi.insert(
                    id,
                    [60, 70]
                        .map(|pitch| diva_engine::MidiGate {
                            pitch,
                            velocity: 100,
                            start: 0.25,
                            end: 0.3125,
                        })
                        .into(),
                );
                tx.instant();
            });
            rt.frame(0.);
            assert!(rt.find(&format!("sounding-{id}-{note}")).is_some());
            for (pitch, left, right) in [(60, 60, 85), (70, 8, 45)] {
                let key = sample(&mut rt, &format!("key-{id}-{pitch}"));
                let background = key(0.52, 0.5);
                let contrast = (left..right)
                    .map(|x| contrast(key(x as f32 / 100., 0.5), background))
                    .fold(1., f32::max);
                assert!(contrast >= 4.5, "held key {pitch} contrast {contrast}");
            }
        }
        let sample = sample(&mut rt, &format!("note-{id}-{note}"));
        let fill = sample(0.13, 0.5);
        let mut best = 1.0_f32;
        for y in 25..75 {
            for x in 20..80 {
                best = best.max(contrast(fill, sample(x as f32 / 100., y as f32 / 100.)));
            }
        }
        assert!(best >= 4.5, "pitch against {}: {best}", fill.hex());
    }
}

#[test]
fn scale_keys_keep_distinct_marks_for_the_root_and_other_members() {
    for color in [None, Some(24)] {
        let (mut rt, id) = oscillator(color, 2.);
        click(&mut rt, &format!("fit-node-{id}"));
        for pitch in [60, 61, 62, 70, 71] {
            let key = sample(&mut rt, &format!("key-{id}-{pitch}"));
            // Only the root's bar extends above the other scale keys' dots.
            let marked = |y| contrast(key(0.925, y), key(0.98, y)) >= 3.;
            assert_eq!(marked(0.5), matches!(pitch, 60 | 62 | 70), "pitch {pitch}");
            assert_eq!(marked(0.25), pitch == 60, "root {pitch}");
        }
        click(&mut rt, "scale");
        assert!(!rt.state.project().scale.enabled);
        rt.frame(0.25);
        let key = sample(&mut rt, &format!("key-{id}-60"));
        assert!(
            contrast(key(0.925, 0.5), key(0.98, 0.5)) < 1.1,
            "{} and {}",
            key(0.925, 0.5).hex(),
            key(0.98, 0.5).hex()
        );
    }
}

#[test]
fn negative_octave_labels_leave_a_gap_before_the_scale_mark() {
    let (mut rt, id) = oscillator(None, 2.);
    click(&mut rt, &format!("fit-node-{id}"));
    click(&mut rt, &format!("octave-{id}"));
    click(&mut rt, "octave--1");
    rt.frame(0.25);
    for pitch in [0, 2, 5, 7] {
        let key = sample(&mut rt, &format!("key-{id}-{pitch}"));
        let background = key(0.98, 0.5);
        for x in [44., 45.] {
            assert!(
                contrast(key(x / 52., 0.5), background) < 1.1,
                "pitch {pitch} at {x}"
            );
        }
    }
}

fn check_frame(rt: &mut Runtime<Workspace>, id: Id, selected: bool) {
    for _ in 0..8 {
        rt.frame(0.03);
    }
    let [left, top, width, height] = rt.presented("canvas").unwrap().0;
    let [x, y, w, h] = rt.presented(&format!("node-{id}")).unwrap().0;
    let zoom = rt.state.canvas.camera().zoom;
    let image = sample(rt, "canvas");
    let pixel = |u: f32, v: f32| image((x + u - left) / width, (y + v - top) / height);
    let highlighted = |u, v| {
        let c = pixel(u, v);
        contrast(c, super::rgb(super::RAISED)) >= 3. && (c.r > 2. * c.g) == selected
    };
    // Sweep each side, including the title, keys, grid and velocity lane.
    // The MIDI output is painted over the right edge.
    for i in 1..40 {
        let u = w * i as f32 / 40.;
        let v = h * i as f32 / 40.;
        for (u, v, du, dv) in [
            (u, 0., 0., 1.),
            (u, h, 0., -1.),
            (0., v, 1., 0.),
            (w, v, -1., 0.),
        ] {
            if u == w && (v - h / 2.).abs() < (7. * zoom).max(3.) {
                continue;
            }
            assert!(
                (-7..=2).any(|n| highlighted(u + du * n as f32 / 2., v + dv * n as f32 / 2.)),
                "missing frame at ({u},{v}) of {w}×{h}, selected={selected}"
            );
        }
    }
    for (u, v, du, dv) in [
        (0., 0., 1., 1.),
        (w, 0., -1., 1.),
        (0., h, 1., -1.),
        (w, h, -1., -1.),
    ] {
        assert!(
            (-7..=5).any(|n| highlighted(u + du * n as f32 / 2., v + dv * n as f32 / 2.)),
            "missing corner at ({u},{v}), selected={selected}"
        );
    }
    assert!(
        pixel(w, h / 2.).luminance() < 0.05,
        "MIDI port center is covered"
    );
}

#[test]
fn hover_reaches_the_whole_frame_at_fit_and_working_zoom() {
    for scale in [1., 2.] {
        let (mut rt, id) = oscillator(None, scale);
        let (x, y) = rt.find(&format!("header-{id}")).unwrap();
        rt.pointer_move(x, y);
        check_frame(&mut rt, id, false);
        click(&mut rt, &format!("fit-node-{id}"));
        let (x, y) = rt.find(&format!("key-{id}-65")).unwrap();
        rt.pointer_move(x, y);
        check_frame(&mut rt, id, false);
    }
}

#[test]
fn selection_stays_distinct_from_hover_on_a_tinted_node_and_during_pan() {
    for scale in [1., 2.] {
        let (mut rt, id) = oscillator(Some(24), scale);
        let title = format!("header-{id}");
        let (x, y) = rt.find(&title).unwrap();
        rt.pointer_move(x, y);
        click(&mut rt, &title);
        check_frame(&mut rt, id, true);
        click(&mut rt, &format!("fit-node-{id}"));
        click(&mut rt, &title);
        rt.pointer_move(2., 2.);
        check_frame(&mut rt, id, true);
        click(&mut rt, "pan-tool");
        check_frame(&mut rt, id, true);
    }
}
