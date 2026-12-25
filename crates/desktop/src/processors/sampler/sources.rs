use crate::{Workspace, menu::Menu, ui::*};
use diva_domain::{AssetKind, Command, Id, Node, SampleLayer};
use rune::{El, Tx};

impl Workspace {
    pub(crate) fn select_sample_layer(&mut self, node: Id, layer: Option<Id>) {
        self.samplers.insert(
            node,
            super::SamplerEditor {
                layer,
                ..Default::default()
            },
        );
    }

    pub(super) fn sampler_sources(
        &self,
        mut body: El,
        node: &Node,
        selected: Option<&SampleLayer>,
        w: f32,
    ) -> El {
        let id = node.id;
        body = body
            .child(
                button(
                    format!("sampler-import-{id}"),
                    "Import one or more WAV or FLAC recordings",
                )
                .absolute(8., 34.)
                .size(76., 28.)
                .fill(rgb(RAISED))
                .child(label("Import…"))
                .on_press(move |s: &mut Workspace, tx: &mut Tx| s.import_layers(id, None, tx)),
            )
            .child(
                button(format!("sampler-add-{id}"), "Add a project recording")
                    .absolute(88., 34.)
                    .size(64., 28.)
                    .fill(rgb(RAISED))
                    .child(label("Add…"))
                    .on_press(move |s: &mut Workspace, tx: &mut Tx| {
                        s.sampler_recordings(id, None, tx)
                    }),
            );
        let Some(layer) = selected else { return body };
        let selected = layer.id;
        let number = node.layers().iter().position(|l| l.id == selected).unwrap() + 1;
        let name = format!("{number} · {}", self.layer_name(layer));
        body.child(
            dropdown(
                format!("sampler-layers-{id}"),
                "Select a layer",
                name,
                w - 286.,
            )
            .absolute(156., 34.)
            .on_press(move |s: &mut Workspace, tx: &mut Tx| s.layer_menu(id, selected, tx)),
        )
        .child(
            button(
                format!("sampler-replace-{id}"),
                "Replace this layer’s recording",
            )
            .absolute(w - 126., 34.)
            .size(86., 28.)
            .fill(rgb(RAISED))
            .child(label("Replace…"))
            .on_press(move |s: &mut Workspace, tx: &mut Tx| {
                s.sampler_recordings(id, Some(selected), tx)
            }),
        )
        .child(
            button(format!("sampler-delete-{id}"), "Delete this layer")
                .absolute(w - 36., 34.)
                .size(28., 28.)
                .child(icon(TRASH, 16., rgb(MUTED)))
                .on_press(move |s: &mut Workspace, tx: &mut Tx| {
                    tx.instant();
                    s.apply(Command::DeleteSampleLayer(id, selected));
                }),
        )
    }

    fn layer_name(&self, layer: &SampleLayer) -> &str {
        self.project()
            .assets
            .iter()
            .find(|asset| asset.id == layer.recording)
            .and_then(|asset| asset.path.rsplit('/').next())
            .unwrap_or("Missing recording")
    }

    fn layer_menu(&mut self, id: Id, selected: Id, tx: &mut Tx) {
        let Some(node) = self.project().node(id) else {
            return;
        };
        let mut menu = Menu::new("Select a layer").searchable();
        for (index, layer) in node.layers().iter().enumerate() {
            let key = layer.id;
            let [lo, hi] = layer.keys;
            let [soft, hard] = layer.velocity;
            let title = format!(
                "{} · {} · Keys {lo}–{hi} · Vel {soft}–{hard}",
                index + 1,
                self.layer_name(layer)
            );
            menu = menu.item(
                format!("sampler-layer-{key}"),
                title,
                key == selected,
                move |s, _| s.select_sample_layer(id, Some(key)),
            );
        }
        menu.show(self, tx);
    }

    fn sampler_recordings(&mut self, id: Id, replace: Option<Id>, tx: &mut Tx) {
        let title = if replace.is_some() {
            "Replace recording"
        } else {
            "Add a project recording"
        };
        let mut menu = Menu::new(title).searchable();
        if replace.is_some() {
            menu = menu.item(
                "sampler-replace-file",
                "Import WAV or FLAC…",
                false,
                move |s, tx| s.import_layers(id, replace, tx),
            );
        }
        let current = replace
            .and_then(|key| self.project().node(id)?.layer(key))
            .map(|l| l.recording);
        let mut empty = replace.is_none();
        for asset in self
            .project()
            .assets
            .iter()
            .filter(|a| a.kind == AssetKind::Recording)
        {
            let take = asset.id;
            empty = false;
            menu = menu.item(
                format!("sampler-use-{take}"),
                self.recording_title(take),
                Some(take) == current,
                move |s, _| {
                    if Some(take) != current {
                        s.use_layer_recording(id, replace, take);
                    }
                },
            );
        }
        if empty {
            self.notice = Some("Import a WAV or FLAC recording first.".into());
        } else {
            menu.show(self, tx);
        }
    }
}
