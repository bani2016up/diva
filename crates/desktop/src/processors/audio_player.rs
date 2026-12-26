//! The node displays the selected placement on its own row. The idle recording
//! is local editor state. Only the player's bindings and placements are saved.
mod chooser;
mod warp;
mod waveform;

use super::small;
use crate::{
    Workspace,
    transport::{decimal, positive_bars},
    ui::*,
};
use diva_domain::{AudioLoop, AudioPlacement, Command, Id, Node, Param, Target};
use diva_engine::RecordingInfo;
use rune::{El, Tx, col, el};
use std::time::Duration;

const OFFLINE_OFFSET: &str = "Locate the recording to edit Offset.";
const WAVE_HEIGHT: f32 = 64.;

fn nanos(seconds: f64) -> Option<u64> {
    Duration::try_from_secs_f64(seconds)
        .ok()?
        .as_nanos()
        .try_into()
        .ok()
}

impl Workspace {
    pub(super) fn audio_player(&self, mut body: El, node: &Node, w: f32) -> El {
        let id = node.id;
        let selected = match self.selected.as_slice() {
            [placement] => self
                .project()
                .audio_placement(*placement)
                .filter(|p| p.player == id),
            _ => None,
        };
        let recording = selected
            .map(|p| p.recording)
            .or_else(|| self.idle_recording(node));
        let width = w - 16.;
        body = body
            .child(
                self.recording_trigger(node, selected, format!("recording-{id}"), width - 100.)
                    .absolute(8., 34.),
            )
            .child(
                button(
                    format!("import-recording-{id}"),
                    "Import WAV or FLAC recording",
                )
                .absolute(w - 100., 34.)
                .size(92., 28.)
                .fill(rgb(RAISED))
                .child(label("Import…"))
                .on_press(move |s: &mut Workspace, tx: &mut Tx| s.import_recording(id, tx)),
            );
        let info = recording.and_then(|take| {
            self.files
                .dependencies
                .waveforms
                .get(&take)
                .map(|wave| (take, wave.info))
        });
        if let Some((take, info)) = info {
            let seconds = info.frames as f64 / f64::from(info.sample_rate);
            body = body.child(
                self.source_region(node, take, selected, width, seconds)
                    .absolute(8., 68.),
            );
            if selected.is_none() {
                body = body.child(
                    small(format!(
                        "{seconds:.3} s  ·  {} Hz  ·  Draw on this row to place audio",
                        info.sample_rate
                    ))
                    .key(format!("recording-info-{id}"))
                    .w(width)
                    .absolute(8., 146.)
                    .color(rgb(MUTED)),
                );
            }
        } else {
            let message = if recording.is_some() {
                "Recording unavailable"
            } else {
                "Import WAV or FLAC, then draw on this row."
            };
            let mut placeholder = col()
                .key(format!("recording-placeholder-{id}"))
                .absolute(8., 68.)
                .size(width, if selected.is_some() { WAVE_HEIGHT } else { 98. })
                .fill(rgb(WELL))
                .center()
                .gap(4.)
                .child(label(message).color(rgb(MUTED)));
            if selected.is_some() {
                placeholder = placeholder.child(
                    small(OFFLINE_OFFSET)
                        .key(format!("offset-help-{id}"))
                        .color(rgb(MUTED)),
                );
            }
            body = body.child(placeholder);
        }
        // Offset and Window belong to the placement, even without audio.
        if let Some(p) = selected {
            let available = info.map(|(take, mut info)| {
                if let Some(warp) = node.active_warp(take)
                    && node.active_loop(take).is_none()
                {
                    info.frames = info.frames.saturating_sub(warp.first_beat);
                }
                info
            });
            body = body.child(
                self.source_fields(p, width, available)
                    .key(format!("recording-fields-{id}"))
                    .absolute(8., 138.),
            );
        }
        if let Some((take, info)) = info {
            let cycle = node
                .audio_loops
                .get(&take)
                .copied()
                .unwrap_or(AudioLoop::whole(info.frames));
            body = body
                .child(
                    Self::source_loop_controls(id, take, cycle, info.frames, width)
                        .absolute(8., 172.),
                )
                .child(
                    Self::source_warp_controls(node, take, info.frames, width).absolute(8., 206.),
                );
        }
        let half = (width - 12.) / 2.;
        body.child(
            self.compact_range(Target::Node(id, Param::Volume), half)
                .absolute(8., 244.),
        )
        .child(
            self.compact_range(Target::Node(id, Param::Pan), half)
                .absolute(20. + half, 244.),
        )
    }

