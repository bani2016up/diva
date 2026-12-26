use super::{set_loop, set_region};
use crate::{
    Workspace,
    processors::{sampler::number, small},
    ui::*,
};
use diva_domain::{Command, Id, SampleLayer};
use rune::{El, Tx, el};

#[derive(Clone, Copy)]
enum Marker {
    Start,
    End,
    LoopStart,
    LoopEnd,
    Fade,
}

impl Marker {
    fn control(self, id: Id, layer: &SampleLayer, frames: u64, width: f32) -> El {
        let (key, title, value, min, max) = match (self, layer.loop_range) {
            (Self::Start, _) => ("start", "Start", layer.start, 0, layer.end - 1),
            (Self::End, _) => ("end", "End", layer.end, layer.start + 1, frames),
            (Self::LoopStart, Some(range)) => (
                "loop-start",
                "Loop in",
                range.start,
                layer.start,
                range.end - 1,
            ),
            (Self::LoopEnd, Some(range)) => (
                "loop-end",
                "Loop out",
                range.end,
                range.start + 1,
                layer.end,
            ),
            (Self::Fade, Some(range)) => (
                "fade",
                "Fade",
                range.crossfade,
                0,
                (range.end - range.start) / 2,
            ),
            (_, None) => return el(),
        };
        let key = format!("sampler-{key}-{id}");
        let layer_id = layer.id;
        number(key, title, value.to_string(), width).on_press(
            move |s: &mut Workspace, tx: &mut Tx| {
                let prompt = format!("{title} · Frames {min}–{max}");
                s.ask(&prompt, value.to_string(), tx, move |s, text, _| {
                    let Some(v) = text.parse::<u64>().ok().filter(|v| (min..=max).contains(v))
                    else {
                        s.notice = Some(format!("Enter a frame value from {min} to {max}."));
                        return;
                    };
                    let Some(mut draft) = s.sample_layer(id, layer_id) else {
                        return;
                    };
                    let (start, end) = (draft.start, draft.end);
                    match (self, draft.loop_range) {
                        (Self::Start, _) => set_region(&mut draft, v, end),
                        (Self::End, _) => set_region(&mut draft, start, v),
                        (Self::LoopStart, Some(range)) => set_loop(&mut draft, v, range.end),
                        (Self::LoopEnd, Some(range)) => set_loop(&mut draft, range.start, v),
                        (Self::Fade, Some(mut range)) => {
                            range.crossfade = v;
                            draft.loop_range = Some(range);
                        }
                        (_, None) => return,
                    }
                    s.apply(Command::EditSampleLayer(id, draft, None));
                });
            },
        )
    }
}

pub(super) fn controls(mut body: El, id: Id, layer: &SampleLayer, frames: u64, w: f32) -> El {
    let width = (w - 76.) / 5.;
    let layer_id = layer.id;
    let enabled = layer.loop_range.is_some();
    let toggle = button(format!("sampler-loop-{id}"), "Toggle forward loop")
        .size(60., 34.)
        .fill(rgb(if enabled { ACTIVE } else { RAISED }))
        .child(label("Loop").color(rgb(if enabled { ACCENT } else { TEXT })))
        .on_press(move |s: &mut Workspace, tx: &mut Tx| {
            tx.instant();
            let Some(mut draft) = s.sample_layer(id, layer_id) else {
                return;
            };
            let (start, end) = (draft.start, draft.end);
            if enabled {
                draft.loop_range = None;
            } else {
                set_loop(&mut draft, start, end);
            }
            s.apply(Command::EditSampleLayer(id, draft, None));
        });
    body = body
        .child(
            Marker::Start
                .control(id, layer, frames, width - 4.)
                .absolute(8., 160.),
        )
        .child(
            Marker::End
                .control(id, layer, frames, width - 4.)
                .absolute(8. + width, 160.),
        )
        .child(toggle.absolute(8. + 2. * width, 160.));
    let x = 72. + 2. * width;
    if enabled {
        for (i, key) in [Marker::LoopStart, Marker::LoopEnd, Marker::Fade]
            .into_iter()
            .enumerate()
        {
            body = body.child(
                key.control(id, layer, frames, width - 4.)
                    .absolute(x + width * i as f32, 160.),
            );
        }
    } else {
        body = body.child(
            small("Enable Loop to set In, Out and Fade.")
                .color(rgb(MUTED))
                .absolute(x + 4., 169.),
        );
    }
    body
}
