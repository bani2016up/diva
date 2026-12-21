use super::*;
use crate::menu::Menu;
use diva_domain::{Metronome, Mode, Scale};
use rune::el;

const METERS: [(u8, u8); 8] = [
    (2, 4),
    (3, 4),
    (4, 4),
    (5, 4),
    (6, 8),
    (7, 8),
    (9, 8),
    (12, 8),
];

fn rhythm_label(rhythm: Rhythm) -> &'static str {
    match rhythm {
        Rhythm::Auto => "Auto",
        Rhythm::Eighths => "1/8",
        Rhythm::Sixteenths => "1/16",
    }
}

fn meter_menu(s: &mut Workspace, tx: &mut Tx) {
    let mut menu = Menu::new("Time signature");
    for (beats, denominator) in METERS {
        let meter = Meter { beats, denominator };
        menu = menu.item(
            format!("meter-{beats}-{denominator}"),
            format!("{beats}/{denominator}"),
            s.project().meter == meter,
            move |s, _| {
                s.apply(Command::SetMeter(meter));
            },
        );
    }
    menu.show(s, tx);
}

fn rhythm_menu(s: &mut Workspace, tx: &mut Tx) {
    let mut menu = Menu::new("Metronome rhythm");
    for rhythm in [Rhythm::Auto, Rhythm::Eighths, Rhythm::Sixteenths] {
        menu = menu.item(
            format!("rhythm-{rhythm:?}"),
            rhythm_label(rhythm),
            s.project().metronome.rhythm == rhythm,
            move |s, _| {
                s.apply(Command::SetMetronome(Metronome {
                    rhythm,
                    ..s.project().metronome
                }));
            },
        );
    }
    menu.show(s, tx);
}

fn root_menu(s: &mut Workspace, tx: &mut Tx) {
    let mut menu = Menu::new("Root note");
    for (index, title) in PITCHES.iter().enumerate() {
        let root = index as u8;
        menu = menu.item(
            format!("root-{root}"),
            *title,
            s.project().scale.root == root,
            move |s, _| {
                s.apply(Command::SetScale(Scale {
                    root,
                    ..s.project().scale
                }));
            },
        );
    }
    menu.show(s, tx);
}

fn mode_menu(s: &mut Workspace, tx: &mut Tx) {
    let mut menu = Menu::new("Scale");
    for mode in Mode::ALL {
        menu = menu.item(
            format!("mode-{mode:?}"),
            format!("{mode:?}"),
            s.project().scale.mode == mode,
            move |s, _| {
                s.apply(Command::SetScale(Scale {
                    mode,
                    ..s.project().scale
                }));
            },
        );
    }
    menu.show(s, tx);
}

fn tap(s: &mut Workspace, tx: &mut Tx) {
    if let Some(bpm) = s.transport.taps.push(tx.clock()) {
        s.apply(Command::SetTempo(bpm));
    }
}

fn compact_scale(s: &mut Workspace, tx: &mut Tx) {
    let scale = s.project().scale;
    Menu::new("Pitch guide")
        .item(
            "root-note",
            format!("Root note   {}", PITCHES[scale.root as usize]),
            false,
            root_menu,
        )
        .item(
            "mode",
            format!("Scale   {:?}", scale.mode),
            false,
            mode_menu,
        )
        .show(s, tx);
}

