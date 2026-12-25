//! Settings are local to this Mac. A rejected route never replaces the working device.
mod autosave;
mod view;
use super::Request;
use crate::{Workspace, files::AutosaveSettings};
use diva_domain::SignalDisplay;
use diva_engine::{DeviceInfo, DeviceSettings};
use rune::{Key, KeyEvent, Tx};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Preferences {
    device: DeviceSettings,
    display: SignalDisplay,
    #[serde(default = "snap_enabled")]
    snap_to_nodes: bool,
    #[serde(default)]
    library: crate::library::History,
    #[serde(default)]
    autosave: AutosaveSettings,
}

fn snap_enabled() -> bool {
    true
}

impl Preferences {
    pub(super) fn store(&self, path: &Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?
        }
        let pending = path.with_extension(format!("{}.pending", std::process::id()));
        std::fs::write(&pending, serde_json::to_vec_pretty(self)?)?;
        std::fs::rename(pending, path)
    }
}

#[derive(Default)]
pub(crate) struct Output {
    pub(super) selected: DeviceSettings,
    devices: Vec<DeviceInfo>,
    draft: Option<DeviceSettings>,
    autosave: Option<AutosaveSettings>,
    error: Option<String>,
    applying: bool,
    pub(super) path: Option<PathBuf>,
    suspended: bool,
}

impl Output {
    pub(crate) fn active_modal(&self) -> bool {
        self.draft.is_some()
    }
    pub(super) fn reject_if_applying(&mut self, message: &str) {
        if self.applying {
            self.applying = false;
            self.error = Some(message.into());
        }
    }

    pub fn suspended(&self) -> bool {
        self.suspended
    }
    fn device<'a>(
        &'a self,
        choice: &DeviceSettings,
        status: &'a diva_engine::AudioStatus,
    ) -> Option<&'a DeviceInfo> {
        if let Some(id) = &choice.id {
            self.devices
                .iter()
                .find(|d| d.id == *id)
                .or_else(|| status.device.as_ref().filter(|d| d.id == *id))
        } else if self.selected.id.is_none() {
            status.device.as_ref()
        } else {
            None
        }
    }
}

impl Workspace {
    pub fn initialize_output(&mut self) {
        if let Some(home) = std::env::var_os("HOME") {
            let path = PathBuf::from(home).join("Library/Application Support/Diva/settings.json");
            if !self.restore_preferences(path) {
                return;
            }
        }
        self.connect_audio(self.output.selected.clone());
    }

    pub(super) fn restore_preferences(&mut self, path: PathBuf) -> bool {
        self.output.path = Some(path.clone());
        let result = std::fs::read(path)
            .and_then(|bytes| Ok(serde_json::from_slice::<Preferences>(&bytes)?));
        match result {
            Ok(prefs) => {
                self.output.selected = prefs.device;
                self.default_display = prefs.display;
                self.snap_to_nodes = prefs.snap_to_nodes;
                self.library_history = prefs.library;
                self.files.autosave.configure(prefs.autosave);
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => (),
            Err(error) => {
                self.notice = Some(format!(
                    "Audio settings could not be loaded. Choose an output. {error}"
                ));
                self.output.suspended = true;
                return false;
            }
        }
        true
    }

    pub fn persist_preferences(&mut self) {
        if let Some(path) = self.output.path.clone()
            && !self.output.suspended
        {
            let prefs = Preferences {
                device: self.output.selected.clone(),
                display: self.default_display,
                snap_to_nodes: self.snap_to_nodes,
                library: self.library_history.clone(),
                autosave: self.files.autosave.settings,
            };
            self.send_audio(Request::Persist(path, prefs));
        }
    }

    pub fn open_output(&mut self, tx: &mut Tx) {
        if self.files.active_modal()
            || self.browser.is_some()
            || self.note_preview_open()
            || tx.text_focused()
            || self.prompt.is_some()
            || self.output.applying
        {
            return;
        }
        self.menu = None;
        self.output.autosave = None;
        self.output.draft = Some(self.output.selected.clone());
        self.output.error = self.status.error.clone();
        self.reload_devices();
        tx.instant()
    }

    fn reload_devices(&mut self) {
        if self.output.suspended {
            self.got_devices(diva_engine::list_devices().map_err(|error| error.to_string()));
        } else {
            self.send_audio(Request::ListDevices);
        }
    }

    pub(super) fn got_devices(&mut self, reply: Result<Vec<DeviceInfo>, String>) {
        match reply {
            Ok(devices) => self.output.devices = devices,
            Err(error) => self.output.error = Some(error),
        }
    }

    fn apply_output(&mut self, tx: &mut Tx) {
        let Some(choice) = self.output.draft.clone() else {
            return;
        };
        if self.output.applying {
            return;
        }
        self.output.error = None;
        if self.audio.is_none() {
            if !self.output.suspended {
                self.output.error = Some("The audio worker is unavailable".into());
                return;
            }
            self.connect_audio(choice.clone());
            if self.audio.is_none() {
                self.output.error = self.notice.clone();
                return;
            }
        }
        self.output.applying = true;
        self.send_audio(Request::SelectDevice(choice));
        tx.instant()
    }

    pub(super) fn configured(&mut self, reply: Result<DeviceSettings, String>) {
        self.output.applying = false;
        match reply {
            Ok(choice) => {
                self.output.selected = choice;
                self.output.suspended = false;
                self.output.draft = None;
                self.output.error = None;
                self.persist_preferences();
            }
            Err(error) => self.output.error = Some(error),
        }
    }

    fn cancel_output(&mut self, tx: &mut Tx) {
        if !self.output.applying {
            self.output.draft = None;
            self.output.autosave = None;
            self.output.error = None;
        }
        tx.instant()
    }

    pub fn output_key(&mut self, event: &KeyEvent, tx: &mut Tx) -> bool {
        if self.menu.is_some() {
            return false;
        }
        if self.output.draft.is_some() {
            if event.key == Key::Escape {
                self.cancel_output(tx);
            }
            return !matches!(event.key, Key::Tab | Key::Enter);
        }
        if event.is_command(',') && !tx.text_focused() {
            self.open_output(tx);
            return true;
        }
        false
    }
}
