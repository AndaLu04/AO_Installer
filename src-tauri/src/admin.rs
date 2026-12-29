//! Admin-Rechte auf macOS via osascript "with administrator privileges" (Spec §8.4, D6).

use std::path::Path;
use std::process::Command;

/// Pfad für die Übergabe an /bin/sh sicher in einfache Anführungszeichen setzen.
/// Einzelne Quotes werden als '\'' escapt — sonst Shell-Injection über Dateinamen möglich.
pub fn sh_quote(p: &Path) -> String {
    let s = p.display().to_string();
    format!("'{}'", s.replace('\'', "'\\''"))
}

/// Führt die übergebenen Shell-Zeilen mit Admin-Rechten aus.
/// Wirft einen verständlichen Fehler, wenn der Nutzer den Dialog abbricht (Spec F13).
pub fn run_admin_script(lines: &[String]) -> Result<(), String> {
    if !cfg!(target_os = "macos") {
        return Err("Admin-Prompt wird aktuell nur auf macOS unterstützt.".to_string());
    }
    let tmp = std::env::temp_dir().join(format!(
        "ao-admin-{}-{}-{}.sh",
        std::process::id(),
        lines.len(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0)
    ));
    let body = format!("#!/bin/sh\nset -e\n{}\n", lines.join("\n"));
    std::fs::write(&tmp, body).map_err(|e| format!("Temp-Skript nicht schreibbar: {e}"))?;

    // Der Pfad enthält weder Leerzeichen noch Quotes, damit ist die Übergabe an osascript sicher.
    let script = format!(
        "do shell script \"/bin/sh {}\" with administrator privileges",
        tmp.display()
    );
    let output = Command::new("osascript").arg("-e").arg(&script).output();
    let _ = std::fs::remove_file(&tmp);

    match output {
        Ok(o) if o.status.success() => Ok(()),
        Ok(o) => {
            let err = String::from_utf8_lossy(&o.stderr);
            if err.contains("-128") || err.to_lowercase().contains("user canceled") {
                Err("Admin-Rechte wurden verweigert (Dialog abgebrochen).".to_string())
            } else {
                Err(format!("Admin-Aktion fehlgeschlagen: {}", err.trim()))
            }
        }
        Err(e) => Err(format!("osascript nicht ausführbar: {e}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn sh_quote_escaped_quotes_im_dateinamen() {
        // Dateiname mit einfachem Quote darf die Shell nicht aufbrechen
        let q = sh_quote(Path::new("/tmp/evil'.component"));
        assert_eq!(q, "'/tmp/evil'\\''.component'");
        // normales Beispiel
        assert_eq!(sh_quote(Path::new("/Library/Application Support/Avid/Audio/Plug-Ins")),
                   "'/Library/Application Support/Avid/Audio/Plug-Ins'");
    }
}
