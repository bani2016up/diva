use super::*;
use diva_domain::{
    Command, Connection, Division, Effect, Node, NodeKind, Note, Param, Pattern, Placement, Port,
    Target, Time,
};
use rune::{Key, Mods};

pub(super) fn processor(kind: NodeKind) -> (Runtime<Workspace>, Id) {
    let mut p = Project::new("Studio");
    let node = Node::new(kind, "Processor", 840., 201.);
    let id = node.id;
    p.nodes.push(node);
    let mut rt = project_window(p);
    click(&mut rt, &format!("fit-node-{id}"));
    (rt, id)
}

fn control(id: Id, param: Param) -> String {
    format!("node-{id}-{param:?}")
}

#[test]
fn oscillator_header_and_lane_share_mute_solo_and_history_at_both_zooms() {
    let (mut rt, id, _) = super::piano::keyboard(vec![], 1);
    let original = rt.state.project().clone();
    for focused in [true, false] {
        if !focused {
            click(&mut rt, "fit-canvas");
        }
        let camera = rt.state.canvas.camera();
        assert_eq!(camera.zoom >= 0.98, focused);
        for parameter in [Param::Mute, Param::Solo] {
            let target = Target::Node(id, parameter);
            click(&mut rt, &format!("node-{parameter:?}-{id}"));
            assert_eq!(rt.state.value(target), 1.);
            click(&mut rt, &format!("lane-{parameter:?}-{id}"));
            assert_eq!(rt.state.value(target), 0.);
            click(&mut rt, "undo");
            assert_eq!(rt.state.value(target), 1.);
            click(&mut rt, "undo");
            assert_eq!(rt.state.project(), &original);
            assert_eq!(rt.state.canvas.camera(), camera);
        }
    }
}

#[test]
fn instrument_mix_faders_accept_drag_keyboard_cancel_and_one_step_undo() {
    let (mut rt, id) = processor(NodeKind::Instrument);
    let target = Target::Node(id, Param::Pan);
    let pan = control(id, Param::Pan);
    for p in [Param::Attack, Param::Release, Param::Pan, Param::Volume] {
        assert!(rt.find(&control(id, p)).is_some(), "{p:?}");
    }
    at(&mut rt, &pan, (0.5, 0.5), (0.5, 0.), true);
    assert_eq!(rt.state.value(target), 0.);
    assert!(!rt.state.session.can_undo());
    at(&mut rt, &pan, (0.5, 0.5), (0.5, 0.), false);
    assert_eq!(rt.state.value(target), 100.);
    key(&mut rt, Key::Left, Mods::NONE);
    assert_eq!(rt.state.value(target), 99.);
    click(&mut rt, "undo");
    click(&mut rt, "undo");
    assert_eq!(rt.state.value(target), 0.);
    for parameter in [Param::Mute, Param::Solo] {
        click(&mut rt, &format!("node-{parameter:?}-{id}"));
        assert_eq!(rt.state.value(Target::Node(id, parameter)), 1.);
    }
}

#[test]
fn all_effects_offer_registered_dials_and_bypass_without_discarding_their_values() {
    for effect in Effect::ALL {
        let (mut rt, id) = processor(NodeKind::Effect(effect));
        if effect == Effect::Utility {
            super::utility::exercise_controls(&mut rt, id);
        } else if effect == Effect::MultibandDynamics {
            super::multiband::exercise_controls(&mut rt, id);
        } else if effect == Effect::AutoFilter {
            super::auto_filter::exercise_controls(&mut rt, id);
        } else {
            for (page, keys) in effect.params().chunks(2).enumerate() {
                if page != 0 && effect != Effect::ConvolutionReverb {
                    click(&mut rt, &format!("fx-page-{id}"));
                    click(&mut rt, &format!("fx-choose-{id}-{:?}", keys[0]));
                }
                for &p in keys {
                    let key = control(id, p);
                    let target = Target::Node(id, p);
                    let initial = rt.state.value(target);
                    let spec = p.spec();
                    let toward_min = rt
                        .state
                        .project()
                        .division(target, Time::ZERO)
                        .map_or(initial > (spec.min + spec.max) / 2., |d| d.fraction() > 0.5);
                    let dy = if toward_min { 96. } else { -96. };
                    drag(&mut rt, &key, 0., dy, false);
                    assert_ne!(
                        rt.state.value(Target::Node(id, p)),
                        initial,
                        "{effect:?} {p:?}"
                    );
                    click(&mut rt, "undo");
                    assert_eq!(rt.state.value(Target::Node(id, p)), initial);
                }
            }
        }
        click(&mut rt, &format!("bypass-{id}"));
        assert_eq!(rt.state.value(Target::Node(id, Param::Bypass)), 1.);
    }
}

