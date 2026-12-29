# SPEC — AO Installer

**Spec-Driven Development, Phase 1: Spezifikation**
Version: 1.0 | Datum: 2026-12-28 | Status: Entwurf zur Freigabe

Grafischer Installer für die kostenlosen Plugins von [Analog Obsession](https://analogobsession.com/).

---

## 1. Vision

Eine simple Desktop-App, mit der man alle Analog-Obsession-Plugins an einem Ort sieht,
mit einem Klick installiert und wieder deinstalliert — ohne manuelles Suchen auf Patreon,
 ohne Entpacken von ZIPs, ohne Rätselraten, welches Plugin schon installiert ist.

---

## 2. Decision Log (alle bestätigten Entscheidungen)

| # | Entscheidung | Festlegung |
|---|--------------|------------|
| D1 | Tech-Stack | **Tauri 2.x** (Backend: **Rust**), Frontend: **Svelte + Vite** |
| D2 | Download-Quelle | **Vollautomatisch** von `analogobsession.com` (direkte `wp-content/uploads/...`-Links, HTTPS) |
| D3 | ZIP-Dateien | **Automatisch**: App lädt ZIP, entpackt, kopiert Plugin-Dateien in die Zielordner |
| D4 | PKG-Dateien | App lädt PKG und startet den **normalen macOS-Installer** (`open` → Installer.app, nicht silent). Der Nutzer klickt sich durch den Installer. Danach Rescan. |
| D5 | Plugin-Formate | **AU + VST3 + AAX** |
| D6 | Installationsziel macOS | AU/VST3 in **User-Ordner** (`~/Library/Audio/Plug-Ins/...`, kein Admin nötig); **AAX in Systempfad** `/Library/Application Support/Avid/Audio/Plug-Ins` mit **Admin-Prompt** |
| D7 | Plugin-Katalog | **Kuratierte `catalog.json`** im Projekt + pro Plugin **manuelle URL-Override** durch den Nutzer |
| D8 | Sprache | **Deutsch + Englisch**, in der App umschaltbar |
| D9 | Extras | **„Alle installieren“ / „Alle deinstallieren“** (Batch) + **Versionsanzeige** der installierten Plugins |
| D10 | Plattformen | **macOS ist Pflicht** (vollständig funktionsfähig). Windows/Linux **optional**: Architektur und Pfade werden plattformübergreifend vorbereitet, Implementierung Mac-first |
| D11 | Backup vor Deinstallation | **Nein** (nicht gewählt) |
| D12 | Update-Hinweis für Plugins | **Nein** (nicht gewählt) |

---

## 3. Plattformen & Systemvoraussetzungen

- **Pflicht:** macOS (Apple Silicon & Intel). Metal-fähige GPU (Voraussetzung der AO-Plugins selbst, nicht der App).
- **Optional (architektonisch vorbereitet):** Windows 10/11, Linux. Im Rust-Backend werden alle Pfade über `cfg!(target_os)` gekapselt, sodass Windows/Linux später ohne Architekturänderung ergänzt werden können.
- Die App läuft lokal, benötigt Netzwerk nur für Downloads.

---

## 4. Tech-Stack & Architektur

```
AO_Installer/
├── SPEC.md                     ← dieses Dokument
├── package.json                ← Frontend-Deps (Svelte, Vite, Tauri CLI)
├── vite.config.ts
├── svelte.config.js
├── src/                        ← Frontend (Svelte + TypeScript)
│   ├── main.ts
│   ├── App.svelte              ← Hauptfenster
│   ├── lib/
│   │   ├── PluginList.svelte
│   │   ├── PluginCard.svelte
│   │   ├── SettingsDialog.svelte
│   │   └── i18n.ts
│   ├── i18n/
│   │   ├── de.json
│   │   └── en.json
│   └── catalog/
│       └── catalog.json        ← kuratierte Plugin-Liste (siehe §5)
└── src-tauri/                  ← Rust-Backend
    ├── Cargo.toml
    ├── tauri.conf.json
    ├── capabilities/default.json
    └── src/
        ├── main.rs
        ├── catalog.rs          ← Laden/Validieren von catalog.json + URL-Overrides
        ├── scanner.rs          ← Erkennung installierter Plugins (Ordner-Scan)
        ├── installer.rs        ← Download, ZIP-Entpacken, Kopieren, PKG starten
        ├── paths.rs            ← plattformspezifische Plugin-Pfade (cfg!(target_os))
        └── admin.rs            ← Admin-Rechte via osascript für AAX/Systempfade
```

- **Tauri 2.x**: IPC zwischen Svelte-Frontend und Rust-Backend via `invoke`.
- **Capabilities** (tauri.conf.json / capabilities): minimal — `http` nur für Allowlist-Domain, `fs` nur für Plugin-Ordner und App-Cache, `shell` nur für `open` (PKG-Installer) und `installer`.
- **Kein Framework im Backend**, keine externen Server — alles lokal.

---

## 5. Datenmodell: `catalog.json`

Die App kennt alle Plugins ausschließlich aus dieser Datei (plus Nutzer-Overrides).

```json
{
  "schemaVersion": 1,
  "source": "https://analogobsession.com",
  "lastUpdated": "2026-12-28",
  "plugins": [
    {
      "id": "lala",
      "name": "LALA",
      "category": "Compressor / Limiter",
      "descriptionKey": "plugins.lala.description",
      "downloads": {
        "mac":     { "url": "https://analogobsession.com/wp-content/uploads/2026/01/LALA_2.5_MAC.zip", "type": "zip", "formats": ["AU", "VST3", "AAX"] },
        "windows": { "url": "https://analogobsession.com/wp-content/uploads/2026/01/LALA_2.5_WIN.zip", "type": "zip", "formats": ["VST3", "AAX"] },
        "linux": null
      },
      "detect": {
        "au":   "LALA.component",
        "vst3": "LALA.vst3",
        "aax":  "LALA.aax"
      }
    }
  ]
}
```

- `downloads.<os>.type`: `zip` (automatisch installierbar) oder `pkg` (App startet normalen Installer).
- `detect`: Dateinamen, anhand derer die App im Ordner-Scan erkennt, ob das Plugin installiert ist (pro Format).
- **URL-Override**: Der Nutzer kann pro Plugin eine eigene URL speichern (persistiert im App-Config-Ordner, z. B. `urlOverrides.json`). Override hat Vorrang vor `catalog.json`.

---

## 6. Plugin-Erkennung („Installiert / Nicht installiert“)

 Beim Start und nach jeder Aktion scannt das Backend die Plugin-Ordner und matcht Dateinamen gegen `detect` aus dem Katalog.

**Scan-Pfade macOS:**

| Format | User-Pfad (kein Admin) | System-Pfad (Admin) |
|--------|------------------------|---------------------|
| AU | `~/Library/Audio/Plug-Ins/Components` | `/Library/Audio/Plug-Ins/Components` |
| VST3 | `~/Library/Audio/Plug-Ins/VST3` | `/Library/Audio/Plug-Ins/VST3` |
| AAX | — (nicht unterstützt von Pro Tools) | `/Library/Application Support/Avid/Audio/Plug-Ins` |

**Scan-Pfade Windows (vorbereitet, Phase „optional“):**

| Format | Pfade |
|--------|-------|
| VST3 | `%COMMONPROGRAMFILES%\VST3`, `%APPDATA%\VST3` |
| AAX | `%COMMONPROGRAMFILES%\Avid\Audio\Plug-Ins` |

**Scan-Pfade Linux (vorbereitet):** `~/.vst3`, `~/.clap`, `/usr/lib/vst3`, …

- Ein Plugin gilt als **„installiert“**, wenn mindestens eines seiner `detect`-Muster in einem der Scan-Pfade gefunden wird.
- Pro erkanntem Format wird ein Badge angezeigt (AU / VST3 / AAX).
- **Es gibt keine separate „Installierte“-Liste** — eine zentrale Liste, Status ist eine Eigenschaft jedes Eintrags.

---

## 7. Funktionale Anforderungen (testbar)

| ID | Anforderung | Abnahmekriterium |
|----|-------------|------------------|
| F1 | Zentraler Pluginbrowser zeigt alle Plugins aus `catalog.json` | Liste rendert vollständig, auch offline |
| F2 | Pro Plugin: Name, Kategorie, Beschreibung (i18n), Status, erkannte Formate, Version | Alle Felder sichtbar und korrekt |
| F3 | Suche (Freitext über Name/Kategorie/Beschreibung) | Filtert live während des Tippens |
| F4 | Filter-Dropdown: Alle / Installiert / Nicht installiert / pro Kategorie | Korrekte Teilmenge wird angezeigt |
| F5 | Installieren per Klick (ZIP: automatisch; PKG: normaler Installer startet) | Status wechselt nach erfolgreichem Vorgang auf „Installiert“ |
| F6 | Deinstallieren per Klick | Plugin-Dateien werden aus den Scan-Pfaden entfernt, Status wechselt auf „Nicht installiert“ |
| F7 | „Alle installieren“ / „Alle deinstallieren“ (Batch, sequentiell mit Fortschritt) | Alle zutreffenden Plugins werden abgearbeitet, Fortschritt sichtbar |
| F8 | Versionsanzeige des installierten Plugins | Version aus `Info.plist` (CFBundleShortVersionString) von `.component`/`.vst3`, Fallback: Dateiname |
| F9 | Manuelle Download-URL pro Plugin hinterlegen (Override) | Override wird gespeichert, persistiert über Neustart, hat Vorrang vor Katalog |
| F10 | Sprachumschaltung Deutsch ↔ Englisch zur Laufzeit | Alle UI-Texte + Beschreibungen wechseln sofort, Auswahl persistiert |
| F11 | Fortschrittsanzeige pro Plugin (Download % + Phase: Laden/Entpacken/Kopieren/Installer) | Fortschrittsbalken während laufender Aktionen |
| F12 | „Neu scannen“-Button + automatischer Rescan nach Install/Deinstall | Status aktualisieren ohne Neustart |
| F13 | Fehlermeldungen verständlich (Download fehlgeschlagen, ZIP korrupt, Admin verweigert, Schreibfehler) mit Retry-Option | Jeder Fehlerzustand ist abgefangen und erklärend dargestellt |

---

## 8. Installations- & Deinstallationslogik

### 8.1 ZIP-Installation (automatisch, macOS)
1. Download nach `~/Library/Caches/com.ao-installer/downloads/` (nur HTTPS, nur Allowlist-Domain `analogobsession.com` — manuelle Overrides mit Warnhinweis).
2. ZIP in temporäres Verzeichnis entpacken.
3. Inhalt mappen:
   - `*.component` → `~/Library/Audio/Plug-Ins/Components/`
   - `*.vst3` → `~/Library/Audio/Plug-Ins/VST3/`
   - `*.aax` → `/Library/Application Support/Avid/Audio/Plug-Ins/` (**Admin-Prompt** via `osascript … with administrator privileges`)
4. Ordner anlegen, falls nicht vorhanden. Temp-Dateien und Download-ZIP nach Erfolg löschen.
5. Rescan → Status aktualisieren.

### 8.2 PKG-Installation (macOS)
1. Download wie oben.
2. App startet den PKG mit `open <datei.pkg>` → normaler Installer.app-Dialog, **nicht silent** (D4).
3. Nutzer führt den Installer manuell durch.
4. App scannt automatisch nach Schließen des Installers und bietet "manuell Scannen" an → Status aktualisieren.

### 8.3 Deinstallation
- Gefundene Plugin-Dateien des Plugins löschen — nur die Dateien, die per `detect` gematcht wurden, **nie ganze Ordner**.
- User-Pfade: ohne Admin-Rechte.
- System-Pfade / AAX: mit Admin-Prompt.
- Kein Backup (D11).

### 8.4 Rechte-Matrix

| Aktion | Admin nötig? |
|--------|--------------|
| AU/VST3 in User-Ordner installieren/deinstallieren | Nein |
| AAX in Systempfad installieren/deinstallieren | Ja (macOS Admin-Prompt) |
| PKG-Installer starten | Nein (Installer fragt selbst, wenn nötig) |

---

## 9. UI-Spezifikation (einfach, nativ)

**Hauptfenster:**

- **Header:** App-Titel „AO Installer“, Suchfeld, Filter-Dropdown (Alle/Installiert/Nicht installiert/Kategorien), Sprachumschalter (DE | EN), Buttons „Alle installieren“ / „Alle deinstallieren“.
- **Plugin-Liste:** pro Plugin eine Karte/Zeile:
  - Name (fett), Kategorie-Chip, Beschreibung
  - Status-Badge: grün „Installiert“ / grau „Nicht installiert“ (+ erkannte Formate als kleine Badges: AU, VST3, AAX)
  - Version (installiert) rechts oder unter dem Namen
  - Aktions-Button: „Installieren“ / „Deinstallieren“ / „Erneut laden“; Zahnrad-Icon für manuelle URL
  - Fortschrittsbalken bei laufendem Download/Vorgang
- **Footer:** „X von Y installiert“, Zeitpunkt des letzten Scans, Button „Neu scannen“.
- **Settings-Dialog:** manuelle URLs bearbeiten, Plugin-Pfade anzeigen, Download-Cache leeren, Sprache.

**Zustände:** leer (keine Treffer), laden, Fehler (mit Retry), Fortschritt.

---

## 10. Internationalisierung (i18n)

- Dateien: `src/i18n/de.json`, `src/i18n/en.json`.
- Alle UI-Strings und Plugin-Beschreibungen über Keys (`descriptionKey` in catalog.json → `plugins.<id>.description` in den Sprachdateien).
- Umschaltung zur Laufzeit, Persistenz im App-Config.

---

## 11. Sicherheit & Datenschutz

- Downloads nur per **HTTPS**; Katalog-URLs nur von Allowlist `analogobsession.com`; manuelle Override-URLs nur mit sichtbarem Warnhinweis.
- Downloads landen im App-Cache und werden nach der Installation gelöscht; „Cache leeren“ im Settings.
- Keine Telemetrie, kein Tracking, keine externen Server außer den Plugin-Downloads.
- Tauri-Capabilities minimal halten (siehe §4).
- PKG wird nie silent ausgeführt; der Nutzer sieht jeden Installationsschritt.

---

## 12. Nicht-funktionale Anforderungen

- Startzeit < 2 s; Liste mit ~100 Plugins flüssig scrollbar.
- Schlank (Tauri-Vorteil), geringer RAM-Verbrauch.
- Offline nutzbar: Katalog und UI ohne Netzwerk; nur Download/Installation braucht Netz.
- App ist „simple“: keine verschachtelten Menüs, eine Ebene, klare Buttons.

---

## 13. Phasen & Abnahme

- **Phase 1 (dieses Dokument):** SPEC.md — Freigabe durch den Nutzer.
- **Phase 2:** Implementierung der App selbstständig aus diesem Dokument heraus. Abnahme: alle Anforderungen F1–F13 erfüllt und auf macOS demonstriert.

---

## 14. Offene Punkte (bewusst nicht entschieden)

- Windows/Linux-Implementierung (erst nach macOS-Fertigstellung, Architektur ist vorbereitet).
- CLAP/VST2-Support (AO liefert aktuell keins — Scan könnte später ergänzt werden).
- App-Auto-Update (Tauri Updater) und Code-Signing/Notarization für die Verteilung.
- Ob `catalog.json` manuell gepflegt oder halbautomatisch von der AO-Website aktualisiert wird.
