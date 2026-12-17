// Page PROGRAMMES de ESPACE (E5a) : les programmes installés, lus dans les clés « Uninstall » du registre (HKLM 64 bits,
// HKLM 32 bits, HKCU), avec leur taille déclarée, leur éditeur et la commande du désinstalleur officiel.
// La partie pure (filtrage, dédoublonnage, tri, dates, découpe de commande) est testée sans registre. La taille est
// celle que le programme déclare (`EstimatedSize`) : absente, elle reste inconnue, jamais devinée par un parcours disque.
// SpaceFiles ne supprime jamais rien lui-même ici : il lance le désinstalleur de l'éditeur (Windows gère l'élévation).

use crate::stockages::{self, Cle};
use windows::Win32::System::Registry::{HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};

const CHEMIN: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall";
const CHEMIN_32: &str = r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall";

/// D'où vient l'entrée (sert à départager un doublon : la version 64 bits gagne)
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Source {
    Machine64,
    Machine32,
    Utilisateur,
    /// Appli du Store (paquet Appx/MSIX), lue à part par `store.rs`
    Store,
}

/// Tri de la liste
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tri {
    Taille,
    Nom,
    Date,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Programme {
    /// Nom de la clé de registre (identifiant stable)
    pub cle: String,
    pub nom: String,
    pub editeur: String,
    pub version: String,
    /// Taille déclarée en octets ; `None` si le programme n'en déclare pas
    pub octets: Option<u64>,
    /// « AAAA-MM-JJ » ou vide
    pub date: String,
    pub source: Source,
    /// Commande du désinstalleur officiel (jamais la variante silencieuse)
    pub desinstaller: String,
    /// Appli de Windows ou de Microsoft (Store seulement) : la carte de confirmation avertit avant de la retirer
    pub systeme: bool,
}

/// Valeurs brutes d'une clé, telles que le registre les donne
#[derive(Clone, Debug, Default)]
pub struct Brut {
    pub cle: String,
    pub textes: Vec<(String, String)>,
    pub nombres: Vec<(String, u32)>,
}

impl Brut {
    fn texte(&self, nom: &str) -> Option<&str> {
        self.textes.iter().find(|(n, _)| n.eq_ignore_ascii_case(nom)).map(|(_, v)| v.trim()).filter(|v| !v.is_empty())
    }
    fn nombre(&self, nom: &str) -> Option<u32> {
        self.nombres.iter().find(|(n, _)| n.eq_ignore_ascii_case(nom)).map(|(_, v)| *v)
    }
}

/// « KB5012345 » ou « Mise à jour … (KB5012345) » : un correctif Windows, pas un programme
fn est_correctif(nom: &str) -> bool {
    let b = nom.as_bytes();
    (0..b.len()).any(|i| {
        let debut = i == 0 || !b[i - 1].is_ascii_alphanumeric();
        debut && b[i..].len() > 3 && b[i..i + 2].eq_ignore_ascii_case(b"KB") && b[i + 2..].iter().take_while(|c| c.is_ascii_digit()).count() >= 6
    })
}

/// Transforme les valeurs d'une clé en programme, ou `None` si ce n'en est pas un à montrer : pas de nom, composant
/// système, mise à jour ou correctif, ou pas de désinstalleur (rien à lancer).
pub fn construire(b: &Brut, source: Source) -> Option<Programme> {
    let nom = b.texte("DisplayName")?.to_string();
    if b.nombre("SystemComponent") == Some(1) || b.texte("ParentKeyName").is_some() || b.texte("ParentDisplayName").is_some() {
        return None;
    }
    if let Some(t) = b.texte("ReleaseType") {
        if ["update", "hotfix", "security update", "service pack"].iter().any(|x| t.eq_ignore_ascii_case(x)) {
            return None;
        }
    }
    if est_correctif(&nom) {
        return None;
    }
    let desinstaller = b.texte("UninstallString")?.to_string();
    // EstimatedSize est en Ko ; 0 veut dire « non renseigné » chez la plupart des installeurs
    let octets = b.nombre("EstimatedSize").filter(|k| *k > 0).map(|k| k as u64 * 1024);
    Some(Programme {
        cle: b.cle.clone(),
        nom,
        editeur: b.texte("Publisher").unwrap_or("").to_string(),
        version: b.texte("DisplayVersion").unwrap_or("").to_string(),
        octets,
        date: date_lisible(b.texte("InstallDate").unwrap_or("")),
        source,
        desinstaller,
        systeme: false,
    })
}

/// « 20261107 » → « 2026-11-07 » ; tout ce qui n'a pas la forme AAAAMMJJ plausible → vide (jamais deviné)
pub fn date_lisible(s: &str) -> String {
    if s.len() != 8 || !s.bytes().all(|c| c.is_ascii_digit()) {
        return String::new();
    }
    let (a, m, j): (u32, u32, u32) = (s[..4].parse().unwrap_or(0), s[4..6].parse().unwrap_or(0), s[6..].parse().unwrap_or(0));
    if !(1980..=2100).contains(&a) || !(1..=12).contains(&m) || !(1..=31).contains(&j) {
        return String::new();
    }
    format!("{}-{}-{}", &s[..4], &s[4..6], &s[6..])
}

/// Un même programme peut figurer dans plusieurs ruches : on garde une entrée par (nom, version), la plus prioritaire
pub fn dedoublonner(mut v: Vec<Programme>) -> Vec<Programme> {
    crate::tri::trier_par(&mut v, |a, b| (a.nom.to_lowercase(), &a.version, a.source).cmp(&(b.nom.to_lowercase(), &b.version, b.source)));
    v.dedup_by(|suivant, garde| garde.nom.eq_ignore_ascii_case(&suivant.nom) && garde.version == suivant.version);
    v
}

/// Trie la liste : taille décroissante (tailles inconnues en dernier), nom A→Z, ou date décroissante (sans date en dernier)
pub fn trier(v: &mut [Programme], tri: Tri) {
    let nom = |p: &Programme| p.nom.to_lowercase();
    match tri {
        Tri::Nom => crate::tri::trier_par_cle(v, nom),
        Tri::Taille => crate::tri::trier_par(v, |a, b| match (a.octets, b.octets) {
            (Some(x), Some(y)) => y.cmp(&x).then_with(|| nom(a).cmp(&nom(b))),
            (Some(_), None) => std::cmp::Ordering::Less,
            (None, Some(_)) => std::cmp::Ordering::Greater,
            (None, None) => nom(a).cmp(&nom(b)),
        }),
        Tri::Date => crate::tri::trier_par(v, |a, b| match (a.date.is_empty(), b.date.is_empty()) {
            (false, false) => b.date.cmp(&a.date).then_with(|| nom(a).cmp(&nom(b))),
            (false, true) => std::cmp::Ordering::Less,
            (true, false) => std::cmp::Ordering::Greater,
            (true, true) => nom(a).cmp(&nom(b)),
        }),
    }
}

/// Sépare une commande « "C:\\x\\un.exe" /arg » ou « C:\\x\\un.exe /arg » en (exécutable, arguments). Un chemin non
/// guillemeté avec espaces (« C:\\Program Files\\X\\un.exe /S ») est coupé au premier « .exe » rencontré.
pub fn decouper_commande(c: &str) -> (String, String) {
    let c = c.trim();
    if let Some(reste) = c.strip_prefix('"') {
        return match reste.find('"') {
            Some(i) => (reste[..i].to_string(), reste[i + 1..].trim().to_string()),
            None => (reste.to_string(), String::new()),
        };
    }
    let bas = c.to_ascii_lowercase();
    if let Some(i) = bas.find(".exe") {
        let fin = i + 4;
        return (c[..fin].to_string(), c[fin..].trim().to_string());
    }
    // Sans « .exe » (script .bat, .cmd…) : comme CreateProcess, le plus long préfixe coupé à un espace qui est un
    // fichier existant ; à défaut, le premier mot.
    let espaces: Vec<usize> = c.match_indices(' ').map(|(i, _)| i).collect();
    for &i in espaces.iter().rev() {
        if std::path::Path::new(&c[..i]).is_file() {
            return (c[..i].to_string(), c[i..].trim().to_string());
        }
    }
    if std::path::Path::new(c).is_file() {
        return (c.to_string(), String::new());
    }
    match c.split_once(' ') {
        Some((e, a)) => (e.to_string(), a.trim().to_string()),
        None => (c.to_string(), String::new()),
    }
}

fn lire_ruche(racine: HKEY, chemin: &str, source: Source, sortie: &mut Vec<Programme>) {
    let Some(base) = stockages::ouvrir(racine, chemin) else { return };
    for sous in stockages::sous_cles(&base) {
        let Some(c): Option<Cle> = stockages::ouvrir(racine, &format!("{chemin}\\{sous}")) else { continue };
        let brut = Brut { cle: sous, textes: stockages::valeurs(&c), nombres: stockages::valeurs_dword(&c) };
        if let Some(p) = construire(&brut, source) {
            sortie.push(p);
        }
    }
}

/// Lit les trois ruches, dédoublonne et trie. Lecture seule du registre ; quelques centaines de clés.
pub fn lister(tri: Tri) -> Vec<Programme> {
    let mut v = Vec::new();
    lire_ruche(HKEY_LOCAL_MACHINE, CHEMIN, Source::Machine64, &mut v);
    lire_ruche(HKEY_LOCAL_MACHINE, CHEMIN_32, Source::Machine32, &mut v);
    lire_ruche(HKEY_CURRENT_USER, CHEMIN, Source::Utilisateur, &mut v);
    let mut v = dedoublonner(v);
    trier(&mut v, tri);
    v
}

/// Lance le désinstalleur officiel. `runas` n'est pas forcé : l'installeur demande lui-même l'élévation (UAC) s'il en a besoin.
pub fn desinstaller(hwnd: windows::Win32::Foundation::HWND, p: &Programme) -> bool {
    if p.source == Source::Store {
        return super::store::desinstaller(p);
    }
    use windows::core::{w, HSTRING};
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    let (exe, args) = decouper_commande(&p.desinstaller);
    if exe.is_empty() {
        return false;
    }
    // Un « MsiExec.exe /I{GUID} » du registre ouvre le mode réparation : /X est la vraie désinstallation
    let args = if exe.to_ascii_lowercase().ends_with("msiexec.exe") { args.replacen("/I{", "/X{", 1).replacen("/i{", "/X{", 1) } else { args };
    // SAFETY : `hwnd` est la fenêtre principale (propriétaire du désinstalleur) ; les HSTRING temporaires vivent jusqu'à la fin de l'instruction ; fil d'interface (STA, OleInitialize).
    let r = unsafe { ShellExecuteW(hwnd, w!("open"), &HSTRING::from(exe), &HSTRING::from(args), None, SW_SHOWNORMAL) };
    // ShellExecuteW réussit au-dessus de 32
    r.0 as usize > 32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn script_sans_exe_dans_un_dossier_a_espaces() {
        let dossier = std::env::temp_dir().join("sf prog test");
        std::fs::create_dir_all(&dossier).unwrap();
        let bat = dossier.join("un.bat");
        std::fs::write(&bat, "@echo off").unwrap();
        let cmd = format!("{} /S", bat.display());
        let (e, a) = decouper_commande(&cmd);
        assert_eq!(e, bat.display().to_string());
        assert_eq!(a, "/S");
        let _ = std::fs::remove_dir_all(&dossier);
    }

    fn brut(textes: &[(&str, &str)], nombres: &[(&str, u32)]) -> Brut {
        Brut {
            cle: "K".into(),
            textes: textes.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect(),
            nombres: nombres.iter().map(|(a, b)| (a.to_string(), *b)).collect(),
        }
    }

    fn prog(nom: &str, version: &str, octets: Option<u64>, date: &str, source: Source) -> Programme {
        Programme { cle: nom.into(), nom: nom.into(), editeur: String::new(), version: version.into(), octets, date: date.into(), source, desinstaller: "x.exe".into(), systeme: false }
    }

    #[test]
    fn programme_normal_reconnu() {
        let b = brut(
            &[("DisplayName", "7-Zip"), ("Publisher", "Igor Pavlov"), ("DisplayVersion", "24.08"), ("UninstallString", "\"C:\\7z\\Uninstall.exe\""), ("InstallDate", "20261107")],
            &[("EstimatedSize", 5120)],
        );
        let p = construire(&b, Source::Machine64).unwrap();
        assert_eq!((p.nom.as_str(), p.editeur.as_str(), p.version.as_str()), ("7-Zip", "Igor Pavlov", "24.08"));
        assert_eq!(p.octets, Some(5120 * 1024));
        assert_eq!(p.date, "2026-11-07");
    }

    #[test]
    fn exclus_sans_nom_composant_systeme_enfant_et_sans_desinstalleur() {
        assert!(construire(&brut(&[("UninstallString", "u.exe")], &[]), Source::Machine64).is_none());
        assert!(construire(&brut(&[("DisplayName", "A"), ("UninstallString", "u.exe")], &[("SystemComponent", 1)]), Source::Machine64).is_none());
        assert!(construire(&brut(&[("DisplayName", "A"), ("UninstallString", "u.exe"), ("ParentKeyName", "P")], &[]), Source::Machine64).is_none());
        assert!(construire(&brut(&[("DisplayName", "A")], &[]), Source::Machine64).is_none());
        // SystemComponent à 0 : un programme comme les autres
        assert!(construire(&brut(&[("DisplayName", "A"), ("UninstallString", "u.exe")], &[("SystemComponent", 0)]), Source::Machine64).is_some());
    }

    #[test]
    fn exclus_mises_a_jour_et_correctifs() {
        let u = |n: &str, r: Option<&str>| {
            let mut t = vec![("DisplayName", n), ("UninstallString", "u.exe")];
            if let Some(r) = r {
                t.push(("ReleaseType", r));
            }
            construire(&brut(&t, &[]), Source::Machine64)
        };
        assert!(u("Mise à jour de sécurité (KB5012345)", None).is_none());
        assert!(u("KB5012345", None).is_none());
        assert!(u("Truc", Some("Security Update")).is_none());
        assert!(u("Truc", Some("Hotfix")).is_none());
        assert!(u("Truc", Some("Application")).is_some());
        // « KB » dans un mot ou sans assez de chiffres : pas un correctif
        assert!(u("KBTools", None).is_some());
        assert!(u("Outil KB12", None).is_some());
    }

    #[test]
    fn taille_zero_ou_absente_reste_inconnue() {
        let b = |n: &[(&str, u32)]| construire(&brut(&[("DisplayName", "A"), ("UninstallString", "u.exe")], n), Source::Machine64).unwrap().octets;
        assert_eq!(b(&[]), None);
        assert_eq!(b(&[("EstimatedSize", 0)]), None);
        assert_eq!(b(&[("EstimatedSize", 1)]), Some(1024));
    }

    #[test]
    fn dates() {
        assert_eq!(date_lisible("20261107"), "2026-11-07");
        assert_eq!(date_lisible(""), "");
        assert_eq!(date_lisible("2026-11-07"), "");
        assert_eq!(date_lisible("20261307"), "");
        assert_eq!(date_lisible("19000101"), "");
        assert_eq!(date_lisible("2026110a"), "");
    }

    #[test]
    fn doublons_gardent_le_64_bits() {
        let v = dedoublonner(vec![
            prog("Git", "2.4", Some(1), "", Source::Utilisateur),
            prog("git", "2.4", Some(2), "", Source::Machine64),
            prog("Git", "2.4", Some(3), "", Source::Machine32),
            prog("Git", "2.5", Some(4), "", Source::Machine32),
        ]);
        assert_eq!(v.len(), 2);
        assert_eq!(v.iter().find(|p| p.version == "2.4").unwrap().source, Source::Machine64);
    }

    #[test]
    fn tris() {
        let mut v = vec![
            prog("b", "", None, "2026-01-01", Source::Machine64),
            prog("a", "", Some(10), "", Source::Machine64),
            prog("C", "", Some(99), "2026-05-05", Source::Machine64),
        ];
        trier(&mut v, Tri::Taille);
        assert_eq!(v.iter().map(|p| p.nom.as_str()).collect::<Vec<_>>(), ["C", "a", "b"]);
        trier(&mut v, Tri::Nom);
        assert_eq!(v.iter().map(|p| p.nom.as_str()).collect::<Vec<_>>(), ["a", "b", "C"]);
        trier(&mut v, Tri::Date);
        assert_eq!(v.iter().map(|p| p.nom.as_str()).collect::<Vec<_>>(), ["C", "b", "a"]);
    }

    #[test]
    fn decoupe_de_commande() {
        assert_eq!(decouper_commande("\"C:\\A B\\u.exe\" /S"), ("C:\\A B\\u.exe".into(), "/S".into()));
        assert_eq!(decouper_commande("C:\\Program Files\\X\\u.exe /S /x"), ("C:\\Program Files\\X\\u.exe".into(), "/S /x".into()));
        assert_eq!(decouper_commande("MsiExec.exe /I{ABC}"), ("MsiExec.exe".into(), "/I{ABC}".into()));
        assert_eq!(decouper_commande("u.cmd arg"), ("u.cmd".into(), "arg".into()));
        assert_eq!(decouper_commande("  "), (String::new(), String::new()));
    }
}