#[test]
fn vertical_dial_fine_motion_and_double_click_restore_registered_defaults() {
    let (mut rt, id) = processor(NodeKind::Effect(Effect::Delay));
    let target = Target::Node(id, Param::Feedback);
    let key = control(id, Param::Feedback);
    let initial = rt.state.value(target);
    drag(&mut rt, &key, 0., -48., true);
    assert!(!rt.state.session.can_undo());
    drag(&mut rt, &key, 0., -48., false);
    let coarse = rt.state.value(target) - initial;
    click(&mut rt, "undo");
    modifiers(
        &mut rt,
        Mods {
            shift: true,
            ..Mods::NONE
        },
    );
    drag(&mut rt, &key, 0., -48., false);
    modifiers(&mut rt, Mods::NONE);
    let fine = rt.state.value(target) - initial;
    assert!(coarse > fine && fine > 0., "{coarse} vs {fine}");
    rt.frame(1.);
    click(&mut rt, &key);
    click(&mut rt, &key);
    assert_eq!(rt.state.value(target), initial);
}

#[test]
fn oscillator_and_master_faders_share_the_same_registry_behavior() {
    let (mut rt, id) = processor(NodeKind::Oscillator);
    at(
        &mut rt,
        &control(id, Param::VelocityScale),
        (0.999, 0.5),
        (0., 0.),
        false,
    );
    assert_eq!(rt.state.value(Target::Node(id, Param::VelocityScale)), 150.);
    let master = rt.state.project().master().id;
    rt.update(|s, tx| {
        s.focus_node(master);
        tx.instant();
    });
    rt.frame(0.);
    at(
        &mut rt,
        &control(master, Param::Volume),
        (0.01, 0.5),
        (0., 0.),
        false,
    );
    assert!(rt.state.value(Target::Node(master, Param::Volume)) < -28.);
}

#[test]
fn arp_direction_bypass_and_overlap_are_backed_by_the_real_midi_schedule() {
    let mut p = Project::new("MIDI");
    let source = Node::new(NodeKind::Oscillator, "Phrases", 0., 20.);
    let merge = Node::new(NodeKind::MidiCombiner, "Merge", 598., 110.);
    let mut arp = Node::new(NodeKind::Arpeggiator, "Sequence", 964., 110.);
    arp.controls = [(Param::Direction, 0.), (Param::Bypass, 0.)].into();
    arp.sync.clear();
    let mut pattern = Pattern::new("Triad", Time::ONE);
    for pitch in [60, 64, 67] {
        pattern
            .notes
            .push(Note::new(pitch, Time::ZERO, Time::new(1, 4), 100));
    }
    p.placements
        .push(Placement::new(source.id, &pattern, Time::ZERO));
    p.patterns.push(pattern);
    p.connections.extend([
        Connection::new(&source, Port::Out, &merge, 0),
        Connection::new(&merge, Port::Out, &arp, 0),
    ]);
    let id = arp.id;
    let merge_id = merge.id;
    p.nodes.extend([source, merge, arp]);
    let mut rt = project_window(p);
    assert!(rt.find(&format!("overlap-{merge_id}")).is_some());
    click(&mut rt, &format!("fit-node-{id}"));
    for key in ["midi-input", "midi-output"] {
        assert!(rt.find(&format!("{key}-{id}")).is_some());
    }
    click(&mut rt, &format!("direction-{id}"));
    click(&mut rt, "direction-down");
    assert_eq!(rt.state.value(Target::Node(id, Param::Direction)), 1.);
    let gates = diva_engine::midi_preview(rt.state.project()).unwrap();
    assert_eq!(gates[&id][0].pitch, 67);
    click(&mut rt, &format!("bypass-{id}"));
    let gates = diva_engine::midi_preview(rt.state.project()).unwrap();
    assert!(gates[&id].iter().all(|n| n.start == 0.));
    let legacy = rt.state.project().clone();
    click(&mut rt, &format!("arp-upgrade-{id}"));
    let node = rt.state.project().node(id).unwrap();
    assert!(!node.legacy_arpeggiator());
    assert_eq!(node.controls[&Param::ArpStyle], 1.);
    assert_eq!(node.controls[&Param::Bypass], 1.);
    click(&mut rt, "undo");
    assert_eq!(rt.state.project(), &legacy);
    assert!(rt.find(&format!("direction-{id}")).is_some());
}

#[test]
fn right_clicking_the_fader_is_a_project_curve_shortcut() {
    let (mut rt, id) = processor(NodeKind::Instrument);
    let target = Target::Node(id, Param::Volume);
    secondary(&mut rt, &control(id, Param::Volume));
    assert!(rt.state.project().curve(target).is_some());
    assert!(rt.state.apply(Command::SetValue(target, -4.)));
    assert_eq!(
        rt.state.project().curve(target).unwrap().override_value,
        Some(-4.)
    );
}

