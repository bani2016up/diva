//! Pitch partition editor. Each row, label and socket belongs to the same group ID.
use super::small;
use crate::{
    Workspace,
    canvas::{MIDI_FIRST, MIDI_STEP},
    menu::Menu,
    piano::pitch_name,
    ui::*,
};
use diva_domain::{Command, Id, MidiGroup, Node, PitchRange};
use rune::{El, Tx, el};

pub(crate) fn group_notes(group: &MidiGroup) -> String {
    group
        .ranges
        .iter()
        .map(|range| {
            let first = pitch_name(range.first);
            if range.first == range.last {
                first
            } else {
                format!("{first}–{}", pitch_name(range.last))
            }
        })
        .collect::<Vec<_>>()
        .join(", ")
}

fn pitch(value: &str) -> Option<u8> {
    let value = value.trim();
    if let Ok(number) = value.parse::<u8>() {
        return (number <= 127).then_some(number);
    }
    let mut chars = value.chars();
    let mut semitone = match chars.next()?.to_ascii_uppercase() {
        'C' => 0,
        'D' => 2,
        'E' => 4,
        'F' => 5,
        'G' => 7,
        'A' => 9,
        'B' => 11,
        _ => return None,
    };
    let mut octave = chars.as_str();
    if let Some(rest) = octave.strip_prefix(['#', '♯']) {
        semitone += 1;
        octave = rest;
    } else if let Some(rest) = octave.strip_prefix(['b', '♭']) {
        semitone -= 1;
        octave = rest;
    }
    let octave = i32::from(octave.parse::<i16>().ok()?);
    let note = (octave + 1) * 12 + semitone;
    (0..=127).contains(&note).then_some(note as u8)
}

fn parse_range(value: &str) -> Option<PitchRange> {
    if let Some(note) = pitch(value) {
        return Some(PitchRange::one(note));
    }
    // An octave may be negative. Only treat a dash as a separator if
    // both sides are complete pitches.
    value.match_indices(['–', '-']).find_map(|(i, dash)| {
        let first = pitch(&value[..i])?;
        let last = pitch(&value[i + dash.len()..])?;
        (first <= last).then_some(PitchRange::new(first, last))
    })
}

fn parse_group(value: &str) -> Option<MidiGroup> {
    let (name, notes) = value.split_once('=')?;
    if name.trim().is_empty() {
        return None;
    }
    let ranges = notes
        .split(',')
        .map(parse_range)
        .collect::<Option<Vec<_>>>()?;
    Some(MidiGroup::new(name.trim(), ranges))
}

impl Workspace {
    fn group_prompt(&mut self, node: Id, existing: Option<Id>, tx: &mut Tx) {
        let initial = existing
            .and_then(|id| {
                self.project()
                    .node(node)?
                    .midi_split
                    .groups
                    .iter()
                    .find(|g| g.id == id)
            })
            .map(|g| format!("{} = {}", g.name, group_notes(g)))
            .unwrap_or_else(|| "Kick = C#4".to_owned());
        self.ask(
            "Group = notes or ranges",
            &initial,
            tx,
            move |s, input, _| {
                let Some(mut group) = parse_group(&input) else {
                    s.notice = Some(
                        "Enter a name and notes, e.g. Hats = F#4, A4. Use MIDI 0–127 or C-1 to G9."
                            .into(),
                    );
                    return;
                };
                let command = if let Some(id) = existing {
                    group.id = id;
                    Command::EditMidiGroup(node, group)
                } else {
                    Command::AddMidiGroup(node, group)
                };
                s.apply(command);
            },
        );
    }

