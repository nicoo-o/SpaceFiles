// Restes après désinstallation (E6) : dossiers et clés de registre qu'un programme laisse derrière lui. Étape la plus
// risquée de la page PROGRAMMES, donc écrite dans cet ordre : (1) la garde de liste blanche et ses tests de refus,
// (2) la détection en lecture seule, (3) l'export `.reg` obligatoire avant toute clé supprimée, (4) la revérification de
// la garde juste avant la suppression. Rien n'est jamais coché par défaut (c'est à l'écran de l'imposer) ; seules les
// clés de HKCU\Software sont supprimables ici ; les dossiers sont détectés mais leur retrait passera par la Corbeille.

use std::path::{Component, Path, PathBuf};

/// Noms de dossiers ou de clés qu'on ne touche jamais, même s'ils portent le nom d'un programme
const INTERDITS: [&str; 22] = [
    "microsoft", "windows", "windowsapps", "common files", "packages", "temp", "programs", "classes", "policies", "wow6432node",
    "default", "system32", "syswow64", "users", "program files", "program files (x86)", "programdata", "appdata", "local", "roaming",
    "microsoft shared", "windows nt",
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reste {
    Dossier(PathBuf),
    /// Chemin sous HKCU, par exemple `Software\Acme`
    Cle(String),
}

fn nom_interdit(n: &str) -> bool {
    // Windows normalise le chemin : point ou espace final, nom court 8.3 (~), flux NTFS (:) désigneraient un autre dossier
    n.chars().any(|c| c.is_control() || ":~*?\"<>|/\\".contains(c)) || n.ends_with(['.', ' ']) || n.chars().count() < 3 || INTERDITS.iter().any(|i| n.eq_ignore_ascii_case(i))
}

/// Racines sous lesquelles un dossier peut être proposé (profil de l'utilisateur, Program Files, ProgramData)
fn racines() -> Vec<PathBuf> {
    ["LOCALAPPDATA", "APPDATA", "ProgramFiles", "ProgramFiles(x86)", "ProgramData"].iter().filter_map(|v| std::env::var_os(v)).map(PathBuf::from).collect()
}

/// Garde : le dossier est un **enfant direct** d'une racine permise, sans `..`, d'un nom permis
pub fn dossier_permis(d: &Path) -> bool {
    dossier_permis_sous(d, &racines())
}

fn dossier_permis_sous(d: &Path, racines: &[PathBuf]) -> bool {
    if d.components().any(|c| matches!(c, Component::ParentDir | Component::CurDir)) {
        return false;
    }
    let Some(nom) = d.file_name().and_then(|n| n.to_str()) else { return false };
    if nom_interdit(nom) {
        return false;
    }
    let Some(parent) = d.parent() else { return false };
    racines.iter().any(|r| !r.as_os_str().is_empty() && parent.as_os_str().eq_ignore_ascii_case_path(r.as_os_str()))
}

trait EgalChemin {
    fn eq_ignore_ascii_case_path(&self, autre: &std::ffi::OsStr) -> bool;
}
impl EgalChemin for std::ffi::OsStr {
    fn eq_ignore_ascii_case_path(&self, autre: &std::ffi::OsStr) -> bool {
        let norm = |s: &std::ffi::OsStr| s.to_string_lossy().trim_end_matches(['\\', '/']).replace('/', "\\").to_lowercase();
        norm(self) == norm(autre)
    }
}

/// Garde : la clé est `Software\<éditeur ou produit>`, jamais `Software`, ni Microsoft, ni une sous-clé plus profonde
pub fn cle_permise(c: &str) -> bool {
    let parts: Vec<&str> = c.split('\\').collect();
    parts.len() == 2 && parts[0].eq_ignore_ascii_case("Software") && !parts[1].is_empty() && !c.contains('\0') && !parts[1].contains("..") && !nom_interdit(parts[1])
}

/// Le reste respecte la garde
pub fn permis(r: &Reste) -> bool {
    match r {
        // revérification juste avant suppression : le dossier ne doit pas être devenu un lien ou une jonction
        Reste::Dossier(d) => dossier_permis(d) && std::fs::symlink_metadata(d).map(|m| !m.file_type().is_symlink()).unwrap_or(false),
        Reste::Cle(c) => cle_permise(c),
    }
}

/// Cherche les restes d'un programme **déjà désinstallé** (l'appelant a vérifié qu'il n'est plus listé). Correspondance sur le
/// nom exact du programme seulement : jamais sur l'éditeur, qui regroupe d'autres produits. Lecture seule.
pub fn chercher(nom: &str) -> Vec<Reste> {
    chercher_sous(nom, &racines())
}

fn chercher_sous(nom: &str, racines: &[PathBuf]) -> Vec<Reste> {
    let mut v = Vec::new();
    let nom = nom.trim();
    if nom_interdit(nom) {
        return v;
    }
    for r in racines {
        let d = r.join(nom);
        // un lien symbolique ou une jonction peut pointer ailleurs : on ne le propose pas
        let lien = std::fs::symlink_metadata(&d).map(|m| m.file_type().is_symlink()).unwrap_or(true);
        if d.is_dir() && !lien && dossier_permis_sous(&d, racines) {
            v.push(Reste::Dossier(d));
        }
    }
    let cle = format!("Software\\{nom}");
    if cle_permise(&cle) && cle_existe(&cle) {
        v.push(Reste::Cle(cle));
    }
    v
}

fn cle_existe(chemin: &str) -> bool {
    use windows::core::HSTRING;
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::System::Registry::{RegCloseKey, RegOpenKeyExW, HKEY, HKEY_CURRENT_USER, KEY_READ};
    let mut h = HKEY::default();
    // SAFETY : le HSTRING vit pendant l'appel ; la clé ouverte est fermée aussitôt.
    unsafe {
        let ok = RegOpenKeyExW(HKEY_CURRENT_USER, &HSTRING::from(chemin), 0, KEY_READ, &mut h) == ERROR_SUCCESS;
        if ok {
            let _ = RegCloseKey(h);
        }
        ok
    }
}

/// Chemin absolu de reg.exe : une recherche dans le dossier de l'exe (modifiable par l'utilisateur) serait détournable
fn reg_exe() -> PathBuf {
    let racine = std::env::var_os("SystemRoot").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
    racine.join("System32").join("reg.exe")
}

/// Exporte la clé HKCU dans `dossier` (`reg.exe export`), avant toute suppression ; rend le fichier écrit
pub fn exporter_reg(cle: &str, dossier: &Path) -> Option<PathBuf> {
    use std::os::windows::process::CommandExt;
    if !cle_permise(cle) {
        return None;
    }
    std::fs::create_dir_all(dossier).ok()?;
    let nom: String = cle.chars().map(|c| if c.is_alphanumeric() || c == ' ' { c } else { '_' }).collect();
    let heure = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let fichier = dossier.join(format!("{nom}-{heure}.reg"));
    let sortie = std::process::Command::new(reg_exe()).args(["export", &format!("HKCU\\{cle}")]).arg(&fichier).arg("/y").creation_flags(0x0800_0000).output().ok()?;
    (sortie.status.success() && fichier.is_file()).then_some(fichier)
}

/// Supprime une clé de HKCU : garde revérifiée, export `.reg` obligatoire et réussi, puis suppression de l'arbre
pub fn supprimer_cle(cle: &str, sauvegarde: &Path) -> Result<PathBuf, String> {
    use windows::core::HSTRING;
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::System::Registry::{RegDeleteTreeW, HKEY_CURRENT_USER};
    if !cle_permise(cle) {
        return Err("Clé refusée par la liste blanche".into());
    }
    if !cle_existe(cle) {
        return Err("La clé n'existe plus".into());
    }
    let Some(fichier) = exporter_reg(cle, sauvegarde) else { return Err("Sauvegarde .reg impossible : rien n'est supprimé".into()) };
    // SAFETY : le HSTRING vit pendant l'appel.
    let r = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(cle)) };
    if r == ERROR_SUCCESS {
        Ok(fichier)
    } else {
        Err("Windows a refusé la suppression".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn racine() -> Vec<PathBuf> {
        vec![PathBuf::from(r"C:\Users\x\AppData\Local"), PathBuf::from(r"C:\Program Files")]
    }

    #[test]
    fn la_garde_refuse_dossiers_systeme_racines_et_evasions() {
        let r = racine();
        for d in [
            r"C:\Windows", r"C:\Windows\System32", r"C:\Users\x\AppData\Local", r"C:\Users\x\AppData\Local\Microsoft", r"C:\Users\x\AppData\Local\Temp",
            r"C:\Program Files\WindowsApps", r"C:\Program Files\Common Files", r"C:\Users\x\AppData\Local\Acme\Sous", r"C:\Users\x\AppData\Local\..\Acme",
            r"C:\Users\x\AppData\Local\ab", r"C:\Users\x\AppData\Local\Microsoft.", r"C:\Program Files\WINDOW~1", r"C:\Users\x\AppData\Local\Microsoft::$INDEX_ALLOCATION", r"C:\",r"D:\Acme", r"C:\Program Files (x86)\Acme",
        ] {
            assert!(!dossier_permis_sous(Path::new(d), &r), "{d} doit être refusé");
        }
        for d in [r"C:\Users\x\AppData\Local\Acme", r"c:\users\x\appdata\local\Acme", r"C:\Program Files\Acme Tools"] {
            assert!(dossier_permis_sous(Path::new(d), &r), "{d} doit être permis");
        }
    }

    #[test]
    fn la_garde_refuse_les_cles_hors_liste_blanche() {
        for c in [
            "", "Software", r"Software\Microsoft", r"Software\Classes", r"Software\Policies", r"Software\Wow6432Node", r"Software\Acme\Sous",
            r"Software\..\Acme", "Software\\Microsoft\0x", "Software\\Microsoft.", r"Software\MICROS~1", r"Software\Acme:x", r"SYSTEM\CurrentControlSet", r"Software\ab", r"Software\", r"Hardware\Acme", r"\Software\Acme",
        ] {
            assert!(!cle_permise(c), "{c:?} doit être refusée");
        }
        assert!(cle_permise(r"Software\Acme"));
        assert!(cle_permise(r"software\Acme Tools"));
    }

    #[test]
    fn rien_n_est_supprime_ni_exporte_hors_garde() {
        let tmp = std::env::temp_dir().join("spacefiles_restes_refus");
        for c in ["Software", r"Software\Microsoft", r"Software\Acme\Sous", r"SYSTEM\X"] {
            assert!(supprimer_cle(c, &tmp).is_err(), "{c} : suppression refusée");
            assert!(exporter_reg(c, &tmp).is_none(), "{c} : export refusé");
        }
        assert!(!tmp.exists(), "aucun fichier créé par un refus");
    }

    #[test]
    fn un_nom_trop_court_ou_systeme_ne_cherche_rien() {
        assert!(chercher_sous("ab", &racine()).is_empty());
        assert!(chercher_sous("Microsoft", &racine()).is_empty());
        assert!(chercher_sous("", &racine()).is_empty());
    }

    /// Clé jetable : exportée puis supprimée ; une seconde suppression dit qu'elle n'existe plus
    #[test]
    fn cle_jetable_exportee_puis_supprimee() {
        let nom = format!("SpaceFilesTestRestes{}", std::process::id());
        let cle = format!("Software\\{nom}");
        assert!(crate::stockages::ecrire_binaire_hkcu(&cle, "v", &[1, 2, 3]));
        assert!(chercher_sous(&nom, &[]).contains(&Reste::Cle(cle.clone())));
        let sauv = std::env::temp_dir().join(format!("spacefiles_restes_{}", std::process::id()));
        let fichier = supprimer_cle(&cle, &sauv).expect("suppression");
        assert!(fichier.is_file(), "le .reg existe");
        assert!(!cle_existe(&cle));
        assert!(supprimer_cle(&cle, &sauv).is_err());
        let _ = std::fs::remove_dir_all(&sauv);
    }
}
