// Relevé de l'espace libre (S2) : la partie Win32 de `historique.rs`. Dans le résident, une seule minuterie lente et un
// fil court par relevé (le fil de la boucle de messages porte le crochet clavier Win+E : il ne touche ni disque ni
// fichier) : réveil, mesure, écriture, rien gardé. Dans la fenêtre, `charger` lit le fichier à l'ouverture de la page
// VUE D'ENSEMBLE, qui le libère en la quittant.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

use windows::core::PCWSTR;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::Storage::FileSystem::{GetDriveTypeW, GetLogicalDrives, GetVolumeNameForVolumeMountPointW};
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::UI::WindowsAndMessaging::{KillTimer, PostMessageW, WM_APP};

use super::historique::{self as h, Guid, Historique, Lecture, Mesure, Volume, HEURE_S};
use crate::minuteries::{armer_minuterie, MINUTERIE_HISTORIQUE};
use crate::sante::disque;

/// Résident : délai (secondes, en wparam) avant le prochain relevé ; 0 : réglage coupé, plus de minuterie
pub const WM_ECHEANCE: u32 = WM_APP + 25;
/// Résident : une fenêtre vient de changer le réglage
pub const WM_REGLER: u32 = WM_APP + 26;

pub fn maintenant() -> u32 {
    super::declencheurs::maintenant_s().min(u32::MAX as u64) as u32
}

/// Les disques fixes qui ont un GUID de volume. Le type est demandé AVANT tout le reste : rien n'est ouvert sur une clé,
/// un CD ou un lecteur réseau ; un lecteur `subst` n'a pas de GUID.
pub fn disques_fixes() -> Vec<(char, Guid)> {
    // SAFETY : appel sans argument qui lit un masque de bits.
    let masque = unsafe { GetLogicalDrives() };
    // Une boucle simple : la chaîne d'itérateurs équivalente pesait près de 2 Ko de plus dans l'exe
    let mut v = Vec::new();
    for b in 0..26u8 {
        // « X: » puis la barre oblique inversée et NUL
        let racine = [u16::from(b'A' + b), u16::from(b':'), u16::from(b'\\'), 0];
        // SAFETY : `racine` est terminé par NUL et vit pendant l'appel.
        if masque & (1 << b) == 0 || !h::releve_permis(unsafe { GetDriveTypeW(PCWSTR(racine.as_ptr())) }) {
            continue;
        }
        // 49 caractères suffisent au nom « Volume{GUID} » complet (doc de la fonction : prévoir 50)
        let mut nom = [0u16; 64];
        // SAFETY : `racine` finit par une barre oblique inversée puis NUL ; Windows écrit au plus `nom.len()` caractères.
        if unsafe { GetVolumeNameForVolumeMountPointW(PCWSTR(racine.as_ptr()), &mut nom) }.is_ok() {
            let fin = nom.iter().position(|&c| c == 0).unwrap_or(nom.len());
            if let Some(guid) = h::guid_depuis_nom(&String::from_utf16_lossy(&nom[..fin])) {
                v.push(((b'A' + b) as char, guid));
            }
        }
    }
    v
}

fn mesurer() -> Vec<Mesure> {
    disques_fixes()
        .into_iter()
        .filter_map(|(lettre, guid)| disque::espace_libre(&format!("{lettre}:\\")).map(|(libre, total)| Mesure { guid, lettre, libre, total }))
        .collect()
}

/// `%LOCALAPPDATA%\SpaceFiles\espace-historique.bin` ; aucun accès aux données réelles pendant les tests
fn chemin() -> Option<PathBuf> {
    if cfg!(test) {
        return None;
    }
    Some(crate::reglages::dossier_donnees(true)?.join(h::FICHIER))
}

// ───────────────────────── Résident ─────────────────────────

static EN_COURS: AtomicBool = AtomicBool::new(false);
static DEMANDE: AtomicBool = AtomicBool::new(false);

/// Demande un relevé s'il est dû : au démarrage du résident, à l'échéance, au retour de veille, au changement du réglage.
/// Un seul fil à la fois ; une demande arrivée pendant un relevé en refait un tour.
/// Invariant (unsafe) : fil de la fenêtre `hwnd` (la minuterie y est armée).
pub unsafe fn demander(hwnd: HWND) {
    // Échéance de repli AVANT tout : si le fil ne part pas ou si son message se perd, la minuterie n'est pas perdue.
    // WM_ECHEANCE la remplace (ou la détruit, réglage coupé)
    regler_echeance(hwnd, HEURE_S);
    DEMANDE.store(true, Ordering::SeqCst);
    if EN_COURS.swap(true, Ordering::SeqCst) {
        return;
    }
    let cible = hwnd.0 as isize;
    if std::thread::Builder::new().name("historique-espace".into()).spawn(move || fil(cible)).is_err() {
        EN_COURS.store(false, Ordering::SeqCst);
        crate::journal::ecrire(crate::journal::Niveau::Avert, "historique", "relevé de l'espace libre impossible à lancer : nouvel essai dans une heure");
    }
}

