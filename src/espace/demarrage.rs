// Page DÉMARRAGE de ESPACE (E7) : ce qui se lance à l'ouverture de session, avec son état, et de quoi l'activer ou le
// désactiver. Sources : clés `Run` (HKCU, HKLM, HKLM 32 bits) et dossiers Démarrage (utilisateur et commun).
// L'état est celui que lit et écrit le Gestionnaire des tâches : `HKCU\...\Explorer\StartupApproved\{Run,Run32,StartupFolder}`,
// une valeur binaire de 12 octets par entrée (premier octet pair = activé, impair = désactivé ; absente = activé).
// Désactiver ne supprime rien : la clé `Run` et le raccourci restent en place, seule la valeur approuvée change, et
// cela ne demande aucun droit d'administrateur. Aucune mesure du coût de démarrage (décision du plan, § 8).

use crate::stockages;
use windows::Win32::System::Registry::{HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};

const RUN: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Run";
const RUN_32: &str = r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Run";
/// Clé de l'état (sous HKCU) ; une sous-clé par origine
pub const BASE_APPROUVEE: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved";

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Origine {
    RunUtilisateur,
    RunMachine,
    RunMachine32,
    DossierUtilisateur,
    DossierCommun,
}

impl Origine {
    /// Sous-clé de `StartupApproved` qui porte l'état de cette origine
    pub fn sous_cle(self) -> &'static str {
        match self {
            Origine::RunUtilisateur | Origine::RunMachine => "Run",
            Origine::RunMachine32 => "Run32",
            Origine::DossierUtilisateur | Origine::DossierCommun => "StartupFolder",
        }
    }
    pub fn libelle(self) -> &'static str {
        match self {
            Origine::RunUtilisateur => "REGISTRE · UTILISATEUR",
            Origine::RunMachine => "REGISTRE · MACHINE",
            Origine::RunMachine32 => "REGISTRE · MACHINE 32 BITS",
            Origine::DossierUtilisateur => "DOSSIER DÉMARRAGE",
            Origine::DossierCommun => "DOSSIER DÉMARRAGE COMMUN",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entree {
    /// Nom de la valeur `Run` ou du fichier du dossier Démarrage (clé de l'état)
    pub nom: String,
    pub commande: String,
    pub origine: Origine,
    pub actif: bool,
}

/// État d'après la valeur approuvée : absente ou vide = activé ; premier octet impair = désactivé
pub fn est_actif(octets: Option<&[u8]>) -> bool {
    octets.and_then(|o| o.first()).is_none_or(|b| b & 1 == 0)
}

pub fn octets_actif() -> [u8; 12] {
    let mut o = [0u8; 12];
    o[0] = 2;
    o
}

/// Valeur « désactivé » : 3, trois zéros, puis l'instant de la désactivation (FILETIME, 8 octets)
pub fn octets_inactif(filetime: u64) -> [u8; 12] {
    let mut o = [0u8; 12];
    o[0] = 3;
    o[4..].copy_from_slice(&filetime.to_le_bytes());
    o
}

/// Maintenant en FILETIME (intervalles de 100 ns depuis 1601)
pub fn filetime_maintenant() -> u64 {
    let depuis_1970 = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos() / 100) as u64;
    depuis_1970 + 11_644_473_600 * 10_000_000
}

/// Actifs d'abord, puis par nom (sans tenir compte de la casse)
pub fn trier(v: &mut [Entree]) {
    crate::tri::trier_par(v, |a, b| b.actif.cmp(&a.actif).then_with(|| a.nom.to_lowercase().cmp(&b.nom.to_lowercase())).then_with(|| a.origine.cmp(&b.origine)));
}

/// Les valeurs approuvées d'une sous-clé, cherchées sans tenir compte de la casse du nom
fn etat_de(approuvees: &[(String, Vec<u8>)], nom: &str) -> bool {
    est_actif(approuvees.iter().find(|(n, _)| n.eq_ignore_ascii_case(nom)).map(|(_, o)| o.as_slice()))
}

fn approuvees(base: &str, sous: &str) -> Vec<(String, Vec<u8>)> {
    stockages::ouvrir(HKEY_CURRENT_USER, &format!("{base}\\{sous}")).map(|c| stockages::valeurs_binaires(&c)).unwrap_or_default()
}

fn lire_run(racine: HKEY, chemin: &str, origine: Origine, sortie: &mut Vec<Entree>) {
    let Some(c) = stockages::ouvrir(racine, chemin) else { return };
    let etats = approuvees(BASE_APPROUVEE, origine.sous_cle());
    for (nom, commande) in stockages::valeurs(&c) {
        let actif = etat_de(&etats, &nom);
        sortie.push(Entree { nom, commande, origine, actif });
    }
}

fn lire_dossier(dossier: &std::path::Path, origine: Origine, sortie: &mut Vec<Entree>) {
    let Ok(rd) = std::fs::read_dir(dossier) else { return };
    let etats = approuvees(BASE_APPROUVEE, origine.sous_cle());
    for e in rd.flatten() {
        let nom = e.file_name().to_string_lossy().to_string();
        if nom.eq_ignore_ascii_case("desktop.ini") || !e.path().is_file() {
            continue;
        }
        let actif = etat_de(&etats, &nom);
        sortie.push(Entree { commande: e.path().to_string_lossy().to_string(), nom, origine, actif });
    }
}