impl Workspace {
    pub(super) fn music_controls(&self, layout: Layout) -> El {
        let project = self.project();
        let meter = project.meter;
        let scale = project.scale;
        let metronome = project.metronome;
        let compact = layout.width < 1220.;
        let meter_x = if compact { 104. } else { 140. };
        let scale_x = meter_x + if layout.width >= 1350. { 218. } else { 166. };
        let mut controls = el()
            .absolute(12., 8.)
            .size(layout.width / 2. - 150., 28.)
            .child(
                button("tap", "Tap quarter notes to set tempo")
                    .size(40., 28.)
                    .fill(rgb(RAISED))
                    .child(label("Tap"))
                    .on_press(tap),
            )
            .child(Field::Tempo.show(self, 56.).absolute(40., 0.))
            .child(
                dropdown(
                    "meter",
                    "Time signature",
                    format!("{}/{}", meter.beats, meter.denominator),
                    52.,
                )
                .absolute(meter_x, 0.)
                .on_press(meter_menu),
            )
            .child(
                tool(
                    "metronome",
                    "Toggle metronome",
                    METRONOME,
                    metronome.enabled,
                )
                .absolute(meter_x + 60., 0.)
                .on_press(|s: &mut Workspace| {
                    let old = s.project().metronome;
                    s.apply(Command::SetMetronome(Metronome {
                        enabled: !old.enabled,
                        ..old
                    }));
                }),
            )
            .child(
                dropdown(
                    "rhythm",
                    "Metronome rhythm",
                    rhythm_label(metronome.rhythm),
                    56.,
                )
                .absolute(meter_x + 92., 0.)
                .on_press(rhythm_menu),
            )
            .child(
                el().absolute(scale_x - 10., 3.)
                    .size(1., 22.)
                    .fill(rgb(LINE)),
            )
            .child(
                tool(
                    "scale",
                    "Highlight scale in piano rolls",
                    SCALE,
                    scale.enabled,
                )
                .absolute(scale_x, 0.)
                .on_press(|s: &mut Workspace| {
                    let old = s.project().scale;
                    s.apply(Command::SetScale(Scale {
                        enabled: !old.enabled,
                        ..old
                    }));
                }),
            );
        controls = controls.child(if layout.width >= 1350. {
            self.pulse_indicator(40., 7.).absolute(meter_x + 155., 10.)
        } else {
            self.pulse_indicator(50., 2.).absolute(meter_x + 95., 30.)
        });
        if compact {
            controls = controls.child(
                tool("scale-options", "Root note and scale", DOWN, false)
                    .size(24., 28.)
                    .absolute(scale_x + 32., 0.)
                    .on_press(compact_scale),
            );
        } else {
            controls = controls
                .child(label("BPM").absolute(102., 7.).color(rgb(MUTED)))
                .child(
                    dropdown("root-note", "Root note", PITCHES[scale.root as usize], 45.)
                        .absolute(scale_x + 32., 0.)
                        .on_press(root_menu),
                )
                .child(
                    dropdown("mode", "Scale", format!("{:?}", scale.mode), 96.)
                        .absolute(scale_x + 78., 0.)
                        .on_press(mode_menu),
                );
        }
        controls
    }

    pub(super) fn loop_controls(&self, layout: Layout) -> El {
        let compact = layout.width < 1090.;
        let width = if compact { 324. } else { 388. };
        let a = if compact { 55. } else { 84. };
        let b = if compact { 149. } else { 210. };
        let selection = if self.selected.is_empty() {
            "Full song"
        } else {
            "Selection"
        };
        el().absolute(layout.width - width - 10., 8.)
            .size(width, 28.)
            .child(
                tool(
                    "loop",
                    "Loop region (L)",
                    LOOP,
                    self.project().loop_range.enabled,
                )
                .on_press(|s: &mut Workspace| s.toggle_loop()),
            )
            .child(
                label(if compact { "S" } else { "Start" })
                    .absolute(42., 7.)
                    .color(rgb(MUTED)),
            )
            .child(Field::LoopStart.show(self, 64.).absolute(a, 0.))
            .child(
                label(if compact { "L" } else { "Length" })
                    .absolute(a + 72., 7.)
                    .color(rgb(MUTED)),
            )
            .child(Field::LoopLength.show(self, 64.).absolute(b, 0.))
            .child(
                button(
                    "selection-loop",
                    "Loop selected placements or entire song (⌘L)",
                )
                .absolute(width - 104., 0.)
                .size(104., 28.)
                .fill(rgb(RAISED))
                .child(label(selection).absolute(9., 6.))
                .child(label("⌘L").absolute(76., 6.).color(rgb(MUTED)))
                .on_press(|s: &mut Workspace| s.loop_selection()),
            )
    }
}