fn fil(cible: isize) {
    loop {
        while DEMANDE.swap(false, Ordering::SeqCst) {
            let delai = passe();
            // SAFETY : poster à une fenêtre détruite échoue sans effet ; aucune mémoire n'est transmise
            if unsafe { PostMessageW(HWND(cible as *mut _), WM_ECHEANCE, WPARAM(delai as usize), LPARAM(0)) }.is_err() {
                crate::journal::ecrire(crate::journal::Niveau::Avert, "historique", "échéance du relevé non transmise au résident : nouvel essai dans une heure");
            }
        }
        EN_COURS.store(false, Ordering::SeqCst);
        // Une demande a pu tomber entre le dernier test et la libération du drapeau
        if !DEMANDE.load(Ordering::SeqCst) || EN_COURS.swap(true, Ordering::SeqCst) {
            break;
        }
    }
}

/// Un relevé, sur le fil court : rend le délai avant le suivant (0 : réglage coupé)
fn passe() -> u32 {
    decider(crate::reglages::historique_espace_relu(), || chemin().map_or(HEURE_S, |c| h::relever(&c, &mesurer(), maintenant(), HEURE_S)))
}

/// Réglage coupé : rien n'est mesuré ni écrit, et l'échéance 0 détruit la minuterie
fn decider(actif: bool, relever: impl FnOnce() -> u32) -> u32 {
    if actif {
        relever()
    } else {
        0
    }
}

/// Durée de la minuterie (ms) pour une échéance en secondes, bornée à une heure ; `None` : pas de minuterie
fn duree_minuterie(secondes: u32) -> Option<u32> {
    // Une demi-seconde de marge : une minuterie en avance d'un rien ne relèverait pas et repasserait une minute après
    (secondes != 0).then(|| secondes.min(HEURE_S) * 1000 + 500)
}

/// Réarme l'unique minuterie sur l'échéance (0 : la détruit)
/// Invariant (unsafe) : fil de la fenêtre `hwnd`.
pub unsafe fn regler_echeance(hwnd: HWND, secondes: u32) {
    match duree_minuterie(secondes) {
        Some(ms) => {
            armer_minuterie(hwnd, MINUTERIE_HISTORIQUE, ms);
        }
        None => {
            let _ = KillTimer(hwnd, MINUTERIE_HISTORIQUE);
        }
    }
}

// ───────────────────────── Fenêtre ─────────────────────────

/// Ce que la page VUE D'ENSEMBLE garde tant qu'elle est affichée
pub struct Page {
    pub historique: Historique,
    /// Disques fixes branchés à l'ouverture de la page
    pub presents: Vec<(char, Guid)>,
    /// Heures UTC des nettoyages du journal
    pub nettoyages: Vec<u32>,
    /// Pourquoi le fichier n'a pas pu être lu
    pub probleme: Option<&'static str>,
    /// Réglage `historique_espace`
    pub actif: bool,
}

impl Page {
    pub fn volume_de(&self, lettre: char) -> Option<&Volume> {
        let guid = self.presents.iter().find(|p| p.0 == lettre)?.1;
        self.historique.volumes.iter().find(|v| v.guid == guid)
    }

    /// Volumes de l'historique qui ne sont plus branchés
    pub fn absents(&self) -> impl Iterator<Item = &Volume> {
        self.historique.volumes.iter().filter(|v| !self.presents.iter().any(|p| p.1 == v.guid))
    }
}

/// Lit le fichier et le journal de nettoyage (à l'ouverture de la page, jamais pendant le dessin)
pub fn charger() -> Page {
    let presents = disques_fixes();
    let actif = crate::reglages::actuels().historique_espace;
    let (historique, probleme) = match chemin().map(|c| h::lire(&c)) {
        Some(Lecture::Ok(x)) => (x, None),
        Some(Lecture::Illisible) => (Historique::default(), Some("HISTORIQUE ILLISIBLE : IL SERA REMPLACÉ AU PROCHAIN RELEVÉ")),
        Some(Lecture::PlusRecent) => (Historique::default(), Some("HISTORIQUE D'UNE VERSION PLUS RÉCENTE : METTEZ SPACEFILES À JOUR")),
        Some(Lecture::Inaccessible) => (Historique::default(), Some("HISTORIQUE INACCESSIBLE : VÉRIFIEZ LES DROITS, PUIS ROUVREZ LA PAGE")),
        Some(Lecture::Absent) | None => (Historique::default(), None),
    };
    let nettoyages = h::nettoyages(&crate::journal_historique::instantane(), decalage_local());
    Page { historique, presents, nettoyages, probleme, actif }
}

