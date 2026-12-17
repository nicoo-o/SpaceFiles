// Droits (idée N5) : les dossiers sous le dossier courant où « Tout le monde » (S-1-1-0) peut écrire. Lecture seule : les listes
// de droits sont lues (`GetNamedSecurityInfoW`), jamais écrites. Parcours borné, annulable, hors du fil d'interface.

use std::collections::VecDeque;
use std::os::windows::fs::MetadataExt;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use windows::core::HSTRING;
use windows::Win32::Foundation::{LocalFree, HLOCAL};
use windows::Win32::Security::Authorization::{GetNamedSecurityInfoW, SE_FILE_OBJECT};
use windows::Win32::Security::{GetAce, IsWellKnownSid, WinWorldSid, ACCESS_ALLOWED_ACE, ACL, DACL_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, PSID};

use crate::constat::Ligne;

const PROFONDEUR: usize = 4;
const MAX_DOSSIERS: usize = 20_000;
const MAX_TROUVES: usize = 500;
const DUREE_MAX: Duration = Duration::from_secs(30);
/// Créer un fichier, créer un dossier, `GENERIC_WRITE`, `GENERIC_ALL`
const ECRIRE: u32 = 0x2 | 0x4 | 0x4000_0000 | 0x1000_0000;
/// Entrée héritée par les enfants seulement : elle ne vaut pas pour ce dossier
const POUR_LES_ENFANTS: u8 = 0x08;
const DOSSIER: u32 = 0x10;
/// Lien ou jonction, ou dossier en ligne seulement (le lire le téléchargerait)
const NON_PARCOURU: u32 = 0x400 | 0x1000 | 0x4_0000 | 0x40_0000;

/// « Tout le monde » peut-il créer quelque chose avec cette liste ? Les refus qui précèdent une autorisation l'emportent ; pas de
/// liste du tout : tout est permis.
///
/// # Safety
/// `dacl` est nul ou pointe une liste de droits valide pendant l'appel.
unsafe fn tous_peuvent_ecrire(dacl: *const ACL) -> bool {
    if dacl.is_null() {
        return true;
    }
    let (mut refuse, mut accorde) = (0, 0);
    for i in 0..u32::from((*dacl).AceCount) {
        let mut p = std::ptr::null_mut();
        if GetAce(dacl, i, &mut p).is_err() {
            break;
        }
        // Les genres 0 (autorise) et 1 (refuse) ont la même forme ; les autres ne concernent pas « Tout le monde » sur un dossier
        let ace = p as *const ACCESS_ALLOWED_ACE;
        let entete = (*ace).Header;
        if entete.AceType > 1 || entete.AceFlags & POUR_LES_ENFANTS != 0 || !IsWellKnownSid(PSID(std::ptr::addr_of!((*ace).SidStart) as *mut _), WinWorldSid).as_bool() {
            continue;
        }
        match entete.AceType {
            0 => accorde |= (*ace).Mask & !refuse,
            _ => refuse |= (*ace).Mask,
        }
    }
    accorde & ECRIRE != 0
}

/// Lit la liste de droits du dossier et la donne à `voir` ; `None` : illisible
fn avec_dacl<T>(chemin: &str, voir: impl FnOnce(*const ACL) -> T) -> Option<T> {
    let mut dacl: *mut ACL = std::ptr::null_mut();
    let mut sd = PSECURITY_DESCRIPTOR::default();
    // SAFETY: `dacl` pointe dans `sd`, alloué par l'appel et libéré après `voir`
    unsafe {
        if GetNamedSecurityInfoW(&HSTRING::from(chemin), SE_FILE_OBJECT, DACL_SECURITY_INFORMATION, None, None, Some(&mut dacl), None, &mut sd).0 != 0 {
            return None;
        }
        let r = voir(dacl);
        LocalFree(HLOCAL(sd.0));
        Some(r)
    }
}

