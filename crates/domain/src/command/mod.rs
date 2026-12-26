//! Musical edits are commands. Only the dispatcher can apply one to a candidate revision.

mod arrangement;
mod automation;
mod identities;
mod midi_split;
mod notes;
mod passage;
pub use passage::Passage;
mod rhythm;
mod routing;
mod vst_replacement;

use crate::{
    Asset, AudioPlacement, Connection, Division, EqBand, Error, ExpressionLane, ExpressionPoint,
    Group, Id, LoopRange, Meter, Metronome, Node, Note, Patch, Pattern, Placement, Project, Scale,
    SignalDisplay, Target, Time,
};

#[derive(Clone, Debug, PartialEq)]
#[allow(
    clippy::large_enum_variant,
    reason = "Keep the established Command::AddNode(Node) API"
)]
pub enum Command {
    Compound(Vec<Command>),
    RenameProject(String),
    SetTempo(f64),
    SetMeter(Meter),
    SetLoop(LoopRange),
    SetScale(Scale),
    SetMetronome(Metronome),

    AddNode(Node),
    UpgradeArpeggiator(Id),
    DeleteNode(Id),
    RenameNode(Id, String),
    MoveNode(Id, f64, f64),
    SetColor(Id, u8),
    SetPatch(Id, Patch, Vec<Asset>),
    SetSynth(Id, crate::SynthPreset),
    BindVstInstrument(Id, crate::VstInstrument, Box<crate::Requirement>),
    BindVstEffect(Id, crate::VstEffect, Box<crate::Requirement>),
    ReplaceVst(
        Box<Command>,
        std::collections::BTreeMap<u32, crate::VstParameter>,
    ),
    SetDisabled(Id, bool),
    ConfigureVstParameters(Id, std::collections::BTreeMap<u32, crate::VstParameter>),
    SetVstState(Id, Box<crate::Requirement>),
    /// Replace the node's recording list, supplying asset records only for new imports.
    SetRecordings(Id, Vec<Id>, Vec<Asset>),
    SetImpulseResponse(Id, Option<crate::ImpulseResponse>, Option<Asset>),
    AddSampleLayer(Id, crate::SampleLayer, Option<Asset>),
    EditSampleLayer(Id, crate::SampleLayer, Option<Asset>),
    DeleteSampleLayer(Id, Id),
    SetSplitMidi(Id, bool),
    AddMidiGroup(Id, crate::MidiGroup),
    EditMidiGroup(Id, crate::MidiGroup),
    MoveMidiGroup(Id, Id, usize),
    RemoveMidiGroup(Id, Id),
    Connect(Connection),
    Disconnect(Id),
    SetDisplay(Id, Option<SignalDisplay>),
    AddGroup(Group),
    RenameGroup(Id, String),
    SetGroupColor(Id, u8),
    ResizeGroup(Id, f64, f64),
    MoveGroup(Id, f64, f64),
    Ungroup(Id),

    AddPattern(Pattern),
    RenamePattern(Id, String),
    SetExpressionPoint(Id, ExpressionPoint),
    DeleteExpressionPoint(Id, ExpressionLane, Time),
    AddNote(Id, Note),
    EditNote(Id, Note),
    EditNotes(Id, Vec<Note>),
    DeleteNotes(Id, Vec<Id>),
    DeleteNote(Id, Id),
    AddPlacement(Placement),
    AddAudioPlacement(AudioPlacement),
    ReplaceRecording(Id, Id),
    SetRecordingOffset(Id, u64),
    SetAudioLoop(Id, Id, crate::AudioLoop),
    SetAudioWarp(Id, Id, crate::AudioWarp),
    PlaceRange(Id, Id, Time, Time),
    MovePlacements(Vec<Id>, Time),
    CopyPlacements(Vec<Id>, Time),
    DeletePlacements(Vec<Id>),
    Repeat(Id),
    MakeIndependent(Id),
    ReplacePattern(Id, Id),
    Trim(Id, Time, Time),
    SetRate(Id, Time),

    CopyRhythm(Id, crate::Effect),
    AddBand(Id, EqBand),
    MoveBand(Id, Id, usize),
    DeleteBand(Id, Id),
    SetValue(Target, f64),
    SetDivision(Target, Division),
    AddCurve(Target),
    SetPoint(Target, Time, f64),
    InsertPoint(Target, Time, f64),
    MovePoint(Target, Id, Time, f64),
    DeletePoint(Target, Id),
    BendSegment(Target, Id, f64),
    PastePassage(Target, Time, Passage),
    ClearPassage(Target, Time, Time),
    MovePassage(Target, Time, Time, Time),
    SetCurveVisible(Target, bool),
    RemoveCurve(Target),
    ResumeAutomation(Option<Target>),
}

