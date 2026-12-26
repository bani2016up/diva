use crate::{Workspace, controls::control_id, menu::Menu, ui::*};
use diva_domain::{Command, Controls, Effect, EqBand, Id, Node, Param, ReverbKeys, Target};
use rune::{El, Shape, Tx, canvas, el};

// Static control diagrams are normalized transfer or decay sketches, never metered samples.
fn response(effect: Effect, x: f32, values: &Controls) -> f32 {
    let value = |p| values[&p] as f32;
    diva_domain::effect_catalog! {
        match (effect) {
            Effect::Flanger | Effect::ThroughZeroFlanger => unreachable!("flanger timing plot"),
            Effect::Phaser => unreachable!("Phaser uses its own notch response"),
            Effect::FrequencyShifter => unreachable!("Frequency Shifter displays both signed offsets"),
            Effect::AutoFilter => unreachable!("Auto Filter uses the engine filter response"),
            Effect::Utility => unreachable!("Utility uses its own signal flow editor"),
            Effect::Eq => unreachable!("EQ uses its engine transfer"),
            Effect::Gate | Effect::DrumGate => unreachable!("Gates show their current state"),
            Effect::ConvolutionReverb => unreachable!("Convolution Reverb shows the measured response"),
            Effect::PitchShifter | Effect::VocalPitchShifter => unreachable!("pitch latency display"),
            Effect::Tremolo | Effect::AutoPan => unreachable!("Rhythm uses channel envelopes"),
            Effect::MultibandDynamics => unreachable!("Multiband Dynamics uses its own crossover display"),
            Effect::Vocoder => unreachable!("Vocoder displays live modulator envelopes"),
            Effect::Compressor => {
                let threshold = value(Param::Threshold);
                let db = -48. + 48. * x;
                let out = diva_engine::compressor_output_db(
                    db, threshold, value(Param::Ratio), value(Param::CompressorKnee),
                    value(Param::CompressorResponse) == 4.,
                );
                (out + 48.) / 48.
            }
            Effect::Saturator => unreachable!("Saturator has its own transfer plot"),
            Effect::Bitcrusher => {
                let input = 2. * x - 1.;
                let mut wet = input * 10_f32.powf(value(Param::CrusherDrive) / 20.);
                let depth = value(Param::CrusherDepth) as u32;
                if depth != 0 {
                    let scale = (1_u32 << (depth - 1)) as f32;
                    wet = (wet * scale).round().clamp(-scale, scale - 1.) / scale;
                }
                wet *= 10_f32.powf(value(Param::CrusherTrim) / 20.);
                0.5 + 0.46 * (input + (wet - input) * value(Param::CrusherMix) / 100.)
            }
            Effect::GuitarAmp => {
                let transfer = diva_engine::guitar_amp_transfer(
                    2. * x - 1.,
                    value(Param::GuitarAmpMode) as usize,
                    values[&Param::GuitarAmpDrive],
                    values[&Param::GuitarAmpTrim],
                );
                0.5 + 0.42 * transfer
            }
            Effect::GuitarCabinet => {
                let hz = 20. * 1000_f32.powf(x);
                let closed = value(Param::GuitarCabinetVoicing) == 1.;
                let (low, high, center) = if closed {
                    (103., 4_050., 1_700.)
                } else {
                    (126., 5_600., 2_500.)
                };
                let bass = 1. + (low / hz).powi(4);
                let treble = 1. + (hz / high).powi(4);
                let presence = 2.5 / (1. + (3. * (hz / center).log2()).powi(2));
                0.65 + (value(Param::GuitarCabinetTrim) - 10. * (bass * treble).log10() + presence) / 60.
            }
            Effect::ChorusClassic | Effect::ChorusEnsemble => unreachable!("Chorus modulation plot"),
            Effect::Delay | Effect::TapeDelay | Effect::DiffuseDelay
            | Effect::RhythmDelay | Effect::LofiDelay => unreachable!("echo timing plot"),
            Effect::ReverbRoom | Effect::ReverbHall | Effect::ReverbPlate | Effect::ReverbModulated => {
                reverb_response(effect.reverb_keys().unwrap(), x, value)
            }
            Effect::Reverb => {
                0.5 + 0.46
                    * (-6.91 * x * 4. / value(Param::Decay)).exp()
                    * (x * 180.).sin()
                    * value(Param::ReverbMix)
                    / 100.
            }
        } fixtures {
            Effect::Jet | Effect::Hollow => {
                let depth = value(effect.params()[0]) / 100.;
                let sign = if effect == Effect::Jet { 1. } else { -1. };
                0.5 + sign * 0.4 * depth * (x * std::f32::consts::TAU * 6.).cos()
            }
        }
    }
    .clamp(0.03, 0.97)
}

