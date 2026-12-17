// Applis du Store (E5b) pour la page PROGRAMMES : les paquets Appx/MSIX de l'utilisateur, lus par `Get-AppxPackage`
// (PowerShell, ~0,5 s : toujours en fil de fond, jamais sur le fil d'interface) et retirés par `Remove-AppxPackage`.
// Aucune fonction Windows ni dépendance de plus : c'est un processus caché. La partie pure (analyse de la sortie, nom
// lisible, éditeur, avertissement « appli système ») est testée sans PowerShell.
// Frameworks, paquets de ressources et paquets non désinstallables sont écartés : on ne montre que ce qu'on peut retirer.
// Les applis de Microsoft ou de Windows se retirent aussi, mais l'auteur est prévenu avant (carte de confirmation).

use super::programmes::{Programme, Source};
use std::sync::Mutex;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};

/// La fenêtre reçoit ce message quand la liste des applis du Store est prête (`prendre()` la livre)
pub const WM_STORE: u32 = WM_APP + 64;

const SANS_CONSOLE: u32 = 0x0800_0000;

/// Script de lecture : une ligne par paquet, champs séparés par une tabulation
const SCRIPT_LISTE: &str = "[Console]::OutputEncoding=[Text.Encoding]::UTF8; Get-AppxPackage | Where-Object { -not $_.IsFramework -and -not $_.IsResourcePackage -and -not $_.NonRemovable } | ForEach-Object { ($_.Name,$_.PackageFullName,$_.Publisher,$_.Version,$_.SignatureKind,$_.InstallLocation) -join [char]9 }";

static LIVRAISON: Mutex<Option<Vec<Programme>>> = Mutex::new(None);

/// « CN=Microsoft Corporation, O=Microsoft Corporation, L=Redmond… » → « Microsoft Corporation »
pub fn editeur_lisible(sujet: &str) -> String {
    for morceau in sujet.split(',') {
        if let Some(v) = morceau.trim().strip_prefix("CN=") {
            return v.trim().trim_matches('"').to_string();
        }
    }
    String::new()
}

/// « Microsoft.WindowsCalculator » → « Windows Calculator » ; « 5319275A.WhatsAppDesktop » → « Whats App Desktop ».
/// Le nom d'affichage réel est une ressource du paquet que seul Windows sait résoudre : ce nom est une approximation
/// lisible, l'identifiant exact reste dans la carte de confirmation.
pub fn nom_lisible(nom: &str) -> String {
    let base = match nom.split_once('.') {
        Some((_, reste)) if !reste.is_empty() => reste,
        _ => nom,
    };
    let mut sortie = String::new();
    let mut precedent: Option<char> = None;
    for c in base.chars() {
        let separe = c == '.' || c == '_';
        if separe {
            sortie.push(' ');
        } else {
            if c.is_uppercase() && precedent.is_some_and(|p| p.is_lowercase() || p.is_ascii_digit()) {
                sortie.push(' ');
            }
            sortie.push(c);
        }
        precedent = Some(c);
    }
    sortie.trim().to_string()
}

/// Un nom de paquet complet ne contient que lettres, chiffres, « . _ ~ - » : tout autre caractère est refusé, ce qui
/// ferme la porte à une injection dans la commande de désinstallation.
pub fn nom_complet_valide(s: &str) -> bool {
    !s.is_empty() && s.len() < 260 && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '~' | '-'))
}

