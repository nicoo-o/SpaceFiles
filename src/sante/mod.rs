// Santé du PC : l'échantillonneur (S0) et sa première page, « Vue d'ensemble » (S1, `espace/vue_ensemble.rs`). Il relève
// CPU, mémoire, disque et réseau et garde les 60 derniers points (une minute à 1 s) dans des anneaux. SANS minuterie ni
// fil : la fenêtre appelle `echantillonner()` une fois par seconde, page affichée seulement (minuterie
// `MINUTERIE_SANTE`), et `liberer()` en la quittant (règle de docs/PLAN-SANTE-PC.md § 4 ter : l'échantillonneur n'existe
// que page affichée, rien ne tourne ni ne reste en mémoire hors page).
// Un relevé manquant est un trou dans l'anneau, jamais une valeur inventée.

pub mod anneau;
pub mod courbe;
pub mod cpu;
pub mod disque;
pub mod memoire;
pub mod reseau;

use anneau::Anneau;
use std::time::Instant;

/// Un relevé de l'espace de tous les lecteurs ne se fait qu'une fois toutes les `PERIODE_SYNTHESE` secondes (un volume
/// amovible peut être lent à répondre) ; le lecteur choisi, lui, est relu à chaque seconde.
const PERIODE_SYNTHESE: u32 = 5;

/// Un lecteur local et son espace (libre, total) en octets ; `None` si le volume ne répond pas (clé sans média, par exemple).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InfoLecteur {
    pub lettre: char,
    pub espace: Option<(u64, u64)>,
}

impl InfoLecteur {
    #[allow(dead_code)] // utilisé par les tests ; gardé pour le sélecteur de lecteur
    /// Racine du volume, ex. `C:\`.
    pub fn racine(&self) -> String {
        format!("{}:\\", self.lettre)
    }
}

pub struct Echantillonneur {
    /// Part de l'espace LIBRE du lecteur choisi, en % du total du volume.
    pub espace_libre: Anneau,
    /// Espace (libre, total) du lecteur choisi, octets, au dernier relevé.
    pub espace_courant: Option<(u64, u64)>,
    /// Tous les lecteurs locaux avec leur espace (synthèse), relue toutes les `PERIODE_SYNTHESE` secondes.
    pub lecteurs: Vec<InfoLecteur>,
    /// Lecteur dont le débit et le temps actif sont montrés (`None` : tous les disques physiques).
    pub lecteur: Option<char>,
    /// Vrai si le lecteur demandé n'a pas pu être suivi par PDH : le débit montré est alors celui de tous les disques.
    pub debit_global: bool,
    ticks: u32,
    pub cpu_utilisateur: Anneau,
    pub cpu_noyau: Anneau,
    pub cpu_inactif: Anneau,
    /// Part de mémoire utilisée, en % du total physique.
    pub memoire_utilisee: Anneau,
    pub disque_lecture: Anneau,
    pub disque_ecriture: Anneau,
    pub disque_actif: Anneau,
    pub reseau_recu: Anneau,
    pub reseau_emis: Anneau,
    /// Dernière composition mémoire exacte (octets), pour les chiffres et la barre utilisée / cache / libre.
    pub memoire_courante: Option<memoire::Memoire>,
    cpu_precedent: Option<cpu::TempsCpu>,
    reseau_precedent: Option<(reseau::OctetsReseau, Instant)>,
    compteurs_disque: Option<disque::CompteursDisque>,
}

impl Echantillonneur {
    /// Ouvre la requête PDH du disque (tous les disques physiques) ; les anneaux sont vides. Tests seulement : la page passe par
    /// `sans_requete` puis `choisir_lecteur`.
    #[cfg(test)]
    pub fn nouveau() -> Self {
        let mut e = Self::sans_requete();
        e.compteurs_disque = disque::CompteursDisque::ouvrir();
        e
    }

