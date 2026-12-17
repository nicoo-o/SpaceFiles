// N52 : démarrage de secours. Un témoin liste les processus dont le démarrage n'est pas terminé (un PID par ligne) ; un PID
// mort resté là est un plantage au démarrage. Deux d'affilée : la fenêtre s'ouvre sans index ni résident et sans lire les
// réglages (ils restent tels quels sur le disque, rien n'est enregistré). Un démarrage réussi efface le témoin, donc le
// lancement suivant redevient normal. PID plutôt que compteur : deux fenêtres lancées coup sur coup ne passent pas pour
// deux plantages.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

const TEMOIN: &str = "temoin-demarrage";
/// Plantages au démarrage d'affilée qui déclenchent le secours
const SEUIL: usize = 2;
/// Au-delà, le démarrage est réussi (la fermeture normale et l'arrêt de Windows le disent plus tôt)
const DELAI_S: u64 = 10;
/// Affiché dans la barre d'état tant que le secours dure, avec le moyen d'en sortir
pub const TEXTE: &str = "DÉMARRAGE DE SECOURS · RÉGLAGES IGNORÉS, SANS INDEX · FERMEZ PUIS ROUVREZ";

#[cfg(not(test))]
static ACTIF: AtomicBool = AtomicBool::new(false);
// En test, propre à chaque fil : un test en secours ne change pas le comportement des autres
#[cfg(test)]
thread_local!(pub static ACTIF: AtomicBool = const { AtomicBool::new(false) });

/// Ce processus a-t-il inscrit son démarrage ? Sinon (résident, essai, tests) le témoin n'est jamais touché à la sortie
static INSCRIT: AtomicBool = AtomicBool::new(false);

pub fn actif() -> bool {
    #[cfg(not(test))]
    return ACTIF.load(Ordering::Relaxed);
    #[cfg(test)]
    return ACTIF.with(|a| a.load(Ordering::Relaxed));
}

fn pids(chemin: &Path) -> Vec<u32> {
    std::fs::read_to_string(chemin).unwrap_or_default().lines().filter_map(|l| l.trim().parse().ok()).collect()
}

fn ecrire(chemin: &Path, liste: &[u32]) {
    if liste.is_empty() {
        let _ = std::fs::remove_file(chemin);
    } else {
        // Les huit derniers suffisent : le témoin ne grossit pas si le secours plante lui aussi
        let texte: String = liste[liste.len().saturating_sub(8)..].iter().map(|p| format!("{p}\n")).collect();
        crate::atomique::ecrire_journalise(chemin, texte.as_bytes(), "session");
    }
}

/// Au début d'un démarrage : faut-il le secours ? `essai` : le témoin est lu, jamais incrémenté
fn inscrire(chemin: &Path, pid: u32, vivant: &dyn Fn(u32) -> bool, essai: bool) -> bool {
    let mut liste = pids(chemin);
    let secours = liste.iter().filter(|p| !vivant(**p)).count() >= SEUIL;
    if !essai {
        liste.push(pid);
        if let Some(d) = chemin.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        ecrire(chemin, &liste);
    }
    secours
}

/// Sortie du témoin. `reussi` : les plantages passés sont oubliés ; sinon (argument confié à l'Explorateur) seul notre PID part
fn clore(chemin: &Path, pid: u32, vivant: &dyn Fn(u32) -> bool, reussi: bool) {
    let mut liste = pids(chemin);
    liste.retain(|p| *p != pid && (!reussi || vivant(*p)));
    ecrire(chemin, &liste);
}

fn chemin() -> Option<PathBuf> {
    Some(crate::reglages::dossier_donnees(true)?.join(TEMOIN))
}

/// À appeler une fois par fenêtre, avant toute lecture des réglages
pub fn commencer() {
    let Some(c) = chemin() else { return };
    // Essais et bancs de mesure : un processus tué par le script n'est pas un plantage
    let essai = crate::defaut::sans_registre() || std::env::var_os(crate::chrono_demarrage::VARIABLE).is_some();
    let secours = inscrire(&c, std::process::id(), &crate::fenetre::processus_vivant, essai);
    INSCRIT.store(!essai, Ordering::Relaxed);
    #[cfg(not(test))]
    ACTIF.store(secours, Ordering::Relaxed);
    #[cfg(test)]
    ACTIF.with(|a| a.store(secours, Ordering::Relaxed));
    if secours {
        crate::journal::ecrire(crate::journal::Niveau::Avert, "main", "demarrage de secours apres deux plantages au demarrage");
    }
}

