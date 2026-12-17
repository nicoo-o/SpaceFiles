// Disque : trois mesures DISTINCTES (avis du 23/11) : débit (octets/s lecture et écriture), temps actif (%) et espace
// libre (octets). Le débit et le temps actif viennent des compteurs de performance (PDH) : objet « LogicalDisk » pour UN
// lecteur choisi (S1, décision Q1 : un lecteur à la fois), objet « PhysicalDisk » instance « _Total » (tous les disques
// physiques) quand aucun lecteur n'est choisi ou que PDH refuse le lecteur. L'espace libre est une lecture ponctuelle
// d'un volume. Noms anglais via `PdhAddEnglishCounterW` : indépendant de la langue.
// Un compteur qui échoue donne `None` (jamais de panique, `panic = abort`). Le premier relevé PDH n'a pas de valeur
// (un débit exige deux collectes) : c'est un trou, pas un zéro.

use windows::core::PCWSTR;
use windows::Win32::Storage::FileSystem::{GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives};
use std::cell::Cell;
use windows::Win32::System::Performance::{
    PdhAddEnglishCounterW, PdhCloseQuery, PdhCollectQueryData, PdhGetFormattedCounterValue, PdhGetRawCounterValue, PdhOpenQueryW,
    PDH_FMT_COUNTERVALUE, PDH_FMT_DOUBLE, PDH_RAW_COUNTER,
};

/// Valeur « tout va bien » de PDH (ERROR_SUCCESS).
const PDH_OK: u32 = 0;
/// `PDH_CSTATUS_NEW_DATA` : valeur valide (première lecture d'un compteur), à accepter comme PDH_OK.
const PDH_NOUVELLES_DONNEES: u32 = 1;

