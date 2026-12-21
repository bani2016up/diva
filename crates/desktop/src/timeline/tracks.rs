use super::Axis;
use crate::{Workspace, transport::position, ui::*};
use diva_domain::{AudioPlacement, Id, Node, NodeKind, Note, Param, Placement};
use std::collections::HashSet;
use std::hash::{Hash, Hasher};

struct Miniature<'a>(&'a [Note]);

impl Hash for Miniature<'_> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        for n in self.0 {
            (n.pitch, n.start, n.duration).hash(state);
        }
    }
}
use rune::{Cursor, El, Shape, TextStyle, Tx, canvas, el};

enum Clip<'a> {
    Midi(&'a Placement),
    Audio(&'a AudioPlacement),
}

struct RowSelection {
    ids: HashSet<Id>,
    source: Option<Id>,
}

impl Axis {
    pub(super) fn lane_grid(self, height: f32) -> El {
        let mut shape = Shape::new();
        let stride = self.bar_stride();
        let w = self.x(diva_domain::Time::bars(stride));
        for (i, bar) in (0..self.length.floor())
            .step_by(stride as usize)
            .enumerate()
        {
            let x = self.x(diva_domain::Time::bars(bar));
            if i % 8 == 0 {
                shape = shape.rect([x, 0., 4. * w, height], rgb(0x17181a));
            }
            shape = shape.rect([x, 0., 1., height], rgb(0x28292e));
        }
        canvas(shape).absolute(0., 0.).size(self.width, height)
    }
}

impl Workspace {
    pub(super) fn lane(&self, axis: Axis, node: &Node, h: f32) -> El {
        let id = node.id;
        let project = self.project();
        let color = project.branch_color(id);
        let tint = tint(color);
        let active = project.audible(id, self.transport.cursor);
        let mut row = el()
            .key(format!("lane-{id}"))
            .absolute(axis.sidebar, 0.)
            .size(axis.width, h - 1.)
            .clip_soft(0.)
            .fill(rgb(WELL))
            .child(axis.lane_grid(h))
            .cursor(Cursor::Crosshair)
            .on_drag(move |s: &mut Workspace, d, tx| s.empty_drag(axis, id, d, tx))
            .opacity(if active { 1. } else { 0.38 });
        // Keep the placement borrowed throughout drawing. Only the single
        // selected source can require a lookup outside this row.
        let audio = node.kind == NodeKind::AudioPlayer;
        let selection = RowSelection {
            ids: self.selected.iter().copied().collect(),
            source: match self.selected.as_slice() {
                [id] if audio => project.audio_placement(*id).map(|p| p.recording),
                [id] => project.placement(*id).map(|p| p.pattern),
                _ => None,
            },
        };
        let draw = |clip| self.clip(axis, clip, h, color, &selection);
        if audio {
            for p in project.audio_placements.iter().filter(|p| p.player == id) {
                row = row.child(draw(Clip::Audio(p)));
            }
        } else {
            for p in project.placements.iter().filter(|p| p.oscillator == id) {
                row = row.child(draw(Clip::Midi(p)));
            }
        }
        if let Some(range) = self.timeline.range.as_ref().filter(|r| r.node == id) {
            row = row.child(
                el().absolute(axis.x(range.start), 2.)
                    .size(axis.x(range.end - range.start), h - 5.)
                    .border(1., tint)
                    .fill(tint.alpha(0.18)),
            );
        }
        el().size(axis.width + axis.sidebar, h)
            .fill(rgb(0x2b2c31))
            .child(
                el().absolute(0., 0.)
                    .size(axis.sidebar - 1., h - 1.)
                    .fill(rgb(SURFACE))
                    .child(el().absolute(0., 0.).size(4., h - 1.).fill(tint))
                    .child(
                        button(format!("lane-title-{id}"), &node.name)
                            .absolute(10., (h - 28.) / 2.)
                            .size(axis.sidebar - 74., 28.)
                            .child(label(&node.name).absolute(4., 6.).w(axis.sidebar - 82.))
                            .on_press(move |s: &mut Workspace, tx: &mut Tx| {
                                tx.instant();
                                s.focus_node(id);
                            }),
                    )
                    .child(
                        self.flag("lane", id, Param::Mute)
                            .absolute(axis.sidebar - 61., (h - 24.) / 2.),
                    )
                    .child(
                        self.flag("lane", id, Param::Solo)
                            .absolute(axis.sidebar - 33., (h - 24.) / 2.),
                    ),
            )
            .child(row)
    }

    fn midi_glyphs(&self, p: &Placement, w: f32, height: f32, color: Option<u8>) -> El {
        let tint = tint(color);
        let pattern = self
            .project()
            .pattern(p.pattern)
            .expect("validated placement");
        rune::memo(
            format!("notes-{}", p.id),
            (
                w.to_bits(),
                height.to_bits(),
                color,
                p.duration,
                p.offset,
                p.rate,
                Miniature(&pattern.notes),
            ),
            || {
                let mut shape = Shape::new();
                #[cfg(test)]
                crate::tests::retained::CLIP.set(crate::tests::retained::CLIP.get() + 1);
                let mut pitches = pattern.notes.iter().map(|n| n.pitch);
                let min = pitches.clone().min().unwrap_or(0);
                let max = pitches.by_ref().max().unwrap_or(0);
                let dy = (height - 6.) / f32::from((max - min + 1).max(12));
                for note in &pattern.notes {
                    let start = (note.start.as_f64() - p.offset.as_f64()) / p.rate.as_f64();
                    let end = (note.end().as_f64() - p.offset.as_f64()) / p.rate.as_f64();
                    let x = (start / p.duration.as_f64()) as f32 * w;
                    let y = height - 5. - f32::from(note.pitch - min) * dy;
                    let width = ((end - start) / p.duration.as_f64()) as f32 * w;
                    if start >= 0. && start < p.duration.as_f64() {
                        shape = shape.rect([x, y, width.max(1.4), dy.clamp(1.5, 3.)], tint);
                    }
                }
                canvas(shape).absolute(0., 0.).size(w, height)
            },
        )
    }

    fn clip(
        &self,
        axis: Axis,
        placement: Clip<'_>,
        h: f32,
        color: Option<u8>,
        selection: &RowSelection,
    ) -> El {
        let (id, start, duration, source) = match placement {
            Clip::Midi(p) => (p.id, p.start, p.duration, p.pattern),
            Clip::Audio(p) => (p.id, p.start, p.duration, p.recording),
        };
        let selected = selection.ids.contains(&id);
        let shared = !selected && selection.source == Some(source);
        let w = (axis.x(duration) - 1.).max(1.);
        let height = h - 5.;
        let tint = tint(color);
        let (glyphs, name) = match placement {
            Clip::Audio(audio) => {
                let offset = audio.offset_seconds();
                let end = offset + duration.as_f64() * self.project().seconds_per_bar();
                let glyphs = self.waveform(
                    format!("clip-wave-{id}"),
                    audio.recording,
                    color,
                    [w, height],
                    offset..end,
                );
                (glyphs, self.recording_title(audio.recording))
            }
            Clip::Midi(midi) => {
                let name = self
                    .project()
                    .pattern(midi.pattern)
                    .expect("validated placement")
                    .name
                    .clone();
                (self.midi_glyphs(midi, w, height, color), name)
            }
        };
        let title = format!(
            "{} · {} · drag to move, Option-drag to copy",
            name,
            position(start, self.project().meter)
        );
        let mut clip = el()
            .key(format!("clip-{id}"))
            .label(&title)
            .help(title)
            .absolute(axis.x(start), 2.)
            .size(w, height)
            .radius(2.)
            .clip_soft(2.)
            .cursor(Cursor::Grab)
            .fill(rgb(WELL).mix(tint, if selected { 0.36 } else { 0.2 }))
            .child(glyphs)
            .on_drag(move |s: &mut Workspace, d, tx| s.clip_drag(axis, id, d, tx));
        if self.status.playing
            && start <= self.transport.cursor
            && self.transport.cursor < start + duration
        {
            clip = clip.child(
                el().key(format!("current-{id}"))
                    .absolute(0., height - 3.)
                    .size(w, 3.)
                    .fill(rgb(ACCENT))
                    .inert(),
            );
        }
        if w >= 72. {
            clip = clip.child(
                label(&name)
                    .absolute(4., 2.)
                    .font(TextStyle::new(10., 550.))
                    .w(w - 8.),
            );
        }
        if selected {
            clip = clip.border(2., tint);
            if self.selected.len() == 1 && w > 12. {
                for x in [2., w - 7.] {
                    clip = clip.child(
                        el().absolute(x, height * 0.28)
                            .size(2., height * 0.4)
                            .fill(tint)
                            .inert(),
                    );
                }
            }
        }
        if shared {
            clip = clip.child(
                el().key(format!("shared-{id}"))
                    .absolute(0., 0.)
                    .size(w, 2.)
                    .fill(tint),
            );
        }
        clip
    }

    pub(super) fn selection_controls(&self, mut dock: El, width: f32) -> El {
        let left = 310.;
        if self.selected.len() > 1 {
            return dock
                .child(
                    label(format!(
                        "{} placements  ·  Drag together or Shift-click to toggle",
                        self.selected.len()
                    ))
                    .absolute(left, 10.),
                )
                .child(self.remove_control(left + 330.));
        }
        let [id] = self.selected.as_slice() else {
            return dock.child(
                label("Drag in empty space to choose a pattern or recording")
                    .absolute(left, 10.)
                    .color(rgb(MUTED)),
            );
        };
        let Some(p) = self.project().placement_window(*id) else {
            return dock;
        };
        let node = self.project().node(p.node).expect("validated source");
        let placement = *id;
        let source = p.node;
        let wide = width >= 1190.;
        let x = if wide { left + 110. } else { left };
        let w = if wide { 160. } else { 115. };
        if wide {
            dock = dock.child(
                label(&node.name)
                    .absolute(left, 10.)
                    .w(98.)
                    .color(tint(self.project().branch_color(node.id))),
            );
        }
        let start = position(p.start, self.project().meter);
        let end = position(p.end(), self.project().meter);
        let midi = self.project().placement(placement);
        let rate = midi.map(|p| p.rate);
        let selector = if let Some(audio) = self.project().audio_placement(placement) {
            self.recording_trigger(node, Some(audio), "selected-recording", w)
        } else {
            self.pattern_trigger(source, Some(placement), "selected-pattern", w)
        };
        dock.child(self.edit_controls(placement, rate, x + w + 154., wide))
            .child(selector.absolute(x, 6.))
            .child(
                mono(start)
                    .absolute(x + w + 10., 3.)
                    .font(TextStyle::new(10., 500.).mono()),
            )
            .child(
                mono(end)
                    .absolute(x + w + 10., 17.)
                    .font(TextStyle::new(10., 500.).mono())
                    .color(rgb(MUTED)),
            )
            .child(
                button("edit-pattern", "Edit selected placement")
                    .absolute(x + w + 88., 4.)
                    .size(56., 28.)
                    .fill(rgb(RAISED))
                    .child(label("Edit"))
                    .on_press(move |s: &mut Workspace, tx: &mut Tx| {
                        tx.instant();
                        if rate.is_some()
                            && s.status.playing
                            && s.project()
                                .active_placement(source, s.transport.cursor)
                                .map(|p| p.id)
                                != Some(placement)
                        {
                            s.pause();
                        }
                        s.show_placement(placement);
                        s.focus_node(source);
                    }),
            )
    }
}

#[test]
fn repeated_placements_draw_each_clip_once_and_link_only_other_uses_of_the_selected_source() {
    use diva_domain::{Asset, AssetKind, Pattern, Project, Time};
    const COUNT: usize = 4096;
    let mut project = Project::new("Repeats");
    let mut player = Node::new(NodeKind::AudioPlayer, "Voice", 32., 48.);
    let oscillator = Node::new(NodeKind::Oscillator, "Notes", 32., 480.);
    let (voice, notes) = (player.id, oscillator.id);
    let take = Id::new();
    player.recordings.push(take);
    project.assets.push(Asset {
        id: take,
        kind: AssetKind::Recording,
        path: format!("Assets/{take}/voice.wav"),
        bytes: 48,
        checksum: "a".repeat(64),
        patches: vec![],
    });
    let pattern = Pattern::new("Repeat", Time::ONE);
    project.length = Time::bars(COUNT as i64);
    for bar in 0..COUNT {
        let start = Time::bars(bar as i64);
        project
            .audio_placements
            .push(AudioPlacement::new(voice, take, start, Time::ONE));
        project
            .placements
            .push(Placement::new(notes, &pattern, start));
    }
    let audio = project.audio_placements.last().unwrap().id;
    let midi = project.placements.last().unwrap().id;
    let axis = Axis {
        sidebar: 200.,
        width: 1200.,
        length: project.length,
        snap: 4,
    };
    project.nodes.extend([player, oscillator]);
    project.patterns.push(pattern);
    let mut ws = Workspace::for_project(project);
    let mut comparisons = Vec::new();
    for (node, selected, shared) in [
        (voice, audio, COUNT - 1),
        (notes, midi, COUNT - 1),
        (voice, midi, 0),
        (notes, audio, 0),
    ] {
        ws.selected = vec![selected];
        let source = ws.project().node(node).unwrap();
        let (view, count) = diva_domain::count_placement_comparisons(|| ws.lane(axis, source, 60.));
        comparisons.push(count);
        let clips = view
            .children
            .last()
            .unwrap()
            .children
            .iter()
            .filter(|child| {
                child
                    .key
                    .as_deref()
                    .is_some_and(|key| key.starts_with("clip-"))
            });
        assert_eq!(clips.clone().count(), COUNT);
        let markers = clips
            .flat_map(|clip| &clip.children)
            .filter_map(|el| el.key.as_deref())
            .filter(|key| key.starts_with("shared-"))
            .count();
        assert_eq!(markers, shared);
    }
    // The last selected ID or a miss can require one full scan per row.
    eprintln!("Placement ID comparisons per {COUNT}-clip row: {comparisons:?}");
    assert!(comparisons.iter().all(|count| *count <= COUNT));
}
