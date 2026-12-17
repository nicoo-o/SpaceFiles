// Partages (idée N6) : ce que ce PC partage (`NetShareEnum`) et qui y est connecté (`NetSessionEnum`). Lecture seule, hors du
// fil d'interface. Sans droits d'administrateur, Windows cache les dossiers partagés et les sessions : c'est dit.

use windows::core::{PCWSTR, PWSTR};
use windows::Win32::NetworkManagement::NetManagement::NetApiBufferFree;
use windows::Win32::Storage::FileSystem::{NetSessionEnum, NetShareEnum, SESSION_INFO_10, SHARE_INFO_1, SHARE_INFO_2};

use crate::constat::Ligne;

const ACCES_REFUSE: u32 = 5;

/// Les éléments d'une énumération réseau au niveau demandé (celui de `T`), ou le code d'erreur
fn lire<T: Copy, R>(appel: impl FnOnce(*mut *mut u8, *mut u32, *mut u32) -> u32, voir: impl Fn(T) -> R) -> Result<Vec<R>, u32> {
    let mut tampon = std::ptr::null_mut();
    let (mut lus, mut total) = (0, 0);
    let code = appel(&mut tampon, &mut lus, &mut total);
    let v = if code == 0 && !tampon.is_null() {
        // SAFETY: l'appel a rempli `lus` structures `T` contiguës, valides jusqu'à la libération
        Ok(unsafe { std::slice::from_raw_parts(tampon.cast::<T>(), lus as usize) }.iter().map(|x| voir(*x)).collect())
    } else if code == 0 {
        Ok(Vec::new())
    } else {
        Err(code)
    };
    if !tampon.is_null() {
        // SAFETY: tampon alloué par l'énumération, libéré une fois
        unsafe { NetApiBufferFree(Some(tampon.cast())) };
    }
    v
}

fn texte(p: PWSTR) -> String {
    // SAFETY: chaîne terminée par un zéro, dans le tampon encore alloué
    if p.is_null() {
        String::new()
    } else {
        unsafe { p.to_string() }.unwrap_or_default()
    }
}

fn genre(t: u32) -> &'static str {
    match (t & 0x8000_0000 != 0, t & 0xFF) {
        (true, _) => "PARTAGE D'ADMINISTRATION DE WINDOWS",
        (_, 0) => "DOSSIER PARTAGÉ",
        (_, 1) => "IMPRIMANTE PARTAGÉE",
        _ => "AUTRE PARTAGE",
    }
}

fn partage(nom: PWSTR, t: u32, chemin: String) -> Ligne {
    let aller = (!chemin.is_empty() && t & 0xFF == 0).then(|| chemin.clone());
    let lieu = if chemin.is_empty() { String::new() } else { format!(" · {chemin}") };
    Ligne { titre: texte(nom), detail: format!("{}{lieu}", genre(t)), aller }
}

fn partages() -> Result<Vec<Ligne>, u32> {
    // SAFETY: serveur nul (ce PC) ; `b`, `lus` et `total` pointent les variables de `lire`, qui libère le tampon
    let niveau = |n: u32| move |b, lus, total| unsafe { NetShareEnum(PCWSTR::null(), n, b, u32::MAX, lus, total, None) };
    // Le niveau 2 donne le dossier, réservé aux administrateurs ; le niveau 1 reste permis à tous
    lire(niveau(2), |s: SHARE_INFO_2| partage(s.shi2_netname, s.shi2_type.0, texte(s.shi2_path))).or_else(|_| lire(niveau(1), |s: SHARE_INFO_1| partage(s.shi1_netname, s.shi1_type.0, String::new())))
}

fn sessions(r: Result<Vec<Ligne>, u32>) -> Vec<Ligne> {
    match r {
        Ok(v) if v.is_empty() => vec![Ligne::nouvelle("AUCUNE SESSION ENTRANTE", "PERSONNE N'EST CONNECTÉ À CE PC PAR SES PARTAGES")],
        Ok(v) => v,
        Err(ACCES_REFUSE) => vec![Ligne::nouvelle("SESSIONS ENTRANTES NON VISIBLES", "WINDOWS LES RÉSERVE AUX ADMINISTRATEURS : ON NE SAIT PAS QUI EST CONNECTÉ")],
        Err(c) => vec![Ligne::nouvelle("SESSIONS ENTRANTES ILLISIBLES", format!("VÉRIFIEZ QUE LE SERVICE « SERVEUR » TOURNE (CODE {c})"))],
    }
}

pub fn constat() -> Vec<Ligne> {
    let mut v = match partages() {
        Ok(v) if v.is_empty() => vec![Ligne::nouvelle("AUCUN PARTAGE", "CE PC NE PARTAGE RIEN")],
        Ok(v) => v,
        Err(c) => vec![Ligne::nouvelle("PARTAGES ILLISIBLES", format!("VÉRIFIEZ QUE LE SERVICE « SERVEUR » TOURNE (CODE {c})"))],
    };
    v.extend(sessions(lire(
        // SAFETY: serveur et filtres nuls ; mêmes pointeurs de `lire`, niveau 10 accordé à `SESSION_INFO_10`
        |b, lus, total| unsafe { NetSessionEnum(PCWSTR::null(), PCWSTR::null(), PCWSTR::null(), 10, b, u32::MAX, lus, total, None) },
        |s: SESSION_INFO_10| Ligne::nouvelle(format!("SESSION : {} SUR {}", texte(s.sesi10_username), texte(s.sesi10_cname)), format!("OUVERTE DEPUIS {} MIN", s.sesi10_time / 60)),
    )));
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn genres_et_sessions_non_visibles_dits() {
        assert_eq!(genre(0), "DOSSIER PARTAGÉ");
        assert_eq!(genre(0x8000_0000), "PARTAGE D'ADMINISTRATION DE WINDOWS");
        assert_eq!(genre(1), "IMPRIMANTE PARTAGÉE");
        assert_eq!(sessions(Err(ACCES_REFUSE))[0].titre, "SESSIONS ENTRANTES NON VISIBLES");
        assert_eq!(sessions(Ok(Vec::new()))[0].titre, "AUCUNE SESSION ENTRANTE");
        // Lecture réelle de ce PC, sans rien modifier : au moins une ligne pour les partages et une pour les sessions
        assert!(constat().len() >= 2);
    }
}