fn sortir(reussi: bool) {
    if INSCRIT.load(Ordering::Relaxed) {
        if let Some(c) = chemin() {
            clore(&c, std::process::id(), &crate::fenetre::processus_vivant, reussi);
        }
    }
}

/// Démarrage terminé : délai passé, fermeture normale ou arrêt de Windows
pub fn reussir() {
    sortir(true);
}

/// Sortie sans fenêtre : ni réussite ni plantage
pub fn abandonner() {
    sortir(false);
}

/// Dans un fil : un plantage du fil d'interface emporte tout le processus, donc ce fil aussi
pub fn surveiller() {
    let _ = std::thread::Builder::new().name("temoin-demarrage".into()).spawn(|| {
        std::thread::sleep(std::time::Duration::from_secs(DELAI_S));
        reussir();
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temoin(nom: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("sf-secours-{nom}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d.join(TEMOIN)
    }

    #[test]
    fn deux_plantages_d_affilee_donnent_le_secours_puis_un_succes_rend_le_demarrage_normal() {
        let c = temoin("plantages");
        let mort = |_: u32| false;
        assert!(!inscrire(&c, 10, &mort, false), "premier lancement");
        assert!(!inscrire(&c, 11, &mort, false), "un seul plantage");
        assert!(inscrire(&c, 12, &mort, false), "deux plantages : secours");
        clore(&c, 12, &mort, true);
        assert!(!c.exists(), "un démarrage réussi efface le témoin");
        assert!(!inscrire(&c, 13, &mort, false), "retour au démarrage normal");
        let _ = std::fs::remove_dir_all(c.parent().unwrap());
    }

    #[test]
    fn fermeture_normale_arret_de_windows_fenetre_voisine_et_essai_ne_comptent_pas() {
        let c = temoin("normal");
        let mort = |_: u32| false;
        // Fermeture normale et arrêt de Windows passent par `reussir` : dix fois de suite, jamais de secours
        for pid in 0..10 {
            assert!(!inscrire(&c, pid, &mort, false));
            clore(&c, pid, &mort, true);
        }
        // Trois fenêtres en cours de démarrage en même temps : vivantes, donc pas des plantages
        for pid in 20..23 {
            assert!(!inscrire(&c, pid, &|_| true, false));
        }
        let _ = std::fs::remove_file(&c);
        // Un essai n'écrit rien, même répété ; il lit seulement un témoin posé à la main
        for pid in 30..34 {
            assert!(!inscrire(&c, pid, &mort, true));
        }
        assert!(!c.exists());
        std::fs::create_dir_all(c.parent().unwrap()).unwrap();
        std::fs::write(&c, "1\n2\n").unwrap();
        assert!(inscrire(&c, 40, &mort, true));
        assert_eq!(std::fs::read_to_string(&c).unwrap(), "1\n2\n");
        // L'argument confié à l'Explorateur retire notre PID sans pardonner les plantages
        inscrire(&c, 41, &mort, false);
        clore(&c, 41, &mort, false);
        assert_eq!(pids(&c), [1, 2]);
        let _ = std::fs::remove_dir_all(c.parent().unwrap());
    }

    #[test]
    fn le_secours_n_ecrase_ni_ne_lit_les_reglages_et_ne_lance_ni_index_ni_resident() {
        let d = temoin("reglages");
        let d = d.parent().unwrap();
        std::fs::create_dir_all(d).unwrap();
        let f = d.join("reglages.toml");
        let avant = "format = 1\nsons = false\nepingles = [\"D:\\\\Photos\"]\n";
        std::fs::write(&f, avant).unwrap();
        ACTIF.with(|a| a.store(true, Ordering::Relaxed));
        crate::reglages::verifier_secours(&f);
        ACTIF.with(|a| a.store(false, Ordering::Relaxed));
        assert_eq!(std::fs::read_to_string(&f).unwrap(), avant);
        let _ = std::fs::remove_dir_all(d);
        // Les gardes (lecture du source : les déclencher pour de vrai toucherait au disque et au résident du PC)
        let index = include_str!("index.rs");
        for debut in ["fn demarrer_verrouille() {", "pub fn reconstruire() {", "fn charger() -> Option<Index> {"] {
            let corps = &index[index.find(debut).expect(debut)..];
            assert!(corps.lines().nth(1).unwrap().contains("crate::secours::actif()"), "{debut}");
        }
        assert!(include_str!("raccourci.rs").contains("if crate::secours::actif() {\n        return;"));
        assert!(TEXTE.contains("SECOURS") && TEXTE.contains("ROUVREZ"));
    }
}