fn reverb_response(keys: ReverbKeys, x: f32, value: impl Fn(Param) -> f32) -> f32 {
    let pre = value(keys.pre_delay) / 1000.;
    let size = value(keys.size) / 100.;
    // A nonlinear time axis expands the first reflections without hiding a
    // long pre-delay. This is a control sketch, not a measured impulse.
    let time = (4. + pre) * x * x - pre;
    if time <= 0. {
        return 0.5;
    }
    let spread = 0.003 * size;
    let mut early = 0.;
    for (center, level) in [(0.007, 1.), (0.014, 0.72), (0.025, 0.48)] {
        let age = (time - center * size) / spread;
        early += level * (-age * age).exp();
    }
    let decay = value(keys.decay);
    let diffusion = value(keys.diffusion) / 100.;
    let dark = (-6.91 * time / (decay * value(keys.low_decay) / 100.)).exp();
    let bright = (-6.91 * time / (decay * value(keys.high_decay) / 100.)).exp();
    let buildup = (time / ((0.016 + 0.05 * diffusion) * size)).min(1.);
    let wave = (time * 64.
        + 2. * (time * value(keys.mod_rate) * std::f32::consts::TAU).sin()
            * value(keys.modulation)
            / 100.)
        .sin();
    let tail = 0.25 * (dark + bright) * buildup * wave;
    let level = value(keys.mix) / 100.;
    0.5 + level * (0.32 * early * value(keys.reflections) / 100. + tail)
}

// Two dials fit at editing scale. The project keeps all controls, including hidden pages.
struct Page {
    title: String,
    targets: Vec<Target>,
}

fn pages(node: &Node, effect: Effect) -> Vec<Page> {
    let mut pages = Vec::new();
    let labels = ["Main", "Space", "Shape", "Tone", "Motion", "Stereo"];
    for (i, keys) in effect.params().chunks(2).enumerate() {
        pages.push(Page {
            title: if effect == Effect::Compressor {
                ["Main", "Timing", "Response", "Mix", "Sidechain"][i].into()
            } else if effect == Effect::Vocoder {
                ["Bands", "Range", "Timing", "Mix", "Detail"][i].into()
            } else if effect.is_gate() {
                ["Trigger", "Opening", "Closing", "Detector"][i].into()
            } else if effect.reverb_keys().is_some() {
                labels[i].into()
            } else if effect.delay_parameters().is_some() {
                super::delay::PAGES[i].into()
            } else if effect.chorus_parameters().is_some() {
                super::chorus::PAGES[i].into()
            } else if effect.pitch_parameters().is_some() {
                ["Pitch", "Output"][i].into()
            } else if effect.flanger_keys().is_some() {
                super::flanger::PAGES[i].into()
            } else if effect == Effect::Phaser {
                super::phaser::PAGES[i].into()
            } else if effect.rhythm_parameters().is_some() {
                ["Rhythm", "Shape", "Phase"][i].into()
            } else if effect == Effect::FrequencyShifter {
                ["Main", "Stereo", "Mix"][i].into()
            } else if i == 0 {
                "Main".into()
            } else {
                format!("Page {}", i + 1)
            },
            targets: keys.iter().map(|&key| Target::Node(node.id, key)).collect(),
        });
    }
    if effect == Effect::Eq {
        for (i, band) in node.bands.iter().enumerate() {
            for keys in EqBand::PARAMS.chunks(2) {
                pages.push(Page {
                    title: format!("Band {}", i + 1),
                    targets: keys
                        .iter()
                        .map(|&key| Target::Band(node.id, band.id, key))
                        .collect(),
                });
            }
        }
    }
    pages
}