    /// Comme `nouveau`, sans requête PDH : quand `choisir_lecteur` suit aussitôt, une seule ouverture suffit.
    pub fn sans_requete() -> Self {
        Echantillonneur {
            espace_libre: Anneau::nouveau(),
            espace_courant: None,
            lecteurs: Vec::new(),
            lecteur: None,
            debit_global: false,
            ticks: 0,
            cpu_utilisateur: Anneau::nouveau(),
            cpu_noyau: Anneau::nouveau(),
            cpu_inactif: Anneau::nouveau(),
            memoire_utilisee: Anneau::nouveau(),
            disque_lecture: Anneau::nouveau(),
            disque_ecriture: Anneau::nouveau(),
            disque_actif: Anneau::nouveau(),
            reseau_recu: Anneau::nouveau(),
            reseau_emis: Anneau::nouveau(),
            memoire_courante: None,
            cpu_precedent: None,
            reseau_precedent: None,
            compteurs_disque: None,
        }
    }

    /// Un relevé de chaque source, à appeler une fois par seconde. Une source en échec ajoute un trou, rien d'autre.
    pub fn echantillonner(&mut self) {
        // CPU : deltas entre deux relevés ; le premier relevé n'a pas de valeur.
        let maintenant = cpu::lire();
        let repartition = match (self.cpu_precedent, maintenant) {
            (Some(avant), Some(apres)) => cpu::repartition(avant, apres),
            _ => None,
        };
        self.cpu_precedent = maintenant;
        self.cpu_utilisateur.pousser(repartition.map(|r| r.utilisateur));
        self.cpu_noyau.pousser(repartition.map(|r| r.noyau));
        self.cpu_inactif.pousser(repartition.map(|r| r.inactif));

        // Mémoire.
        self.memoire_courante = memoire::lire();
        self.memoire_utilisee.pousser(self.memoire_courante.map(|m| m.pourcent_utilisee()));

        // Disque : si la requête n'a pas pu s'ouvrir, trou.
        let d = self.compteurs_disque.as_ref().map(|c| c.lire()).unwrap_or_default();
        self.disque_lecture.pousser(d.lecture);
        self.disque_ecriture.pousser(d.ecriture);
        self.disque_actif.pousser(d.actif);

        // Réseau : débit par delta des cumuls, avec le temps réellement écoulé.
        let instant = Instant::now();
        let cumul = reseau::lire();
        let debit = match (self.reseau_precedent, cumul) {
            (Some((avant, t0)), Some(apres)) => reseau::debit(avant, apres, instant.duration_since(t0).as_secs_f64()),
            _ => None,
        };
        self.reseau_precedent = cumul.map(|c| (c, instant));
        self.reseau_recu.pousser(debit.map(|d| d.0));
        self.reseau_emis.pousser(debit.map(|d| d.1));

        // Espace des lecteurs : le choisi à chaque relevé, la synthèse de tous de temps en temps.
        if self.ticks.is_multiple_of(PERIODE_SYNTHESE) {
            self.actualiser_lecteurs();
        }
        self.ticks = self.ticks.wrapping_add(1);
        self.relever_espace();
    }

    /// Relevé de l'espace du lecteur choisi seul (un point de plus dans l'anneau de l'espace libre).
    pub fn relever_espace(&mut self) {
        self.espace_courant = self.lecteur.and_then(|l| disque::espace_libre(&format!("{l}:\\")));
        self.espace_libre.pousser(self.espace_courant.and_then(|(libre, total)| disque::pourcent_libre(libre, total)));
    }

    /// Marque la synthèse des lecteurs comme faite à l'instant : le prochain `echantillonner` ne la refait pas.
    pub fn synthese_faite(&mut self) {
        self.ticks = 1;
    }

    /// Relit la liste des lecteurs locaux et l'espace de chacun.
    pub fn actualiser_lecteurs(&mut self) {
        self.lecteurs = disque::lister_lecteurs()
            .into_iter()
            .map(|lettre| InfoLecteur { lettre, espace: disque::espace_libre(&format!("{lettre}:\\")) })
            .collect();
    }