pub fn constat(racine: &str, annule: &AtomicBool) -> Vec<Ligne> {
    let debut = Instant::now();
    let mut file = VecDeque::from([(std::path::PathBuf::from(racine), 0)]);
    let (mut lus, mut illisibles, mut laisses, mut partiel) = (0, 0, 0, false);
    let mut trouves = Vec::new();
    while let Some((d, niveau)) = file.pop_front() {
        if annule.load(Ordering::Relaxed) || lus >= MAX_DOSSIERS || trouves.len() >= MAX_TROUVES || debut.elapsed() > DUREE_MAX {
            partiel = true;
            break;
        }
        lus += 1;
        let chemin = d.to_string_lossy().into_owned();
        // SAFETY: la liste vient de `avec_dacl`, valide pendant l'appel
        match avec_dacl(&chemin, |dacl| unsafe { tous_peuvent_ecrire(dacl) }) {
            Some(true) => trouves.push(Ligne { titre: chemin.clone(), detail: "TOUT LE MONDE PEUT Y ÉCRIRE · ENTRÉE : OUVRIR".into(), aller: Some(chemin) }),
            Some(false) => {}
            None => illisibles += 1,
        }
        if niveau == PROFONDEUR {
            continue;
        }
        let Ok(enfants) = std::fs::read_dir(&d) else { continue };
        for e in enfants.flatten() {
            // `DirEntry::metadata` ne suit pas les liens ; les attributs, car `is_dir` est faux pour une jonction
            let a = e.metadata().map_or(0, |m| m.file_attributes());
            if a & DOSSIER == 0 {
                continue;
            }
            if a & NON_PARCOURU != 0 {
                laisses += 1;
            } else {
                file.push_back((e.path(), niveau + 1));
            }
        }
    }
    let mut detail = format!("{lus} DOSSIER(S) LU(S) SUR {PROFONDEUR} NIVEAUX · RIEN N'EST MODIFIÉ");
    if illisibles > 0 {
        detail += &format!(" · {illisibles} ILLISIBLE(S)");
    }
    if laisses > 0 {
        detail += &format!(" · {laisses} LIEN(S) OU DOSSIER(S) EN LIGNE NON PARCOURU(S)");
    }
    if partiel {
        detail += " · LISTE PARTIELLE";
    }
    let titre = match trouves.len() {
        0 => "AUCUN DOSSIER OUVERT EN ÉCRITURE À « TOUT LE MONDE »".to_string(),
        n => format!("{n} DOSSIER(S) OÙ « TOUT LE MONDE » PEUT ÉCRIRE"),
    };
    trouves.insert(0, Ligne::nouvelle(titre, detail));
    trouves
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::Security::Authorization::ConvertStringSecurityDescriptorToSecurityDescriptorW;
    use windows::Win32::Security::GetSecurityDescriptorDacl;

    /// Liste construite en mémoire depuis son écriture SDDL : aucun droit du PC n'est touché
    fn juge(sddl: &str) -> bool {
        unsafe {
            let mut sd = PSECURITY_DESCRIPTOR::default();
            ConvertStringSecurityDescriptorToSecurityDescriptorW(&HSTRING::from(sddl), 1, &mut sd, None).unwrap();
            let (mut presente, mut defaut) = (Default::default(), Default::default());
            let mut dacl = std::ptr::null_mut();
            GetSecurityDescriptorDacl(sd, &mut presente, &mut dacl, &mut defaut).unwrap();
            let r = tous_peuvent_ecrire(dacl);
            LocalFree(HLOCAL(sd.0));
            r
        }
    }

    #[test]
    fn ecriture_de_tout_le_monde() {
        for s in ["D:(A;OICI;FA;;;WD)", "D:(A;;FW;;;WD)", "D:(A;;GA;;;WD)", "D:NO_ACCESS_CONTROL"] {
            assert!(juge(s), "{s}");
        }
        for s in ["D:(A;;FR;;;WD)(A;;FA;;;BA)", "D:(A;;FA;;;BU)", "D:(D;;DCLC;;;WD)(A;;FA;;;WD)", "D:(A;OICIIO;FA;;;WD)", "D:"] {
            assert!(!juge(s), "{s}");
        }
    }

    #[test]
    fn parcours_borne_annulable_et_droits_jamais_modifies() {
        let racine = std::env::temp_dir().join(format!("sf_droits_{}", std::process::id()));
        std::fs::create_dir_all(racine.join(r"1\2\3\4\5\6")).unwrap();
        let chemin = racine.to_string_lossy().into_owned();
        // SAFETY: la liste lue est valide pendant la copie de ses octets
        let octets = || avec_dacl(&chemin, |d| unsafe { std::slice::from_raw_parts(d.cast::<u8>(), usize::from((*d).AclSize)).to_vec() }).unwrap();
        crate::liens::creer(crate::liens::Sorte::Jonction, &racine.join("1").to_string_lossy(), &racine.join("j").to_string_lossy()).unwrap();
        let avant = octets();
        let v = constat(&chemin, &AtomicBool::new(false));
        assert!(v[0].detail.starts_with("5 DOSSIER(S) LU(S)"), "{v:?}");
        assert!(v[0].detail.contains("1 LIEN(S)"), "{v:?}");
        assert_eq!(octets(), avant);
        std::fs::remove_dir(racine.join("j")).unwrap();
        let v = constat(&chemin, &AtomicBool::new(true));
        assert!(v[0].detail.starts_with("0 DOSSIER(S)") && v[0].detail.ends_with("LISTE PARTIELLE"), "{v:?}");
        std::fs::remove_dir_all(&racine).unwrap();
    }
}
