use crate::{
    Asset, AudioPlacement, Command, Connection, Curve, Error, Group, Id, LoopRange, Meter,
    Metronome, Node, Pattern, Placement, Project, Requirement, Scale, Time,
};
use std::collections::HashSet;
use std::sync::Arc;

/// One dispatcher per open project. Neither playback state nor editor focus enters the history.
#[derive(Debug)]
pub struct Session {
    project: Arc<Project>,
    revision: u64,
    saved: Option<u64>,
    serial: u64,
    live: HashSet<Id>,
    retired: HashSet<Id>,
    undo: Vec<RecordedCommand>,
    redo: Vec<RecordedCommand>,
}

/// A validated, still cancelable command. A preview is tied to its exact starting revision.
#[derive(Debug)]
pub struct Prepared {
    base: Arc<Project>,
    candidate: Arc<Project>,
    ids: HashSet<Id>,
}

impl Prepared {
    pub fn project(&self) -> &Project {
        &self.candidate
    }

    pub fn snapshot(&self) -> Arc<Project> {
        Arc::clone(&self.candidate)
    }
}

impl Session {
    pub fn new(project: Project) -> Result<Self, Error> {
        let live = project.validated_ids()?;
        Ok(Self {
            project: Arc::new(project),
            revision: 0,
            saved: Some(0),
            serial: 0,
            live,
            retired: HashSet::new(),
            undo: Vec::new(),
            redo: Vec::new(),
        })
    }

    pub fn project(&self) -> &Project {
        &self.project
    }