    /// Choisit le lecteur dont on montre le débit et l'espace libre (`None` : tous les disques). La requête PDH est rouverte
    /// pour ce lecteur et les anneaux du disque sont vidés (l'historique d'un autre lecteur n'a pas de sens). Si PDH
    /// refuse le lecteur, le débit reste global et `debit_global` le dit : la page l'affiche, rien n'est caché.
    pub fn choisir_lecteur(&mut self, lecteur: Option<char>) {
        self.compteurs_disque = None; // ferme l'ancienne requête (Drop)
        // `ouvrir_pour` refuse un lecteur absent ou illisible (état du compteur après l'amorçage) : repli global, dit par `debit_global`
        let dedie = lecteur.and_then(|l| disque::CompteursDisque::ouvrir_pour(Some(l)));
        self.debit_global = lecteur.is_some() && dedie.is_none();
        self.compteurs_disque = dedie.or_else(|| disque::CompteursDisque::ouvrir_pour(None));
        self.lecteur = lecteur;
        for a in [&mut self.disque_lecture, &mut self.disque_ecriture, &mut self.disque_actif, &mut self.espace_libre] {
            a.vider();
        }
        self.espace_courant = None;
    }

    /// Libère tout : anneaux vidés, relevés précédents oubliés, poignées PDH fermées. Après cet appel l'échantillonneur
    /// peut être jeté ; s'il est de nouveau utilisé, le PDH reste fermé (disque en trous) : en créer un nouveau.
    pub fn liberer(&mut self) {
        for a in [
            &mut self.cpu_utilisateur,
            &mut self.cpu_noyau,
            &mut self.cpu_inactif,
            &mut self.memoire_utilisee,
            &mut self.disque_lecture,
            &mut self.disque_ecriture,
            &mut self.disque_actif,
            &mut self.reseau_recu,
            &mut self.reseau_emis,
            &mut self.espace_libre,
        ] {
            a.vider();
        }
        self.espace_courant = None;
        self.lecteurs = Vec::new();
        self.ticks = 0;
        self.memoire_courante = None;
        self.cpu_precedent = None;
        self.reseau_precedent = None;
        // Le `Drop` de CompteursDisque ferme la requête PDH.
        self.compteurs_disque = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn echantillonneur_deux_releves_reels_sans_panique() {
        let mut e = Echantillonneur::nouveau();
        e.echantillonner();
        // Le premier relevé CPU n'a pas de valeur (pas de delta) : trou explicite.
        assert_eq!(e.cpu_inactif.longueur(), 1);
        assert_eq!(e.cpu_inactif.dernier(), None);
        std::thread::sleep(std::time::Duration::from_millis(250));
        e.echantillonner();
        assert_eq!(e.cpu_inactif.longueur(), 2);
        let inactif = e.cpu_inactif.dernier().expect("CPU après deux relevés");
        assert!((0.0..=100.0).contains(&inactif));
        let m = e.memoire_courante.expect("mémoire");
        assert_eq!(m.utilisee + m.cache + m.libre, m.total);
        assert!(e.memoire_utilisee.dernier().is_some());
        assert!(e.reseau_recu.dernier().is_some_and(|v| v >= 0.0));
    }

    #[test]
    fn echantillonneur_liberer_vide_tout() {
        let mut e = Echantillonneur::nouveau();
        e.echantillonner();
        e.echantillonner();
        e.liberer();
        assert!(e.cpu_inactif.est_vide() && e.reseau_emis.est_vide() && e.disque_actif.est_vide());
        assert!(e.memoire_courante.is_none());
        e.liberer(); // idempotent
    }

    #[test]
    fn echantillonneur_lecteur_choisi_donne_espace_et_synthese() {
        let mut e = Echantillonneur::nouveau();
        e.choisir_lecteur(Some('C'));
        assert_eq!(e.lecteur, Some('C'));
        e.echantillonner();
        e.echantillonner();
        let (libre, total) = e.espace_courant.expect("espace de C:");
        assert!(total > 0 && libre <= total);
        assert_eq!(e.espace_libre.longueur(), 2);
        let pct = e.espace_libre.dernier().expect("part libre");
        assert!((0.0..=100.0).contains(&pct));
        let c = e.lecteurs.iter().find(|l| l.lettre == 'C').expect("C: dans la synthèse");
        assert!(c.espace.is_some());
        assert_eq!(c.racine(), "C:\\");
    }

    #[test]
    fn echantillonneur_changer_de_lecteur_vide_les_anneaux_du_disque() {
        let mut e = Echantillonneur::nouveau();
        e.choisir_lecteur(Some('C'));
        e.echantillonner();
        e.echantillonner();
        assert_eq!(e.disque_actif.longueur(), 2);
        e.choisir_lecteur(None);
        assert!(e.disque_actif.est_vide() && e.disque_lecture.est_vide() && e.espace_libre.est_vide());
        assert!(!e.debit_global);
        // Un lecteur que PDH ne connaît pas : le débit reste global et le dit.
        e.choisir_lecteur(Some('~'));
        assert!(e.debit_global);
        e.echantillonner();
        assert_eq!(e.espace_courant, None, "volume inexistant : pas d'espace inventé");
        assert_eq!(e.espace_libre.dernier(), None);
    }

    #[test]
    fn echantillonneur_liberer_vide_aussi_l_espace_et_les_lecteurs() {
        let mut e = Echantillonneur::nouveau();
        e.choisir_lecteur(Some('C'));
        e.echantillonner();
        e.liberer();
        assert!(e.espace_libre.est_vide() && e.lecteurs.is_empty() && e.espace_courant.is_none());
    }

    /// Coût réel d'un relevé : `cargo test --release sante::tests::mesure_cout -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn mesure_cout_echantillonner() {
        use windows::Win32::Foundation::FILETIME;
        use windows::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
        use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};

