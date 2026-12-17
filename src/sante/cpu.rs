// Processeur : pourcentages utilisateur / noyau / inactif à partir de `GetSystemTimes`.
// Piège (avis du 23/11) : le temps « noyau » rendu par Windows CONTIENT l'inactif. Sans le retrancher, la courbe
// « noyau » ressemble à l'inverse de la charge. Ici : utilisateur = utilisateur, noyau = noyau - inactif, inactif séparé.
// Un pourcentage se calcule sur des DELTAS entre deux relevés : le premier relevé ne donne donc aucune valeur.

use windows::Win32::Foundation::FILETIME;
use windows::Win32::System::Threading::GetSystemTimes;

/// Temps cumulés du système, en intervalles de 100 ns, tels que rendus par `GetSystemTimes`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TempsCpu {
    pub inactif: u64,
    /// Noyau BRUT : contient l'inactif.
    pub noyau: u64,
    pub utilisateur: u64,
}

/// Répartition en pourcentages (0 à 100) ; la somme vaut 100.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RepartitionCpu {
    pub utilisateur: f32,
    pub noyau: f32,
    pub inactif: f32,
}

fn filetime_en_u64(f: FILETIME) -> u64 {
    ((f.dwHighDateTime as u64) << 32) | f.dwLowDateTime as u64
}

/// Lit les temps cumulés. `None` si l'appel échoue (jamais de panique).
pub fn lire() -> Option<TempsCpu> {
    let mut inactif = FILETIME::default();
    let mut noyau = FILETIME::default();
    let mut utilisateur = FILETIME::default();
    // SAFETY : trois pointeurs vers des FILETIME locaux valides pour toute la durée de l'appel.
    unsafe { GetSystemTimes(Some(&mut inactif), Some(&mut noyau), Some(&mut utilisateur)).ok()? };
    Some(TempsCpu {
        inactif: filetime_en_u64(inactif),
        noyau: filetime_en_u64(noyau),
        utilisateur: filetime_en_u64(utilisateur),
    })
}

/// Fonction pure : répartition entre deux relevés. `None` si le temps écoulé est nul ou si un compteur a reculé.
pub fn repartition(avant: TempsCpu, apres: TempsCpu) -> Option<RepartitionCpu> {
    let d_inactif = apres.inactif.checked_sub(avant.inactif)?;
    let d_noyau_brut = apres.noyau.checked_sub(avant.noyau)?;
    let d_utilisateur = apres.utilisateur.checked_sub(avant.utilisateur)?;
    // Le noyau brut contient l'inactif : le total est noyau brut + utilisateur (l'inactif n'est pas ajouté une seconde fois).
    let total = d_noyau_brut.checked_add(d_utilisateur)?;
    if total == 0 {
        return None;
    }
    // Un arrondi de Windows peut faire dépasser l'inactif du noyau brut de quelques intervalles : on borne à 0.
    let d_noyau = d_noyau_brut.saturating_sub(d_inactif);
    let t = total as f64;
    Some(RepartitionCpu {
        utilisateur: (d_utilisateur as f64 / t * 100.0) as f32,
        noyau: (d_noyau as f64 / t * 100.0) as f32,
        inactif: (d_inactif.min(total) as f64 / t * 100.0) as f32,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(inactif: u64, noyau: u64, utilisateur: u64) -> TempsCpu {
        TempsCpu { inactif, noyau, utilisateur }
    }

    #[test]
    fn cpu_le_noyau_contient_l_inactif() {
        // Sur 1000 intervalles : 600 inactifs, 100 en noyau « réel » (donc 700 de noyau brut), 300 utilisateur.
        let r = repartition(t(0, 0, 0), t(600, 700, 300)).unwrap();
        assert!((r.inactif - 60.0).abs() < 1e-3, "inactif {}", r.inactif);
        assert!((r.noyau - 10.0).abs() < 1e-3, "noyau {}", r.noyau);
        assert!((r.utilisateur - 30.0).abs() < 1e-3, "utilisateur {}", r.utilisateur);
        assert!((r.inactif + r.noyau + r.utilisateur - 100.0).abs() < 1e-3);
    }

    #[test]
    fn cpu_machine_au_repos_est_presque_entierement_inactive() {
        let r = repartition(t(10, 20, 5), t(1010, 1020, 15)).unwrap();
        assert!(r.inactif > 98.0);
    }

    #[test]
    fn cpu_sans_temps_ecoule_ou_compteur_qui_recule_donne_rien() {
        assert_eq!(repartition(t(5, 5, 5), t(5, 5, 5)), None);
        assert_eq!(repartition(t(10, 10, 10), t(5, 20, 20)), None);
    }

    #[test]
    fn cpu_inactif_superieur_au_noyau_ne_donne_pas_de_noyau_negatif() {
        let r = repartition(t(0, 0, 0), t(105, 100, 100)).unwrap();
        assert!(r.noyau >= 0.0);
        assert!(r.inactif <= 100.0);
    }

    #[test]
    fn cpu_lecture_reelle_est_croissante() {
        let a = lire().expect("GetSystemTimes");
        let b = lire().expect("GetSystemTimes");
        assert!(b.noyau >= a.noyau && b.utilisateur >= a.utilisateur && b.inactif >= a.inactif);
    }
}
