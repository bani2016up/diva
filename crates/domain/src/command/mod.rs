//! Musical edits are commands. Only the dispatcher can apply one to a candidate revision.

mod arrangement;
mod automation;
mod identities;
mod routing;

use crate::{
    Asset, AudioPlacement, Connection, Division, EqBand, Error, Group, Id, LoopRange, Meter,
    Metronome, Node, Note, Patch, Pattern, Placement, Project, Scale, SignalDisplay, Target, Time,
};

#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    Compound(Vec<Command>),
    RenameProject(String),
    SetTempo(f64),
    SetMeter(Meter),
    SetLoop(LoopRange),
    SetScale(Scale),
    SetMetronome(Metronome),

    AddNode(Node),
    DeleteNode(Id),
    RenameNode(Id, String),
    MoveNode(Id, f64, f64),
    SetColor(Id, u8),
    SetPatch(Id, Patch, Vec<Asset>),
    BindVstInstrument(Id, crate::VstInstrument, Box<crate::Requirement>),
    BindVstEffect(Id, crate::VstEffect, Box<crate::Requirement>),
    SetDisabled(Id, bool),
    ConfigureVstParameters(Id, std::collections::BTreeMap<u32, crate::VstParameter>),
    SetVstState(Id, Box<crate::Requirement>),
    /// Replace the node's recording list, supplying asset records only for new imports.
    SetRecordings(Id, Vec<Id>, Vec<Asset>),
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
    AddNote(Id, Note),
    EditNote(Id, Note),
    DeleteNote(Id, Id),
    AddPlacement(Placement),
    AddAudioPlacement(AudioPlacement),
    ReplaceRecording(Id, Id),
    SetRecordingOffset(Id, u64),
    SetAudioLoop(Id, Id, crate::AudioLoop),
    PlaceRange(Id, Id, Time, Time),
    MovePlacements(Vec<Id>, Time),
    CopyPlacements(Vec<Id>, Time),
    DeletePlacements(Vec<Id>),
    Repeat(Id),
    MakeIndependent(Id),
    ReplacePattern(Id, Id),
    Trim(Id, Time, Time),
    SetRate(Id, Time),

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
        match self {
            Self::Compound(commands) => {
                for command in commands {
                    command.edit(p, pending)?;
                }
            }
            Self::RenameProject(name) => p.name = name,
            Self::SetTempo(bpm) => {
                if bpm != p.bpm {
                    p.rebase_audio_trims();
                    p.bpm = bpm;
                }
            }
            Self::SetMeter(meter) => {
                if meter != p.meter {
                    p.rebase_audio_trims();
                    p.meter = meter;
                }
            }
            Self::SetLoop(range) => p.loop_range = range,
            Self::SetScale(scale) => p.scale = scale,
            Self::SetMetronome(metronome) => p.metronome = metronome,

            Self::AddNode(node) => p.add_node(node)?,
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
            Self::SetDisabled(id, disabled) => p.node_mut(id)?.disabled = disabled,
            Self::SetPatch(id, patch, assets) => p.set_patch(id, patch, assets)?,
            Self::SetRecordings(id, recordings, assets) => {
                p.set_recordings(id, recordings, assets)?
            }
            Self::Connect(cable) => p.connections.push(cable),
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
                p.curves.retain(|curve| !matches!(curve.target, Target::Band(owner, b, _) if owner == id && b == band));
            }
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
        Ok(())
    }
}