/// Appli de Windows ou de Microsoft : à retirer en connaissance de cause (certaines sont réclamées par le système)
pub fn est_systeme(editeur: &str, signature: &str, emplacement: &str) -> bool {
    signature.eq_ignore_ascii_case("System")
        || editeur.to_ascii_lowercase().contains("microsoft")
        || emplacement.to_ascii_lowercase().replace('/', "\\").starts_with(r"c:\windows\")
}

/// Une ligne de la sortie du script → un programme du Store, ou `None` (ligne mal formée, nom refusé)
pub fn analyser_ligne(ligne: &str) -> Option<Programme> {
    let c: Vec<&str> = ligne.trim_end_matches(['\r', '\n']).split('\t').collect();
    if c.len() < 6 {
        return None;
    }
    let (nom, complet, sujet, version, signature, emplacement) = (c[0].trim(), c[1].trim(), c[2], c[3].trim(), c[4], c[5]);
    if nom.is_empty() || !nom_complet_valide(complet) {
        return None;
    }
    let editeur = editeur_lisible(sujet);
    Some(Programme {
        cle: complet.to_string(),
        nom: nom_lisible(nom),
        systeme: est_systeme(&editeur, signature, emplacement),
        editeur,
        version: version.to_string(),
        octets: None,
        date: String::new(),
        source: Source::Store,
        desinstaller: format!("Remove-AppxPackage -Package '{complet}'"),
    })
}

/// Toute la sortie du script → les applis du Store (sans doublon de nom complet)
pub fn analyser(sortie: &str) -> Vec<Programme> {
    let mut v: Vec<Programme> = sortie.lines().filter_map(analyser_ligne).collect();
    crate::tri::trier_par(&mut v, |a, b| a.cle.cmp(&b.cle));
    v.dedup_by(|a, b| a.cle == b.cle);
    v
}

fn powershell(script: &str) -> std::process::Command {
    use std::os::windows::process::CommandExt;
    let mut c = std::process::Command::new("powershell.exe");
    c.args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", script]).creation_flags(SANS_CONSOLE);
    c
}

/// Lance la lecture dans un fil de fond ; la fenêtre reçoit `WM_STORE` à la fin (liste vide si PowerShell échoue)
pub fn lancer_lecture(hwnd: HWND) {
    let h = hwnd.0 as isize;
    let _ = std::thread::Builder::new().name("store".into()).spawn(move || {
        let liste = match powershell(SCRIPT_LISTE).stdin(std::process::Stdio::null()).stderr(std::process::Stdio::null()).output() {
            Ok(o) if o.status.success() => analyser(&String::from_utf8_lossy(&o.stdout)),
            _ => Vec::new(),
        };
        *LIVRAISON.lock().unwrap_or_else(|e| e.into_inner()) = Some(liste);
        // SAFETY : PostMessageW est appelable depuis n'importe quel fil ; si la fenêtre a disparu, l'appel échoue sans effet.
        unsafe {
            let _ = PostMessageW(HWND(h as *mut _), WM_STORE, WPARAM(0), LPARAM(0));
        }
    });
}

/// Reprend la liste livrée par le fil (fil d'interface, à la réception de `WM_STORE`)
pub fn prendre() -> Option<Vec<Programme>> {
    LIVRAISON.lock().unwrap_or_else(|e| e.into_inner()).take()
}

/// Retire l'appli : `Remove-AppxPackage` dans un processus caché. Vrai si le processus a démarré ; le résultat réel se
/// voit en relisant la liste. Refuse un nom de paquet qui n'a pas la forme attendue.
pub fn desinstaller(p: &Programme) -> bool {
    if p.source != Source::Store || !nom_complet_valide(&p.cle) {
        return false;
    }
    powershell(&format!("Remove-AppxPackage -Package '{}'", p.cle)).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn().is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ligne(nom: &str, complet: &str, sujet: &str, signature: &str, emplacement: &str) -> String {
        [nom, complet, sujet, "1.2.3.0", signature, emplacement].join("\t")
    }

    #[test]
    fn editeur_extrait_du_sujet() {
        assert_eq!(editeur_lisible("CN=Microsoft Corporation, O=Microsoft Corporation, L=Redmond, S=Washington, C=US"), "Microsoft Corporation");
        assert_eq!(editeur_lisible("O=Truc, CN=\"Éditeur, SA\""), "Éditeur");
        assert_eq!(editeur_lisible("sans cn"), "");
    }

    #[test]
    fn noms_lisibles() {
        assert_eq!(nom_lisible("Microsoft.WindowsCalculator"), "Windows Calculator");
        assert_eq!(nom_lisible("Microsoft.Xbox.TCUI"), "Xbox TCUI");
        assert_eq!(nom_lisible("Spotify"), "Spotify");
        assert_eq!(nom_lisible("5319275A.WhatsAppDesktop"), "Whats App Desktop");
    }

    #[test]
    fn nom_complet_refuse_les_caracteres_dangereux() {
        assert!(nom_complet_valide("Microsoft.WindowsCalculator_11.2607.0.0_x64__8wekyb3d8bbwe"));
        assert!(!nom_complet_valide("a'; Remove-Item C:\\ -Recurse; '"));
        assert!(!nom_complet_valide("a b"));
        assert!(!nom_complet_valide(""));
    }

    #[test]
    fn avertissement_systeme() {
        assert!(est_systeme("Microsoft Corporation", "Store", r"C:\Program Files\WindowsApps\x"));
        assert!(est_systeme("Autre", "System", r"C:\Program Files\WindowsApps\x"));
        assert!(est_systeme("Autre", "Store", r"C:\Windows\SystemApps\x"));
        assert!(!est_systeme("Spotify AB", "Store", r"C:\Program Files\WindowsApps\Spotify"));
    }

    #[test]
    fn ligne_valide_donne_un_programme_du_store() {
        let l = ligne("Spotify", "SpotifyAB.Spotify_1.2.3.0_x64__zpdnekdrzrea0", "CN=Spotify AB", "Store", r"C:\Program Files\WindowsApps\x");
        let p = analyser_ligne(&l).unwrap();
        assert_eq!(p.nom, "Spotify");
        assert_eq!(p.editeur, "Spotify AB");
        assert_eq!(p.source, Source::Store);
        assert!(!p.systeme);
        assert_eq!(p.octets, None);
        assert!(p.desinstaller.contains("Remove-AppxPackage"));
    }

    #[test]
    fn lignes_mal_formees_ou_dangereuses_ecartees() {
        assert!(analyser_ligne("").is_none());
        assert!(analyser_ligne("a\tb\tc").is_none());
        assert!(analyser_ligne(&ligne("X", "x'; calc; '", "CN=Y", "Store", "")).is_none());
        assert!(analyser_ligne(&ligne("", "X_1_x64__abc", "CN=Y", "Store", "")).is_none());
    }

    #[test]
    fn analyse_dedoublonne_et_garde_le_drapeau_systeme() {
        let a = ligne("Microsoft.Photos", "Microsoft.Photos_1_x64__8we", "CN=Microsoft Corporation", "Store", r"C:\Program Files\WindowsApps\p");
        let sortie = format!("{a}\r\n{a}\r\n\r\nbruit\r\n");
        let v = analyser(&sortie);
        assert_eq!(v.len(), 1);
        assert!(v[0].systeme);
    }

    #[test]
    fn desinstaller_refuse_ce_qui_n_est_pas_du_store() {
        let mut p = analyser_ligne(&ligne("Spotify", "SpotifyAB.Spotify_1_x64__z", "CN=Spotify AB", "Store", "")).unwrap();
        p.source = Source::Machine64;
        assert!(!desinstaller(&p));
    }

    #[test]
    #[ignore = "lance PowerShell : lecture réelle des applis du Store"]
    fn lecture_reelle() {
        let o = powershell(SCRIPT_LISTE).output().unwrap();
        let v = analyser(&String::from_utf8_lossy(&o.stdout));
        eprintln!("{} applis du Store", v.len());
        assert!(!v.is_empty());
    }
}
