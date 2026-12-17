// Mémoire physique : une composition SANS recouvrement (utilisée / cache / libre), dont la somme est le total physique.
// Sources : `GlobalMemoryStatusEx` (total et disponible) et `GetPerformanceInfo` (cache système, en pages).
// Le « disponible » de Windows contient déjà le cache recyclable : on le sépare en cache + libre au lieu de
// montrer trois catégories qui se chevauchent (avis du 23/11).

use windows::Win32::System::ProcessStatus::{GetPerformanceInfo, PERFORMANCE_INFORMATION};
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};

/// Octets. Invariant : `utilisee + cache + libre == total`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Memoire {
    pub total: u64,
    pub utilisee: u64,
    pub cache: u64,
    pub libre: u64,
}

impl Memoire {
    /// Part utilisée, en % du total (0 si le total est inconnu).
    pub fn pourcent_utilisee(&self) -> f32 {
        if self.total == 0 {
            0.0
        } else {
            (self.utilisee as f64 / self.total as f64 * 100.0) as f32
        }
    }
}

/// Fonction pure. `disponible` (cache recyclable inclus) et `cache` sont bornés au total pour que la somme reste exacte.
pub fn composer(total: u64, disponible: u64, cache: u64) -> Memoire {
    let disponible = disponible.min(total);
    let utilisee = total - disponible;
    // Le cache n'est compté que dans la part recyclable : il ne mord jamais sur la mémoire utilisée.
    let cache = cache.min(disponible);
    let libre = disponible - cache;
    Memoire { total, utilisee, cache, libre }
}

/// Lit l'état courant. `None` si l'une des deux API échoue.
pub fn lire() -> Option<Memoire> {
    let mut etat = MEMORYSTATUSEX {
        dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    // SAFETY : `etat` est local, `dwLength` renseigné comme l'API l'exige.
    unsafe { GlobalMemoryStatusEx(&mut etat).ok()? };
    let mut info = PERFORMANCE_INFORMATION {
        cb: std::mem::size_of::<PERFORMANCE_INFORMATION>() as u32,
        ..Default::default()
    };
    // SAFETY : `info` est local et `cb` est sa taille exacte.
    unsafe { GetPerformanceInfo(&mut info, info.cb).ok()? };
    let cache = (info.SystemCache as u64).saturating_mul(info.PageSize as u64);
    Some(composer(etat.ullTotalPhys, etat.ullAvailPhys, cache))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memoire_somme_egale_total_cas_normal() {
        let m = composer(16_000, 6_000, 2_500);
        assert_eq!(m.utilisee, 10_000);
        assert_eq!(m.cache, 2_500);
        assert_eq!(m.libre, 3_500);
        assert_eq!(m.utilisee + m.cache + m.libre, m.total);
    }

    #[test]
    fn memoire_somme_egale_total_cas_limites() {
        for (total, dispo, cache) in [(100, 0, 50), (100, 200, 10), (100, 100, 500), (0, 0, 0), (100, 30, 30)] {
            let m = composer(total, dispo, cache);
            assert_eq!(m.utilisee + m.cache + m.libre, m.total, "total {total} dispo {dispo} cache {cache}");
        }
    }

    #[test]
    fn memoire_lecture_reelle_somme_egale_total() {
        let m = lire().expect("lecture mémoire");
        assert!(m.total > 0);
        assert_eq!(m.utilisee + m.cache + m.libre, m.total);
        let p = m.pourcent_utilisee();
        assert!((0.0..=100.0).contains(&p));
    }
}