        fn cpu_processus() -> u64 {
            let (mut c, mut e, mut k, mut u) =
                (FILETIME::default(), FILETIME::default(), FILETIME::default(), FILETIME::default());
            // SAFETY : pseudo-handle du processus courant et quatre FILETIME locaux.
            unsafe { GetProcessTimes(GetCurrentProcess(), &mut c, &mut e, &mut k, &mut u).ok() };
            let f = |t: FILETIME| ((t.dwHighDateTime as u64) << 32) | t.dwLowDateTime as u64;
            f(k) + f(u)
        }
        fn working_set() -> usize {
            let mut m = PROCESS_MEMORY_COUNTERS { cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32, ..Default::default() };
            // SAFETY : pseudo-handle du processus courant, structure locale dont `cb` est la taille.
            unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut m, m.cb) };
            m.WorkingSetSize
        }

        const N: u32 = 300;
        let ws_avant = working_set();
        let mut e = Echantillonneur::nouveau();
        e.echantillonner(); // amorçage (premiers relevés sans delta)
        let (cpu0, t0) = (cpu_processus(), Instant::now());
        for _ in 0..N {
            e.echantillonner();
        }
        let (cpu1, mur) = (cpu_processus(), t0.elapsed());
        let ws_ouvert = working_set();
        e.liberer();
        drop(e);
        let ws_ferme = working_set();
        let cpu_us = (cpu1 - cpu0) as f64 / 10.0 / N as f64; // intervalles de 100 ns -> µs
        let mur_us = mur.as_secs_f64() * 1e6 / N as f64;
        println!("MESURE appels={N} cpu_par_appel={cpu_us:.1} us mur_par_appel={mur_us:.1} us");
        println!("MESURE cpu_a_1Hz={:.4} % d'un coeur (cpu_par_appel / 1 s)", cpu_us / 1e6 * 100.0);
        println!("MESURE working_set avant={ws_avant} ouvert={ws_ouvert} apres_liberer={ws_ferme} (octets)");
    }
}