#[test]
fn shelf_frequency_and_band_editor_are_available_on_both_eq_surfaces() {
    for kind in [NodeKind::Effect(Effect::Eq), NodeKind::Splitter] {
        let (mut rt, id) = processor(kind);
        let page = format!("fx-page-{id}");
        click(&mut rt, &page);
        click(&mut rt, &format!("fx-choose-{id}-ShelfFrequency"));
        assert!(
            rt.find(&format!("node-{id}-ShelfFrequency")).is_some(),
            "{kind:?}"
        );
        click(&mut rt, &page);
        click(&mut rt, "add-eq-band");
        let a = rt.state.project().node(id).unwrap().bands[0].id;
        let key = format!("node-{id}-{a}-Gain");
        let gain = Target::Band(id, a, Param::Gain);
        secondary(&mut rt, &key);
        let curve = rt.state.project().curve(gain).unwrap().id;
        drag(&mut rt, &key, 0., -30., false);
        assert!(rt.state.value(gain) > 0.);
        click(&mut rt, "resume-all");
        assert_eq!(rt.state.value(gain), 0.);
        click(&mut rt, &page);
        click(&mut rt, "add-eq-band");
        let b = rt.state.project().node(id).unwrap().bands[1].id;
        click(&mut rt, &page);
        click(&mut rt, "move-band-earlier");
        assert_eq!(rt.state.project().node(id).unwrap().bands[0].id, b);
        assert!(rt.find(&format!("node-{id}-{b}-Gain")).is_some());
        assert_eq!(rt.state.project().curve(gain).unwrap().id, curve);
        click(&mut rt, "add-parameter");
        click(&mut rt, &format!("parameter-owner-{id}"));
        for band in [a, b] {
            for name in ["Gain", "Frequency"] {
                assert!(rt.find(&format!("add-{id}-{band}-{name}")).is_some());
            }
        }
        assert!(rt.a11y_json().contains("Band 2 · Gain"));
        click_menu_item(&mut rt, &format!("add-{id}-{b}-Gain"));
        let other = Target::Band(id, b, Param::Gain);
        assert_ne!(rt.state.project().curve(other).unwrap().id, curve);
        if kind == NodeKind::Splitter {
            click(&mut rt, &format!("split-effect-{id}"));
            click(&mut rt, "split-Delay");
            assert!(rt.find(&format!("unused-{curve}")).is_some());
            click(&mut rt, &format!("split-effect-{id}"));
            click(&mut rt, "split-Eq");
            assert!(rt.find(&format!("unused-{curve}")).is_none());
        }
        click(&mut rt, &page);
        click(&mut rt, "delete-eq-band");
        assert!(rt.state.project().curve(other).is_none());
        assert_eq!(rt.state.project().curve(gain).unwrap().id, curve);
        click(&mut rt, "undo");
        assert!(rt.state.project().curve(other).is_some());
    }
}

#[test]
fn tempo_sync_offers_fractions_with_current_equivalents_and_exact_free_entry() {
    let (mut rt, id) = processor(NodeKind::Effect(Effect::Delay));
    rt.update(|s, tx| {
        s.apply(Command::SetTempo(128.));
        tx.instant();
    });
    rt.frame(0.);
    let target = Target::Node(id, Param::Time);
    let edit = format!("node-timing-{id}-Time");
    click(&mut rt, &edit);
    let menu = rt.a11y_json();
    for label in [
        "1/2 · 937.5 ms",
        "1/4 · 468.75 ms",
        "1/6 · 312.5 ms",
        "1/8 · 234.375 ms",
        "1/12 · 156.25 ms",
        "1/16 · 117.1875 ms",
    ] {
        assert!(menu.contains(label), "{label}");
    }
    click(&mut rt, "division-1-2");
    assert_eq!(rt.state.value(target), 937.5);
    click(&mut rt, &edit);
    click(&mut rt, "timing-free");
    assert_eq!(rt.state.value(target), 937.5);
    rt.update(|s, tx| {
        s.apply(Command::SetTempo(64.));
        tx.instant();
    });
    rt.frame(0.);
    assert_eq!(rt.state.value(target), 937.5);
    click(&mut rt, &edit);
    click(&mut rt, "timing-entry");
    enter(&mut rt, "223.75");
    assert_eq!(rt.state.value(target), 223.75);
    click(&mut rt, "undo");
    assert_eq!(rt.state.value(target), 937.5);
}