    pub fn snapshot(&self) -> Arc<Project> {
        Arc::clone(&self.project)
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Call with the revision handed to the file worker, even if editing continued during Save.
    pub fn mark_saved(&mut self, revision: u64) {
        self.saved = Some(revision);
    }

    /// A recovered snapshot is not the manual save, even before its first edit.
    pub fn mark_recovered(&mut self) {
        self.saved = None;
    }

    pub fn is_dirty(&self) -> bool {
        Some(self.revision) != self.saved
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub fn prepare(&self, command: Command) -> Result<Prepared, Error> {
        command.check_identities(&self.project, &self.live, &self.retired)?;
        let mut candidate = self.project.as_ref().clone();
        command.apply(&mut candidate)?;
        let ids = candidate.validated_ids()?;
        if !ids.is_disjoint(&self.retired) {
            return Err(Error::Invalid("New edits cannot reuse retired identities"));
        }
        Ok(Prepared {
            base: self.snapshot(),
            candidate: Arc::new(candidate),
            ids,
        })
    }

    pub fn commit(&mut self, prepared: Prepared) -> Result<bool, Error> {
        if !Arc::ptr_eq(&prepared.base, &self.project) {
            return Err(Error::Invalid(
                "The project changed during this edit. Try the edit again.",
            ));
        }
        if prepared.base == prepared.candidate {
            return Ok(false);
        }
        let inverse = RecordedCommand::inverse(self, &prepared);
        self.retired.extend(inverse.restore.iter().copied());
        self.live = prepared.ids;
        self.serial += 1;
        self.revision = self.serial;
        self.project = prepared.candidate;
        self.undo.push(inverse);
        self.redo.clear();
        Ok(true)
    }

    pub fn execute(&mut self, command: Command) -> Result<bool, Error> {
        self.commit(self.prepare(command)?)
    }

    pub fn undo(&mut self) -> bool {
        let Some(mut command) = self.undo.pop() else {
            return false;
        };
        command.invert(self);
        self.redo.push(command);
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(mut command) = self.redo.pop() else {
            return false;
        };
        command.invert(self);
        self.undo.push(command);
        true
    }
}

/// The inverse retains only affected spans and project settings. Inverting it yields exact Redo
/// data, including any IDs generated while executing the original compound command.
#[derive(Debug)]
struct RecordedCommand {
    revision: u64,
    restore: Vec<Id>,
    retire: Vec<Id>,
    name: String,
    length: Time,
    bpm: f64,
    meter: Meter,
    loop_range: LoopRange,
    scale: Scale,
    metronome: Metronome,
    instrument_ordinal: u64,
    nodes: Splice<Node>,
    connections: Splice<Connection>,
    groups: Splice<Group>,
    patterns: Splice<Pattern>,
    placements: Splice<Placement>,
    audio_placements: Splice<AudioPlacement>,
    curves: Splice<Curve>,
    assets: Splice<Asset>,
    requirements: Splice<Requirement>,
}

impl RecordedCommand {
    fn inverse(session: &Session, prepared: &Prepared) -> Self {
        let (before, after) = (&prepared.base, &prepared.candidate);
        Self {
            revision: session.revision,
            restore: session.live.difference(&prepared.ids).copied().collect(),
            retire: prepared.ids.difference(&session.live).copied().collect(),
            name: before.name.clone(),
            length: before.length,
            bpm: before.bpm,
            meter: before.meter,
            loop_range: before.loop_range,
            scale: before.scale,
            metronome: before.metronome,
            instrument_ordinal: before.instrument_ordinal,
            nodes: Splice::between(&before.nodes, &after.nodes),
            connections: Splice::between(&before.connections, &after.connections),
            groups: Splice::between(&before.groups, &after.groups),
            patterns: Splice::between(&before.patterns, &after.patterns),
            placements: Splice::between(&before.placements, &after.placements),
            audio_placements: Splice::between(&before.audio_placements, &after.audio_placements),
            curves: Splice::between(&before.curves, &after.curves),
            assets: Splice::between(&before.assets, &after.assets),
            requirements: Splice::between(&before.requirements, &after.requirements),
        }
    }

    fn invert(&mut self, session: &mut Session) {
        use std::mem::swap;
        let project = Arc::make_mut(&mut session.project);
        swap(&mut self.revision, &mut session.revision);
        swap(&mut self.name, &mut project.name);
        swap(&mut self.length, &mut project.length);
        swap(&mut self.bpm, &mut project.bpm);
        swap(&mut self.meter, &mut project.meter);
        swap(&mut self.loop_range, &mut project.loop_range);
        swap(&mut self.scale, &mut project.scale);
        swap(&mut self.metronome, &mut project.metronome);
        swap(
            &mut self.instrument_ordinal,
            &mut project.instrument_ordinal,
        );
        self.nodes.exchange(&mut project.nodes);
        self.connections.exchange(&mut project.connections);
        self.groups.exchange(&mut project.groups);
        self.patterns.exchange(&mut project.patterns);
        self.placements.exchange(&mut project.placements);
        self.audio_placements
            .exchange(&mut project.audio_placements);
        self.curves.exchange(&mut project.curves);
        self.assets.exchange(&mut project.assets);
        self.requirements.exchange(&mut project.requirements);
        for &id in &self.restore {
            session.retired.remove(&id);
            session.live.insert(id);
        }
        for &id in &self.retire {
            session.live.remove(&id);
            session.retired.insert(id);
        }
        swap(&mut self.restore, &mut self.retire);
    }
}

#[derive(Debug)]
struct Splice<T> {
    start: usize,
    count: usize,
    replacement: Vec<T>,
}

impl<T: PartialEq + Clone> Splice<T> {
    fn between(before: &[T], after: &[T]) -> Self {
        let start = before.iter().zip(after).take_while(|(a, b)| a == b).count();
        let unchanged = before[start..]
            .iter()
            .rev()
            .zip(after[start..].iter().rev())
            .take_while(|(a, b)| a == b)
            .count();
        Self {
            start,
            count: after.len() - unchanged - start,
            replacement: before[start..before.len() - unchanged].to_vec(),
        }
    }

    fn exchange(&mut self, values: &mut Vec<T>) {
        if self.count == 0 && self.replacement.is_empty() {
            return;
        }
        let previous = std::mem::take(&mut self.replacement);
        let end = self.start + self.count;
        self.count = previous.len();
        self.replacement = values.splice(self.start..end, previous).collect();
    }
}