impl Command {
    pub(crate) fn apply(self, project: &mut Project) -> Result<(), Error> {
        // A compound can add the pattern after adding and trimming its first
        // placement. Hold only unresolved source lengths until that command.
        self.edit(project, &mut std::collections::BTreeMap::new())?;
        project.extend_song()?;
        project.prune_dependencies();
        Ok(())
    }

    fn edit(
        self,
        p: &mut Project,
        pending: &mut std::collections::BTreeMap<Id, Time>,
    ) -> Result<(), Error> {
        let changed_points = match &self {
            Self::SetPoint(target, ..)
            | Self::InsertPoint(target, ..)
            | Self::MovePoint(target, ..)
            | Self::DeletePoint(target, ..)
            | Self::BendSegment(target, ..) => Some(*target),
            _ => None,
        };
        match self {
            Self::Compound(commands) => {
                for command in commands {
                    command.edit(p, pending)?;
                }
            }
            Self::RenameProject(name) => p.name = name,
            Self::SetTempo(bpm) => {
                if bpm != p.bpm {
                    p.rebase_audio_trims(false);
                    p.bpm = bpm;
                }
            }
            Self::SetMeter(meter) => {
                if meter != p.meter {
                    p.rebase_audio_trims(true);
                    p.meter = meter;
                }
            }
            Self::SetLoop(range) => p.loop_range = range,
            Self::SetScale(scale) => p.scale = scale,
            Self::SetMetronome(metronome) => p.metronome = metronome,

            Self::AddNode(node) => p.add_node(node)?,
            Self::UpgradeArpeggiator(id) => p.upgrade_arpeggiator(id)?,
            Self::DeleteNode(id) => p.delete_node(id)?,
            Self::RenameNode(id, name) => p.node_mut(id)?.name = name,
            Self::MoveNode(id, x, y) => {
                let node = p.node_mut(id)?;
                (node.x, node.y) = (x, y);
            }
            Self::SetColor(id, color) => {
                let node = p.node_mut(id)?;
                if !node.kind.is_audio_source() {
                    return Err(Error::Invalid(
                        "Assign branch colors on Instruments or Audio Players",
                    ));
                }
                node.color = color;
            }
            Self::BindVstInstrument(id, layout, requirement) => {
                p.bind_vst_instrument(id, layout, *requirement)?
            }
            Self::ConfigureVstParameters(id, parameters) => {
                let saved = &mut p.node_mut(id)?.vst_parameters;
                for (id, mut parameter) in parameters {
                    if let Some(prior) = saved.get(&id) {
                        parameter.value = prior.value;
                    }
                    saved.insert(id, parameter);
                }
            }
            Self::SetVstState(id, replacement) => {
                let requirement = p
                    .requirements
                    .iter_mut()
                    .find(|r| r.kind == "VST3" && r.nodes == [id])
                    .ok_or(Error::Invalid("This node has no VST3 state"))?;
                if replacement.kind != requirement.kind
                    || replacement.nodes != requirement.nodes
                    || replacement.product_id != requirement.product_id
                    || replacement.vendor != requirement.vendor
                    || replacement.version != requirement.version
                {
                    return Err(Error::Invalid(
                        "VST3 state must belong to this installed class and instance",
                    ));
                }
                requirement.state = replacement.state;
            }
            Self::BindVstEffect(id, layout, requirement) => {
                p.bind_vst_effect(id, layout, *requirement)?
            }
            Self::ReplaceVst(binding, parameters) => p.replace_vst(*binding, parameters)?,
            Self::SetDisabled(id, disabled) => p.node_mut(id)?.disabled = disabled,
            Self::SetPatch(id, patch, assets) => p.set_patch(id, patch, assets)?,
            Self::SetSynth(id, preset) => p.set_synth(id, preset)?,
            Self::SetRecordings(id, recordings, assets) => {
                p.set_recordings(id, recordings, assets)?
            }
            Self::SetImpulseResponse(id, response, asset) => {
                p.set_impulse_response(id, response, asset)?
            }
            Self::AddSampleLayer(id, layer, asset) => p.set_sample_layer(id, layer, asset, true)?,
            Self::EditSampleLayer(id, layer, asset) => {
                p.set_sample_layer(id, layer, asset, false)?
            }
            Self::DeleteSampleLayer(id, layer) => p.delete_sample_layer(id, layer)?,
            Self::SetSplitMidi(id, enabled) => p.split_mode(id, enabled)?,
            Self::AddMidiGroup(id, group) => p.midi_groups(id)?.push(group),
            Self::EditMidiGroup(id, group) => p.edit_midi_group(id, group)?,
            Self::MoveMidiGroup(id, group, pos) => p.move_midi_group(id, group, pos)?,
            Self::RemoveMidiGroup(id, group) => p.remove_midi_group(id, group)?,
            Self::Connect(cable) => p.connect(cable)?,
            Self::Disconnect(id) => p.disconnect(id)?,
            Self::SetDisplay(id, display) => p.connection_mut(id)?.display = display,
            Self::AddGroup(group) => p.groups.push(group),
            Self::RenameGroup(id, name) => p.group_mut(id)?.name = name,
            Self::SetGroupColor(id, color) => p.group_mut(id)?.color = color,
            Self::ResizeGroup(id, right, bottom) => {
                let frame = p.group_mut(id)?;
                (frame.right, frame.bottom) = (right, bottom);
            }
            Self::MoveGroup(id, x, y) => p.move_group(id, x, y)?,
            Self::Ungroup(id) => {
                p.group_mut(id)?;
                p.groups.retain(|group| group.id != id);
            }

            Self::AddPattern(mut pattern) => {
                if let Some(end) = pending.remove(&pattern.id) {
                    pattern.length = pattern.length.max(end);
                }
                p.patterns.push(pattern);
            }
            Self::RenamePattern(id, name) => p.pattern_mut(id)?.name = name,
            Self::SetExpressionPoint(id, point) => {
                let pattern = p.pattern_mut(id)?;
                if let Some(previous) = pattern
                    .expression
                    .iter_mut()
                    .find(|p| p.lane == point.lane && p.time == point.time)
                {
                    *previous = point;
                } else {
                    pattern.expression.push(point);
                    pattern
                        .expression
                        .sort_unstable_by_key(|p| (p.lane, p.time));
                }
            }
            Self::DeleteExpressionPoint(id, lane, time) => p
                .pattern_mut(id)?
                .expression
                .retain(|p| p.lane != lane || p.time != time),
            Self::AddNote(pattern, note) => p.pattern_mut(pattern)?.notes.push(note),
            Self::EditNote(pattern, note) => {
                let id = note.id;
                let original = p
                    .pattern_mut(pattern)?
                    .notes
                    .iter_mut()
                    .find(|n| n.id == id)
                    .ok_or(Error::Missing("note", id))?;
                *original = note;
            }
            Self::EditNotes(pattern, notes) => p.pattern_mut(pattern)?.edit_notes(notes)?,
            Self::DeleteNotes(pattern, ids) => p.pattern_mut(pattern)?.delete_notes(ids)?,
            Self::DeleteNote(pattern, id) => {
                let notes = &mut p.pattern_mut(pattern)?.notes;
                let index = notes
                    .iter()
                    .position(|n| n.id == id)
                    .ok_or(Error::Missing("note", id))?;
                notes.remove(index);
            }
            Self::AddPlacement(slice) => p.placements.push(slice),
            Self::AddAudioPlacement(slice) => p.audio_placements.push(slice),
            Self::ReplaceRecording(id, recording) => {
                let slice = p.audio_placement_mut(id)?;
                if slice.recording != recording {
                    slice.recording = recording;
                    slice.offset_nanos = 0;
                    slice.trim_delta = None;
                }
            }
            Self::SetAudioLoop(id, take, region) => {
                p.node_mut(id)?.audio_loops.insert(take, region);
            }
            Self::SetAudioWarp(id, take, warp) => {
                let player = p.node_mut(id)?;
                let previous = player.active_warp(take).map(|w| w.source_bpm);
                player.audio_warps.insert(take, warp);
                let next = player.active_warp(take).map(|w| w.source_bpm);
                if previous.unwrap_or(p.bpm) != next.unwrap_or(p.bpm) {
                    for clip in &mut p.audio_placements {
                        if clip.player == id && clip.recording == take {
                            clip.trim_delta = None;
                        }
                    }
                }
            }
            Self::SetRecordingOffset(id, nanos) => {
                let slice = p.audio_placement_mut(id)?;
                if slice.offset_nanos != nanos {
                    slice.offset_nanos = nanos;
                    slice.trim_delta = None;
                }
            }
            Self::PlaceRange(oscillator, pattern, start, end) => {
                p.place_range(oscillator, pattern, start, end)?
            }
            Self::MovePlacements(ids, delta) => p.move_placements(&ids, delta, false)?,
            Self::CopyPlacements(ids, delta) => p.move_placements(&ids, delta, true)?,
            Self::DeletePlacements(ids) => p.delete_placements(&ids)?,
            Self::Repeat(id) => {
                let duration = p
                    .placement_window(id)
                    .ok_or(Error::Missing("placement", id))?
                    .duration;
                p.move_placements(&[id], duration, true)?;
            }
            Self::MakeIndependent(id) => p.make_independent(id)?,
            Self::ReplacePattern(id, pattern) => p.replace_pattern(id, pattern)?,
            Self::Trim(id, start, end) if p.audio_placement(id).is_some() => {
                p.trim_audio(id, start, end)?
            }
            Self::Trim(id, start, end) => p.trim(id, start, end, pending)?,
            Self::SetRate(id, rate) => p.set_rate(id, rate)?,

            Self::AddBand(id, band) => p.node_mut(id)?.bands.push(band),
            Self::MoveBand(id, band, index) => {
                let bands = &mut p.node_mut(id)?.bands;
                let from = bands
                    .iter()
                    .position(|b| b.id == band)
                    .ok_or(Error::Missing("band", band))?;
                if index >= bands.len() {
                    return Err(Error::Invalid("Invalid EQ band position"));
                }
                let moved = bands.remove(from);
                bands.insert(index, moved);
            }
            Self::DeleteBand(id, band) => {
                let bands = &mut p.node_mut(id)?.bands;
                let index = bands
                    .iter()
                    .position(|b| b.id == band)
                    .ok_or(Error::Missing("band", band))?;
                bands.remove(index);
                let bound = |target| matches!(target, Target::Band(owner, b, _) if owner == id && b == band);
                p.curves.retain(|curve| !bound(curve.target));
                p.remove_routes(
                    p.connections
                        .iter()
                        .filter(|c| c.target.is_some_and(bound))
                        .map(|c| c.id)
                        .collect(),
                );
            }
            Self::CopyRhythm(id, effect) => p.copy_rhythm(id, effect)?,
            Self::SetValue(target, value) => p.set_value(target, value, None)?,
            Self::SetDivision(target, division) => {
                p.set_value(target, division.fraction(), Some(division))?
            }
            Self::AddCurve(target) => p.add_curve(target)?,
            Self::SetPoint(target, time, value) => {
                let curve = p.curve_mut(target)?;
                curve.set_point(time, curve.point_value(value)?);
            }
            Self::InsertPoint(target, time, value) => {
                let curve = p.curve_mut(target)?;
                curve.insert_point(time, curve.point_value(value)?);
            }
            Self::MovePoint(target, id, time, value) => {
                let curve = p.curve_mut(target)?;
                curve.move_point(id, time, curve.point_value(value)?)?;
            }
            Self::DeletePoint(target, id) => p.curve_mut(target)?.delete_point(id)?,
            Self::BendSegment(target, id, bend) => p.curve_mut(target)?.bend_segment(id, bend)?,
            Self::PastePassage(target, start, span) => {
                let length = p.length;
                p.curve_mut(target)?
                    .paste_passage(start, span, length, false)?;
            }
            Self::ClearPassage(target, start, end) => {
                let length = p.length;
                p.curve_mut(target)?.clear_passage(start, end, length)?;
            }
            Self::MovePassage(target, start, end, destination) => {
                let length = p.length;
                let lane = p.curve_mut(target)?;
                let span = lane.copy_passage(start, end)?;
                if destination != start {
                    lane.clear_passage(start, end, length)?;
                    lane.paste_passage(destination, span, length, true)?;
                } else if end > length {
                    return Err(Error::Invalid(
                        "Keep the whole automation passage inside the song",
                    ));
                }
            }
            Self::SetCurveVisible(target, visible) => p.curve_mut(target)?.visible = visible,
            Self::RemoveCurve(target) => {
                p.curve_mut(target)?;
                p.curves.retain(|curve| curve.target != target);
            }
            Self::ResumeAutomation(Some(target)) => p.curve_mut(target)?.resume(),
            Self::ResumeAutomation(None) => {
                for curve in &mut p.curves {
                    curve.resume();
                }
            }
        }
        if let Some(target) = changed_points {
            p.curve_mut(target)?.discard_changed_sources();
        }
        Ok(())
    }
}