#[test]
fn tempo_sync_all_native_timing_controls_and_only_those_offer_editable_divisions() {
    for (kind, keys) in [
        (NodeKind::Instrument, vec![Param::Attack, Param::Release]),
        (NodeKind::Effect(Effect::Delay), vec![Param::Time]),
        (NodeKind::Effect(Effect::Reverb), vec![Param::Decay]),
        (NodeKind::Splitter, vec![Param::Decay, Param::Time]),
    ] {
        let (mut rt, id) = processor(kind);
        for p in [
            Param::LowCut,
            Param::ShelfFrequency,
            Param::Volume,
            Param::Feedback,
        ] {
            assert!(rt.find(&format!("node-timing-{id}-{p:?}")).is_none());
        }
        for p in keys {
            if kind == NodeKind::Splitter {
                click(&mut rt, &format!("split-effect-{id}"));
                click(
                    &mut rt,
                    if p == Param::Decay {
                        "split-Reverb"
                    } else {
                        "split-Delay"
                    },
                );
            }
            let target = Target::Node(id, p);
            let edit = format!("node-timing-{id}-{p:?}");
            let original = rt.state.project().division(target, Time::ZERO).unwrap();
            click(&mut rt, &edit);
            let menu = rt.a11y_json();
            assert!(menu.contains("dotted 1/8"));
            assert!(menu.contains("1/8 triplet"));
            click(&mut rt, "division-3-16");
            assert_eq!(
                rt.state
                    .project()
                    .division(target, Time::ZERO)
                    .unwrap()
                    .parts(),
                (3, 16)
            );
            click(&mut rt, "undo");
            assert_eq!(
                rt.state.project().division(target, Time::ZERO),
                Some(original)
            );
            click(&mut rt, &edit);
            click(&mut rt, "timing-entry");
            enter(&mut rt, "NaN");
            assert!(rt.state.notice.is_some());
            assert_eq!(
                rt.state.project().division(target, Time::ZERO),
                Some(original)
            );
        }
    }
}

#[test]
fn tempo_sync_drag_keys_reset_and_cancellation_keep_sync() {
    let (mut rt, id) = processor(NodeKind::Effect(Effect::Delay));
    let target = Target::Node(id, Param::Time);
    let key_id = control(id, Param::Time);
    let read = |rt: &Runtime<Workspace>| {
        rt.state
            .project()
            .division(target, Time::ZERO)
            .unwrap()
            .parts()
    };
    drag(&mut rt, &key_id, 0., -42., true);
    assert_eq!(read(&rt), (1, 6));
    assert!(!rt.state.session.can_undo());
    click(&mut rt, &key_id);
    key(&mut rt, Key::Left, Mods::NONE);
    assert_eq!(read(&rt), (1, 8));
    key(&mut rt, Key::Right, Mods::NONE);
    assert_eq!(read(&rt), (1, 6));
    drag(&mut rt, &key_id, 0., -50., false);
    assert_ne!(read(&rt), (1, 6));
    rt.frame(1.);
    click(&mut rt, &key_id);
    click(&mut rt, &key_id);
    assert_eq!(read(&rt), (1, 6));
}

fn timing_menu_across_a_playing_point(scope: &str) -> (Runtime<Workspace>, Target) {
    let (mut rt, id) = processor(NodeKind::Effect(Effect::Delay));
    let target = Target::Node(id, Param::Time);
    rt.update(|s, tx| {
        assert!(s.apply(Command::Compound(vec![
            Command::SetTempo(128.),
            Command::SetDivision(target, Division::try_from([1, 4]).unwrap()),
            Command::AddCurve(target),
            Command::SetPoint(target, Time::ONE, 0.5),
        ])));
        tx.instant();
    });
    rt.frame(0.);
    click(&mut rt, "play");
    assert!(rt.state.status.playing);
    assert_eq!(rt.state.value(target), 468.75);
    click(&mut rt, &format!("{scope}-timing-{id}-Time"));
    // The playhead crosses a step while the menu stays open.
    rt.update(|s, tx| {
        s.transport.cursor = Time::ONE;
        tx.instant();
    });
    rt.frame(0.);
    assert!(rt.state.status.playing);
    assert_eq!(rt.state.value(target), 937.5);
    (rt, target)
}

#[test]
fn tempo_sync_free_menu_holds_the_value_at_click_during_playback() {
    let (mut rt, target) = timing_menu_across_a_playing_point("node");
    let labels = rt.a11y_json();
    let before = rt.state.project().clone();
    click(&mut rt, "timing-free");
    assert_eq!(rt.state.value(target), 937.5);
    assert!(!rt.state.project().synced(target));
    assert!(labels.contains("Free · Keep current value"));
    click(&mut rt, "undo");
    assert_eq!(rt.state.project(), &before);
}

