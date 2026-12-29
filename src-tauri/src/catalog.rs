//! Laden und Validieren von catalog.json (Spec §5) + URL-Overrides (D7).

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Catalog {
    pub schema_version: u32,
    pub source: String,
    pub last_updated: String,
    pub plugins: Vec<CatalogPlugin>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogPlugin {
    pub id: String,
    pub name: String,
    pub category: String,
    pub description_key: String,
    #[serde(default)]
    pub image: Option<String>,
    pub downloads: Downloads,
    pub detect: Detect,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Downloads {
    pub mac: Option<DownloadEntry>,
    pub windows: Option<DownloadEntry>,
    pub linux: Option<DownloadEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadEntry {
    pub url: String,
    #[serde(rename = "type")]
    pub kind: String, // "zip" | "pkg"
    pub formats: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Detect {
    pub au: Option<String>,
    pub vst3: Option<String>,
    pub aax: Option<String>,
}

impl CatalogPlugin {
    pub fn download_for(&self, os: &str) -> Option<&DownloadEntry> {
        match os {
            "mac" => self.downloads.mac.as_ref(),
            "windows" => self.downloads.windows.as_ref(),
            "linux" => self.downloads.linux.as_ref(),
            _ => None,
        }
    }
}

fn is_allowed_host(url: &str) -> bool {
    match reqwest::Url::parse(url) {
        Ok(u) => match u.host_str() {
            Some(h) => h == "analogobsession.com" || h.ends_with(".analogobsession.com"),
            None => false,
        },
        Err(_) => false,
    }
}

/// Katalog wird zur Compile-Zeit eingebettet, damit die App auch offline
/// vollständig nutzbar ist (Spec §12).
pub fn load_catalog() -> Result<Catalog, String> {
    let raw = include_str!("../../src/catalog/catalog.json");
    let catalog: Catalog =
        serde_json::from_str(raw).map_err(|e| format!("catalog.json ungültig: {e}"))?;
    if catalog.schema_version != 1 {
        return Err(format!(
            "Nicht unterstützte schemaVersion: {}",
            catalog.schema_version
        ));
    }
    let mut seen = std::collections::HashSet::new();
    for p in &catalog.plugins {
        if p.id.trim().is_empty() {
            return Err("Plugin ohne id in catalog.json".into());
        }
        if !seen.insert(p.id.clone()) {
            return Err(format!("Doppelte Plugin-id in catalog.json: {}", p.id));
        }
        if p.detect.au.is_none() && p.detect.vst3.is_none() && p.detect.aax.is_none() {
            return Err(format!(
                "Plugin {} hat keine detect-Muster",
                p.id
            ));
        }
        for entry in [&p.downloads.mac, &p.downloads.windows, &p.downloads.linux]
            .into_iter()
            .flatten()
        {
            if !entry.url.starts_with("https://") {
                return Err(format!(
                    "Katalog-URL muss HTTPS sein ({}): {}",
                    p.id, entry.url
                ));
            }
            if !is_allowed_host(&entry.url) {
                return Err(format!(
                    "Katalog-URL nicht in der Allowlist analogobsession.com ({}): {}",
                    p.id, entry.url
                ));
            }
            if entry.kind != "zip" && entry.kind != "pkg" {
                return Err(format!(
                    "Unbekannter Download-Typ '{}' bei {}",
                    entry.kind, p.id
                ));
            }
        }
    }
    Ok(catalog)
}
