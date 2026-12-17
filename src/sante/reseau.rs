// Réseau : débit reçu / émis (octets par seconde) des interfaces PHYSIQUES seulement. `GetIfTable2` liste aussi la
// boucle locale, les tunnels et les cartes virtuelles (Hyper-V, VPN) : les compter doublerait ou fausserait le débit
// (avis du 23/11). Critère : drapeau `HardwareInterface` de l'interface, et ni boucle locale ni tunnel par le type.
// Le débit est un delta entre deux relevés des compteurs cumulés ; un compteur qui recule (interface retirée) donne un trou.

use windows::Win32::Foundation::NO_ERROR;
use windows::Win32::NetworkManagement::IpHelper::{FreeMibTable, GetIfTable2, MIB_IF_ROW2, MIB_IF_TABLE2};

/// Types d'interface IANA exclus (ifType).
const IF_TYPE_SOFTWARE_LOOPBACK: u32 = 24;
const IF_TYPE_TUNNEL: u32 = 131;
/// Bit 0 de `InterfaceAndOperStatusFlags` : `HardwareInterface`.
const DRAPEAU_MATERIEL: u8 = 0b0000_0001;
/// Bit 1 : `FilterInterface` (interface de filtre posée sur une carte : pilote de pare-feu, de capture). Elle répète les
/// octets de la carte qu'elle filtre : la compter les doublerait.
const DRAPEAU_FILTRE: u8 = 0b0000_0010;

/// Octets cumulés (reçus, émis) de toutes les interfaces physiques.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OctetsReseau {
    pub recus: u64,
    pub emis: u64,
}

/// Fonction pure : une interface compte si elle est matérielle, n'est pas une interface de filtre et n'est ni la boucle locale ni un tunnel.
pub fn interface_physique(type_interface: u32, drapeaux: u8) -> bool {
    drapeaux & DRAPEAU_MATERIEL != 0 && drapeaux & DRAPEAU_FILTRE == 0 && type_interface != IF_TYPE_SOFTWARE_LOOPBACK && type_interface != IF_TYPE_TUNNEL
}

/// Fonction pure : somme des interfaces physiques dans une suite de (type, drapeaux, reçus, émis).
pub fn cumuler(interfaces: impl IntoIterator<Item = (u32, u8, u64, u64)>) -> OctetsReseau {
    let mut somme = OctetsReseau { recus: 0, emis: 0 };
    for (t, d, rx, tx) in interfaces {
        if interface_physique(t, d) {
            somme.recus = somme.recus.saturating_add(rx);
            somme.emis = somme.emis.saturating_add(tx);
        }
    }
    somme
}

/// Fonction pure : débit en octets/s entre deux cumuls. `None` si le temps est nul ou si un compteur a reculé.
pub fn debit(avant: OctetsReseau, apres: OctetsReseau, secondes: f64) -> Option<(f32, f32)> {
    if secondes <= 0.0 {
        return None;
    }
    let rx = apres.recus.checked_sub(avant.recus)?;
    let tx = apres.emis.checked_sub(avant.emis)?;
    Some(((rx as f64 / secondes) as f32, (tx as f64 / secondes) as f32))
}

/// Lit les cumuls des interfaces physiques. `None` si `GetIfTable2` échoue.
pub fn lire() -> Option<OctetsReseau> {
    let mut table: *mut MIB_IF_TABLE2 = std::ptr::null_mut();
    // SAFETY : `table` reçoit un bloc alloué par Windows ; il est libéré par `FreeMibTable` sur tous les chemins ci-dessous.
    if unsafe { GetIfTable2(&mut table) } != NO_ERROR || table.is_null() {
        return None;
    }
    // SAFETY : `table` non nul, rempli par GetIfTable2 : `NumEntries` lignes contiguës à partir de `Table`
    // (tableau de longueur déclarée 1, en réalité `NumEntries`). Le bloc reste valide jusqu'à FreeMibTable.
    let somme = unsafe {
        let n = (*table).NumEntries as usize;
        let premiere = std::ptr::addr_of!((*table).Table) as *const MIB_IF_ROW2;
        let lignes = std::slice::from_raw_parts(premiere, n);
        cumuler(
            lignes
                .iter()
                .map(|l| (l.Type, l.InterfaceAndOperStatusFlags._bitfield, l.InOctets, l.OutOctets)),
        )
    };
    // SAFETY : `table` vient de GetIfTable2 et n'est plus utilisée après ; libérée une seule fois.
    unsafe { FreeMibTable(table as *const _) };
    Some(somme)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ETHERNET: u32 = 6;
    const WIFI: u32 = 71;

    #[test]
    fn reseau_filtre_physique_exclut_boucle_virtuelles_et_tunnels() {
        assert!(interface_physique(ETHERNET, 1));
        assert!(interface_physique(WIFI, 1));
        assert!(!interface_physique(IF_TYPE_SOFTWARE_LOOPBACK, 1), "boucle locale");
        assert!(!interface_physique(IF_TYPE_TUNNEL, 1), "tunnel");
        assert!(!interface_physique(ETHERNET, 0), "virtuelle (sans drapeau matériel)");
        assert!(interface_physique(ETHERNET, 0b1111_0001), "les autres bits n'y changent rien");
        assert!(!interface_physique(ETHERNET, 0b011), "interface de filtre : double compte");
    }

    #[test]
    fn reseau_cumul_ne_somme_que_les_physiques() {
        let s = cumuler([
            (ETHERNET, 1, 100, 10),
            (WIFI, 1, 50, 5),
            (IF_TYPE_SOFTWARE_LOOPBACK, 1, 9_999, 9_999),
            (ETHERNET, 0, 7_777, 7_777),
            (ETHERNET, 0b011, 5_555, 5_555),
        ]);
        assert_eq!(s, OctetsReseau { recus: 150, emis: 15 }, "ni virtuelles ni interfaces de filtre");
    }

    #[test]
    fn reseau_debit_par_delta() {
        let a = OctetsReseau { recus: 1_000, emis: 500 };
        let b = OctetsReseau { recus: 3_000, emis: 1_500 };
        assert_eq!(debit(a, b, 2.0), Some((1_000.0, 500.0)));
        assert_eq!(debit(a, b, 0.0), None);
        assert_eq!(debit(b, a, 1.0), None, "compteur qui recule = trou");
    }

    #[test]
    fn reseau_lecture_reelle_sans_panique() {
        let a = lire().expect("GetIfTable2");
        let b = lire().expect("GetIfTable2");
        // Les cumuls ne reculent pas entre deux lectures rapprochées (sauf interface retirée entre-temps, très improbable).
        assert!(debit(a, b, 1.0).is_some(), "cumuls reçus/émis décroissants entre deux lectures");
    }
}
