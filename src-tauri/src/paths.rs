//! Plattformspezifische Plugin-Pfade (Spec §6, D10).
//! Alle Pfade werden über cfg!(target_os) gekapselt, damit Windows/Linux
//! später ohne Architekturänderung ergänzt werden können (Mac-first).

use serde::Serialize;
use std::path::{Path, PathBuf};

/// Unterordner in jedem Plugin-Zielordner, in den AO-Plugins installiert werden.
pub const PLUGIN_SUBFOLDER: &str = "AnalogObsession";

/// Installations-Ziel inkl. Unterordner: <base>/AnalogObsession
pub fn install_dir(base: &Path) -> PathBuf {
    base.join(PLUGIN_SUBFOLDER)
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginDirs {
    pub subfolder: String,
    pub au_user: PathBuf,
    pub au_system: PathBuf,
    pub vst3_user: PathBuf,
    pub vst3_system: PathBuf,
    pub aax: PathBuf,
    pub cache: PathBuf,
    pub config: PathBuf,
}

fn home() -> PathBuf {
    std::env::var("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("/"))
}

/// Systempfade (Admin nötig): AAX + System-AU + System-VST3 (Spec §6/§8.3).
pub fn is_system_path(dirs: &PluginDirs, path: &Path) -> bool {
    path.starts_with(&dirs.aax)
        || path.starts_with(&dirs.au_system)
        || path.starts_with(&dirs.vst3_system)
}

/// OS-Schlüssel passend zu den `downloads`-Keys in catalog.json.
pub fn current_os_key() -> &'static str {
    if cfg!(target_os = "macos") {
        "mac"
    } else if cfg!(target_os = "windows") {
        "windows"
    } else if cfg!(target_os = "linux") {
        "linux"
    } else {
        "unknown"
    }
}

pub fn plugin_dirs(cache: PathBuf, config: PathBuf) -> PluginDirs {
    let h = home();
    if cfg!(target_os = "macos") {
        PluginDirs {
            subfolder: PLUGIN_SUBFOLDER.to_string(),
            au_user: h.join("Library/Audio/Plug-Ins/Components"),
            au_system: PathBuf::from("/Library/Audio/Plug-Ins/Components"),
            vst3_user: h.join("Library/Audio/Plug-Ins/VST3"),
            vst3_system: PathBuf::from("/Library/Audio/Plug-Ins/VST3"),
            aax: PathBuf::from("/Library/Application Support/Avid/Audio/Plug-Ins"),
            cache,
            config,
        }
    } else if cfg!(target_os = "windows") {
        let common = std::env::var("COMMONPROGRAMFILES")
            .unwrap_or_else(|_| r"C:\Program Files\Common Files".to_string());
        let appdata = std::env::var("APPDATA").unwrap_or_default();
        PluginDirs {
            subfolder: PLUGIN_SUBFOLDER.to_string(),
            au_user: PathBuf::new(),
            au_system: PathBuf::new(),
            vst3_user: PathBuf::from(format!(r"{appdata}\VST3")),
            vst3_system: PathBuf::from(format!(r"{common}\VST3")),
            aax: PathBuf::from(format!(r"{common}\Avid\Audio\Plug-Ins")),
            cache,
            config,
        }
    } else if cfg!(target_os = "linux") {
        PluginDirs {
            subfolder: PLUGIN_SUBFOLDER.to_string(),
            au_user: PathBuf::new(),
            au_system: PathBuf::new(),
            vst3_user: h.join(".vst3"),
            vst3_system: PathBuf::from("/usr/lib/vst3"),
            aax: PathBuf::new(),
            cache,
            config,
        }
    } else {
        PluginDirs {
            subfolder: PLUGIN_SUBFOLDER.to_string(),
            au_user: PathBuf::new(),
            au_system: PathBuf::new(),
            vst3_user: PathBuf::new(),
            vst3_system: PathBuf::new(),
            aax: PathBuf::new(),
            cache,
            config,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dirs() -> PluginDirs {
        PluginDirs {
            subfolder: PLUGIN_SUBFOLDER.to_string(),
            au_user: PathBuf::from("/Users/x/Library/Audio/Plug-Ins/Components"),
            au_system: PathBuf::from("/Library/Audio/Plug-Ins/Components"),
            vst3_user: PathBuf::from("/Users/x/Library/Audio/Plug-Ins/VST3"),
            vst3_system: PathBuf::from("/Library/Audio/Plug-Ins/VST3"),
            aax: PathBuf::from("/Library/Application Support/Avid/Audio/Plug-Ins"),
            cache: PathBuf::from("/tmp/c"),
            config: PathBuf::from("/tmp/cfg"),
        }
    }

    #[test]
    fn system_pfade_erkennen_und_user_pfade_nicht() {
        let d = dirs();
        assert!(is_system_path(&d, Path::new("/Library/Audio/Plug-Ins/Components/AHEAD.component")));
        assert!(is_system_path(&d, Path::new("/Library/Audio/Plug-Ins/VST3/X.vst3")));
        assert!(is_system_path(&d, Path::new("/Library/Application Support/Avid/Audio/Plug-Ins/X.aax")));
        assert!(!is_system_path(&d, Path::new("/Users/x/Library/Audio/Plug-Ins/Components/AHEAD.component")));
        assert!(!is_system_path(&d, Path::new("/Users/x/Library/Audio/Plug-Ins/VST3/X.vst3")));
    }
}

/// Öffnet Datei/URL/Ordner plattformübergreifend
/// (macOS: open, Windows: cmd /C start, Linux: xdg-open).
pub fn spawn_open(target: &str) -> Result<(), String> {
    let res = if cfg!(target_os = "macos") {
        std::process::Command::new("open").arg(target).spawn()
    } else if cfg!(target_os = "windows") {
        std::process::Command::new("cmd")
            .args(["/C", "start", "", target])
            .spawn()
    } else {
        std::process::Command::new("xdg-open").arg(target).spawn()
    };
    res.map(|_| ())
        .map_err(|e| format!("Konnte nicht geöffnet werden ({target}): {e}"))
}