/// Un état de compteur PDH qui porte une valeur utilisable (0 ou « nouvelles données »). Fonction pure.
pub fn statut_valide(cstatus: u32) -> bool {
    cstatus == PDH_OK || cstatus == PDH_NOUVELLES_DONNEES
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ReleveDisque {
    /// Octets par seconde.
    pub lecture: Option<f32>,
    pub ecriture: Option<f32>,
    /// Temps actif en % (0 à 100).
    pub actif: Option<f32>,
}

/// Requête PDH ouverte : possède les poignées, fermées par `liberer` ou à la destruction.
pub struct CompteursDisque {
    /// Lecteur mesuré (`None` : tous les disques physiques, `_Total`)
    #[allow(dead_code)] // gardé pour le diagnostic
    pub lecteur: Option<char>,
    requete: isize,
    lecture: isize,
    ecriture: isize,
    repos: isize,
    /// Faux tant que le premier `lire` n'a pas eu lieu : il suivrait l'amorçage de ~1 ms et donnerait une valeur aberrante
    /// (un « temps actif » de 100 % qui déclencherait l'accent). Ce premier relevé est donc un trou.
    amorce: Cell<bool>,
}

impl CompteursDisque {
    /// Ouvre la requête et ajoute les trois compteurs. `None` si la requête ne s'ouvre pas ; un compteur isolé
    /// qui manque reste à 0 (poignée absente) et donnera `None` à la lecture.
    #[cfg(test)]
    pub fn ouvrir() -> Option<Self> {
        Self::ouvrir_pour(None)
    }

    /// Comme `ouvrir`, pour un seul lecteur logique (`LogicalDisk(C:)`) ; `None` pour tous les disques physiques.
    pub fn ouvrir_pour(lecteur: Option<char>) -> Option<Self> {
        let mut requete = 0isize;
        // SAFETY : `requete` est un isize local ; PDH y écrit la poignée. Source de données nulle = temps réel.
        if unsafe { PdhOpenQueryW(PCWSTR::null(), 0, &mut requete) } != PDH_OK {
            return None;
        }
        let mut c = CompteursDisque { lecteur, requete, lecture: 0, ecriture: 0, repos: 0, amorce: Cell::new(false) };
        c.lecture = ajouter(requete, &chemin_compteur(lecteur, "Disk Read Bytes/sec"));
        c.ecriture = ajouter(requete, &chemin_compteur(lecteur, "Disk Write Bytes/sec"));
        c.repos = ajouter(requete, &chemin_compteur(lecteur, "% Idle Time"));
        if c.lecture == 0 && c.ecriture == 0 && c.repos == 0 {
            c.liberer();
            return None;
        }
        // Collecte d'amorçage : les compteurs de débit ont besoin de deux collectes avant de rendre une valeur.
        // SAFETY : poignée de requête valide, ouverte plus haut.
        unsafe { PdhCollectQueryData(c.requete) };
        // PDH accepte d'ajouter l'instance d'un lecteur absent ou illisible (carte vide, BitLocker verrouillé) : l'échec
        // n'apparaît que dans l'état du compteur après la collecte. Un compteur sans valeur possible est écarté ; s'il n'en
        // reste aucun, c'est un refus, et l'appelant se rabat sur le débit global en le disant.
        if lecteur.is_some() {
            for h in [&mut c.lecture, &mut c.ecriture, &mut c.repos] {
                if *h != 0 && !compteur_utilisable(*h) {
                    *h = 0;
                }
            }
            if c.lecture == 0 && c.ecriture == 0 && c.repos == 0 {
                c.liberer();
                return None;
            }
        }
        Some(c)
    }

    /// Collecte et lit les trois compteurs. Toute erreur d'un compteur = `None` pour lui seul.
    pub fn lire(&self) -> ReleveDisque {
        if self.requete == 0 {
            return ReleveDisque::default();
        }
        // SAFETY : poignée de requête valide (non nulle, fermée seulement par `liberer` qui la remet à 0).
        if unsafe { PdhCollectQueryData(self.requete) } != PDH_OK {
            return ReleveDisque::default();
        }
        if !self.amorce.replace(true) {
            return ReleveDisque::default();
        }
        ReleveDisque {
            lecture: valeur(self.lecture).map(|v| v.max(0.0)),
            ecriture: valeur(self.ecriture).map(|v| v.max(0.0)),
            // « % Idle Time » = part de temps sans requête ; actif = 100 - repos, borné (PDH peut dépasser 100).
            actif: valeur(self.repos).map(|v| (100.0 - v).clamp(0.0, 100.0)),
        }
    }

    /// Ferme la requête (et avec elle ses compteurs). Idempotent.
    pub fn liberer(&mut self) {
        if self.requete != 0 {
            // SAFETY : poignée ouverte par `PdhOpenQueryW`, fermée une seule fois (remise à 0 juste après).
            unsafe { PdhCloseQuery(self.requete) };
        }
        self.requete = 0;
        self.lecture = 0;
        self.ecriture = 0;
        self.repos = 0;
    }
}

impl Drop for CompteursDisque {
    fn drop(&mut self) {
        self.liberer();
    }
}

/// Chemin PDH d'un compteur : un lecteur (`LogicalDisk(C:)`) ou tous les disques physiques (`PhysicalDisk(_Total)`).
pub fn chemin_compteur(lecteur: Option<char>, nom: &str) -> String {
    match lecteur {
        Some(l) => format!("\\LogicalDisk({}:)\\{nom}", l.to_ascii_uppercase()),
        None => format!("\\PhysicalDisk(_Total)\\{nom}"),
    }
}

fn ajouter(requete: isize, chemin: &str) -> isize {
    let large: Vec<u16> = chemin.encode_utf16().chain(std::iter::once(0)).collect();
    let mut compteur = 0isize;
    // SAFETY : `large` est terminé par NUL et vit pendant l'appel ; `compteur` est local.
    if unsafe { PdhAddEnglishCounterW(requete, PCWSTR(large.as_ptr()), 0, &mut compteur) } == PDH_OK {
        compteur
    } else {
        0
    }
}

/// Le compteur a-t-il un état exploitable après la collecte d'amorçage ? (`PDH_CSTATUS_NO_INSTANCE` : non)
fn compteur_utilisable(compteur: isize) -> bool {
    let mut brut = PDH_RAW_COUNTER::default();
    // SAFETY : poignée de compteur valide de la requête ouverte ; `brut` est local.
    let code = unsafe { PdhGetRawCounterValue(compteur, None, &mut brut) };
    code == PDH_OK && statut_valide(brut.CStatus)
}

fn valeur(compteur: isize) -> Option<f32> {
    if compteur == 0 {
        return None;
    }
    let mut v = PDH_FMT_COUNTERVALUE::default();
    // SAFETY : poignée de compteur valide de la requête ouverte ; `v` est local ; format double lu ci-dessous.
    let code = unsafe { PdhGetFormattedCounterValue(compteur, PDH_FMT_DOUBLE, None, &mut v) };
    if code != PDH_OK || !statut_valide(v.CStatus) {
        return None;
    }
    // SAFETY : le format demandé est PDH_FMT_DOUBLE : le membre `doubleValue` est celui renseigné.
    let d = unsafe { v.Anonymous.doubleValue };
    if d.is_finite() {
        Some(d as f32)
    } else {
        None
    }
}

/// Espace libre et total (octets) du volume dont `racine` est un chemin (ex. `C:\`). `None` en cas d'échec.
/// Mesure distincte du débit et du temps actif.
pub fn espace_libre(racine: &str) -> Option<(u64, u64)> {
    let large: Vec<u16> = racine.encode_utf16().chain(std::iter::once(0)).collect();
    let (mut libre, mut total) = (0u64, 0u64);
    // SAFETY : `large` est terminé par NUL et vit pendant l'appel ; les sorties sont des u64 locaux.
    unsafe { GetDiskFreeSpaceExW(PCWSTR(large.as_ptr()), Some(&mut libre), Some(&mut total), None).ok()? };
    Some((libre, total))
}

/// Lettres des lecteurs d'un masque `GetLogicalDrives` (bit 0 = A:), dans l'ordre alphabétique.
pub fn lettres_du_masque(masque: u32) -> Vec<char> {
    (0..26u32).filter(|b| masque & (1 << b) != 0).map(|b| (b'A' + b as u8) as char).collect()
}

/// Lecteurs locaux à montrer : disques fixes et amovibles (clé USB). Les lecteurs réseau, optiques et virtuels de RAM
/// en sont exclus : pas de débit PDH fiable, et un lecteur réseau déconnecté ferait attendre l'interface.
pub fn lister_lecteurs() -> Vec<char> {
    // SAFETY : appel sans argument qui lit un masque de bits.
    let masque = unsafe { GetLogicalDrives() };
    lettres_du_masque(masque)
        .into_iter()
        .filter(|l| {
            let racine: Vec<u16> = format!("{l}:\\").encode_utf16().chain(std::iter::once(0)).collect();
            // SAFETY : `racine` est terminé par NUL et vit pendant l'appel.
            let type_ = unsafe { GetDriveTypeW(PCWSTR(racine.as_ptr())) };
            // 2 = DRIVE_REMOVABLE, 3 = DRIVE_FIXED
            type_ == 2 || type_ == 3
        })
        .collect()
}

/// Part libre d'un volume en % (0 à 100) ; `None` si le total est nul.
pub fn pourcent_libre(libre: u64, total: u64) -> Option<f32> {
    (total > 0).then(|| (libre.min(total) as f64 / total as f64 * 100.0) as f32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disque_chemin_compteur_par_lecteur_et_global() {
        assert_eq!(chemin_compteur(Some('c'), "% Idle Time"), "\\LogicalDisk(C:)\\% Idle Time");
        assert_eq!(chemin_compteur(None, "Disk Read Bytes/sec"), "\\PhysicalDisk(_Total)\\Disk Read Bytes/sec");
    }

    #[test]
    fn disque_statut_pdh_valide() {
        assert!(statut_valide(0), "PDH_CSTATUS_VALID_DATA");
        assert!(statut_valide(1), "PDH_CSTATUS_NEW_DATA");
        assert!(!statut_valide(0x800007D1), "PDH_CSTATUS_NO_INSTANCE");
        assert!(!statut_valide(0x800007D0), "PDH_CSTATUS_NO_OBJECT");
    }

    #[test]
    fn disque_premier_releve_est_un_trou() {
        if let Some(c) = CompteursDisque::ouvrir_pour(None) {
            assert_eq!(c.lire(), ReleveDisque::default(), "le premier relevé suit l'amorçage de ~1 ms : pas de valeur");
            let _ = c.lire();
        }
    }

    #[test]
    fn disque_masque_vers_lettres() {
        assert_eq!(lettres_du_masque(0), Vec::<char>::new());
        assert_eq!(lettres_du_masque(0b101), vec!['A', 'C']);
        assert_eq!(lettres_du_masque(1 << 25), vec!['Z']);
    }

    #[test]
    fn disque_pourcent_libre_borne_et_total_nul() {
        assert_eq!(pourcent_libre(25, 100), Some(25.0));
        assert_eq!(pourcent_libre(500, 100), Some(100.0));
        assert_eq!(pourcent_libre(0, 0), None);
    }

    #[test]
    fn disque_lecteurs_locaux_contiennent_le_systeme() {
        assert!(lister_lecteurs().contains(&'C'));
    }

    #[test]
    fn disque_compteurs_d_un_lecteur_ne_paniquent_pas() {
        // Le lecteur C: existe : sinon PDH refuse et `None` est un résultat honnête (débit global ensuite).
        if let Some(c) = CompteursDisque::ouvrir_pour(Some('C')) {
            assert_eq!(c.lecteur, Some('C'));
            let _ = c.lire();
            let _ = c.lire();
        }
        // Instance inexistante : PDH l'accepte à l'ajout, l'état du compteur après l'amorçage la refuse
        assert!(CompteursDisque::ouvrir_pour(Some('~')).is_none(), "un lecteur inexistant doit être refusé");
    }

    #[test]
    fn disque_espace_libre_du_lecteur_systeme() {
        let (libre, total) = espace_libre("C:\\").expect("espace C:");
        assert!(total > 0 && libre <= total);
    }

    #[test]
    fn disque_chemin_inexistant_donne_rien() {
        assert_eq!(espace_libre("Q:\\dossier\\qui\\n\\existe\\pas"), None);
    }

    #[test]
    fn disque_compteurs_se_liberent_et_ne_paniquent_pas() {
        if let Some(mut c) = CompteursDisque::ouvrir() {
            let _ = c.lire();
            let r = c.lire();
            for v in [r.lecture, r.ecriture].into_iter().flatten() {
                assert!(v >= 0.0);
            }
            if let Some(a) = r.actif {
                assert!((0.0..=100.0).contains(&a));
            }
            c.liberer();
            c.liberer(); // idempotent
            assert_eq!(c.lire(), ReleveDisque::default());
        }
    }
}