/// Tout ce qui démarre avec la session, trié. Lecture seule.
pub fn lister() -> Vec<Entree> {
    let mut v = Vec::new();
    lire_run(HKEY_CURRENT_USER, RUN, Origine::RunUtilisateur, &mut v);
    lire_run(HKEY_LOCAL_MACHINE, RUN, Origine::RunMachine, &mut v);
    lire_run(HKEY_LOCAL_MACHINE, RUN_32, Origine::RunMachine32, &mut v);
    if let Ok(a) = std::env::var("APPDATA") {
        lire_dossier(&std::path::Path::new(&a).join(r"Microsoft\Windows\Start Menu\Programs\Startup"), Origine::DossierUtilisateur, &mut v);
    }
    if let Ok(p) = std::env::var("ProgramData") {
        lire_dossier(&std::path::Path::new(&p).join(r"Microsoft\Windows\Start Menu\Programs\StartUp"), Origine::DossierCommun, &mut v);
    }
    trier(&mut v);
    v
}

/// Écrit l'état voulu sous `base` (HKCU) pour une entrée ; vrai si l'écriture a réussi
pub fn ecrire_etat(base: &str, origine: Origine, nom: &str, actif: bool) -> bool {
    let octets = if actif { octets_actif() } else { octets_inactif(filetime_maintenant()) };
    stockages::ecrire_binaire_hkcu(&format!("{base}\\{}", origine.sous_cle()), nom, &octets)
}

/// Lit l'état d'une entrée sous `base` (HKCU)
pub fn lire_etat(base: &str, origine: Origine, nom: &str) -> bool {
    etat_de(&approuvees(base, origine.sous_cle()), nom)
}

/// Inverse l'état d'une entrée et rend l'état relu (le registre fait foi) ; `None` si l'écriture a échoué
pub fn basculer(e: &Entree) -> Option<bool> {
    if !ecrire_etat(BASE_APPROUVEE, e.origine, &e.nom, !e.actif) {
        return None;
    }
    Some(lire_etat(BASE_APPROUVEE, e.origine, &e.nom))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entree(nom: &str, actif: bool, origine: Origine) -> Entree {
        Entree { nom: nom.into(), commande: "c.exe".into(), origine, actif }
    }

    #[test]
    fn etat_depuis_les_octets() {
        assert!(est_actif(None), "valeur absente = activé");
        assert!(est_actif(Some(&[])));
        assert!(est_actif(Some(&[2, 0, 0, 0])));
        assert!(est_actif(Some(&[6, 0, 0, 0])));
        assert!(!est_actif(Some(&[3, 0, 0, 0])));
        assert!(!est_actif(Some(&[7, 0, 0, 0])));
    }

    #[test]
    fn octets_ecrits_ont_la_forme_du_gestionnaire_des_taches() {
        assert_eq!(octets_actif(), [2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        let o = octets_inactif(0x0102_0304_0506_0708);
        assert_eq!(&o[..4], &[3, 0, 0, 0]);
        assert_eq!(&o[4..], &[8, 7, 6, 5, 4, 3, 2, 1]);
        assert!(!est_actif(Some(&o)) && est_actif(Some(&octets_actif())));
    }

    #[test]
    fn filetime_est_apres_2024() {
        // 2024-01-01 en FILETIME ≈ 133 485 408 000 000 000
        assert!(filetime_maintenant() > 133_485_408_000_000_000);
    }

    #[test]
    fn tri_actifs_d_abord_puis_nom() {
        let mut v = vec![entree("zeta", true, Origine::RunUtilisateur), entree("Alpha", false, Origine::RunMachine), entree("beta", true, Origine::RunUtilisateur)];
        trier(&mut v);
        let noms: Vec<_> = v.iter().map(|e| e.nom.as_str()).collect();
        assert_eq!(noms, ["beta", "zeta", "Alpha"]);
    }

    #[test]
    fn nom_cherche_sans_casse_dans_les_valeurs_approuvees() {
        let a = vec![("OneDrive".to_string(), vec![3, 0, 0, 0]), ("Autre".to_string(), vec![2, 0, 0, 0])];
        assert!(!etat_de(&a, "onedrive"));
        assert!(etat_de(&a, "autre"));
        assert!(etat_de(&a, "inconnu"));
    }

    #[test]
    fn sous_cles_par_origine() {
        assert_eq!(Origine::RunUtilisateur.sous_cle(), "Run");
        assert_eq!(Origine::RunMachine.sous_cle(), "Run");
        assert_eq!(Origine::RunMachine32.sous_cle(), "Run32");
        assert_eq!(Origine::DossierCommun.sous_cle(), "StartupFolder");
    }

    /// Entrée de test dans une clé jetable de HKCU (jamais dans la vraie `StartupApproved`) : désactivée, relue,
    /// réactivée, relue, puis la clé de test est supprimée.
    #[test]
    fn desactiver_puis_reactiver_une_entree_de_test() {
        let base = r"Software\SpaceFilesTest\StartupApproved";
        let (nom, o) = ("EntreeDeTest", Origine::RunUtilisateur);
        assert!(lire_etat(base, o, nom), "sans valeur : activée");
        assert!(ecrire_etat(base, o, nom, false));
        assert!(!lire_etat(base, o, nom), "désactivée");
        assert!(ecrire_etat(base, o, nom, true));
        assert!(lire_etat(base, o, nom), "réactivée");
        let sous = format!("{base}\\{}", o.sous_cle());
        assert!(stockages::supprimer_cle_hkcu(&sous));
        assert!(stockages::supprimer_cle_hkcu(base));
        assert!(stockages::supprimer_cle_hkcu(r"Software\SpaceFilesTest"));
    }

    #[test]
    #[ignore = "lit le vrai registre et les vrais dossiers Démarrage"]
    fn lecture_reelle() {
        let v = lister();
        for e in &v {
            eprintln!("{:?} {} {} {}", e.origine, e.actif, e.nom, e.commande);
        }
        assert!(v.iter().all(|e| !e.nom.is_empty()));
    }
}