impl Workspace {
    fn effect_menu(&mut self, id: Id, effect: Effect, selected: Target, tx: &mut Tx) {
        let Some(node) = self.project().node(id) else {
            return;
        };
        let mut menu = Menu::new("Effect controls");
        for page in pages(node, effect) {
            let key = page.targets[0];
            let names = page
                .targets
                .iter()
                .map(|t| t.param().spec().name)
                .collect::<Vec<_>>()
                .join(" · ");
            menu = menu.item(
                control_id("fx-choose", key),
                format!("{} · {names}", page.title),
                key == selected,
                move |s, _| {
                    s.effect_pages.insert(id, key);
                },
            );
        }
        if effect == Effect::Eq {
            menu = menu.item("add-eq-band", "Add high shelf band", false, move |s, _| {
                let band = EqBand::default();
                let target = Target::Band(id, band.id, EqBand::PARAMS[0]);
                if s.apply(Command::AddBand(id, band)) {
                    s.effect_pages.insert(id, target);
                }
            });
            if let Target::Band(_, band, _) = selected
                && let Some(index) = node.bands.iter().position(|b| b.id == band)
            {
                if index > 0 {
                    menu = menu.item(
                        "move-band-earlier",
                        "Move band earlier",
                        false,
                        move |s, _| {
                            s.apply(Command::MoveBand(id, band, index - 1));
                        },
                    );
                }
                if index + 1 < node.bands.len() {
                    menu = menu.item("move-band-later", "Move band later", false, move |s, _| {
                        s.apply(Command::MoveBand(id, band, index + 1));
                    });
                }
                menu = menu.item(
                    "delete-eq-band",
                    "Delete band and its curves",
                    false,
                    move |s, _| {
                        s.apply(Command::DeleteBand(id, band));
                    },
                );
            }
        }
        menu.show(self, tx);
    }

    pub(super) fn fx_controls(&self, id: Id, effect: Effect, width: f32, height: f32) -> El {
        let node = self.project().node(id).unwrap();
        let pages = pages(node, effect);
        let page = pages
            .iter()
            .find(|p| self.effect_pages.get(&id) == p.targets.first())
            .unwrap_or(&pages[0]);
        let selected = page.targets[0];
        let color = self.target_tint(selected);
        let mut body = el().size(width, height);
        let mut w = width - 16.;
        let compressor = effect == Effect::Compressor;
        let h = height
            - if compressor || effect.is_gate() {
                84.
            } else {
                72.
            };
        if pages.len() > 1 {
            w -= 73.;
            body = body.child(
                dropdown(format!("fx-page-{id}"), "Effect controls", &page.title, 68.)
                    .absolute(13. + w, 6. + (h - 28.) / 2.)
                    .on_press(move |s: &mut Workspace, tx: &mut Tx| {
                        s.effect_menu(id, effect, selected, tx)
                    }),
            );
        }
        let bypass = self.value(Target::Node(id, Param::Bypass)) > 0.;
        let plot = if effect.is_gate() {
            self.gate_listen(id, effect, w, color)
        } else if effect == Effect::Saturator {
            let curve = self.value(Target::Node(id, Param::SaturatorCurve)) as usize;
            let reading = self.status.saturators.get(&id).copied().filter(|_| !bypass);
            super::saturator::transfer_plot(id, curve, reading, w, h, color)
        } else if effect.pitch_parameters().is_some() {
            self.pitch_latency(w, h)
        } else if let Some(keys) = effect.rhythm_parameters() {
            self.rhythm_envelopes(id, effect, keys, w, h)
        } else if effect == Effect::Vocoder {
            self.vocoder_bands(id, w, h, color)
        } else {
            self.effect_response(node, effect, w, h, color)
        };
        if effect.is_gate() {
            body = body.child(plot.absolute(8., 6. + (h - 20.) / 2.)).child(
                self.gate_meter(id, width - 16., bypass)
                    .absolute(8., h + 7.),
            );
        } else {
            body = body.child(plot.absolute(8., 6.).opacity(if bypass { 0.4 } else { 1. }));
            if effect == Effect::Eq {
                body = body.child(
                    button(format!("eq-open-{id}"), "Open graphical EQ")
                        .absolute(11., 9.)
                        .size((w - 6.).min(58.), 20.)
                        .fill(rgb(RAISED))
                        .child(super::small("Edit EQ"))
                        .on_press(move |s: &mut Workspace, tx: &mut Tx| s.open_eq(id, tx)),
                );
            }
        }
        if compressor {
            let reduction = if bypass {
                None
            } else {
                self.status.compressor_reduction.get(&id).copied()
            };
            let meter =
                reduction.map_or_else(|| "GR  —".to_owned(), |db| format!("GR  {db:.1} dB"));
            let extent = ((width - 16.) * reduction.unwrap_or_default().min(24.) / 24.).max(0.);
            let accessible = reduction.map_or_else(
                || "Gain reduction".to_owned(),
                |db| format!("Gain reduction {db:.1} dB"),
            );
            body = body.child(
                el().key(format!("compressor-reduction-{id}"))
                    .role("group")
                    .label(&accessible)
                    .help(accessible)
                    .absolute(8., h + 7.)
                    .size(width - 16., 14.)
                    .child(
                        el().absolute(0., 0.)
                            .size(width - 16., 2.)
                            .fill(rgb(RAISED)),
                    )
                    .child(el().absolute(0., 0.).size(extent, 2.).fill(rgb(ACCENT)))
                    .child(super::small(meter).absolute(0., 3.).color(rgb(NEUTRAL))),
            );
        }
        let spacing = (width - 4.) / page.targets.len() as f32;
        for (i, &target) in page.targets.iter().enumerate() {
            body = body.child(
                self.dial(target, spacing - 4.)
                    .absolute(4. + spacing * i as f32, height - 62.),
            );
        }
        body
    }