#[test]
fn tempo_sync_free_entry_uses_the_playhead_when_the_prompt_opens() {
    let (mut rt, target) = timing_menu_across_a_playing_point("curve");
    click(&mut rt, "timing-entry");
    assert_eq!(rt.state.input.text, "937.5");
    click(&mut rt, "prompt-ok");
    assert!(!rt.state.project().synced(target));
    assert_eq!(rt.state.value(target), 937.5);
}

#[test]
fn tempo_sync_open_menu_checkmark_follows_playback_seek_and_automation() {
    // The checkmark and its raised row are rendered by the same menu branch.
    let checked = |rt: &Runtime<Workspace>| {
        rt.elements()
            .into_iter()
            .filter(|e| e.role == "menuitem" && e.fill == ui::rgb(ui::RAISED))
            .filter_map(|e| e.key)
            .collect::<Vec<_>>()
    };
    for scope in ["node", "curve"] {
        let (mut rt, target) = timing_menu_across_a_playing_point(scope);
        assert_eq!(checked(&rt), ["division-1-2"]);
        rt.update(|s, tx| {
            s.seek(Time::ZERO);
            tx.instant();
        });
        rt.frame(0.);
        assert_eq!(checked(&rt), ["division-1-4"]);
        rt.update(|s, tx| {
            assert!(s.apply(Command::SetValue(target, 300.)));
            tx.instant();
        });
        rt.frame(0.);
        assert_eq!(checked(&rt), ["timing-free"]);
        rt.update(|s, tx| {
            assert!(s.apply(Command::ResumeAutomation(Some(target))));
            tx.instant();
        });
        rt.frame(0.);
        assert_eq!(checked(&rt), ["division-1-4"]);
    }
}

#[test]
fn lfo_card_exposes_waveform_phase_timing_and_polarity_through_native_controls() {
    let (mut rt, id) = processor(NodeKind::Lfo);
    let shape = Target::Node(id, Param::LfoShape);
    let phase = Target::Node(id, Param::LfoPhase);
    let rate = Target::Node(id, Param::LfoRate);
    assert!(rt.find(&format!("lfo-waveform-{id}")).is_some());
    assert!(rt.find(&format!("lfo-current-phase-{id}")).is_some());
    click(&mut rt, &control(id, Param::LfoShape));
    click(&mut rt, "lfo-shape-4");
    assert_eq!(rt.state.value(shape), 4.);
    assert!(rt.a11y_json().contains("Square"));
    click(&mut rt, &control(id, Param::LfoPolarity));
    assert!(rt.a11y_json().contains("Unipolar"));
    click(&mut rt, "undo");
    assert!(rt.a11y_json().contains("Bipolar"));
    click(&mut rt, "redo");
    assert!(rt.a11y_json().contains("Unipolar"));
    at(
        &mut rt,
        &control(id, Param::LfoPhase),
        (0.027, 0.5),
        (0.473, 0.),
        false,
    );
    assert!((rt.state.value(phase) - 180.).abs() < 3.);
    let timing = format!("node-timing-{id}-LfoRate");
    click(&mut rt, &timing);
    assert!(rt.a11y_json().contains("1/4"));
    click(&mut rt, "timing-entry");
    enter(&mut rt, "2");
    assert_eq!(rt.state.value(rate), 2.);
    assert_eq!(rt.state.project().division(rate, Time::ZERO), None);
}

#[test]
fn lfo_destinations_open_the_existing_inspector_and_follow_disconnect_and_undo() {
    let mut project = diva_domain::Project::new("Patch");
    let lfo = Node::new(NodeKind::Lfo, "LFO", 0., 0.);
    let filter = Node::new(NodeKind::Effect(Effect::Eq), "Filter", 384., 0.);
    let player = Node::new(NodeKind::AudioPlayer, "Voice", 384., 252.);
    let cutoff =
        Connection::modulation(&lfo, &filter, Target::Node(filter.id, Param::LowCut), 0.25);
    let pan = Connection::modulation(&lfo, &player, Target::Node(player.id, Param::Pan), -0.5);
    let first = cutoff.id;
    let second = pan.id;
    let id = lfo.id;
    project.connections.extend([cutoff, pan]);
    project.nodes.extend([lfo, filter, player]);
    let mut rt = project_window(project);
    click(&mut rt, &format!("fit-node-{id}"));
    let a = format!("lfo-destination-{first}");
    let b = format!("lfo-destination-{second}");
    assert!(rt.find(&a).is_some());
    assert!(rt.find(&b).is_some());
    assert!(rt.a11y_json().contains("Filter · Low cut"));
    assert!(rt.a11y_json().contains("Voice · Pan"));
    click(&mut rt, &b);
    assert!(rt.find("modulation-range").is_some());
    assert!(rt.find(&format!("inspector-{second}-Depth")).is_some());
    click(&mut rt, "disconnect");
    assert!(rt.find(&a).is_some());
    assert!(rt.find(&b).is_none());
    click(&mut rt, "undo");
    assert!(rt.find(&b).is_some());
}

