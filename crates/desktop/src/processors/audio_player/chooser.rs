use crate::{Workspace, menu::Menu, ui::dropdown};
use diva_domain::{Asset, AssetKind, AudioPlacement, Command, Id, Node, Time};
use rune::{El, Tx};

fn title(index: usize, asset: &Asset) -> String {
    let name = asset.path.rsplit('/').next().unwrap_or(&asset.path);
    format!("{} · {name}", index + 1)
}

impl Workspace {
    fn recordings(&self) -> impl Iterator<Item = (usize, &Asset)> {
        self.project()
            .assets
            .iter()
            .filter(|a| a.kind == AssetKind::Recording)
            .enumerate()
    }

    pub(crate) fn recording_title(&self, id: Id) -> String {
        self.recordings()
            .find(|(_, a)| a.id == id)
            .map_or_else(|| "Choose recording".into(), |(i, a)| title(i, a))
    }

    pub(crate) fn idle_recording(&self, node: &Node) -> Option<Id> {
        self.timeline
            .recording
            .get(&node.id)
            .filter(|id| node.recordings.contains(id))
            .or_else(|| node.recordings.last())
            .copied()
    }

    pub(crate) fn recording_trigger(
        &self,
        node: &Node,
        selected: Option<&AudioPlacement>,
        key: impl Into<String>,
        width: f32,
    ) -> El {
        let player = node.id;
        let placement = selected.map(|p| p.id);
        let recording = selected
            .map(|p| p.recording)
            .or_else(|| self.idle_recording(node));
        let text = recording.map_or_else(
            || "Choose recording".into(),
            |take| self.recording_title(take),
        );
        dropdown(key, "Choose recording", text, width).on_press(
            move |s: &mut Workspace, tx: &mut Tx| {
                s.recording_menu(player, placement, None, tx);
            },
        )
    }

    pub(crate) fn recording_menu(
        &mut self,
        player: Id,
        placement: Option<Id>,
        range: Option<(Time, Time)>,
        tx: &mut Tx,
    ) {
        let Some(node) = self.project().node(player) else {
            return;
        };
        let selected = placement
            .and_then(|id| self.project().audio_placement(id))
            .map(|p| p.recording)
            .or_else(|| self.idle_recording(node));
        let mut menu = Menu::new("Choose recording").searchable();
        let mut empty = true;
        for (i, asset) in self.recordings() {
            let take = asset.id;
            let loaded = node.recordings.contains(&take);
            if !loaded && range.is_some() {
                continue;
            }
            empty = false;
            let mut label = title(i, asset);
            if !loaded {
                label = format!("Add · {label}");
            }
            menu = menu.item(
                format!("use-recording-{take}"),
                label,
                range.is_none() && Some(take) == selected,
                move |s, _| {
                    if let Some((start, end)) = range {
                        s.place_recording(player, take, start, end - start);
                    } else {
                        s.choose_recording(player, take, placement);
                    }
                },
            );
        }
        if empty {
            self.focus_node(player);
            self.notice = Some("Import a recording from Audio Player first.".into());
        } else {
            menu.show(self, tx);
        }
    }

    fn choose_recording(&mut self, player: Id, take: Id, placement: Option<Id>) {
        let Some(node) = self.project().node(player) else {
            return;
        };
        let mut edits = Vec::new();
        if !node.recordings.contains(&take) {
            let mut loaded = node.recordings.clone();
            loaded.push(take);
            edits.push(Command::SetRecordings(player, loaded, vec![]));
        }
        if let Some(id) = placement {
            edits.push(Command::ReplaceRecording(id, take));
        }
        if (edits.is_empty() || self.apply(Command::Compound(edits))) && placement.is_none() {
            self.timeline.recording.insert(player, take);
        }
    }

    pub(crate) fn place_recording(&mut self, player: Id, take: Id, start: Time, duration: Time) {
        let p = AudioPlacement::new(player, take, start, duration);
        let id = p.id;
        if self.apply(Command::AddAudioPlacement(p)) {
            self.select_placement(id);
        }
    }
}
