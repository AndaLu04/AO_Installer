//! Download, ZIP-Entpacken, Kopieren, PKG-Start, Deinstallation (Spec §8).

use crate::admin::{run_admin_script, sh_quote};
use crate::catalog::{CatalogPlugin, DownloadEntry};
use crate::paths::current_os_key;
use crate::scanner::{self, PluginStatus};
use crate::state::{AppState, ScanOutcome};
use futures_util::StreamExt;
use serde::Serialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter};
use tokio::io::AsyncWriteExt;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProgressPayload {
    pub id: String,
    pub phase: String, // download | extract | copy | installer | delete
    pub percent: i64,  // 0..100, -1 = unbestimmt
    pub message: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchError {
    pub id: String,
    pub error: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchComplete {
    pub kind: String, // "install" | "uninstall"
    pub ok: Vec<String>,
    pub failed: Vec<BatchError>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchProgress {
    pub kind: String, // "install" | "uninstall" | "download"
    pub phase: String, // "download" | "install" | "uninstall"
    pub done: usize,
    pub total: usize,
    pub current_id: Option<String>,
}

fn emit_batch_progress(app: &AppHandle, phase: &str, done: usize, total: usize, current_id: Option<&str>) {
    let _ = app.emit(
        "batch-progress",
        BatchProgress {
            kind: phase.to_string(),
            phase: phase.to_string(),
            done,
            total,
            current_id: current_id.map(|s| s.to_string()),
        },
    );
}

fn emit(app: Option<&AppHandle>, id: &str, phase: &str, percent: i64) {
    let Some(app) = app else { return };
    let _ = app.emit(
        "plugin-progress",
        ProgressPayload {
            id: id.to_string(),
            phase: phase.to_string(),
            percent,
            message: None,
        },
    );
}

pub fn now_millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub fn is_allowed_host(url: &str) -> bool {
    match reqwest::Url::parse(url) {
        Ok(u) => match u.host_str() {
            Some(h) => h == "analogobsession.com" || h.ends_with(".analogobsession.com"),
            None => false,
        },
        Err(_) => false,
    }
}

fn file_name_from_url(url: &str) -> Option<String> {
    let u = reqwest::Url::parse(url).ok()?;
    let seg = u.path_segments()?.next_back()?;
    let name = seg.trim_end_matches('/').to_string();
    if name.is_empty() {
        None
    } else {
        Some(name)
    }
}

/// Löst Download-Eintrag auf: Katalog + OS, ggf. URL-Override (D7, F9).
pub fn resolve_download(
    state: &AppState,
    overrides: &HashMap<String, String>,
    id: &str,
) -> Result<(CatalogPlugin, DownloadEntry, bool), String> {
    let plugin = state
        .catalog
        .plugins
        .iter()
        .find(|p| p.id == id)
        .cloned()
        .ok_or_else(|| format!("Unbekanntes Plugin: {id}"))?;
    let os = current_os_key();
    let mut entry = plugin
        .download_for(os)
        .cloned()
        .ok_or_else(|| format!("Kein Download für OS '{os}' verfügbar: {}", plugin.name))?;

    let mut is_override = false;
    if let Some(url) = overrides.get(id) {
        let url = url.trim();
        if !url.is_empty() {
            if !url.starts_with("https://") {
                return Err(format!("Override-URL nur HTTPS erlaubt: {url}"));
            }
            reqwest::Url::parse(url).map_err(|e| format!("Override-URL ungültig: {e}"))?;
            entry.url = url.to_string();
            is_override = true;
        }
    }

    if !entry.url.starts_with("https://") {
        return Err(format!("Nur HTTPS-Downloads erlaubt: {}", entry.url));
    }
    // Katalog-URLs müssen in der Allowlist liegen; Overrides dürfen Fremd-URLs
    // (dann mit Warnhinweis im Frontend, Spec §11).
    if !is_override && !is_allowed_host(&entry.url) {
        return Err(format!(
            "URL nicht in der Allowlist (analogobsession.com): {}",
            entry.url
        ));
    }
    Ok((plugin, entry, is_override))
}

async fn download(
    app: Option<&AppHandle>,
    client: &reqwest::Client,
    url: &str,
    dest: &Path,
    id: &str,
) -> Result<(), String> {
    if let Some(p) = dest.parent() {
        tokio::fs::create_dir_all(p)
            .await
            .map_err(|e| format!("Cache-Ordner nicht erstellbar: {e}"))?;
    }
    let resp = client
        .get(url)
        .send()
        .await
        .map_err(|e| format!("Download fehlgeschlagen ({url}): {e}"))?;
    let status = resp.status();
    if !status.is_success() {
        return Err(format!("Download fehlgeschlagen: HTTP {status} für {url}"));
    }
    let total = resp.content_length();
    let mut file = tokio::fs::File::create(dest)
        .await
        .map_err(|e| format!("Zieldatei nicht erstellbar ({}): {e}", dest.display()))?;
    let mut stream = resp.bytes_stream();
    let mut done: u64 = 0;
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|e| format!("Download abgebrochen: {e}"))?;
        file.write_all(&chunk)
            .await
            .map_err(|e| format!("Schreibfehler beim Download: {e}"))?;
        done += chunk.len() as u64;
        if let Some(percent) = total.and_then(|t| (done * 100).checked_div(t)) {
            emit(app, id, "download", percent as i64);
        }
    }
    file.flush()
        .await
        .map_err(|e| format!("Download-Abschluss fehlgeschlagen: {e}"))?;
    Ok(())
}

fn extract_zip(zip_path: &Path, dest: &Path) -> Result<(), String> {
    let file = std::fs::File::open(zip_path)
        .map_err(|e| format!("ZIP nicht lesbar ({}): {e}", zip_path.display()))?;
    let mut archive =
        zip::ZipArchive::new(file).map_err(|e| format!("ZIP korrupt: {e}"))?;
    std::fs::create_dir_all(dest).map_err(|e| format!("Temp-Ordner nicht erstellbar: {e}"))?;
    for i in 0..archive.len() {
        let mut f = archive
            .by_index(i)
            .map_err(|e| format!("ZIP-Eintrag defekt: {e}"))?;
        let Some(rel) = f.enclosed_name() else { continue };
        if rel.to_string_lossy().contains("__MACOSX") {
            continue;
        }
        let out = dest.join(rel);
        if f.is_dir() {
            std::fs::create_dir_all(&out).map_err(|e| format!("Entpacken fehlgeschlagen: {e}"))?;
        } else {
            if let Some(p) = out.parent() {
                std::fs::create_dir_all(p).map_err(|e| format!("Entpacken fehlgeschlagen: {e}"))?;
            }
            let mut w = std::fs::File::create(&out)
                .map_err(|e| format!("Entpacken fehlgeschlagen: {e}"))?;
            std::io::copy(&mut f, &mut w)
                .map_err(|e| format!("Entpacken fehlgeschlagen: {e}"))?;
        }
    }
    Ok(())
}

fn copy_recursive(src: &Path, dst: &Path) -> std::io::Result<()> {
    if src.is_dir() {
        std::fs::create_dir_all(dst)?;
        for entry in std::fs::read_dir(src)? {
            let entry = entry?;
            copy_recursive(&entry.path(), &dst.join(entry.file_name()))?;
        }
    } else {
        if let Some(p) = dst.parent() {
            std::fs::create_dir_all(p)?;
        }
        std::fs::copy(src, dst)?;
    }
    Ok(())
}

/// Sammelt alle Plugin-Dateien/Bundles (.component/.vst3/.aax) im entpackten Baum.
fn collect_plugin_files(root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        for entry in rd.flatten() {
            let p = entry.path();
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with("__MACOSX") || name.starts_with('.') {
                continue;
            }
            let ext = p
                .extension()
                .and_then(|x| x.to_str())
                .unwrap_or("")
                .to_lowercase();
            if matches!(ext.as_str(), "component" | "vst3" | "aax" | "aaxplugin") {
                out.push(p.clone());
            } else if p.is_dir() {
                stack.push(p);
            }
        }
    }
    out
}