#[test]
fn arpeggiator_pattern_and_timing_controls_edit_the_real_project() {
    let (mut rt, id) = processor(NodeKind::Arpeggiator);
    let initial = rt.state.project().clone();
    for key in ["midi-input", "midi-output", "arp-pattern", "arp-restart"] {
        assert!(rt.find(&format!("{key}-{id}")).is_some(), "{key}");
    }
    let style = Target::Node(id, Param::ArpStyle);
    click(&mut rt, &format!("arp-next-{id}"));
    assert_eq!(rt.state.value(style), 1.);
    click(&mut rt, &format!("arp-previous-{id}"));
    assert_eq!(rt.state.project(), &initial);
    click(&mut rt, &control(id, Param::ArpStyle));
    click(&mut rt, "arp-choice-ArpStyle-6");
    assert_eq!(rt.state.value(style), 6.);
    click(&mut rt, "undo");
    assert_eq!(rt.state.project(), &initial);
    click(&mut rt, "redo");
    assert_eq!(rt.state.value(style), 6.);
    click(&mut rt, &format!("node-timing-{id}-ArpRate"));
    click(&mut rt, "division-3-16");
    let rate = Target::Node(id, Param::ArpRate);
    assert_eq!(
        rt.state.project().base_division(rate).unwrap().parts(),
        (3, 16)
    );
    click(&mut rt, &control(id, Param::ArpHold));
    assert_eq!(rt.state.value(Target::Node(id, Param::ArpHold)), 1.);
    secondary(&mut rt, &control(id, Param::ArpGate));
    assert!(
        rt.state
            .project()
            .curve(Target::Node(id, Param::ArpGate))
            .is_some()
    );
}

#[test]
fn saturator_transfer_shows_the_active_curve_and_real_level_change_only_when_available() {
    for kind in [NodeKind::Effect(Effect::Saturator), NodeKind::Splitter] {
        let (mut rt, id) = processor(kind);
        if kind == NodeKind::Splitter {
            click(&mut rt, &format!("split-effect-{id}"));
            click(&mut rt, "split-Saturator");
        }
        let meter = format!("saturator-level-{id}");
        assert!(rt.a11y_json().contains("Tanh transfer"));
        assert!(rt.find(&meter).is_none());
        click(&mut rt, &format!("fx-page-{id}"));
        click(&mut rt, &format!("fx-choose-{id}-SaturatorCurve"));
        let target = Target::Node(id, Param::SaturatorCurve);
        rt.update(|s, tx| {
            s.apply(Command::SetValue(target, 2.));
            s.status.saturators.insert(
                id,
                diva_engine::SaturatorReading {
                    shaper_peak: 0.75,
                    change_db: 2.5,
                },
            );
            tx.instant();
        });
        rt.frame(0.);
        let view = rt.a11y_json();
        assert!(view.contains("Hard transfer"));
        assert!(view.contains("+2.5 dB"));
        assert!(rt.find(&meter).is_some());
        click(&mut rt, &format!("bypass-{id}"));
        assert!(rt.find(&meter).is_none());
        click(&mut rt, "undo");
        click(&mut rt, "undo");
        assert!(rt.a11y_json().contains("Tanh transfer"));
    }
}

#[test]
fn bitcrusher_rate_has_exact_free_entry_and_native_sync_in_both_editors() {
    for kind in [NodeKind::Effect(Effect::Bitcrusher), NodeKind::Splitter] {
        let (mut rt, id) = processor(kind);
        if kind == NodeKind::Splitter {
            click(&mut rt, &format!("split-effect-{id}"));
            click(&mut rt, "split-Bitcrusher");
        }
        click(&mut rt, &format!("fx-page-{id}"));
        click(&mut rt, &format!("fx-choose-{id}-CrusherHold"));
        let target = Target::Node(id, Param::CrusherRate);
        let edit = format!("node-timing-{id}-CrusherRate");
        assert_eq!(
            rt.state
                .project()
                .division(target, Time::ZERO)
                .unwrap()
                .parts(),
            (1, 128)
        );
        click(&mut rt, &edit);
        click(&mut rt, "timing-entry");
        enter(&mut rt, "7429.125");
        assert_eq!(rt.state.value(target), 7429.125);
        assert!(rt.state.project().division(target, Time::ZERO).is_none());
        click(&mut rt, "undo");
        assert_eq!(
            rt.state
                .project()
                .division(target, Time::ZERO)
                .unwrap()
                .parts(),
            (1, 128)
        );
    }
}

