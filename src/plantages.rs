// Rapports de plantage locaux (minidump) : « ACTIVER LES RAPPORTS DE PLANTAGE » dans la palette. Avec `panic = "abort"` et sans
// console, un plantage ne laisse rien ; la fonction « LocalDumps » de Windows Error Reporting écrit alors un minidump sur le disque.
//
// OÙ WINDOWS LIT LA CONFIGURATION (honnêteté) : la documentation Microsoft (« Collecting User-Mode Dumps ») ne décrit
// `LocalDumps` que sous HKEY_LOCAL_MACHINE\SOFTWARE\Microsoft\Windows\Windows Error Reporting. Je n'ai pas pu interroger la doc en
// ligne pendant ce lot (outil absent) et n'ai pas trouvé de preuve que HKEY_CURRENT_USER soit pris en compte : on n'écrit donc que
// dans HKLM, ce qui demande l'administrateur, par l'élévation existante (`espace/admin.rs`, actions fermées, UAC à chaque fois).
// Non vérifié par un vrai plantage (cela exige d'écrire dans le vrai HKLM) : à essayer par l'auteur (voir le rapport du lot).
//
// Portée (honnêteté) : les valeurs sont écrites dans la sous-clé `spacefiles.exe`, donc les autres programmes gardent leur réglage
// propre. MAIS la seule présence de la clé parente `LocalDumps` active la collecte de minidumps pour TOUTES les applications du PC
// (avec les valeurs par défaut de Windows pour celles qui n'ont pas de sous-clé). Si le parent n'existait pas, on le crée donc et on
// le marque (valeur `SpaceFilesCreeParent` dans notre sous-clé) pour le retirer, s'il est vide, à la désactivation ; s'il existait,
// on n'y touche jamais. `DumpFolder` est un REG_EXPAND_SZ `%LOCALAPPDATA%\SpaceFiles\plantages`, développé par WER dans le contexte
// du programme qui plante : il vaut pour l'utilisateur qui lance SpaceFiles, quel que soit le compte qui a élevé. Rien n'est envoyé
// nulle part. Les dumps contiennent de la mémoire (chemins, texte de fichiers ouverts) : le rapport de support (`diagnostic.rs`) en
// donne le nombre mais ne les joint JAMAIS.

use std::path::Path;

/// Sous-clé de HKLM (sans la racine)
pub const CLE: &str = r"SOFTWARE\Microsoft\Windows\Windows Error Reporting\LocalDumps\spacefiles.exe";
/// Clé parente `LocalDumps` : sa seule présence active les dumps de toutes les applications
const PARENT: &str = r"SOFTWARE\Microsoft\Windows\Windows Error Reporting\LocalDumps";
/// Dossier des dumps, tel qu'écrit dans le registre (développé par WER)
pub const DOSSIER_EXPANSIBLE: &str = r"%LOCALAPPDATA%\SpaceFiles\plantages";
/// Nombre de dumps gardés par WER (les plus anciens sont supprimés par Windows)
pub const NOMBRE_GARDE: u32 = 3;
/// 1 = minidump (2 = complet : refusé, bien plus gros et plus indiscret)
pub const TYPE_MINI: u32 = 1;
/// Nom de la valeur-marque : « la clé parente `LocalDumps` a été créée par SpaceFiles »
pub const MARQUE_PARENT: &str = "SpaceFilesCreeParent";