    fn midi_group_menu(&mut self, node: Id, group: Id, tx: &mut Tx) {
        let Some(split) = self.project().node(node) else {
            return;
        };
        let groups = &split.midi_split.groups;
        let Some(index) = groups.iter().position(|g| g.id == group) else {
            return;
        };
        let mut menu = Menu::new(&groups[index].name).item(
            "split-change",
            "Edit notes and name",
            false,
            move |s, tx| s.group_prompt(node, Some(group), tx),
        );
        if index > 0 {
            menu = menu.item("split-move-up", "Move up", false, move |s, _| {
                s.apply(Command::MoveMidiGroup(node, group, index - 1));
            });
        }
        if index + 1 < groups.len() {
            menu = menu.item("split-move-down", "Move down", false, move |s, _| {
                s.apply(Command::MoveMidiGroup(node, group, index + 1));
            });
        }
        menu.item(
            "split-remove",
            "Remove group and routes",
            false,
            move |s, _| {
                s.apply(Command::RemoveMidiGroup(node, group));
            },
        )
        .show(self, tx);
    }

    pub(super) fn split_mode_button(&self, node: Id, midi: bool) -> El {
        let title = if midi {
            "Switch to audio"
        } else {
            "Switch to MIDI"
        };
        let label = if midi { "MIDI  ⇄" } else { "Audio  ⇄" };
        button(format!("split-mode-{node}"), title)
            .size(73., 21.)
            .fill(rgb(WELL))
            .child(small(label).color(if midi { rgb(ACCENT) } else { rgb(TEXT) }))
            .on_press(move |s: &mut Workspace, _: &mut Tx| {
                s.apply(Command::SetSplitMidi(node, !midi));
            })
    }

    pub(super) fn midi_split_editor(&self, mut body: El, node: &Node, w: f32) -> El {
        let id = node.id;
        let groups = &node.midi_split.groups;
        body = body
            .child(self.split_mode_button(id, true).absolute(w - 114., 3.))
            .child(
                primary_button(format!("split-add-{id}"), "Add a MIDI note group")
                    .absolute(9., 36.)
                    .size(92., 25.)
                    .child(label("+ Group").color(rgb(WELL)))
                    .on_press(move |s: &mut Workspace, tx: &mut Tx| s.group_prompt(id, None, tx)),
            )
            .child(
                small("Hats = F♯4, A4")
                    .absolute(115., 42.)
                    .color(rgb(MUTED)),
            );
        for (index, group) in groups.iter().enumerate() {
            let y = MIDI_FIRST + index as f32 * MIDI_STEP;
            let key = group.id;
            let notes = group_notes(group);
            let name = format!("{} · {notes}", group.name);
            body = body
                .child(el().absolute(9., y - 22.).size(w - 20., 1.).fill(rgb(LINE)))
                .child(
                    button(format!("split-edit-{key}"), name)
                        .absolute(8., y - 18.)
                        .size(w - 138., 36.)
                        .child(label(&group.name).absolute(5., 2.).w(w - 150.))
                        .child(small(notes).absolute(5., 19.).w(w - 150.).color(rgb(MUTED)))
                        .on_press(move |s: &mut Workspace, tx: &mut Tx| {
                            s.group_prompt(id, Some(key), tx)
                        })
                        .on_secondary_press(move |s: &mut Workspace, _, tx: &mut Tx| {
                            s.midi_group_menu(id, key, tx)
                        }),
                )
                .child(
                    button(format!("split-options-{key}"), "MIDI group options")
                        .absolute(w - 127., y - 15.)
                        .size(28., 30.)
                        .child(label("…"))
                        .on_press(move |s: &mut Workspace, tx: &mut Tx| {
                            s.midi_group_menu(id, key, tx)
                        }),
                )
                .child(
                    self.midi_plot(Some(key), 72., 24.)
                        .absolute(w - 92., y - 12.),
                );
        }
        let y = MIDI_FIRST + groups.len() as f32 * MIDI_STEP;
        body.child(el().absolute(9., y - 22.).size(w - 20., 1.).fill(rgb(LINE)))
            .child(label("Remainder").absolute(13., y - 16.))
            .child(
                small("All unassigned notes")
                    .absolute(13., y + 2.)
                    .color(rgb(MUTED)),
            )
            .child(
                self.midi_plot(Some(id), 72., 24.)
                    .absolute(w - 92., y - 12.),
            )
    }
}
