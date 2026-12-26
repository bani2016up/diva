use super::{db, display::display_name, level_meter, peak, spectrum};
use crate::{Workspace, ui::*};
use diva_domain::{Connection, Param, Port, Target, Time};
use rune::{El, TextStyle, Tx};

impl Workspace {
    pub fn audio_inspection(&self, mut panel: El, edge: &Connection) -> El {
        let id = edge.id;
        let send = Target::Connection(id, Param::Send);
        let tap = Target::Connection(id, Param::Tap);
        let color = self.target_tint(send);
        let reading = self.status.signals.get(&id);
        let peak_label = reading.map(|r| db(peak(r))).unwrap_or_else(|| "—".into());
        let display = edge.display.map(display_name).unwrap_or("Default");
        panel = panel
            .child(self.parameter_label(send, 56.).absolute(251., 5.))
            .child(self.reading(send).absolute(335., 5.))
            .child(self.fader("inspector", send, 151.).absolute(250., 20.))
            .child(
                tool(
                    "automate-send",
                    "Automate send",
                    CURVE,
                    self.project().curve(send).is_some(),
                )
                .absolute(407., 8.)
                .on_press(move |s: &mut Workspace, tx: &mut Tx| s.add_curve(send, tx)),
            )
            .child(
                dropdown("cable-display", "Connection display", display, 146.)
                    .absolute(536., 8.)
                    .on_press(move |s: &mut Workspace, tx: &mut Tx| s.display_menu(Some(id), tx)),
            )
            .child(
                label("Post-send spectrum    ·    Hz / dBFS")
                    .absolute(12., 44.)
                    .color(rgb(MUTED)),
            )
            .child(
                spectrum(reading, 300., 84., color, true)
                    .key("inspection-spectrum")
                    .absolute(12., 64.),
            )
            .child(
                label("Peak hold   ·   dBFS")
                    .absolute(336., 44.)
                    .color(rgb(MUTED)),
            )
            .child(mono(peak_label).absolute(489., 44.).color(color))
            .child(self.clip_latch("cable-clip", reading).absolute(556., 42.));
        if edge.controls.contains_key(&Param::Tap) {
            panel = panel.child(
                button("tap-point", "Audio source tap · Post or Pre fader")
                    .absolute(445., 8.)
                    .size(84., 28.)
                    .fill(rgb(RAISED))
                    .child(self.curve_mark(tap).absolute(72., 9.))
                    .child(label(if self.value(tap) > 0. {
                        "Tap   Pre"
                    } else {
                        "Tap   Post"
                    }))
                    .on_press(move |s: &mut Workspace, tx: &mut Tx| {
                        tx.instant();
                        s.toggle(tap);
                    })
                    .on_secondary_press(move |s: &mut Workspace, _, tx| s.add_curve(tap, tx)),
            );
        }
        for (i, key) in ["L", "R"].iter().enumerate() {
            panel = panel.child(
                level_meter(key, reading.map(|r| r.peak_db[i]), 264.)
                    .absolute(336., 70. + i as f32 * 23.),
            );
        }
        // An older sampler plan can still report voices for a node that
        // now hosts a plugin. Only its output meters describe the new buses.
        let voices = match edge.port {
            Port::VstBus(_) => None,
            _ => self.status.voices.get(&edge.from).copied(),
        };
        let held = self
            .project()
            .connections
            .iter()
            .filter(|e| e.to == edge.from)
            .any(|e| {
                self.status
                    .midi
                    .get(&e.midi_source())
                    .is_some_and(|notes| !notes.is_empty())
            });
        let (key, state) = match reading {
            None => ("analysis-unavailable", "Analysis unavailable"),
            Some(r) if peak(r) == f32::NEG_INFINITY => ("analysis-silent", "Silence"),
            Some(_) if voices.is_some_and(|n| n > 0) && held => ("analysis-sounding", "Sounding"),
            Some(_) if voices.is_some_and(|n| n > 0) => ("analysis-decaying", "Decaying"),
            Some(_) => ("analysis-ready", "Signal"),
        };
        let count = voices
            .map(|v| {
                format!(
                    "    ·    {}",
                    count_label(v, "active voice", "active voices")
                )
            })
            .unwrap_or_default();
        panel.child(
            label(format!("{state}{count}"))
                .key(key)
                .absolute(336., 123.)
                .color(rgb(MUTED)),
        )
    }

    pub fn midi_inspection(&self, mut panel: El, edge: &Connection) -> El {
        let incoming = self
            .scheduled
            .gates
            .get(&edge.midi_source())
            .map(Vec::as_slice)
            .unwrap_or_default();
        let active = self
            .status
            .midi
            .get(&edge.midi_source())
            .map(Vec::as_slice)
            .unwrap_or_default();
        let at = self.transport.cursor.as_f64();
        let next = active
            .first()
            .or_else(|| incoming.iter().find(|g| g.end > at));
        panel = panel.child(
            self.midi_plot(Some(edge.midi_source()), 148., 43.)
                .key("inspection-midi")
                .absolute(12., 48.),
        );
        if let Some(gate) = next {
            let meter = self.project().meter;
            let position = |value: f64| {
                crate::transport::position(
                    Time::new((value * 1_000_000.).round() as i64, 1_000_000),
                    meter,
                )
            };
            let name = crate::piano::pitch_name(gate.pitch);
            let state = if active.is_empty() {
                "Scheduled"
            } else {
                "Sounding"
            };
            panel = panel
                .child(
                    label(format!(
                        "{state}    {name}   ·   Velocity {}",
                        gate.velocity
                    ))
                    .key(format!("midi-pitch-{}-{}", gate.pitch, gate.velocity))
                    .absolute(174., 50.),
                )
                .child(
                    mono(format!(
                        "{} → {}    ·    {} held",
                        position(gate.start),
                        position(gate.end),
                        active.len()
                    ))
                    .absolute(174., 72.)
                    .font(TextStyle::new(11., 500.).mono())
                    .color(rgb(MUTED)),
                );
        } else {
            panel = panel.child(
                label("Connected   ·   No scheduled notes")
                    .absolute(174., 59.)
                    .color(rgb(MUTED)),
            );
        }
        panel
    }
}
