use crate::{Workspace, layout::Layout, ui::*};
use diva_domain::{Command, Id, Project, Requirement, Target, VstParameter};
use diva_vst3::{Editor, Mode, Role, Setup};
use rune::{El, ScrollSpec, Tx, col, el};
use std::collections::BTreeMap;

pub(crate) struct HostedEditor {
    editor: Editor,
    state: Requirement,
    inventory: BTreeMap<u32, VstParameter>,
    applied: BTreeMap<u32, f64>,
    edits: BTreeMap<u32, f64>,
    dirty: bool,
}

impl HostedEditor {
    fn new(workspace: &Workspace, id: Id) -> Result<Self, String> {
        let project = workspace.session.project();
        let node = project.node(id).ok_or("Missing VST3 node")?;
        let state = project.vst_requirement(id).ok_or("Missing VST3 state")?;
        if node.disabled {
            return Err("Enable the VST3 node first".into());
        }
        let installed = workspace.files.vst_scan().resolve(state)?;
        let setup = Setup {
            role: Role::Instrument,
            mode: Mode::Live,
            sample_rate: workspace.instrument_rate(),
            max_frames: diva_engine::BLOCK,
        };
        installed.check_instrument(node, state, Mode::Live)?;
        let instance = installed.restore(id, setup, state)?;
        let inventory = instance.parameters()?;
        let applied = inventory
            .iter()
            .map(|(&id, param)| (id, param.value))
            .collect();
        Ok(Self {
            editor: Editor::new(instance)?,
            state: state.clone(),
            inventory,
            applied,
            edits: BTreeMap::new(),
            dirty: false,
        })
    }

    fn configure(&self, project: &Project, id: Id) -> Option<Command> {
        let saved = &project.node(id)?.vst_parameters;
        let differs = self.inventory.iter().any(|(id, info)| {
            saved.get(id).is_none_or(|saved| {
                info.name != saved.name
                    || info.units != saved.units
                    || info.steps != saved.steps
                    || info.automatable != saved.automatable
            })
        });
        differs.then(|| Command::ConfigureVstParameters(id, self.inventory.clone()))
    }
}

impl Workspace {
    pub(crate) fn vst_editor_buttons(&self, id: Id, y: f32, width: f32) -> El {
        let disabled = self.project().node(id).is_none_or(|node| node.disabled);
        let mut group = el().size(width, 22.).absolute(8., y);
        for (x, label_text, native) in [(0., "Open editor", true), (96., "Parameters", false)] {
            group = group.child(
                button(format!("vst-{native}-{id}"), label_text)
                    .absolute(x, 0.)
                    .size(92., 18.)
                    .fill(rgb(RAISED))
                    .child(label(label_text))
                    .disabled(disabled)
                    .on_press(move |s: &mut Workspace, tx: &mut Tx| {
                        tx.instant();
                        s.open_vst_editor(id, native);
                    }),
            );
        }
        group
    }

    fn open_vst_editor(&mut self, id: Id, native: bool) {
        let Some(node) = self.project().node(id) else {
            return;
        };
        let name = node.name.clone();
        let result = (|| {
            let mut editor = if let Some(editor) = self.vst_editors.remove(&id) {
                editor
            } else {
                HostedEditor::new(self, id)?
            };
            let configure = editor.configure(self.project(), id);
            if let Some(command) = configure {
                self.apply(command);
            }
            self.sync_vst_values(id, &mut editor)?;
            let shown = if native {
                match editor.editor.show(&name) {
                    Ok(shown) => shown,
                    Err(reason) => {
                        self.notice = Some(format!(
                            "Cannot open the native editor for {name}. {reason}"
                        ));
                        false
                    }
                }
            } else {
                false
            };
            if !shown {
                self.vst_controls = Some(id);
            }
            self.vst_editors.insert(id, editor);
            Ok::<_, String>(())
        })();
        if let Err(reason) = result {
            self.notice = Some(format!("Cannot open {name}. {reason}"));
        }
    }

    fn sync_vst_values(&self, id: Id, editor: &mut HostedEditor) -> Result<(), String> {
        for (&key, parameter) in &editor.inventory {
            let target = Target::Vst3(id, key);
            let value = self.value(target);
            let value = VstParameter::snap(value, parameter.steps);
            if editor.applied.get(&key) != Some(&value) {
                editor
                    .editor
                    .instance()
                    .set_controller_parameter(key, value)?;
                editor.applied.insert(key, value);
            }
        }
        Ok(())
    }

    pub(crate) fn vst_parameter_available(&self, target: Target) -> bool {
        let Target::Vst3(id, parameter) = target else {
            return true;
        };
        let project = self.project();
        project.node(id).is_some_and(|node| !node.disabled)
            && project
                .vst_requirement(id)
                .is_some_and(|r| self.files.vst_scan().resolve(r).is_ok())
            && self
                .vst_editors
                .get(&id)
                .is_none_or(|editor| editor.inventory.contains_key(&parameter))
    }

    pub(crate) fn display_parameter(&self, target: Target, value: f64) -> String {
        let Target::Vst3(id, key) = target else {
            return crate::controls::parameter_value(target.param(), value);
        };
        if let Some(editor) = self.vst_editors.get(&id)
            && editor.inventory.contains_key(&key)
            && let Ok(Some(text)) = editor.editor.instance().parameter_text(key, value)
        {
            let units = &editor.inventory[&key].units;
            if units.is_empty() || text.ends_with(units.as_str()) {
                return text;
            }
            return format!("{text} {units}");
        }
        crate::controls::parameter_value(target.param(), value)
    }