async fn install_zip(
    app: &AppHandle,
    state: &Arc<AppState>,
    zip_path: &Path,
    id: &str,
) -> Result<(), String> {
    emit(Some(app), id, "extract", -1);
    let extract_dir = state
        .dirs
        .cache
        .join(format!("extract-{id}-{}", now_millis()));
    {
        let zip_path = zip_path.to_path_buf();
        let dest = extract_dir.clone();
        tokio::task::spawn_blocking(move || extract_zip(&zip_path, &dest))
            .await
            .map_err(|e| format!("Entpacken fehlgeschlagen (Task): {e}"))??;
    }

    let files = collect_plugin_files(&extract_dir);
    if files.is_empty() {
        let _ = std::fs::remove_dir_all(&extract_dir);
        return Err(
            "ZIP enthält keine Plugin-Dateien (.component/.vst3/.aax) — falsche Datei?".to_string(),
        );
    }

    emit(Some(app), id, "copy", 0);
    let mut admin_cmds: Vec<String> = Vec::new();
    let total = files.len();
    for (i, f) in files.iter().enumerate() {
        let ext = f
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_lowercase();
        let name = f
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        let (dest_dir, needs_admin) = match ext.as_str() {
            "component" => (crate::paths::install_dir(&state.dirs.au_user), false),
            "vst3" => (crate::paths::install_dir(&state.dirs.vst3_user), false),
            // AAX in Systempfad, inkl. Unterordner -> Admin (D6)
            "aax" | "aaxplugin" => (crate::paths::install_dir(&state.dirs.aax), true),
            _ => continue,
        };
        let dest = dest_dir.join(&name);
        if needs_admin {
            admin_cmds.push(format!("mkdir -p {}", sh_quote(&dest_dir)));
            admin_cmds.push(format!("rm -rf {}", sh_quote(&dest)));
            admin_cmds.push(format!("ditto {} {}", sh_quote(f), sh_quote(&dest)));
        } else {
            let src = f.clone();
            let dst = dest.clone();
            tokio::task::spawn_blocking(move || copy_recursive(&src, &dst))
                .await
                .map_err(|e| format!("Kopieren fehlgeschlagen (Task): {e}"))?
                .map_err(|e| format!("Kopieren fehlgeschlagen ({}): {e}", f.display()))?;
        }
        emit(Some(app), id, "copy", ((i + 1) * 100 / total) as i64);
    }
    if !admin_cmds.is_empty() {
        // Admin-Prompt via osascript (Spec §8.4)
        run_admin_async(admin_cmds).await?;
    }
    let _ = std::fs::remove_dir_all(&extract_dir);
    Ok(())
}