/// Heure locale moins UTC, en secondes, au quart d'heure (le journal de nettoyage est daté en heure locale)
fn decalage_local() -> i64 {
    // SAFETY : appel sans argument, qui rend une structure par valeur
    let s = unsafe { GetLocalTime() };
    let local = h::secondes(i64::from(s.wYear), i64::from(s.wMonth), i64::from(s.wDay), i64::from(s.wHour), i64::from(s.wMinute));
    (local - i64::from(maintenant()) + 450).div_euclid(900) * 900
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::historique::{Releve, JOUR_S};

    /// Série synthétique : 90 jours sur le premier disque fixe avec deux trous, un volume débranché, deux nettoyages
    fn serie_d_essai(presents: Vec<(char, Guid)>, actif: bool, fin: u32) -> Page {
        let systeme = presents.first().copied().unwrap_or(('C', [1; 16]));
        let serie = |de: u32, a: u32, libre: &dyn Fn(u32) -> u32| -> Vec<Releve> { (0..=(de - a) * 24).map(|i| Releve { t: fin - de * JOUR_S + i * HEURE_S, libre: libre(i) }).collect() };
        let mut r = serie(89, 0, &|i| 150 * 1024 - i * 32 + if i > 77 * 24 { 9 * 1024 } else { 0 });
        r.retain(|x| {
            let age = (fin - x.t) / JOUR_S;
            !(4..6).contains(&age) && !(30..41).contains(&age)
        });
        let volumes = vec![
            Volume { guid: systeme.1, lettre: systeme.0, total: 476 * 1024, vu: fin, releves: r },
            Volume { guid: [0xE5; 16], lettre: 'E', total: 931 * 1024, vu: fin - 20 * JOUR_S, releves: serie(34, 20, &|i| 400 * 1024 - i * 60) },
        ];
        Page { historique: Historique { volumes }, presents, nettoyages: vec![fin - 12 * JOUR_S, fin - 2 * JOUR_S], probleme: None, actif }
    }

    /// Pour les captures : écrit la série dans le faux profil désigné par `SPACEFILES_SERIE_SORTIE` (le dossier
    /// `SpaceFiles` de son faux `LOCALAPPDATA`), avec le GUID réel du disque système pour qu'elle s'affiche sous C:
    #[test]
    #[ignore = "écrit un fichier : à lancer à la main avec SPACEFILES_SERIE_SORTIE"]
    fn ecrit_la_serie_synthetique() {
        let dossier = PathBuf::from(std::env::var("SPACEFILES_SERIE_SORTIE").expect("SPACEFILES_SERIE_SORTIE"));
        let p = serie_d_essai(disques_fixes(), true, maintenant());
        std::fs::write(dossier.join(h::FICHIER), h::encoder(&p.historique)).unwrap();
    }

    #[test]
    fn le_disque_systeme_est_fixe_et_a_un_guid() {
        let d = disques_fixes();
        assert!(d.iter().any(|p| p.0 == 'C'), "{d:?}");
        assert!(mesurer().iter().any(|m| m.lettre == 'C' && m.total >= m.libre && m.total > 0));
    }

    #[test]
    fn reglage_coupe_ni_releve_ni_minuterie_et_rearmement_borne() {
        assert_eq!(decider(false, || panic!("rien ne doit être relevé")), 0);
        assert_eq!(decider(true, || 1234), 1234);
        assert_eq!(duree_minuterie(0), None);
        assert_eq!(duree_minuterie(60), Some(60_500));
        // L'échéance de repli, et tout ce qui la dépasse, tiennent dans une heure
        assert_eq!(duree_minuterie(HEURE_S), Some(3_600_500));
        assert_eq!(duree_minuterie(u32::MAX), Some(3_600_500));
    }

    #[test]
    fn aucun_acces_au_fichier_reel_pendant_les_tests() {
        assert_eq!(chemin(), None);
        assert!(charger().historique.volumes.is_empty());
    }

    #[test]
    fn serie_d_essai_a_des_trous_et_un_absent() {
        let fin = 1_796_212_800;
        let p = serie_d_essai(vec![('C', [9; 16])], true, fin);
        let v = p.volume_de('C').unwrap();
        assert_eq!(h::trace(&v.releves, fin, 90, h::echelle(&v.releves)).len(), 3);
        assert_eq!(p.absents().map(|v| v.lettre).collect::<Vec<_>>(), vec!['E']);
        assert!(h::baisse(&v.releves, fin).is_some() && h::prevision(&v.releves, fin).is_some());
        assert!(h::enregistrer(&mut p.historique.clone(), &[], fin, 1) == false);
    }
}