    pub(crate) fn poll_vst_editors(&mut self, flush: bool) -> bool {
        let mut changed = false;
        let mut preview = Vec::new();
        for (id, mut editor) in std::mem::take(&mut self.vst_editors) {
            let Some(state) = self.session.project().vst_requirement(id) else {
                changed = true;
                continue;
            };
            if self
                .session
                .project()
                .node(id)
                .is_some_and(|node| node.disabled)
            {
                changed = true;
                continue;
            }
            if state != &editor.state {
                let reopen = editor.editor.visible();
                drop(editor);
                self.open_vst_editor(id, reopen);
                changed = true;
                continue;
            }
            let result = self.collect_vst_edits(id, &mut editor, flush);
            match result {
                Ok((did_change, pending)) => {
                    changed |= did_change;
                    preview.extend(pending);
                }
                Err(reason) => {
                    self.notice = Some(reason);
                    changed = true;
                }
            }
            self.vst_editors.insert(id, editor);
        }
        if self.vst_preview && preview.is_empty() {
            self.vst_preview = false;
            self.preview = None;
            self.refresh_audio();
            changed = true;
        } else if !preview.is_empty() {
            let candidate = self.session.prepare(Command::Compound(preview)).ok();
            if candidate.as_ref().map(|p| p.project()) != self.preview.as_ref().map(|p| p.project())
            {
                self.preview = candidate;
                self.vst_preview = self.preview.is_some();
                self.refresh_audio();
                changed = true;
            }
        }
        changed
    }

    fn collect_vst_edits(
        &mut self,
        id: Id,
        editor: &mut HostedEditor,
        flush: bool,
    ) -> Result<(bool, Vec<Command>), String> {
        let repaint = editor.editor.poll()?;
        let native = editor.editor.instance().take_controller_edits()?;
        if native.refresh_values || native.refresh_parameters || native.dirty {
            editor.inventory = editor.editor.instance().parameters()?;
            if native.refresh_values {
                for (&key, info) in &editor.inventory {
                    if editor.applied.get(&key) != Some(&info.value) {
                        editor.edits.insert(key, info.value);
                    }
                }
            }
        }
        for (&key, &value) in &native.values {
            if let Some(metadata) = editor.inventory.get(&key) {
                editor
                    .edits
                    .insert(key, VstParameter::snap(value, metadata.steps));
            }
        }
        editor.dirty |= native.dirty;
        let playing_gesture = !flush && editor.editor.visible() && !native.gestures.is_empty();
        let mut commands = Vec::new();
        if let Some(configure) = editor.configure(self.session.project(), id) {
            commands.push(configure);
        }
        for (&key, &value) in &editor.edits {
            let target = Target::Vst3(id, key);
            if editor.inventory.contains_key(&key)
                && self
                    .session
                    .project()
                    .control_value(target, self.transport.cursor)
                    != Some(value)
            {
                commands.push(Command::SetValue(target, value));
            }
            editor.applied.insert(key, value);
        }
        if playing_gesture {
            return Ok((repaint || native.has_changes(), commands));
        }
        if editor.dirty || !editor.edits.is_empty() {
            let state = editor.editor.instance_mut().requirement()?;
            if state != editor.state {
                commands.push(Command::SetVstState(id, Box::new(state.clone())));
                editor.state = state;
            }
        }
        editor.dirty = false;
        editor.edits.clear();
        let changed = !commands.is_empty() && self.apply(Command::Compound(commands));
        if !changed {
            editor.state = self.session.project().vst_requirement(id).unwrap().clone();
        }
        self.sync_vst_values(id, editor)?;
        Ok((changed || repaint || native.has_changes(), Vec::new()))
    }

    pub(crate) fn vst_parameter_panel(&self, layout: Layout) -> Option<El> {
        let id = self.vst_controls?;
        let node = self.project().node(id)?;
        let width = 339.;
        let height = 306_f32.min(layout.height - 65.);
        let mut list = col()
            .absolute(12., 37.)
            .size(width - 24., height - 46.)
            .key(format!("vst-parameters-list-{id}"))
            .scroll(ScrollSpec {
                stick_bottom: false,
            });
        for &key in node.vst_parameters.keys() {
            let target = Target::Vst3(id, key);
            list = list.child(
                el().w_full()
                    .h(42.)
                    .shrink_by(0.)
                    .child(self.parameter_label(target, 206.).absolute(0., 4.))
                    .child(self.reading(target).absolute(212., 4.))
                    .child(
                        self.fader("vst", target, width - 32.)
                            .absolute(4., 20.)
                            .disabled(!self.vst_parameter_available(target)),
                    ),
            );
        }
        if node.vst_parameters.is_empty() {
            list = list.child(label("No editable parameters").color(rgb(MUTED)));
        }
        Some(
            el().key(format!("vst-parameter-panel-{id}"))
                .role("group")
                .label(format!("{} parameters", node.name))
                .absolute(layout.width - width - 16., 56.)
                .size(width, height)
                .radius(5.)
                .border(1., rgb(LINE))
                .fill(rgb(BAR))
                .child(label(&node.name).absolute(12., 12.).w(width - 60.))
                .child(
                    tool("close-vst-parameters", "Close parameters", CLOSE, false)
                        .absolute(width - 36., 4.)
                        .on_press(|s: &mut Workspace| s.vst_controls = None),
                )
                .child(list),
        )
    }
}