#[test]
fn reverb_spaces_show_sync_free_and_undo_for_all_timed_controls() {
    for effect in [
        Effect::ReverbRoom,
        Effect::ReverbHall,
        Effect::ReverbPlate,
        Effect::ReverbModulated,
    ] {
        let (mut rt, id) = processor(NodeKind::Effect(effect));
        for (page, keys) in effect.params().chunks(2).enumerate() {
            if keys.iter().all(|key| key.timing().is_none()) {
                continue;
            }
            if page != 0 {
                click(&mut rt, &format!("fx-page-{id}"));
                click(&mut rt, &format!("fx-choose-{id}-{:?}", keys[0]));
            }
            for &key in keys.iter().filter(|key| key.timing().is_some()) {
                let target = Target::Node(id, key);
                let original = rt.state.value(target);
                let sync = format!("node-timing-{id}-{key:?}");
                click(&mut rt, &sync);
                click(&mut rt, "timing-free");
                assert_eq!(rt.state.project().division(target, Time::ZERO), None);
                assert_eq!(rt.state.value(target), original);
                click(&mut rt, "undo");
                assert_eq!(
                    rt.state.project().division(target, Time::ZERO),
                    Some(key.timing().unwrap().default)
                );
            }
        }
        assert!(rt.a11y_json().contains("Reverb reflections and decay"));
    }
}

#[test]
fn envelope_follower_exposes_audio_and_modulation_ports_and_native_timing_controls() {
    let (mut rt, id) = processor(NodeKind::EnvelopeFollower);
    let node = rt.state.project().node(id).unwrap();
    let entry = rt
        .state
        .files
        .registry
        .get("add-envelope-follower")
        .unwrap();
    assert_eq!(entry.section.label(), "Routing");
    assert_eq!(entry.detail(), "Audio → Modulation");
    let a11y = rt.a11y_json();
    for label in [
        "Audio input",
        "Modulation output",
        "Live envelope trace",
        "Sensitivity",
        "Attack",
        "Release",
        "Output range",
    ] {
        assert!(a11y.contains(label), "missing {label}");
    }
    let attack = Target::Node(id, Param::FollowerAttack);
    let existing = node.sync[&Param::FollowerAttack];
    click(&mut rt, &format!("node-timing-{id}-FollowerAttack"));
    click(&mut rt, "division-3-64");
    assert_eq!(
        rt.state
            .project()
            .division(attack, Time::ZERO)
            .unwrap()
            .parts(),
        (3, 64)
    );
    click(&mut rt, "undo");
    assert_eq!(
        rt.state.project().division(attack, Time::ZERO),
        Some(existing)
    );
    let range = Target::Node(id, Param::FollowerPolarity);
    click(&mut rt, &format!("node-{id}-FollowerPolarity"));
    assert_eq!(rt.state.value(range), 1.);
    click(&mut rt, "undo");
    assert_eq!(rt.state.value(range), 0.);

    click(&mut rt, &format!("node-timing-{id}-FollowerAttack"));
    click(&mut rt, "timing-entry");
    enter(&mut rt, "0");
    assert_eq!(rt.state.project().division(attack, Time::ZERO), None);
    assert_eq!(rt.state.value(attack), 0.);
    click(&mut rt, "undo");
    assert_eq!(
        rt.state.project().division(attack, Time::ZERO),
        Some(existing)
    );

    let trace = format!("envelope-trace-{id}");
    let baseline = rt.capture_subtree_pixels(&trace).unwrap();
    rt.update(|s, tx| {
        s.status.playing = true;
        s.status
            .envelopes
            .insert(id, vec![0., 0.8, 0.4, 0.2, 0.1, 0.7, 0.3]);
        tx.instant();
    });
    rt.frame(0.);
    assert!(rt.a11y_json().contains("Live envelope trace · 0.30"));
    let live = rt.capture_subtree_pixels(&trace).unwrap();
    assert_ne!(baseline.rgba(), live.rgba());
}

#[test]
fn arpeggiator_velocity_decay_exposes_the_shared_sync_and_free_editor() {
    let (mut rt, id) = processor(NodeKind::Arpeggiator);
    let decay = Target::Node(id, Param::ArpDecay);
    assert_eq!(
        rt.state.project().base_division(decay).map(Division::parts),
        Some((1, 2))
    );
    let timing = format!("node-timing-{id}-ArpDecay");
    click(&mut rt, &timing);
    click(&mut rt, "division-1-4");
    assert_eq!(
        rt.state.project().base_division(decay).map(Division::parts),
        Some((1, 4))
    );
    let physical = rt.state.value(decay);
    click(&mut rt, &timing);
    click(&mut rt, "timing-free");
    assert_eq!(rt.state.project().base_division(decay), None);
    assert_eq!(rt.state.value(decay), physical);
    click(&mut rt, "undo");
    assert_eq!(
        rt.state.project().base_division(decay).map(Division::parts),
        Some((1, 4))
    );
}