/// Admin-Skript aus async-Kontext non-blocking ausführen (spawn_blocking),
/// damit Watcher/Tokio-Runtime während des Admin-Prompts nicht verhungern.
async fn run_admin_async(cmds: Vec<String>) -> Result<(), String> {
    tokio::task::spawn_blocking(move || run_admin_script(&cmds))
        .await
        .map_err(|e| format!("Admin-Task fehlgeschlagen: {e}"))?
}

/// Startet den normalen macOS-Installer für ein PKG (D4, nicht silent).
/// `output()` statt `spawn()`, damit Fehler von `open` sichtbar werden.
async fn open_pkg(pkg: &Path) -> Result<(), String> {
    eprintln!("[ao-installer] starte Installer: {}", pkg.display());
    if cfg!(target_os = "macos") {
        let pkg = pkg.to_path_buf();
        let out = tokio::task::spawn_blocking(move || std::process::Command::new("open").arg(&pkg).output())
            .await
            .map_err(|e| format!("PKG-Installer konnte nicht gestartet werden: {e}"))?
            .map_err(|e| format!("PKG-Installer konnte nicht gestartet werden: {e}"))?;
        if !out.status.success() {
            return Err(format!(
                "PKG-Installer konnte nicht geöffnet werden: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            ));
        }
        Ok(())
    } else {
        crate::paths::spawn_open(&pkg.to_string_lossy())
    }
}

async fn install_pkg(app: &AppHandle, state: &Arc<AppState>, pkg_path: &Path, id: &str) -> Result<(), String> {
    // D4: normaler macOS-Installer, nicht silent
    emit(Some(app), id, "installer", -1);
    let pkg = pkg_path.to_path_buf();
    open_pkg(&pkg).await?;

    // WICHTIG: PKG erst löschen, NACHDEM der Installer es gelesen hat.
    // `open` reicht die Datei nur an LaunchServices durch — sofortiges Löschen
    // (wie früher) führte zu "Installer öffnet sich nicht".
    // Nach Schließen des Installers: PKG löschen + automatisch neu scannen (Spec §8.2)
    let app2 = app.clone();
    let state2 = state.clone();
    let pkg2 = pkg_path.to_path_buf();
    let id2 = id.to_string();
    tauri::async_runtime::spawn(async move {
        if cfg!(target_os = "macos") {
            let mut seen_installer = false;
            let mut waited = 0;
            loop {
                tokio::time::sleep(Duration::from_secs(2)).await;
                waited += 1;
                let running = tokio::process::Command::new("pgrep")
                    .args(["-x", "Installer"])
                    .output()
                    .await
                    .map(|o| o.status.success())
                    .unwrap_or(false);
                if running {
                    seen_installer = true;
                }
                if (seen_installer && !running) || (!seen_installer && waited > 150) || waited > 1800 {
                    break;
                }
            }
        }
        let _ = &pkg2; // Cache persistiert: PKG bleibt liegen
        eprintln!("[ao-installer] Installer geschlossen, rescan …");
        let _ = rescan_and_emit(&app2, &state2).await;
        // Erst JETZT ist die interaktive Installation wirklich fertig -> Fortschritt zurücksetzen
        let _ = app2.emit("action-complete", &id2);
    });
    Ok(())
}

/// Silent-Install eines PKG: `installer -pkg <pkg> -target /` mit Admin-Rechten
/// (osascript-Prompt, Spec §8.4-Mechanismus). Kein Installer-Fenster (Opt-in, D4 bleibt Standard).
async fn install_pkg_silent(app: Option<&AppHandle>, pkg_path: &Path, id: &str) -> Result<(), String> {
    emit(app, id, "install", 10);
    eprintln!("[ao-installer] silent install: {}", pkg_path.display());
    let cmd = format!("/usr/sbin/installer -pkg {} -target /", sh_quote(pkg_path));
    run_admin_async(vec![cmd]).await.map_err(|e| format!("Silent Install fehlgeschlagen: {e}"))?;
    emit(app, id, "install", 100);
    Ok(())
}

/// Resolve + Download eines Plugins (mit Fortschritts-Events). Räumt die Datei bei Fehler auf.
async fn prepare_download(
    app: Option<&AppHandle>,
    state: &AppState,
    overrides: &HashMap<String, String>,
    id: &str,
) -> Result<(DownloadEntry, PathBuf), String> {
    let (_plugin, entry, is_override) = resolve_download(state, overrides, id)?;
    if is_override && !is_allowed_host(&entry.url) {
        if let Some(app) = app {
            let _ = app.emit(
                "override-warning",
                serde_json::json!({ "id": id, "url": entry.url }),
            );
        }
    }
    let cache = state.dirs.cache.join("downloads");
    tokio::fs::create_dir_all(&cache)
        .await
        .map_err(|e| format!("Cache-Ordner nicht erstellbar: {e}"))?;
    let file_name = file_name_from_url(&entry.url).unwrap_or_else(|| format!("{id}.bin"));
    let dest = cache.join(&file_name);
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::limited(5))
        .build()
        .map_err(|e| format!("HTTP-Client nicht erstellbar: {e}"))?;

    // Download-Cache (persistiert zwischen Restarts): per HEAD content-length prüfen,
    // ob die Datei bereits vollständig im Cache liegt -> Download sparen.
    if let Ok(meta) = tokio::fs::metadata(&dest).await {
        let remote_len = client
            .head(&entry.url)
            .send()
            .await
            .ok()
            .filter(|r| r.status().is_success())
            .and_then(|r| r.content_length());
        if let Some(remote) = remote_len {
            if meta.len() == remote {
                eprintln!("[ao-installer] Cache-Treffer (HEAD {remote} Bytes): {}", dest.display());
                emit(app, id, "download", 100);
                return Ok((entry, dest));
            }
        }
    }

    emit(app, id, "download", 0);
    eprintln!("[ao-installer] Download {} -> {}", entry.url, dest.display());
    if let Err(e) = download(app, &client, &entry.url, &dest, id).await {
        let _ = tokio::fs::remove_file(&dest).await;
        return Err(e);
    }
    eprintln!("[ao-installer] Download fertig ({}), Typ={}", dest.display(), entry.kind);
    Ok((entry, dest))
}

pub async fn install_plugin(app: &AppHandle, state: &Arc<AppState>, id: &str) -> Result<(), String> {
    let _guard = state.action_lock.lock().await;
    let overrides = state.overrides.lock().await.clone();
    let (entry, dest) = prepare_download(Some(app), state, &overrides, id).await?;

    let mut wait_for_installer = false;
    match entry.kind.as_str() {
        "zip" => {
            install_zip(app, state, &dest, id).await?;
            // Cache persistiert: Datei bleibt liegen (nur bei Fehler löschen)
        }
        "pkg" => {
            let silent = state.settings.lock().await.silent_install;
            if silent {
                match install_pkg_silent(Some(app), &dest, id).await {
                    Ok(_) => {}
                    Err(e) => {
                        let _ = tokio::fs::remove_file(&dest).await;
                        return Err(e);
                    }
                }
            } else {
                // PKG NICHT hier löschen — der Watcher in install_pkg löscht es,
                // nachdem der macOS-Installer geschlossen wurde.
                if let Err(e) = install_pkg(app, state, &dest, id).await {
                    let _ = tokio::fs::remove_file(&dest).await;
                    return Err(e);
                }
                wait_for_installer = true;
            }
        }
        other => {
            let _ = tokio::fs::remove_file(&dest).await;
            return Err(format!("Unbekannter Download-Typ: {other}"));
        }
    }

    rescan_and_emit(app, state).await?;
    if !wait_for_installer {
        let _ = app.emit("action-complete", id);
    }
    Ok(())
}

/// Batch-Install (Auswahl): zweiphasig — erst ALLE Downloads (Balken 0->100 %),
/// dann ALLE Installationen (Balken reset auf 0 und pro Programm +1).
/// Alle Silent-PKGs laufen dabei in EINER Admin-Aufforderung (Touch-ID möglich).
pub async fn install_batch(app: &AppHandle, state: &Arc<AppState>, ids: Vec<String>, download_only: bool) -> Result<(), String> {
    let _guard = state.action_lock.lock().await;
    let overrides = state.overrides.lock().await.clone();
    let silent = state.settings.lock().await.silent_install && !download_only;
    let total = ids.len();
    let mut ok: Vec<String> = Vec::new();
    let mut failed: Vec<BatchError> = Vec::new();
    let mut interactive = false;

    // ---------- Phase 1: Downloads ----------
    let mut downloaded: Vec<(String, DownloadEntry, PathBuf)> = Vec::new();
    let mut dl = 0usize;
    emit_batch_progress(app, "download", 0, total, None);
    for id in &ids {
        match prepare_download(Some(app), state, &overrides, id).await {
            Ok((entry, dest)) => downloaded.push((id.clone(), entry, dest)),
            Err(e) => failed.push(BatchError { id: id.clone(), error: e }),
        }
        dl += 1;
        emit_batch_progress(app, "download", dl, total, Some(id));
    }

    // Download-Only: nur geladen, behalten, nicht installiert
    if download_only {
        for (id, _entry, _dest) in &downloaded {
            emit(Some(app), id, "download", 100);
            ok.push(id.clone());
        }
        emit_batch_progress(app, "download", total, total, None);
        for id in &ok {
            let _ = app.emit("action-complete", id);
        }
        let _ = app.emit("batch-complete", BatchComplete { kind: "download".to_string(), ok, failed });
        return Ok(());
    }

    // ---------- Phase 2: Installationen (Balken reset auf 0) ----------
    let mut pending_pkgs: Vec<(String, PathBuf)> = Vec::new();
    let mut done_in = 0usize;
    emit_batch_progress(app, "install", 0, total, None);
    for (id, entry, dest) in &downloaded {
        // Silent-PKGs werden erst im Admin-Lauf installiert -> zählen noch NICHT als done
        let is_pending_pkg = entry.kind == "pkg" && silent;
        match entry.kind.as_str() {
            "zip" => match install_zip(app, state, dest, id).await {
                Ok(_) => {
                    ok.push(id.clone());
                }
                Err(e) => {
                    failed.push(BatchError { id: id.clone(), error: e });
                    let _ = tokio::fs::remove_file(dest).await;
                }
            },
            "pkg" if silent => pending_pkgs.push((id.clone(), dest.clone())),
            "pkg" => {
                interactive = true;
                match install_pkg(app, state, dest, id).await {
                    Ok(_) => ok.push(id.clone()),
                    Err(e) => {
                        failed.push(BatchError { id: id.clone(), error: e });
                        let _ = tokio::fs::remove_file(dest).await;
                    }
                }
            }
            other => {
                failed.push(BatchError {
                    id: id.clone(),
                    error: format!("Unbekannter Download-Typ: {other}"),
                });
                let _ = tokio::fs::remove_file(dest).await;
            }
        }
        if !is_pending_pkg {
            done_in += 1;
        }
        emit_batch_progress(app, "install", done_in, total, Some(id));
    }

    // Alle Silent-PKGs in EINER Admin-Aufforderung; Skript schreibt pro PKG "i/n" in Progress-Datei
    if !pending_pkgs.is_empty() {
        let n = pending_pkgs.len();
        for (id, _) in &pending_pkgs {
            emit(Some(app), id, "install", 10);
        }
        eprintln!("[ao-installer] silent batch: {} PKGs in einer Admin-Aufforderung", n);

        let prog_file = state.dirs.cache.join("batch-progress.txt");
        let fail_file = state.dirs.cache.join("batch-failed.txt");
        let _ = std::fs::remove_file(&prog_file);
        let _ = std::fs::remove_file(&fail_file);

        let mut script = format!(
            "i=0\ntotal={n}\nrm -f {fail} {prog}\n",
            fail = sh_quote(&fail_file),
            prog = sh_quote(&prog_file)
        );
        for (id, p) in &pending_pkgs {
            script.push_str(&format!(
                "i=$((i+1)); if /usr/sbin/installer -pkg {pkg} -target /; then echo \"$i/$total ok:{id}\" > {prog}; else echo '{id}' >> {fail}; echo \"$i/$total fail:{id}\" > {prog}; fi\n",
                prog = sh_quote(&prog_file),
                pkg = sh_quote(p),
                id = id,
                fail = sh_quote(&fail_file)
            ));
        }

        // Watcher: Install-Fortschritt aus der Datei ans UI senden (Phase install, ab base_in)
        let app_w = app.clone();
        let prog_w = prog_file.clone();
        let base_in = done_in;
        let watcher = tauri::async_runtime::spawn(async move {
            loop {
                if let Ok(txt) = tokio::fs::read_to_string(&prog_w).await {
                    let t = txt.trim(); // "i/n ok:id" bzw. "i/n fail:id"
                    if let Some((count, rest)) = t.split_once(' ') {
                        if let Some((a, b)) = count.split_once('/') {
                            if let (Ok(i), Ok(_)) = (a.parse::<usize>(), b.parse::<usize>()) {
                                let cid = rest.split_once(':').map(|(_, c)| c.to_string());
                                if let Some(c) = &cid {
                                    // Pro-Plugin-Balken aktualisieren
                                    emit(Some(&app_w), c, "install", 100);
                                }
                                eprintln!("[ao-installer] batch watcher: {}/{}", base_in + i, total);
                                emit_batch_progress(&app_w, "install", base_in + i, total, cid.as_deref());
                            }
                        }
                    }
                }
                tokio::time::sleep(Duration::from_millis(400)).await;
            }
        });

        let run_res = run_admin_async(vec![script]).await;
        watcher.abort();

        let mut failed_ids: std::collections::HashSet<String> = Default::default();
        if let Ok(txt) = std::fs::read_to_string(&fail_file) {
            for line in txt.lines() {
                failed_ids.insert(line.trim().to_string());
            }
        }
        for (id, _p) in &pending_pkgs {
            let is_fail = match &run_res {
                Err(_) => true,
                Ok(_) => failed_ids.contains(id),
            };
            if is_fail {
                let msg = match &run_res {
                    Err(e) => format!("Silent Install fehlgeschlagen: {e}"),
                    Ok(_) => format!("Silent Install fehlgeschlagen: {id} (installer meldet Fehler)"),
                };
                failed.push(BatchError { id: id.clone(), error: msg });
            } else {
                emit(Some(app), id, "install", 100);
                ok.push(id.clone());
            }
            done_in += 1;
            emit_batch_progress(app, "install", done_in, total, None);
        }
        let _ = std::fs::remove_file(&prog_file);
        let _ = std::fs::remove_file(&fail_file);
    }

    emit_batch_progress(app, "install", total, total, None);
    rescan_and_emit(app, state).await?;
    {
        let failed_ids: Vec<&String> = failed.iter().map(|f| &f.id).collect();
        for id in ok.iter().chain(failed_ids) {
            let _ = app.emit("action-complete", id);
        }
    }
    let _ = interactive;
    let _ = app.emit(
        "batch-complete",
        BatchComplete {
            kind: if download_only { "download".to_string() } else { "install".to_string() },
            ok,
            failed,
        },
    );
    Ok(())
}

pub async fn rescan_inner(state: &Arc<AppState>) -> Result<Vec<PluginStatus>, String> {
    let dirs = state.dirs.clone();
    let catalog = state.catalog.clone();
    let statuses = tokio::task::spawn_blocking(move || scanner::scan(&dirs, &catalog))
        .await
        .map_err(|e| format!("Scan-Task fehlgeschlagen: {e}"))?;
    let at = now_millis();
    *state.last_scan.lock().await = Some(ScanOutcome {
        at,
        statuses: statuses.clone(),
    });
    Ok(statuses)
}

pub async fn rescan_and_emit(app: &AppHandle, state: &Arc<AppState>) -> Result<Vec<PluginStatus>, String> {
    let statuses = rescan_inner(state).await?;
    let at = state
        .last_scan
        .lock()
        .await
        .as_ref()
        .map(|s| s.at)
        .unwrap_or(0);
    let _ = app.emit("scan-complete", at);
    Ok(statuses)
}

/// Löscht die User-Dateien eines Plugins und hängt AAX/Systempfade an admin_cmds an.
/// Rückgabe: Ok(needs_admin)
async fn uninstall_one(
    app: Option<&AppHandle>,
    state: &Arc<AppState>,
    id: &str,
    admin_cmds: &mut Vec<String>,
) -> Result<bool, String> {
    let statuses = rescan_inner(state).await?;
    let status = statuses
        .iter()
        .find(|s| s.id == id)
        .cloned()
        .ok_or_else(|| format!("Unbekanntes Plugin: {id}"))?;
    if !status.installed {
        return Err(format!("Plugin ist nicht installiert: {id}"));
    }
    emit(app, id, "delete", 0);
    let mut needs_admin = false;
    let total = status.formats.len();
    for (i, f) in status.formats.iter().enumerate() {
        let path = PathBuf::from(&f.path);
        if crate::paths::is_system_path(&state.dirs, &path) {
            // Systempfad (AAX + /Library/... AU/VST3) -> Admin-Prompt (Spec §8.3)
            admin_cmds.push(format!("rm -rf {}", sh_quote(&path)));
            needs_admin = true;
        } else {
            let p = path.clone();
            let res = tokio::task::spawn_blocking(move || {
                if p.is_dir() {
                    std::fs::remove_dir_all(&p)
                } else {
                    std::fs::remove_file(&p)
                }
            })
            .await
            .map_err(|e| format!("Löschen fehlgeschlagen (Task): {e}"))?;
            match res {
                Ok(_) => {}
                // Permission denied (os error 13) -> doch über Admin-Prompt versuchen
                Err(e) if e.raw_os_error() == Some(13) => {
                    admin_cmds.push(format!("rm -rf {}", sh_quote(&path)));
                    needs_admin = true;
                }
                Err(e) => return Err(format!("Löschen fehlgeschlagen ({}): {e}", path.display())),
            }
        }
        emit(app, id, "delete", ((i + 1) * 90 / total) as i64); // 100 % erst nach Admin+Rescan
    }
    Ok(needs_admin)
}

pub async fn uninstall_plugin(app: &AppHandle, state: &Arc<AppState>, id: &str) -> Result<(), String> {
    let _guard = state.action_lock.lock().await;
    let mut admin_cmds: Vec<String> = Vec::new();
    uninstall_one(Some(app), state, id, &mut admin_cmds).await?;
    if !admin_cmds.is_empty() {
        run_admin_async(admin_cmds).await?;
    }
    // Kein Backup (D11); nur die gematchten Dateien wurden entfernt, nie ganze Ordner.
    emit(Some(app), id, "delete", 100);
    rescan_and_emit(app, state).await?;
    let _ = app.emit("action-complete", id);
    Ok(())
}

/// Batch-Uninstall: eine Admin-Aufforderung für ALLE AAX/Systempfade des Stapels.
pub async fn uninstall_batch(app: &AppHandle, state: &Arc<AppState>, ids: Vec<String>) -> Result<(), String> {
    let _guard = state.action_lock.lock().await;
    let mut ok: Vec<String> = Vec::new();
    let mut failed: Vec<BatchError> = Vec::new();
    let mut admin_cmds: Vec<String> = Vec::new();
    let mut admin_ids: Vec<String> = Vec::new();
    let total = ids.len();
    let mut done_count = 0usize;
    emit_batch_progress(app, "uninstall", 0, total, None);
    for id in &ids {
        match uninstall_one(Some(app), state, id, &mut admin_cmds).await {
            Ok(needs_admin) => {
                if needs_admin {
                    admin_ids.push(id.clone());
                }
                ok.push(id.clone());
            }
            Err(e) => failed.push(BatchError { id: id.clone(), error: e }),
        }
        done_count += 1;
        emit_batch_progress(app, "uninstall", done_count, total, Some(id));
    }
    if !admin_cmds.is_empty() {
        if let Err(e) = run_admin_async(admin_cmds).await {
            for id in admin_ids {
                ok.retain(|x| x != &id);
                failed.push(BatchError {
                    id,
                    error: format!("Admin-Aktion fehlgeschlagen: {e}"),
                });
            }
        }
    }
    emit_batch_progress(app, "uninstall", done_count, total, None);
    for id in &ok {
        emit(Some(app), id, "delete", 100);
    }
    rescan_and_emit(app, state).await?;
    {
        let failed_ids: Vec<&String> = failed.iter().map(|f| &f.id).collect();
        for id in ok.iter().chain(failed_ids) {
            let _ = app.emit("action-complete", id);
        }
    }
    let _ = app.emit(
        "batch-complete",
        BatchComplete {
            kind: "uninstall".to_string(),
            ok,
            failed,
        },
    );
    Ok(())
}


#[cfg(test)]
mod tests {
    /// Smoke-Test: reqwest (rustls, ohne Browser-UA) muss die echten AO-PKGs laden können.
    #[tokio::test]
    async fn reqwest_lädt_echtes_pkg_vom_ao_server() {
        let client = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::limited(5))
            .build()
            .expect("client");
        let resp = client
            .get("https://analogobsession.com/wp-content/uploads/2023/01/LALA_3.1.pkg")
            .send()
            .await
            .expect("GET muss durchgehen");
        assert!(resp.status().is_success(), "HTTP {}", resp.status());
        let len = resp.content_length().unwrap_or(0);
        assert!(len > 1_000_000, "content-length zu klein: {len}");
        // erste Bytes lesen: echtes PKG ist ein xar-Archiv ("xar!")
        let mut stream = resp.bytes_stream();
        use futures_util::StreamExt;
        let first = stream.next().await.expect("chunk").expect("chunk ok");
        assert_eq!(&first[..4], b"xar!", "kein xar/PKG: {:?}", &first[..16]);
    }
}

