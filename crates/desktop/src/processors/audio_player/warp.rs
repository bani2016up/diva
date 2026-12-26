use crate::{Workspace, ui::*};
use diva_domain::{AudioWarp, Command, Id, Node};
use rune::{El, Tx, el};

impl Workspace {
    pub(super) fn source_warp_controls(node: &Node, take: Id, frames: u64, width: f32) -> El {
        let player = node.id;
        let warp = node.audio_warps.get(&take).copied().unwrap_or(AudioWarp {
            enabled: false,
            source_bpm: 120.,
            first_beat: 0,
        });
        let field = (width - 68.) / 2.;
        let active = warp.enabled;
        let bpm = warp.source_bpm;
        let beat = warp.first_beat;
        el().key(format!("source-warp-controls-{player}"))
            .size(width, 28.)
            .child(
                button(format!("source-warp-{player}"), "Follow song tempo at the original pitch")
                    .size(56., 28.)
                    .fill(rgb(if active { ACTIVE } else { RAISED }))
                    .child(label("Warp").color(rgb(if active { ACCENT } else { TEXT })))
                    .on_press(move |s: &mut Workspace, _: &mut Tx| {
                        s.apply(Command::SetAudioWarp(player, take, AudioWarp { enabled: !active, ..warp }));
                    }),
            )
            .child(
                button(format!("warp-bpm-{player}"), format!("Original recording tempo · {bpm} BPM"))
                    .absolute(62., 0.)
                    .size(field, 28.)
                    .fill(rgb(RAISED))
                    .child(label(format!("Source BPM {bpm}")).w(field - 12.))
                    .on_press(move |s: &mut Workspace, tx: &mut Tx| {
                        s.edit_placement_field("Source tempo in BPM", bpm.to_string(), tx, move |s, text| {
                            if let Ok(source_bpm) = text.trim().parse::<f64>()
                                && (40.0..=240.0).contains(&source_bpm) {
                                s.apply(Command::SetAudioWarp(player, take, AudioWarp { source_bpm, ..warp }));
                            } else {
                                s.notice = Some("Enter a source tempo between 40 and 240 BPM.".into());
                            }
                        });
                    }),
            )
            .child(
                button(format!("warp-first-beat-{player}"), format!("First beat at frame {beat} of {frames}. A loop excluding this beat starts at In."))
                    .absolute(68. + field, 0.)
                    .size(field, 28.)
                    .fill(rgb(RAISED))
                    .child(label(format!("First beat {beat}")).w(field - 12.))
                    .on_press(move |s: &mut Workspace, tx: &mut Tx| {
                        s.edit_placement_field("First beat in source frames", beat.to_string(), tx, move |s, text| {
                            if let Ok(first_beat) = text.trim().parse::<u64>()
                                && first_beat < frames {
                                s.apply(Command::SetAudioWarp(player, take, AudioWarp { first_beat, ..warp }));
                            } else {
                                s.notice = Some(format!("Enter a whole frame from 0 to {}.", frames - 1));
                            }
                        });
                    }),
            )
    }
}