    fn effect_response(
        &self,
        node: &Node,
        effect: Effect,
        w: f32,
        h: f32,
        color: rune::Color,
    ) -> El {
        let id = node.id;
        if effect == Effect::FrequencyShifter {
            return self.shift_response(id, [w, h], color);
        }
        let mut shape = Shape::new();
        for n in 1..8 {
            shape = shape.rect([n as f32 * w / 8., 0., 0.6, h], rgb(SURFACE));
        }
        for n in 1..4 {
            shape = shape.rect([0., n as f32 * h / 4., w, 0.6], rgb(RAISED));
        }
        let values = effect
            .params()
            .iter()
            .map(|&key| (key, self.value(Target::Node(id, key))))
            .collect();
        let mut range = None;
        let label = if let Some(params) = effect.delay_parameters() {
            let (timeline, label) =
                super::delay::timeline(shape, effect, params, &values, [w, h], color);
            shape = timeline;
            label
        } else if effect == Effect::Phaser {
            let (plot, label) = super::phaser::response(
                shape,
                self.playback_rate().unwrap_or(48_000),
                &values,
                [w, h],
                color,
            );
            shape = plot;
            label
        } else if let Some(params) = effect.chorus_parameters() {
            let (sweeps, label, caption) =
                super::chorus::sweeps(shape, params, &values, [w, h], color);
            shape = sweeps;
            range = Some(caption);
            label
        } else if let Some(keys) = effect.flanger_keys() {
            let (timeline, label) =
                super::flanger::timeline(shape, effect, keys, &values, [w, h], color);
            shape = timeline;
            label
        } else {
            let point = |x: f32, height: f32| [x * w, h * (1. - height)];
            let points: Vec<_> = if effect == Effect::Eq {
                let eq = self.eq_response(id);
                super::eq::response_grid(node, |target| self.eq_response_value(target), 160)
                    .into_iter()
                    .map(|x| {
                        let db = eq.gain_db(super::eq::display_hz(x)) as f32;
                        point(x, (0.5 + db / 36.).clamp(0.03, 0.97))
                    })
                    .collect()
            } else {
                (0..=160)
                    .map(|i| {
                        let x = i as f32 / 160.;
                        point(x, response(effect, x, &values))
                    })
                    .collect()
            };
            shape = shape.stroke(points, 1.5, color);
            match effect {
                Effect::Bitcrusher => "Bit depth transfer".into(),
                Effect::GuitarAmp => "Amp transfer".into(),
                Effect::GuitarCabinet => "Speaker response".into(),
                _ if effect.reverb_keys().is_some() => "Reverb reflections and decay".into(),
                _ => "Control response".into(),
            }
        };
        let mut plot = el()
            .size(w, h)
            .clip_soft(2.)
            .fill(rgb(WELL))
            .label(&label)
            .help(&label)
            .child(canvas(shape).absolute(0., 0.).size(w, h));
        if let Some(caption) = range {
            plot = plot.child(super::small(caption).absolute(3., 1.).color(rgb(NEUTRAL)));
        }
        plot
    }
}
