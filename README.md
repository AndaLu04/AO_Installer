# AO Installer

Graphical installer for the free plugins by **Analog Obsession**
([analogobsession.com](https://analogobsession.com/),
[Patreon](https://www.patreon.com/cw/analogobsession)).

See all plugins in one place, install/uninstall with one click — with detection of
what is already installed (AU / VST3 / AAX), version display, search & filter,
multi-select, silent install (PKG), and a persistent download cache.

- **Tech stack:** Tauri 2.x (Rust) + Svelte/Vite (TypeScript); target platform macOS (Apple Silicon & Intel), Windows/Linux architecturally prepared
- **Dev:** `npm install && npm run tauri dev`
- **Build:** `npm run tauri build` → bundle in `src-tauri/target/release/bundle/`
- **Checks & tests:** `npm run check`, `cargo test`, `cargo clippy`

## Legal notes

- **Unofficial project.** This app is an unofficial tool and is **not affiliated with, endorsed, or sponsored by Analog Obsession**.
- **"Analog Obsession" and all plugin names are trademarks of their respective owner.** All rights to the plugins remain with the creator — this repository does **not** contain, host, or distribute any plugin files, code, or artwork. The app only links to and downloads the official installers from `analogobsession.com` / the creator's Patreon.
- The plugin catalog (`src/catalog/catalog.json`) contains only factual data (names, categories, public download URLs). Plugin images referenced in the catalog remain the property of Analog Obsession and are loaded from their servers at runtime.
- The app code in this repository is licensed under the **MIT License** (see [LICENSE](LICENSE)).
- Plugins you install through this app are subject to the creator's own terms — please support Analog Obsession on [Patreon](https://www.patreon.com/cw/analogobsession) for his great work.

## Features

- 80+ curated AO plugins from `src/catalog/catalog.json` (real download URLs from `analogobsession.com`), per-plugin manual URL override possible
- ZIP installs fully automatic (extract + copy into an `…/AnalogObsession/` subfolder); PKG either interactive (macOS Installer) or **silent** (`installer -target /`, one admin prompt per batch, Touch ID possible)
- Uninstall deletes **only the detected plugin files** (never whole folders); system paths / AAX via admin prompt
- Progress per plugin and per batch (download and install phases separated)
- Persistent download cache (repeat downloads are checked via HEAD and skipped)
- German/English switchable at runtime; creator links (Patreon/website) as popup and in the footer
- HTTPS-only downloads; catalog restricted to `analogobsession.com` (allowlist), foreign URLs only with a warning; minimal Tauri capabilities; no telemetry

## ⚠️ Disclosure: Generative AI

This project was developed with the assistance of **generative AI** (Mistral Vibe / Mistral models) — used for scaffolding, implementation, and refactoring of the app code. All AI-generated code was reviewed, tested, and audited by a human before release (`cargo test`, `cargo clippy`, `svelte-check`, manual end-to-end tests on macOS, plus a security review of all file/system operations). The app contains **no AI-generated runtime components** — AI was a development tool only, not shipped in the binary. Use at your own risk; see the disclaimer below.

## Security

- Downloads only over HTTPS; catalog restricted to `analogobsession.com`; user URL overrides only HTTPS and shown with a warning
- ZIP extraction uses safe path handling (no zip-slip); shell arguments are strictly quoted/escaped; admin actions only via the macOS system prompt (`osascript … with administrator privileges`)
- `open_folder` / `open_external_url` commands validate paths / URL schemes
- No telemetry, no tracking, no external servers except the official plugin downloads

## Disclaimer

Use at your own risk. The software is provided "as is", without warranty of any kind (see [LICENSE](LICENSE)). The authors are not liable for any data loss or damage; installing/uninstalling plugins modifies your audio plugin folders — the app only ever deletes files it positively identified as belonging to a catalog plugin.
