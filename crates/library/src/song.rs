//! Build editable starter projects through the same command boundary as the workspace.
use crate::{Library, LibraryError};
use diva_domain::*;
use diva_storage::ProjectFiles;

pub(crate) struct Song<'a> {
    library: &'a Library,
    files: &'a mut ProjectFiles,
    project: Project,
    pub edits: Vec<Command>,
}

impl<'a> Song<'a> {
    pub fn new(library: &'a Library, files: &'a mut ProjectFiles, name: &str) -> Self {
        let mut project = Project::new(name);
        // Master is already present, so it never goes through Song::node.
        for node in &mut project.nodes {
            node.sync.clear();
        }
        Self {
            library,
            files,
            project,
            edits: Vec::new(),
        }
    }

    pub fn master(&self) -> Node {
        self.project.master().clone()
    }

    pub fn node(&mut self, kind: NodeKind, name: &str, x: f64, y: f64) -> Node {
        let mut node = Node::new(kind, name, x, y);
        // Keep the authored sound of both starter arrangements, including
        // Night Drive's original 324 ms Delay and 2.4 s Reverb.
        node.sync.clear();
        self.edits.push(Command::AddNode(node.clone()));
        node
    }

    pub fn voice(
        &mut self,
        names: (&str, &str),
        sound: &str,
        center: f64,
        envelope: [f64; 2],
    ) -> Result<(Node, Node), LibraryError> {
        let sound = self
            .library
            .sound(sound)
            .ok_or_else(|| LibraryError::Entry(sound.into()))?;
        let (patch, assets) = self
            .files
            .collect(&sound.sfz, &sound.name, &sound.version)?;
        // The 312-unit Oscillator and 192-unit Instrument share a center
        // before and after the editor rounds their origins to 12-unit steps.
        let source = self.node(NodeKind::Oscillator, names.0, 0., center - 156.);
        let voice = self.node(NodeKind::Instrument, names.1, 616., center - 96.);
        self.edits.push(Command::SetPatch(voice.id, patch, assets));
        self.set(&voice, Param::Attack, envelope[0]);
        self.set(&voice, Param::Release, envelope[1]);
        self.route(&source, &voice);
        Ok((source, voice))
    }

    pub fn route(&mut self, from: &Node, to: &Node) {
        self.edits
            .push(Command::Connect(Connection::new(from, Port::Out, to, 0)));
    }

    pub fn set(&mut self, node: &Node, param: Param, value: f64) {
        self.edits
            .push(Command::SetValue(Target::Node(node.id, param), value));
    }

    pub fn curve(&mut self, target: Target, points: &[(i64, f64)]) {
        self.edits.push(Command::AddCurve(target));
        for &(bar, value) in points {
            self.edits
                .push(Command::SetPoint(target, Time::bars(bar), value));
        }
    }

    pub fn arrange(&mut self, row: &Node, pattern: Pattern, starts: impl IntoIterator<Item = i64>) {
        for bar in starts {
            self.edits.push(Command::AddPlacement(Placement::new(
                row.id,
                &pattern,
                Time::bars(bar),
            )));
        }
        self.edits.push(Command::AddPattern(pattern));
    }

    pub fn finish(self) -> Result<Project, LibraryError> {
        let mut session = Session::new(self.project)?;
        session.execute(Command::Compound(self.edits))?;
        Ok(session.project().clone())
    }
}