#[cfg(test)]
mod e2e_tests {
    use super::*;

    /// Ende-zu-Ende durch den App-Code: echtes PKG downloaden und per open_pkg starten.
    /// Räumt danach Installer-Prozess und Temp-Datei wieder auf.
    #[tokio::test]
    async fn download_und_open_pkg_end_to_end() {
        let dir = std::env::temp_dir().join(format!("ao-e2e-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let dest = dir.join("LALA_3.1.pkg");
        let client = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::limited(5))
            .build()
            .unwrap();
        download(None, &client, "https://analogobsession.com/wp-content/uploads/2023/01/LALA_3.1.pkg", &dest, "lala")
            .await
            .expect("Download muss klappen");
        assert!(dest.metadata().unwrap().len() > 1_000_000);

        open_pkg(&dest).await.expect("open_pkg muss klappen");

        let mut appeared = false;
        for _ in 0..12 {
            tokio::time::sleep(Duration::from_millis(500)).await;
            let running = tokio::process::Command::new("pgrep")
                .args(["-x", "Installer"])
                .output()
                .await
                .map(|o| o.status.success())
                .unwrap_or(false);
            if running {
                appeared = true;
                break;
            }
        }
        let _ = tokio::process::Command::new("pkill").args(["-x", "Installer"]).output().await;
        let _ = tokio::fs::remove_dir_all(&dir).await;
        assert!(appeared, "macOS-Installer-Prozess ist nicht erschienen");
    }
}