/// Une valeur à écrire dans la clé
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Valeur {
    ChaineExpansible(&'static str),
    Dword(u32),
}

/// Les trois valeurs posées par « ACTIVER » (logique pure, testée)
pub fn valeurs() -> [(&'static str, Valeur); 3] {
    [
        ("DumpFolder", Valeur::ChaineExpansible(DOSSIER_EXPANSIBLE)),
        ("DumpCount", Valeur::Dword(NOMBRE_GARDE)),
        ("DumpType", Valeur::Dword(TYPE_MINI)),
    ]
}

/// Code de sortie du processus élevé quand le registre n'a pas été touché (échec, ou mode essai)
pub const CODE_ECHEC_REGISTRE: i32 = 7;

/// Dans le processus ÉLEVÉ seulement : pose (`activer`) ou retire la sous-clé. Respecte `SPACEFILES_SANS_REGISTRE` (rien n'est écrit).
pub fn ecrire_hklm(activer: bool) -> Result<(), String> {
    ecrire_selon(crate::defaut::sans_registre(), activer)
}

/// Opérations de registre dont dépend l'activation : un trait pour tester le rollback sans jamais toucher au vrai HKLM
trait Registre {
    /// Ouvre ou crée la clé parente `LocalDumps` seule ; `Ok(true)` si on vient de la créer
    fn ouvrir_parent(&mut self) -> Result<bool, u32>;
    fn creer_sous_cle(&mut self) -> Result<(), u32>;
    /// Écrit une valeur dans la sous-clé `spacefiles.exe`
    fn ecrire(&mut self, nom: &str, v: Valeur) -> Result<(), u32>;
    /// La sous-clé porte-t-elle la marque « parent créé par nous » ?
    fn sous_cle_marquee(&mut self) -> bool;
    /// Supprime la sous-clé (succès aussi si elle est absente)
    fn supprimer_sous_cle(&mut self) -> Result<(), u32>;
    /// Supprime le parent seulement s'il n'a ni sous-clé ni valeur
    fn supprimer_parent_si_vide(&mut self) -> Result<(), u32>;
}

/// Défait ce qu'on a posé : la sous-clé, puis le parent si c'est nous qui l'avons créé (sans quoi il activerait les dumps de tout le PC)
fn rollback(reg: &mut impl Registre, parent_cree: bool) {
    let _ = reg.supprimer_sous_cle();
    if parent_cree {
        let _ = reg.supprimer_parent_si_vide();
    }
}

fn activer_avec(reg: &mut impl Registre) -> Result<(), String> {
    let parent_cree = reg.ouvrir_parent().map_err(|c| format!("clé non créée ({c})"))?;
    if let Err(c) = reg.creer_sous_cle() {
        rollback(reg, parent_cree);
        return Err(format!("clé non créée ({c})"));
    }
    if parent_cree {
        if let Err(c) = reg.ecrire(MARQUE_PARENT, Valeur::Dword(1)) {
            rollback(reg, parent_cree);
            return Err(format!("marque non écrite ({c})"));
        }
    }
    for (nom, v) in valeurs() {
        if let Err(c) = reg.ecrire(nom, v) {
            rollback(reg, parent_cree);
            return Err(format!("valeur {nom} non écrite ({c})"));
        }
    }
    Ok(())
}

fn desactiver_avec(reg: &mut impl Registre) -> Result<(), String> {
    // La marque se lit AVANT la suppression de la sous-clé qui la porte
    let marquee = reg.sous_cle_marquee();
    reg.supprimer_sous_cle().map_err(|c| format!("suppression impossible ({c})"))?;
    if marquee {
        // Au mieux : un parent non vide (autre programme) reste, c'est voulu
        let _ = reg.supprimer_parent_si_vide();
    }
    Ok(())
}

/// Le vrai registre (HKLM)
struct Hklm;

impl Registre for Hklm {
    fn ouvrir_parent(&mut self) -> Result<bool, u32> {
        use windows::core::HSTRING;
        use windows::Win32::Foundation::ERROR_SUCCESS;
        use windows::Win32::System::Registry::*;
        let mut h = HKEY::default();
        let mut dispo = REG_CREATE_KEY_DISPOSITION(0);
        // SAFETY : chaîne HSTRING vivante pendant l'appel ; `h` et `dispo` sont des sorties locales ; le handle est fermé aussitôt.
        unsafe {
            let r = RegCreateKeyExW(HKEY_LOCAL_MACHINE, &HSTRING::from(PARENT), 0, None, REG_OPTION_NON_VOLATILE, KEY_READ, None, &mut h, Some(&mut dispo));
            if r != ERROR_SUCCESS {
                return Err(r.0);
            }
            let _ = RegCloseKey(h);
        }
        Ok(dispo == REG_CREATED_NEW_KEY)
    }

    fn creer_sous_cle(&mut self) -> Result<(), u32> {
        use windows::core::HSTRING;
        use windows::Win32::Foundation::ERROR_SUCCESS;
        use windows::Win32::System::Registry::*;
        let mut h = HKEY::default();
        // SAFETY : voir `ouvrir_parent` ; handle fermé sur tous les chemins.
        unsafe {
            let r = RegCreateKeyExW(HKEY_LOCAL_MACHINE, &HSTRING::from(CLE), 0, None, REG_OPTION_NON_VOLATILE, KEY_WRITE, None, &mut h, None);
            if r != ERROR_SUCCESS {
                return Err(r.0);
            }
            let _ = RegCloseKey(h);
        }
        Ok(())
    }

    fn ecrire(&mut self, nom: &str, v: Valeur) -> Result<(), u32> {
        use windows::core::HSTRING;
        use windows::Win32::Foundation::ERROR_SUCCESS;
        use windows::Win32::System::Registry::*;
        let mut h = HKEY::default();
        // SAFETY : chaînes terminées par 0 vivant pendant les appels ; le handle ouvert est fermé sur tous les chemins ; les tampons de
        // valeur (UTF-16 terminé par 0, ou 4 octets) sont locaux et leur longueur est celle passée à l'API.
        unsafe {
            let r = RegOpenKeyExW(HKEY_LOCAL_MACHINE, &HSTRING::from(CLE), 0, KEY_WRITE, &mut h);
            if r != ERROR_SUCCESS {
                return Err(r.0);
            }
            let r = match v {
                Valeur::ChaineExpansible(s) => {
                    let w: Vec<u16> = s.encode_utf16().chain(std::iter::once(0)).collect();
                    let octets = std::slice::from_raw_parts(w.as_ptr() as *const u8, w.len() * 2);
                    RegSetValueExW(h, &HSTRING::from(nom), 0, REG_EXPAND_SZ, Some(octets))
                }
                Valeur::Dword(d) => RegSetValueExW(h, &HSTRING::from(nom), 0, REG_DWORD, Some(&d.to_le_bytes())),
            };
            let _ = RegCloseKey(h);
            if r == ERROR_SUCCESS { Ok(()) } else { Err(r.0) }
        }
    }

    fn sous_cle_marquee(&mut self) -> bool {
        use windows::core::HSTRING;
        use windows::Win32::Foundation::ERROR_SUCCESS;
        use windows::Win32::System::Registry::*;
        let mut donnee = 0u32;
        let mut taille = 4u32;
        // SAFETY : `donnee` fait 4 octets, `taille` le dit à l'API ; chaînes vivantes pendant l'appel.
        let r = unsafe {
            RegGetValueW(
                HKEY_LOCAL_MACHINE,
                &HSTRING::from(CLE),
                &HSTRING::from(MARQUE_PARENT),
                RRF_RT_REG_DWORD,
                None,
                Some(&mut donnee as *mut u32 as *mut std::ffi::c_void),
                Some(&mut taille),
            )
        };
        r == ERROR_SUCCESS && donnee == 1
    }

    fn supprimer_sous_cle(&mut self) -> Result<(), u32> {
        use windows::core::HSTRING;
        use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
        use windows::Win32::System::Registry::*;
        // SAFETY : chaîne HSTRING vivante pendant l'appel.
        let r = unsafe { RegDeleteTreeW(HKEY_LOCAL_MACHINE, &HSTRING::from(CLE)) };
        if r == ERROR_SUCCESS || r == ERROR_FILE_NOT_FOUND { Ok(()) } else { Err(r.0) }
    }

    fn supprimer_parent_si_vide(&mut self) -> Result<(), u32> {
        use windows::core::{HSTRING, PWSTR};
        use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
        use windows::Win32::System::Registry::*;
        let parent = HSTRING::from(PARENT);
        let mut h = HKEY::default();
        let (mut sous, mut valeurs) = (0u32, 0u32);
        // SAFETY : handle ouvert puis fermé sur tous les chemins ; les sorties sont des entiers locaux.
        unsafe {
            let r = RegOpenKeyExW(HKEY_LOCAL_MACHINE, &parent, 0, KEY_READ, &mut h);
            if r == ERROR_FILE_NOT_FOUND {
                return Ok(());
            }
            if r != ERROR_SUCCESS {
                return Err(r.0);
            }
            let q = RegQueryInfoKeyW(h, PWSTR::null(), None, None, Some(&mut sous), None, None, Some(&mut valeurs), None, None, None, None);
            let _ = RegCloseKey(h);
            if q != ERROR_SUCCESS {
                return Err(q.0);
            }
            if sous != 0 || valeurs != 0 {
                return Ok(()); // quelqu'un d'autre s'en sert : on le laisse
            }
            // RegDeleteKeyW (non récursif) : refuse de toute façon une clé qui aurait gagné une sous-clé entre-temps
            let r = RegDeleteKeyW(HKEY_LOCAL_MACHINE, &parent);
            if r == ERROR_SUCCESS || r == ERROR_FILE_NOT_FOUND { Ok(()) } else { Err(r.0) }
        }
    }
}

/// `sans_registre` en paramètre : le mode essai se teste sans toucher à l'environnement du processus de test
fn ecrire_selon(sans_registre: bool, activer: bool) -> Result<(), String> {
    if sans_registre {
        return Err("mode essai : registre non touché".into());
    }
    if activer { activer_avec(&mut Hklm) } else { desactiver_avec(&mut Hklm) }
}

/// Phrase de barre d'état pour l'issue d'une demande (pure : testée)
pub fn bilan(activer: bool, issue: &crate::espace::admin::Issue) -> String {
    use crate::espace::admin::Issue;
    match (activer, issue) {
        (_, Issue::Refuse) => "RAPPORTS DE PLANTAGE : DEMANDE WINDOWS REFUSÉE, RIEN CHANGÉ".into(),
        (_, Issue::Echec(m)) => format!("RAPPORTS DE PLANTAGE : ÉCHEC ({})", m.to_uppercase()),
        (true, Issue::Fait(_)) => format!("RAPPORTS DE PLANTAGE ACTIVÉS · MINIDUMPS ({NOMBRE_GARDE} MAX) DANS LE DOSSIER PLANTAGES DE SPACEFILES · RIEN N'EST ENVOYÉ · LA COLLECTE VAUT POUR TOUT LE PC TANT QU'ELLE EST ACTIVE"),
        (false, Issue::Fait(_)) => "RAPPORTS DE PLANTAGE DÉSACTIVÉS (LES FICHIERS DÉJÀ ÉCRITS RESTENT)".into(),
    }
}

/// Nombre de fichiers `.dmp` dans le dossier des dumps ; `None` si le dossier n'existe pas
pub fn compter_dumps(dossier: &Path) -> Option<usize> {
    let lecture = std::fs::read_dir(dossier).ok()?;
    Some(lecture.filter_map(|e| e.ok()).filter(|e| e.path().extension().is_some_and(|x| x.eq_ignore_ascii_case("dmp"))).count())
}

/// Ligne du rapport de support : le nombre de dumps seulement, ni dossier, ni nom de fichier, ni contenu
pub fn ligne_diagnostic(nombre: Option<usize>) -> String {
    format!("minidumps de plantage (non joints : ils contiennent de la mémoire) : {}\r\n", nombre.unwrap_or(0))
}

/// Dossier réel des dumps de l'utilisateur
pub fn dossier_reel() -> Option<std::path::PathBuf> {
    crate::espace::outils::dossier_local().map(|d| d.join("SpaceFiles").join("plantages"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn les_valeurs_sont_celles_du_brief_et_en_minidump() {
        let v = valeurs();
        assert_eq!(v[0], ("DumpFolder", Valeur::ChaineExpansible(r"%LOCALAPPDATA%\SpaceFiles\plantages")));
        assert_eq!(v[1], ("DumpCount", Valeur::Dword(3)));
        assert_eq!(v[2], ("DumpType", Valeur::Dword(1)), "1 = mini, jamais un dump complet");
        assert!(CLE.ends_with(r"LocalDumps\spacefiles.exe"), "portée limitée à notre exe");
        assert!(CLE.starts_with(PARENT), "le parent est bien celui de la sous-clé");
    }

    #[test]
    fn rien_n_est_ecrit_en_mode_essai() {
        // En mode essai, la fonction refuse avant tout accès au registre (aucun appel registre dans ce test)
        assert!(ecrire_selon(true, true).is_err() && ecrire_selon(true, false).is_err());
    }

    #[test]
    fn le_bilan_dit_ce_qui_s_est_passe() {
        use crate::espace::admin::{Issue, Mesures};
        assert!(bilan(true, &Issue::Fait(Mesures::default())).contains("ACTIVÉS") && bilan(true, &Issue::Fait(Mesures::default())).contains("RIEN N'EST ENVOYÉ"));
        assert!(bilan(true, &Issue::Fait(Mesures::default())).contains("TOUT LE PC"), "la portée machine doit être dite");
        assert!(bilan(true, &Issue::Fait(Mesures::default())).contains(&format!("({NOMBRE_GARDE} MAX)")));
        assert!(bilan(false, &Issue::Fait(Mesures::default())).contains("DÉSACTIVÉS"));
        assert!(bilan(true, &Issue::Refuse).contains("REFUSÉE"));
        assert!(bilan(true, &Issue::Echec("code 7".into())).contains("ÉCHEC (CODE 7)"));
    }

    #[test]
    fn le_dossier_de_probleme_compte_les_dumps_sans_les_joindre() {
        let d = std::env::temp_dir().join(format!("sf-plantages-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        assert_eq!(compter_dumps(&d), None);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("a.dmp"), b"x").unwrap();
        std::fs::write(d.join("B.DMP"), b"x").unwrap();
        std::fs::write(d.join("notes.txt"), b"x").unwrap();
        assert_eq!(compter_dumps(&d), Some(2));
        let _ = std::fs::remove_dir_all(&d);
        let l = ligne_diagnostic(Some(2));
        assert!(l.ends_with(": 2\r\n") && l.contains("non joints"), "{l}");
        assert!(!l.contains('\\') && !l.contains('%'), "aucun chemin : {l}");
        assert!(ligne_diagnostic(None).ends_with(": 0\r\n"));
    }

    /// Faux registre en mémoire (jamais le vrai HKLM) : échoue sur demande
    #[derive(Default)]
    struct Faux {
        parent_existe: bool,
        parent_cree_par_nous: bool,
        sous_cle: bool,
        echec_sur: Option<&'static str>,
        valeurs: Vec<String>,
    }
    impl Registre for Faux {
        fn ouvrir_parent(&mut self) -> Result<bool, u32> {
            let cree = !self.parent_existe;
            self.parent_existe = true;
            Ok(cree)
        }
        fn creer_sous_cle(&mut self) -> Result<(), u32> {
            self.sous_cle = true;
            Ok(())
        }
        fn ecrire(&mut self, nom: &str, _v: Valeur) -> Result<(), u32> {
            if self.echec_sur == Some(nom) {
                return Err(5);
            }
            if nom == MARQUE_PARENT {
                self.parent_cree_par_nous = true;
            }
            self.valeurs.push(nom.to_string());
            Ok(())
        }
        fn sous_cle_marquee(&mut self) -> bool {
            self.sous_cle && self.parent_cree_par_nous
        }
        fn supprimer_sous_cle(&mut self) -> Result<(), u32> {
            self.sous_cle = false;
            self.valeurs.clear();
            Ok(())
        }
        fn supprimer_parent_si_vide(&mut self) -> Result<(), u32> {
            if !self.sous_cle {
                self.parent_existe = false;
            }
            Ok(())
        }
    }

    #[test]
    fn l_activation_cree_le_parent_marque_puis_la_desactivation_le_retire() {
        let mut r = Faux::default();
        activer_avec(&mut r).unwrap();
        assert!(r.parent_existe && r.sous_cle && r.parent_cree_par_nous);
        for (nom, _) in valeurs() {
            assert!(r.valeurs.iter().any(|v| v == nom), "{nom} écrit");
        }
        desactiver_avec(&mut r).unwrap();
        assert!(!r.sous_cle && !r.parent_existe, "parent créé par nous : retiré");
    }

    #[test]
    fn un_parent_preexistant_n_est_jamais_supprime() {
        let mut r = Faux { parent_existe: true, ..Default::default() };
        activer_avec(&mut r).unwrap();
        assert!(!r.parent_cree_par_nous);
        desactiver_avec(&mut r).unwrap();
        assert!(!r.sous_cle && r.parent_existe, "le parent d'un autre reste");
    }

    #[test]
    fn un_echec_d_ecriture_defait_la_sous_cle_et_le_parent_cree() {
        for nom in ["DumpFolder", "DumpCount", "DumpType", MARQUE_PARENT] {
            let mut r = Faux { echec_sur: Some(nom), ..Default::default() };
            assert!(activer_avec(&mut r).is_err(), "{nom} : l'erreur remonte");
            assert!(!r.sous_cle && !r.parent_existe, "{nom} : rollback complet");
        }
        let mut r = Faux { parent_existe: true, echec_sur: Some("DumpType"), ..Default::default() };
        assert!(activer_avec(&mut r).is_err());
        assert!(!r.sous_cle && r.parent_existe, "parent préexistant conservé après rollback");
    }
}
