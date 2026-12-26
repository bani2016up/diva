//! Node editors share registered controls. Only data from the engine is shown as measured audio.

mod arpeggiator;
mod audio_player;
mod auto_filter;
mod chorus;
mod convolution;
mod delay;
mod effects;
pub(crate) mod eq;
mod flanger;
mod follower;
mod gate;
mod lfo;
pub(crate) use lfo::LFO_DESTINATION_HEIGHT;
mod frequency_shifter;
mod listen;
mod midi;
mod midi_split;
mod multiband;
mod phaser;
mod pitch;
mod rhythm;
mod sampler;
pub(crate) use midi_split::group_notes;
mod saturator;
mod sounds;
mod split;
mod utility;
mod vocoder;
mod vst;
use crate::{Workspace, ui::*};
use diva_domain::{Connection, Effect, Id, Node, NodeKind, Param, Target};
use rune::{El, TextStyle, Tx, el};
pub(crate) use sampler::SamplerEditor;
pub use split::{Comparisons, direct_splitter};
pub(crate) use vst::HostedEditor;

pub(super) fn small(value: impl Into<String>) -> El {
    label(value).font(TextStyle::new(10.5, 500.))
}

impl Workspace {
    pub fn processor_view(&self, node: &Node, w: f32, h: f32, incoming: &[&Connection]) -> El {
        let id = node.id;
        let mut body = el().absolute(0., 0.).size(w, h);
        let mut body = match node.kind {
            NodeKind::Oscillator => body.child(self.piano_view(id)).child(
                self.compact_range(Target::Node(id, Param::VelocityScale), 136.)
                    .absolute(8., 32.),
            ),
            NodeKind::AudioPlayer => self.audio_player(body, node, w),
            NodeKind::Lfo => self.lfo_view(body, node, w),
            #[cfg(feature = "registry-fixtures")]
            NodeKind::ModulationFixture { .. } => body
                .child(
                    label("Modulation out")
                        .absolute(8., 33.)
                        .color(rgb(MODULATION)),
                )
                .child(
                    self.compact_range(Target::Node(id, Param::FixtureLevel), w - 16.)
                        .absolute(8., 52.),
                ),
            NodeKind::Instrument if node.sampler.is_some() => self.sampler_view(body, node, w),
            NodeKind::Instrument => match &node.vst_instrument {
                Some(layout) => self.vst_instrument(body, node, layout),
                None => self.instrument(body, node, incoming.len()),
            },
            NodeKind::EnvelopeFollower => self.envelope_follower(body, id, w),
            NodeKind::Effect(Effect::Vocoder) => self.vocoder_panel(body, node, w, h, incoming),
            NodeKind::Effect(effect) => {
                let sources = self.project().branch_instruments(id);
                let mut top = 30.;
                if sources.len() > 1 {
                    let names = sources
                        .into_iter()
                        .map(|n| n.name.as_str())
                        .collect::<Vec<_>>()
                        .join(" + ");
                    let title = format!("{} · {names}", node.name);
                    body = body.child(
                        el().key(format!("shared-sources-{id}"))
                            .role("group")
                            .label(&title)
                            .help(title)
                            .absolute(8., 30.)
                            .size(w - 16., 14.)
                            .child(small(names).w(w - 16.).color(rgb(NEUTRAL))),
                    );
                    top += 14.;
                }
                let controls = match effect {
                    Effect::Utility => self.utility_panel(id, w, false),
                    Effect::MultibandDynamics => self.multiband_panel(id, w, h - top),
                    Effect::ConvolutionReverb => self.convolution_panel(node, w),
                    Effect::AutoFilter => self.auto_filter_panel(id, w, h - top),
                    _ => self.fx_controls(id, effect, w, 142. - top),
                };
                body.child(controls.absolute(0., top))
            }
            NodeKind::VstEffect => self.vst_effect(body, node, w),
            NodeKind::Master => self.master_levels(body, id, w, incoming).child(
                self.compact_range(Target::Node(id, Param::Volume), w - 16.)
                    .absolute(8., 149.),
            ),
            NodeKind::Arpeggiator if !node.legacy_arpeggiator() => {
                self.arpeggiator(body, id, incoming, w)
            }
            NodeKind::MidiCombiner | NodeKind::Arpeggiator => {
                self.midi_editor(body, node, incoming)
            }
            NodeKind::Splitter if node.midi_split.enabled => self.midi_split_editor(body, node, w),
            NodeKind::Splitter => self
                .split_editor(body, id)
                .child(self.split_mode_button(id, false).absolute(w - 114., 3.)),
            NodeKind::Blender => self.blend_editor(body, id, w, h, incoming),
        };
        if matches!(
            node.kind,
            NodeKind::Effect(_) | NodeKind::VstEffect | NodeKind::Arpeggiator
        ) {
            body = body.child(self.bypass(id).absolute(2., 2.));
        }
        body
    }

    fn vst_effect(&self, mut body: El, node: &Node, w: f32) -> El {
        let product = self
            .project()
            .vst_requirement(node.id)
            .expect("validated effect");
        let layout = node.vst_effect.as_ref().expect("validated effect buses");
        let identity = format!(
            "VST3 · {} · {} · {}",
            product.name, product.vendor, product.version
        );
        let channel_label = |channels| if channels == 1 { "Mono" } else { "Stereo" };
        let layout = format!(
            "{} → {}",
            channel_label(layout.input.channels),
            channel_label(layout.output.channels)
        );
        body = body
            .child(label(&identity).help(identity).w(w - 16.).absolute(8., 37.))
            .child(small(layout).color(rgb(MUTED)).absolute(8., 61.))
            .child(self.vst_editor_buttons(node.id, 100., w - 16.));
        if node.disabled {
            body = body.child(
                small("Disabled")
                    .color(rgb(MUTED))
                    .help("This Effect outputs silence while disabled")
                    .key(format!("vst-disabled-{}", node.id))
                    .absolute(8., 81.),
            );
        }
        body
    }

