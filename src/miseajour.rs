// Recherche d'une nouvelle version : le résident lance `miseajour.ps1`, posé à côté de l'exe par l'installeur. Tout le reste
// (une fois par jour, fenêtre de confirmation, téléchargement, SHA-256) est dans le script : l'exe est près de son plafond
// de taille. Sans le script (case décochée, lancement depuis les sources), rien ne se passe.

use std::os::windows::process::CommandExt;
use std::time::Duration;

pub fn surveiller() {
    if crate::defaut::sans_registre() {
        return;
    }
    let Some(script) = std::env::current_exe().ok().and_then(|e| Some(e.parent()?.join("miseajour.ps1"))) else { return };
    let _ = std::thread::Builder::new().name("mise-a-jour".into()).stack_size(128 * 1024).spawn(move || {
        // Pas pendant l'ouverture de session
        std::thread::sleep(Duration::from_secs(120));
        loop {
            if script.is_file() {
                // `status` attend la fin : jamais deux fenêtres de confirmation
                let _ = std::process::Command::new("powershell.exe")
                    .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-WindowStyle", "Hidden", "-File"])
                    .arg(&script)
                    .creation_flags(crate::outils::SANS_CONSOLE)
                    .status();
            }
            std::thread::sleep(Duration::from_secs(6 * 3600));
        }
    });
}
