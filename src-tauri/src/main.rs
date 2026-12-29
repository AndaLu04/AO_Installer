//! AO Installer — Tauri 2 Backend (Spec §4).

mod admin;
mod catalog;
mod installer;
mod paths;
mod scanner;
mod state;

use crate::paths::PluginDirs;
use crate::scanner::{FormatHit, PluginStatus};
use crate::state::{AppState, Settings};
use serde::Serialize;
use std::sync::Arc;
use tauri::{AppHandle, Manager, State};
use tokio::sync::Mutex;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginView {
    pub id: String,
    pub name: String,
    pub category: String,
    pub description_key: String,
    pub image: Option<String>,
    pub download_kind: Option<String>,
    pub download_formats: Vec<String>,
    pub override_url: Option<String>,
    pub installed: bool,
    pub installed_formats: Vec<FormatHit>,
    pub version: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Overview {
    pub plugins: Vec<PluginView>,
    pub settings: Settings,
    pub dirs: PluginDirs,
    pub last_scan_at: Option<u64>,
}

/// F1/F2: Katalog + Scan-Status + Settings + Pfade in einem Call.
#[tauri::command]
async fn get_overview(state: State<'_, Arc<AppState>>) -> Result<Overview, String> {
    let st = state.inner().clone();
    // Lock nur kurz halten und droppen, bevor rescan_inner es erneut lockt (kein Re-Lock nötig).
    let existing_scan = st.last_scan.lock().await.clone();
    let statuses = match existing_scan {
        Some(scan) => scan.statuses,
        None => installer::rescan_inner(&st).await?,
    };
    let overrides = st.overrides.lock().await.clone();
    let settings = st.settings.lock().await.clone();
    let os = paths::current_os_key();

    let plugins = st
        .catalog
        .plugins
        .iter()
        .map(|p| {
            let mut status = statuses
                .iter()
                .find(|s| s.id == p.id)
                .cloned()
                .unwrap_or_default();
            status.id = p.id.clone();
            let dl = p.download_for(os);
            PluginView {
                id: p.id.clone(),
                name: p.name.clone(),
                category: p.category.clone(),
                description_key: p.description_key.clone(),
                image: p.image.clone(),
                download_kind: dl.map(|d| d.kind.clone()),
                download_formats: dl.map(|d| d.formats.clone()).unwrap_or_default(),
                override_url: overrides.get(&p.id).cloned(),
                installed: status.installed,
                installed_formats: status.formats,
                version: status.version,
            }
        })
        .collect();

    let last_scan_at = st.last_scan.lock().await.as_ref().map(|s| s.at);
    Ok(Overview {
        plugins,
        settings,
        dirs: st.dirs.clone(),
        last_scan_at,
    })
}

/// F12: Manueller Rescan.
#[tauri::command]
async fn rescan(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
) -> Result<Vec<PluginStatus>, String> {
    installer::rescan_and_emit(&app, &state.inner().clone()).await
}

/// F5: Installieren (ZIP automatisch, PKG via macOS-Installer).
#[tauri::command]
async fn install_plugin(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    plugin_id: String,
) -> Result<(), String> {
    installer::install_plugin(&app, &state.inner().clone(), &plugin_id).await
}

/// F6: Deinstallieren (nur gematchte Dateien, nie ganze Ordner).
#[tauri::command]
async fn uninstall_plugin(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    plugin_id: String,
) -> Result<(), String> {
    installer::uninstall_plugin(&app, &state.inner().clone(), &plugin_id).await
}

/// Ausgewählte Plugins installieren (Mehrfachauswahl im Frontend -> ein Batch, eine Admin-Aufforderung).
#[tauri::command]
async fn install_selected(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    ids: Vec<String>,
) -> Result<(), String> {
    let st = state.inner().clone();
    let statuses = installer::rescan_inner(&st).await?;
    let selected: Vec<String> = ids
        .into_iter()
        .filter(|id| statuses.iter().any(|s| &s.id == id && !s.installed))
        .collect();
    installer::install_batch(&app, &st, selected, false).await
}

/// F9: Manuelle Download-URL pro Plugin (persistiert, Vorrang vor Katalog).
#[tauri::command]
async fn set_url_override(
    state: State<'_, Arc<AppState>>,
    plugin_id: String,
    url: String,
) -> Result<(), String> {
    let st = state.inner().clone();
    if !st.catalog.plugins.iter().any(|p| p.id == plugin_id) {
        return Err(format!("Unbekanntes Plugin: {plugin_id}"));
    }
    let url = url.trim().to_string();
    if url.is_empty() {
        return Err("URL darf nicht leer sein.".to_string());
    }
    if !url.starts_with("https://") {
        return Err(format!("Nur HTTPS-URLs erlaubt: {url}"));
    }
    reqwest::Url::parse(&url).map_err(|e| format!("Ungültige URL: {e}"))?;
    let mut map = st.overrides.lock().await;
    map.insert(plugin_id, url);
    st.save_overrides(&map)
}

#[tauri::command]
async fn clear_url_override(
    state: State<'_, Arc<AppState>>,
    plugin_id: String,
) -> Result<(), String> {
    let st = state.inner().clone();
    let mut map = st.overrides.lock().await;
    map.remove(&plugin_id);
    st.save_overrides(&map)
}

/// Ausgewählte Plugins nur downloaden (Archiv landet im Downloads-Ordner, wird nicht installiert).
#[tauri::command]
async fn download_selected(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    ids: Vec<String>,
) -> Result<(), String> {
    let st = state.inner().clone();
    let valid: Vec<String> = ids
        .into_iter()
        .filter(|id| st.catalog.plugins.iter().any(|p| &p.id == id))
        .collect();
    installer::install_batch(&app, &st, valid, true).await
}

/// Plugin-Ordner im Finder öffnen. Erlaubt sind nur die bekannten Plugin-/Cache-Pfade.
#[tauri::command]
async fn open_folder(state: State<'_, Arc<AppState>>, path: String) -> Result<(), String> {
    let st = state.inner().clone();
    let p = std::path::PathBuf::from(&path);
    let allowed = [
        &st.dirs.au_user,
        &st.dirs.au_system,
        &st.dirs.vst3_user,
        &st.dirs.vst3_system,
        &st.dirs.aax,
        &st.dirs.cache,
    ];
    if !allowed.iter().any(|d| p.starts_with(d)) {
        return Err(format!("Pfad nicht erlaubt: {path}"));
    }
    std::fs::create_dir_all(&p).map_err(|e| format!("Ordner nicht erstellbar: {e}"))?;
    paths::spawn_open(&p.to_string_lossy())
}

/// Ausgewählte Plugins deinstallieren (Mehrfachauswahl -> ein Batch, eine Admin-Aufforderung).
#[tauri::command]
async fn uninstall_selected(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    ids: Vec<String>,
) -> Result<(), String> {
    let st = state.inner().clone();
    let statuses = installer::rescan_inner(&st).await?;
    let selected: Vec<String> = ids
        .into_iter()
        .filter(|id| statuses.iter().any(|s| &s.id == id && s.installed))
        .collect();
    installer::uninstall_batch(&app, &st, selected).await
}

/// Downloads-Ordner im Finder öffnen (für Download-Only / archivierte PKGs).
#[tauri::command]
async fn open_downloads_dir(state: State<'_, Arc<AppState>>) -> Result<(), String> {
    let dir = state.inner().dirs.cache.join("downloads");
    std::fs::create_dir_all(&dir).map_err(|e| format!("Ordner nicht erstellbar: {e}"))?;
    std::process::Command::new("open")
        .arg(&dir)
        .spawn()
        .map_err(|e| format!("Finder konnte nicht geöffnet werden: {e}"))?;
    Ok(())
}

/// Silent-Install-Schalter: PKG wird ohne Installer-Fenster per `installer -target /` installiert.
#[tauri::command]
async fn set_silent_install(state: State<'_, Arc<AppState>>, silent: bool) -> Result<(), String> {
    let st = state.inner().clone();
    let mut settings = st.settings.lock().await;
    settings.silent_install = silent;
    st.save_settings(&settings)
}

/// F10: Sprache zur Laufzeit umschalten + persistieren.
#[tauri::command]
async fn set_language(state: State<'_, Arc<AppState>>, language: String) -> Result<(), String> {
    let st = state.inner().clone();
    let lang = match language.as_str() {
        "de" | "en" => language,
        other => return Err(format!("Unbekannte Sprache: {other}")),
    };
    let mut settings = st.settings.lock().await;
    settings.language = lang;
    st.save_settings(&settings)
}

/// Merkt, dass das Creator-Popup beim ersten Start angezeigt wurde.
#[tauri::command]
async fn set_creator_popup_seen(state: State<'_, Arc<AppState>>, seen: bool) -> Result<(), String> {
    let st = state.inner().clone();
    let mut settings = st.settings.lock().await;
    settings.creator_popup_seen = seen;
    st.save_settings(&settings)
}

/// Externe URL im Standard-Browser öffnen (nur http/https erlaubt).
#[tauri::command]
async fn open_external_url(url: String) -> Result<(), String> {
    let parsed = reqwest::Url::parse(&url).map_err(|e| format!("Ungültige URL: {e}"))?;
    match parsed.scheme() {
        "http" | "https" => {}
        other => return Err(format!("Schema nicht erlaubt: {other}")),
    }
    paths::spawn_open(&url)
}

/// Download-Cache leeren (Spec §11).
#[tauri::command]
async fn clear_cache(state: State<'_, Arc<AppState>>) -> Result<(), String> {
    let cache = state.inner().dirs.cache.clone();
    tokio::task::spawn_blocking(move || {
        if cache.exists() {
            for entry in std::fs::read_dir(&cache).map_err(|e| e.to_string())? {
                let entry = entry.map_err(|e| e.to_string())?;
                let p = entry.path();
                if p.is_dir() {
                    std::fs::remove_dir_all(&p).map_err(|e| e.to_string())?;
                } else {
                    std::fs::remove_file(&p).map_err(|e| e.to_string())?;
                }
            }
        }
        std::fs::create_dir_all(&cache).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| format!("Cache leeren fehlgeschlagen (Task): {e}"))?
    .map_err(|e| format!("Cache leeren fehlgeschlagen: {e}"))?;
    Ok(())
}

fn main() {
    tauri::Builder::default()
        .setup(|app| {
            let result: Result<(), String> = (|| {
                let handle = app.handle().clone();
                let cache = handle
                    .path()
                    .app_cache_dir()
                    .map_err(|e| format!("Cache-Pfad nicht ermittelbar: {e}"))?;
                let config = handle
                    .path()
                    .app_config_dir()
                    .map_err(|e| format!("Config-Pfad nicht ermittelbar: {e}"))?;
                std::fs::create_dir_all(&cache)
                    .map_err(|e| format!("Cache-Ordner nicht erstellbar: {e}"))?;
                std::fs::create_dir_all(&config)
                    .map_err(|e| format!("Config-Ordner nicht erstellbar: {e}"))?;

                let dirs = paths::plugin_dirs(cache, config);
                let catalog = catalog::load_catalog()?;
                let overrides = AppState::load_overrides(&dirs);
                let settings = AppState::load_settings(&dirs);

                app.manage(Arc::new(AppState {
                    catalog: Arc::new(catalog),
                    dirs,
                    overrides: Mutex::new(overrides),
                    settings: Mutex::new(settings),
                    last_scan: Mutex::new(None),
                    action_lock: Mutex::new(()),
                }));
                Ok(())
            })();
            result.map_err(|e| -> Box<dyn std::error::Error> { e.into() })
        })
        .invoke_handler(tauri::generate_handler![
            get_overview,
            rescan,
            install_plugin,
            uninstall_plugin,
            install_selected,
            uninstall_selected,
            download_selected,
            open_folder,
            open_downloads_dir,
            set_url_override,
            clear_url_override,
            set_language,
            set_silent_install,
            set_creator_popup_seen,
            open_external_url,
            clear_cache
        ])
        .run(tauri::generate_context!())
        .expect("Fehler beim Start von AO Installer");
}