    fn compact_range(&self, target: Target, w: f32) -> El {
        self.compact_range_enabled(target, w, true)
    }

    fn compact_range_enabled(&self, target: Target, w: f32, enabled: bool) -> El {
        el().size(w, 32.)
            .child(self.parameter_label(target, w - 49.).absolute(0., 1.))
            .child(
                el().absolute(w - 53., 0.)
                    .size(53., 14.)
                    .center()
                    .child(self.reading(target)),
            )
            .child(
                self.fader_enabled("node", target, w, enabled)
                    .absolute(0., 14.),
            )
    }

    fn vst_instrument(&self, mut body: El, node: &Node, layout: &diva_domain::VstInstrument) -> El {
        let id = node.id;
        let product = self
            .project()
            .vst_requirement(id)
            .expect("validated instance");
        let title = format!(
            "VST3 · {} · {} · {}",
            product.name, product.vendor, product.version
        );
        body = body
            .child(self.flag("node", id, Param::Mute).absolute(115., 2.))
            .child(self.flag("node", id, Param::Solo).absolute(141., 2.))
            .child(
                el().role("group")
                    .label(&title)
                    .help(&title)
                    .absolute(8., 34.)
                    .size(246., 18.)
                    .child(label(&title).w(if node.disabled { 167. } else { 246. })),
            )
            .child(
                self.compact_range(Target::Node(id, Param::Pan), 112.)
                    .absolute(8., 61.),
            )
            .child(
                self.compact_range(Target::Node(id, Param::Volume), 126.)
                    .absolute(132., 61.),
            );
        body = body.child(self.vst_editor_buttons(id, 93., 240.));
        if node.disabled {
            body = body.child(
                el().key(format!("vst-disabled-{id}"))
                    .role("group")
                    .label("Disabled")
                    .absolute(186., 34.)
                    .size(69., 18.)
                    .child(label("Disabled").color(rgb(MUTED))),
            );
        }
        for bus in &layout.outputs {
            let channels = if bus.channels == 1 { "Mono" } else { "Stereo" };
            let name = bus.label();
            let title = format!("{name} · {channels}");
            body = body.child(
                el().key(format!("vst-bus-{}", bus.id))
                    .role("group")
                    .label(&title)
                    .help(&title)
                    .absolute(8., crate::canvas::vst_row(bus.index) - 10.)
                    .size(240., 20.)
                    .child(label(name).w(184.).absolute(0., 2.))
                    .child(small(channels).color(rgb(MUTED)).absolute(195., 3.)),
            );
        }
        body
    }

    fn instrument(&self, mut body: El, node: &Node, incoming: usize) -> El {
        let id = node.id;
        let project = self.project();
        let outgoing = project.connections.iter().filter(|e| e.from == id).count();
        body = body
            .child(self.sound_selector(id).absolute(8., 33.))
            .child(self.instrument_trace(id).absolute(8., 65.))
            .child(self.flag("node", id, Param::Mute).absolute(115., 2.))
            .child(self.flag("node", id, Param::Solo).absolute(141., 2.))
            .child(
                small(format!("{incoming} in"))
                    .absolute(170., 1.)
                    .color(rgb(MUTED)),
            )
            .child(
                small(format!("{outgoing} out"))
                    .absolute(170., 13.)
                    .color(rgb(MUTED)),
            );
        for (i, key) in [Param::Attack, Param::Release, Param::Pan, Param::Volume]
            .into_iter()
            .enumerate()
        {
            let target = Target::Node(id, key);
            let x = 8. + i as f32 * 62.;
            body = body
                .child(self.parameter_label(target, 60.).absolute(x, 126.))
                .child(self.timing_reading("node", target, 56.).absolute(x, 140.))
                .child(self.fader("node", target, 56.).absolute(x, 154.));
        }
        if node.synth.is_some() {
            for (i, key) in diva_domain::SynthPreset::TIMBRE.into_iter().enumerate() {
                body = body.child(
                    self.compact_range(Target::Node(id, key), 116.)
                        .absolute(8. + i as f32 * 124., 173.),
                );
            }
        }
        body
    }

    fn bypass(&self, id: Id) -> El {
        let target = Target::Node(id, Param::Bypass);
        let off = self.value(target) > 0.;
        let mut toggle = button(
            format!("bypass-{id}"),
            if off { "Enable" } else { "Bypass" },
        )
        .size(24., 24.)
        .fill(rgb(RAISED))
        .child(icon(
            POWER,
            16.,
            if off {
                rgb(MUTED)
            } else {
                self.target_tint(target)
            },
        ))
        .on_press(move |s: &mut Workspace, tx: &mut Tx| {
            tx.instant();
            s.toggle(target);
        })
        .on_secondary_press(move |s: &mut Workspace, _, tx| s.add_curve(target, tx));
        if off {
            toggle = toggle.child(icon("M3 21 21 3", 17., rgb(MUTED)).absolute(3., 3.));
        }
        toggle.child(self.curve_mark(target).absolute(14., 14.))
    }
}