#[test]
fn delay_native_pages_expose_right_time_mix_and_variant_controls() {
    for kind in [NodeKind::Effect(Effect::RhythmDelay), NodeKind::Splitter] {
        let (mut rt, id) = processor(kind);
        if kind == NodeKind::Splitter {
            click(&mut rt, &format!("split-effect-{id}"));
            click(&mut rt, "split-RhythmDelay");
            assert!(rt.a11y_json().contains("A + B = Input"));
        }
        let params = Effect::RhythmDelay.delay_parameters().unwrap();
        let page = format!("fx-page-{id}");
        let select = |rt: &mut Runtime<Workspace>, key: Param| {
            click(rt, &page);
            click(rt, &format!("fx-choose-{id}-{key:?}"));
        };
        select(&mut rt, params.right_time);
        let timing = format!("node-timing-{id}-{:?}", params.right_time);
        let target = Target::Node(id, params.right_time);
        click(&mut rt, &timing);
        click(&mut rt, "division-3-16");
        assert_eq!(
            rt.state
                .project()
                .division(target, Time::ZERO)
                .unwrap()
                .parts(),
            (3, 16)
        );
        click(&mut rt, "undo");
        assert_eq!(
            rt.state
                .project()
                .division(target, Time::ZERO)
                .unwrap()
                .parts(),
            (1, 6)
        );
        select(&mut rt, params.mix);
        assert!(rt.a11y_json().contains("Ping-Pong") || rt.a11y_json().contains("Linked"));
        let pattern = params.character.unwrap();
        select(&mut rt, pattern);
        assert!(rt.a11y_json().contains("Even"));
        assert!(rt.a11y_json().contains("Echo timing"));
    }
}

#[test]
fn compressor_opens_timing_and_sidechain_pages_and_exposes_a_meter() {
    let (mut rt, id) = processor(NodeKind::Effect(Effect::Compressor));
    let page = format!("fx-page-{id}");
    click(&mut rt, &page);
    assert!(rt.a11y_json().contains("Timing · Attack · Release"));
    click(&mut rt, &format!("fx-choose-{id}-CompressorAttack"));
    assert!(
        rt.state
            .project()
            .synced(Target::Node(id, Param::CompressorAttack))
    );
    assert!(rt.find(&control(id, Param::CompressorRelease)).is_some());
    click(&mut rt, &page);
    click(&mut rt, &format!("fx-choose-{id}-SidechainHighPass"));
    assert!(rt.find(&control(id, Param::CompressorLookahead)).is_some());
    assert!(rt.a11y_json().contains("Processor audio Sidechain"));
    rt.update(|ws, tx| {
        ws.status.compressor_reduction.insert(id, 4.25);
        tx.instant();
    });
    rt.frame(0.);
    assert!(rt.a11y_json().contains("Gain reduction 4.2 dB"));
    click(&mut rt, &format!("bypass-{id}"));
    assert!(!rt.a11y_json().contains("Gain reduction 4.2 dB"));
}

#[test]
fn vocoder_library_entry_uses_shared_timing_controls_and_is_standalone() {
    let mut rt = run_workspace();
    let id = add_at(&mut rt, "vocoder", 490., 270.);
    assert_eq!(
        rt.state.project().node(id).unwrap().kind,
        NodeKind::Effect(Effect::Vocoder)
    );
    assert_eq!(Effect::Vocoder.selector(), None);
    click(&mut rt, &format!("fit-node-{id}"));
    click(&mut rt, &format!("fx-page-{id}"));
    click(&mut rt, &format!("fx-choose-{id}-VocoderAttack"));
    let target = Target::Node(id, Param::VocoderAttack);
    assert!(rt.state.project().synced(target));
    assert!(rt.find(&control(id, Param::VocoderAttack)).is_some());
    assert!(rt.find(&control(id, Param::VocoderRelease)).is_some());
    let edit = format!("node-timing-{id}-VocoderAttack");
    let before = rt.state.value(target);
    click(&mut rt, &edit);
    click(&mut rt, "timing-free");
    assert!(!rt.state.project().synced(target));
    rt.update(|s, tx| {
        s.apply(Command::SetTempo(80.));
        tx.instant();
    });
    assert_eq!(rt.state.value(target), before);
}
