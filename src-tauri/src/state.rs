//! Globaler App-Zustand: Katalog, Overrides, Settings, letzter Scan.

use crate::catalog::Catalog;
use crate::paths::PluginDirs;
use crate::scanner::PluginStatus;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio::sync::Mutex;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub language: String, // "de" | "en"
    /// Silent-Install: PKG wird per `installer -pkg … -target /` ohne Installer-Fenster installiert.
    #[serde(default)]
    pub silent_install: bool,
    /// Creator-Popup wurde beim ersten Start bereits angezeigt.
    #[serde(default)]
    pub creator_popup_seen: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            language: "de".to_string(),
            silent_install: false,
            creator_popup_seen: false,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanOutcome {
    pub at: u64, // epoch millis
    pub statuses: Vec<PluginStatus>,
}

pub struct AppState {
    pub catalog: Arc<Catalog>,
    pub dirs: PluginDirs,
    pub overrides: Mutex<HashMap<String, String>>,
    pub settings: Mutex<Settings>,
    pub last_scan: Mutex<Option<ScanOutcome>>,
    /// Serialisiert Install/Uninstall-Vorgänge (Batch läuft sequentiell, Spec F7).
    pub action_lock: Mutex<()>,
}

fn overrides_path(config: &Path) -> PathBuf {
    config.join("urlOverrides.json")
}

fn settings_path(config: &Path) -> PathBuf {
    config.join("settings.json")
}

impl AppState {
    pub fn load_overrides(dirs: &PluginDirs) -> HashMap<String, String> {
        let path = overrides_path(&dirs.config);
        match std::fs::read_to_string(&path) {
            Ok(raw) => serde_json::from_str(&raw).unwrap_or_default(),
            Err(_) => HashMap::new(),
        }
    }

    pub fn save_overrides(&self, map: &HashMap<String, String>) -> Result<(), String> {
        let path = overrides_path(&self.dirs.config);
        let raw = serde_json::to_string_pretty(map)
            .map_err(|e| format!("Overrides nicht serialisierbar: {e}"))?;
        std::fs::write(&path, raw)
            .map_err(|e| format!("urlOverrides.json nicht schreibbar ({}): {e}", path.display()))
    }

    pub fn load_settings(dirs: &PluginDirs) -> Settings {
        let path = settings_path(&dirs.config);
        match std::fs::read_to_string(&path) {
            Ok(raw) => serde_json::from_str(&raw).unwrap_or_default(),
            Err(_) => Settings::default(),
        }
    }

    pub fn save_settings(&self, s: &Settings) -> Result<(), String> {
        let path = settings_path(&self.dirs.config);
        let raw = serde_json::to_string_pretty(s)
            .map_err(|e| format!("Settings nicht serialisierbar: {e}"))?;
        std::fs::write(&path, raw)
            .map_err(|e| format!("settings.json nicht schreibbar ({}): {e}", path.display()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_camel_case_mit_silent_install_default_false() {
        let s = Settings::default();
        assert!(!s.silent_install);
        let v = serde_json::to_value(&s).unwrap();
        assert_eq!(v["silentInstall"], false);
        assert_eq!(v["creatorPopupSeen"], false);
        assert_eq!(v["language"], "de");
        // alte settings.json ohne das Feld müssen ladbar bleiben
        let old: Settings = serde_json::from_str(r#"{"language":"en"}"#).unwrap();
        assert_eq!(old.language, "en");
        assert!(!old.silent_install);
    }
}
