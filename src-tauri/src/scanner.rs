//! Erkennung installierter Plugins per Ordner-Scan (Spec §6, F8).

use crate::catalog::{Catalog, CatalogPlugin};
use crate::paths::{install_dir, PluginDirs};
use serde::Serialize;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FormatHit {
    pub format: String, // "AU" | "VST3" | "AAX"
    pub path: String,
    pub version: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginStatus {
    pub id: String,
    pub installed: bool,
    pub formats: Vec<FormatHit>,
    pub version: Option<String>,
}

/// Version aus der Info.plist eines .component/.vst3-Bundles (CFBundleShortVersionString).
fn read_plist_version(path: &Path) -> Option<String> {
    let plist_path = path.join("Contents/Info.plist");
    let value = plist::Value::from_file(&plist_path).ok()?;
    let dict = value.as_dictionary()?;
    dict.get("CFBundleShortVersionString")
        .and_then(|v| v.as_string())
        .map(|s| s.to_string())
}

fn find_in(candidates: &[&PathBuf], name: &str) -> Option<PathBuf> {
    for dir in candidates {
        let p = dir.join(name);
        if p.exists() {
            return Some(p);
        }
    }
    None
}

fn scan_plugin(dirs: &PluginDirs, p: &CatalogPlugin) -> PluginStatus {
    let mut formats: Vec<FormatHit> = Vec::new();

    // Reihenfolge: Unterordner AnalogObsession zuerst, dann Basisordner (Altbestand)
    let au_dirs = [install_dir(&dirs.au_user), dirs.au_user.clone(), install_dir(&dirs.au_system), dirs.au_system.clone()];
    let vst3_dirs = [install_dir(&dirs.vst3_user), dirs.vst3_user.clone(), install_dir(&dirs.vst3_system), dirs.vst3_system.clone()];
    let aax_dirs = [install_dir(&dirs.aax), dirs.aax.clone()];
    if let Some(name) = &p.detect.au {
        if let Some(path) = find_in(&au_dirs.iter().collect::<Vec<_>>(), name) {
            formats.push(FormatHit {
                format: "AU".to_string(),
                path: path.to_string_lossy().to_string(),
                version: read_plist_version(&path),
            });
        }
    }
    if let Some(name) = &p.detect.vst3 {
        if let Some(path) = find_in(&vst3_dirs.iter().collect::<Vec<_>>(), name) {
            formats.push(FormatHit {
                format: "VST3".to_string(),
                path: path.to_string_lossy().to_string(),
                version: read_plist_version(&path),
            });
        }
    }
    if let Some(name) = &p.detect.aax {
        if let Some(path) = find_in(&aax_dirs.iter().collect::<Vec<_>>(), name) {
            formats.push(FormatHit {
                format: "AAX".to_string(),
                path: path.to_string_lossy().to_string(),
                version: read_plist_version(&path),
            });
        }
    }

    let installed = !formats.is_empty();
    // F8: Version aus Info.plist, Fallback Dateiname
    let version = formats
        .iter()
        .find_map(|f| f.version.clone())
        .or_else(|| {
            formats.first().map(|f| {
                Path::new(&f.path)
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default()
            })
        });

    PluginStatus {
        id: p.id.clone(),
        installed,
        formats,
        version,
    }
}

pub fn scan(dirs: &PluginDirs, catalog: &Catalog) -> Vec<PluginStatus> {
    catalog
        .plugins
        .iter()
        .map(|p| scan_plugin(dirs, p))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::load_catalog;
    use crate::paths::PLUGIN_SUBFOLDER;
    use std::path::Path;

    fn test_dirs(root: &Path) -> PluginDirs {
        PluginDirs {
            subfolder: PLUGIN_SUBFOLDER.to_string(),
            au_user: root.join("au-user"),
            au_system: root.join("au-system"),
            vst3_user: root.join("vst3-user"),
            vst3_system: root.join("vst3-system"),
            aax: root.join("aax"),
            cache: root.join("cache"),
            config: root.join("config"),
        }
    }

    #[test]
    fn catalog_laedt_und_ist_valide() {
        let c = load_catalog().expect("catalog.json muss valide sein");
        assert!(c.plugins.len() >= 10);
        assert!(c.plugins.iter().any(|p| p.id == "lala"));
        for p in &c.plugins {
            assert!(p.download_for("mac").is_some(), "{} ohne mac-Download", p.id);
        }
    }

    #[test]
    fn scan_erkennt_installiertes_plugin_mit_version_aus_info_plist() {
        let root = std::env::temp_dir().join(format!("ao-scanner-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let dirs = test_dirs(&root);

        // Fake AU-Bundle mit Info.plist (Version 2.5)
        let bundle = install_dir(&dirs.au_user).join("LALA.component");
        std::fs::create_dir_all(bundle.join("Contents")).unwrap();
        std::fs::write(
            bundle.join("Contents/Info.plist"),
            r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict><key>CFBundleShortVersionString</key><string>2.5</string></dict></plist>"#,
        )
        .unwrap();
        // Fake VST3-Bundle ohne plist -> Fallback Dateiname
        std::fs::create_dir_all(dirs.vst3_user.join("LALA.vst3")).unwrap();

        let catalog = load_catalog().unwrap();
        let statuses = scan(&dirs, &catalog);

        let lala = statuses.iter().find(|s| s.id == "lala").unwrap();
        assert!(lala.installed);
        assert_eq!(lala.formats.len(), 2);
        assert!(lala.formats.iter().any(|f| f.format == "AU"));
        assert!(lala.formats.iter().any(|f| f.format == "VST3"));
        assert_eq!(lala.version.as_deref(), Some("2.5")); // F8: Info.plist gewinnt

        let fetish = statuses.iter().find(|s| s.id == "fetish").unwrap();
        assert!(!fetish.installed);
        assert!(fetish.formats.is_empty());

        let _ = std::fs::remove_dir_all(&root);
    }
}