    fn source_loop_controls(player: Id, take: Id, cycle: AudioLoop, frames: u64, width: f32) -> El {
        let active = cycle.enabled;
        let mut row = el()
            .key(format!("source-loop-controls-{player}"))
            .size(width, 28.)
            .child(
                button(
                    format!("source-loop-{player}"),
                    "Repeat the selected recording region across this row",
                )
                .size(56., 28.)
                .fill(rgb(if active { ACTIVE } else { RAISED }))
                .child(label("Loop").color(rgb(if active { ACCENT } else { TEXT })))
                .on_press(move |s: &mut Workspace, _: &mut Tx| {
                    let mut next = cycle;
                    next.enabled = !active;
                    if next.end > frames {
                        next = AudioLoop {
                            enabled: !active,
                            ..AudioLoop::whole(frames)
                        };
                    }
                    s.apply(Command::SetAudioLoop(player, take, next));
                }),
            );
        let field = (width - 56. - 78. - 3. * 6.) / 2.;
        for (start, name, value, x) in [
            (true, "In", cycle.start, 62.),
            (false, "Out", cycle.end, 68. + field),
        ] {
            let key = if start { "in" } else { "out" };
            let prompt = if start {
                "Loop start frame (included)"
            } else {
                "Loop end frame (excluded)"
            };
            row = row.child(
                button(
                    format!("loop-{key}-{player}"),
                    format!("{prompt} · {value} of {frames}"),
                )
                .absolute(x, 0.)
                .size(field, 28.)
                .fill(rgb(RAISED))
                .child(label(format!("{name} {value}")).w(field - 12.))
                .on_press(move |s: &mut Workspace, tx: &mut Tx| {
                    s.edit_placement_field(prompt, value.to_string(), tx, move |s, input| {
                        if let Ok(frame) = input.trim().parse::<u64>() {
                            let mut next = cycle;
                            if start {
                                next.start = frame;
                            } else {
                                next.end = frame;
                            }
                            if next.start < next.end && next.end <= frames {
                                s.apply(Command::SetAudioLoop(player, take, next));
                                return;
                            }
                        }
                        s.notice = Some(format!("Use whole frames. Keep 0 ≤ In < Out ≤ {frames}."));
                    });
                }),
            );
        }
        row.child(
            button(
                format!("loop-seam-{player}"),
                "Exact keeps transients. Smooth fades both edges by up to 2 ms.",
            )
            .absolute(width - 78., 0.)
            .size(78., 28.)
            .fill(rgb(RAISED))
            .child(label(if cycle.smooth { "Smooth" } else { "Exact" }))
            .on_press(move |s: &mut Workspace, _: &mut Tx| {
                s.apply(Command::SetAudioLoop(
                    player,
                    take,
                    AudioLoop {
                        smooth: !cycle.smooth,
                        ..cycle
                    },
                ));
            }),
        )
    }

    fn edit_placement_field(
        &mut self,
        title: &str,
        initial: String,
        tx: &mut Tx,
        submit: impl FnOnce(&mut Workspace, &str) + 'static,
    ) {
        self.ask(title, initial.clone(), tx, move |s, text, _| {
            // A rounded window or a trim beyond file end can be valid in the
            // model even when the displayed text cannot reproduce it.
            if text != initial {
                submit(s, &text);
            }
        });
    }

    fn source_fields(&self, p: &AudioPlacement, w: f32, info: Option<RecordingInfo>) -> El {
        let id = p.id;
        let start = p.start;
        let source = Duration::from_nanos(p.offset_nanos);
        let length = p.duration;
        let duration = length.as_f64() * self.project().seconds_per_bar();
        let initial = format!("{}.{:09}", source.as_secs(), source.subsec_nanos())
            .trim_end_matches('0')
            .trim_end_matches('.')
            .to_owned();
        let offset = |title: String| {
            button(format!("source-offset-{}", p.player), title)
                .size(146., 28.)
                .child(label(format!("Offset {initial} s")).w(134.))
        };
        let offset = if let Some(info) = info {
            let seconds = info.frames as f64 / f64::from(info.sample_rate);
            offset(format!("Source offset in seconds · {seconds:.3} s available"))
                .fill(rgb(RAISED))
                .on_press(move |s: &mut Workspace, tx: &mut Tx| {
                    s.edit_placement_field(
                        "Source offset in seconds",
                        initial.clone(),
                        tx,
                        move |s, input| {
                            let parsed = input
                                .parse::<f64>()
                                .ok()
                                .filter(|v| *v < seconds)
                                .and_then(nanos)
                                // The renderer reads whole nanoseconds. Rounding can
                                // move an otherwise valid entry to or past file end.
                                .filter(|&value| {
                                    u128::from(value) * u128::from(info.sample_rate)
                                        < u128::from(info.frames) * 1_000_000_000
                                });
                            if let Some(value) = parsed {
                                s.apply(Command::SetRecordingOffset(id, value));
                            } else {
                                s.notice = Some(
                                    "Enter a nonnegative offset that rounds to a time before the recording ends.".into()
                                );
                            }
                        },
                    )
                })
        } else {
            offset(format!("Offset {initial} s · {OFFLINE_OFFSET}"))
                .fill(rgb(WELL))
                .disabled(true)
        };
        el().size(w, 28.).child(offset).child(
            button(
                format!("window-duration-{}", p.player),
                "Playback window in bars",
            )
            .absolute(154., 0.)
            .size(w - 154., 28.)
            .fill(rgb(RAISED))
            .child(label(format!("Window {} bars · {duration:.3} s", decimal(length))).w(w - 166.))
            .on_press(move |s: &mut Workspace, tx: &mut Tx| {
                s.edit_placement_field(
                    "Playback window in bars",
                    decimal(length),
                    tx,
                    move |s, input| {
                        if let Some(end) =
                            positive_bars(input).and_then(|bars| start.checked_add(bars).ok())
                        {
                            s.apply(Command::Trim(id, start, end));
                        } else {
                            s.notice = Some("Enter a positive number of bars.".into());
                        }
                    },
                )
            }),
        )
    }
}
