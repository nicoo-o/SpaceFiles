// QP5-a (b) : détection d'un fil d'interface gelé. `panic = "abort"` laisse une trace, un gel n'en laisse aucune : la fenêtre
// ne répond plus et le journal est muet. Ici, la procédure de la fenêtre incrémente un compteur à chaque message (un
// `fetch_add`, pas d'horloge sur le fil d'interface) ; un fil de garde, toutes les 3 s, poste un `WM_NULL` à la fenêtre
// (sans effet, mais il réveille une boucle au repos) et relit le compteur. S'il n'a pas bougé depuis 10 s, UNE ligne part au
// journal (une seule par gel), puis une ligne de reprise quand le compteur repart. Le fil dort sur un canal (`recv_timeout`) :
// l'arrêt est immédiat, et il ne consomme rien entre deux battements. Aucune dépendance.
//
// Deux cas qui ne sont PAS des gels : la mise en veille du PC (le fil de garde dort lui aussi : au réveil, l'intervalle écoulé est
// anormalement long, donc le relevé est ignoré et le compteur repart de zéro) et la fenêtre réduite (rien n'est posté, donc le
// fil d'interface n'est pas réveillé toutes les 3 s pour rien, et aucun gel n'est signalé).
//
// Limite : un gel dans une boucle modale qui distribue quand même les messages (menu du Shell) n'est pas vu, et ce qui
// bloque la boucle sans jamais rendre la main (appel COM bloqué) l'est : c'est le cas visé.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Sender};
use std::time::Duration;

/// Messages traités par la procédure de la fenêtre depuis le lancement
static BATTEMENTS: AtomicU64 = AtomicU64::new(0);

/// Silence du fil d'interface à partir duquel on parle de gel
pub const SEUIL: Duration = Duration::from_secs(10);
/// Délai entre deux relevés du fil de garde
const PERIODE: Duration = Duration::from_secs(3);

/// Un intervalle entre deux relevés bien plus long que la période (plus de trois fois) : le PC était en veille ou le processus
/// suspendu, le silence du compteur n'a alors aucun sens (pure : testée)
pub fn intervalle_anormal(ecart: Duration) -> bool {
    ecart > PERIODE * 3
}

/// À appeler en tête de la procédure de la fenêtre : le fil d'interface est vivant
#[inline]
pub fn battre() {
    BATTEMENTS.fetch_add(1, Ordering::Relaxed);
}

/// Ce que le fil de garde doit écrire au journal
#[derive(Debug, PartialEq, Eq)]
pub enum Constat {
    /// Le compteur n'a pas bougé depuis ce temps (écrit une seule fois par gel)
    Gel(Duration),
    /// Le fil d'interface repart après ce temps de silence
    Reprise(Duration),
}

/// État du fil de garde : pure, sans horloge ni fil, pour que les règles se testent sans attendre 10 s
pub struct Observateur {
    dernier: u64,
    /// Instant (depuis le début de la garde) du dernier relevé où le compteur avait bougé
    vu_vivant: Duration,
    signale: bool,
}

impl Observateur {
    pub fn nouveau(compteur: u64) -> Self {
        Self { dernier: compteur, vu_vivant: Duration::ZERO, signale: false }
    }

    /// Oublie le silence passé (veille, fenêtre réduite) : le compteur courant devient la référence, un gel déjà signalé est clos
    /// sans ligne de reprise (rien de fiable à dire)
    pub fn repartir(&mut self, compteur: u64, maintenant: Duration) {
        self.dernier = compteur;
        self.vu_vivant = maintenant;
        self.signale = false;
    }

    /// Un relevé : `compteur` lu maintenant, `maintenant` = temps écoulé depuis le début de la garde
    pub fn observer(&mut self, compteur: u64, maintenant: Duration) -> Option<Constat> {
        if compteur != self.dernier {
            self.dernier = compteur;
            let silence = maintenant.saturating_sub(self.vu_vivant);
            self.vu_vivant = maintenant;
            return if std::mem::take(&mut self.signale) { Some(Constat::Reprise(silence)) } else { None };
        }
        let silence = maintenant.saturating_sub(self.vu_vivant);
        if silence >= SEUIL && !self.signale {
            self.signale = true;
            return Some(Constat::Gel(silence));
        }
        None
    }
}

/// Le fil de garde ; l'arrêt est propre (au `Drop` ou par `arreter`)
pub struct Garde {
    arret: Option<Sender<()>>,
    fil: Option<std::thread::JoinHandle<()>>,
}

impl Garde {
    /// Démarre la garde de la fenêtre `hwnd` (valeur brute : un `HWND` ne passe pas d'un fil à l'autre). Rend `None` si le fil
    /// ne se crée pas : la garde est un confort, jamais une raison d'empêcher le démarrage.
    pub fn demarrer(hwnd: isize) -> Option<Garde> {
        let (arret, recu) = mpsc::channel::<()>();
        let fil = std::thread::Builder::new()
            .name("garde-gel".into())
            .stack_size(64 * 1024)
            .spawn(move || {
                let debut = std::time::Instant::now();
                let mut obs = Observateur::nouveau(BATTEMENTS.load(Ordering::Relaxed));
                let mut precedent = Duration::ZERO;
                // Tant que l'expéditeur vit et n'a rien envoyé, `recv_timeout` rend `Timeout` : on relève. Un message ou la
                // fermeture du canal : on s'arrête.
                while let Err(mpsc::RecvTimeoutError::Timeout) = recu.recv_timeout(PERIODE) {
                    let maintenant = debut.elapsed();
                    let ecart = maintenant.saturating_sub(precedent);
                    precedent = maintenant;
                    // SAFETY : IsIconic accepte n'importe quel HWND (faux si la fenêtre n'existe plus)
                    let reduite = unsafe { windows::Win32::UI::WindowsAndMessaging::IsIconic(windows::Win32::Foundation::HWND(hwnd as *mut core::ffi::c_void)) }.as_bool();
                    if intervalle_anormal(ecart) || reduite {
                        obs.repartir(BATTEMENTS.load(Ordering::Relaxed), maintenant);
                        continue;
                    }
                    // SAFETY : PostMessageW accepte n'importe quel HWND (échec simple si la fenêtre n'existe plus) ; WM_NULL est sans effet
                    unsafe {
                        let _ = windows::Win32::UI::WindowsAndMessaging::PostMessageW(
                            windows::Win32::Foundation::HWND(hwnd as *mut core::ffi::c_void),
                            windows::Win32::UI::WindowsAndMessaging::WM_NULL,
                            windows::Win32::Foundation::WPARAM(0),
                            windows::Win32::Foundation::LPARAM(0),
                        );
                    }
                    // Laisse au fil d'interface le temps de traiter le WM_NULL avant de lire le compteur
                    std::thread::sleep(Duration::from_millis(50));
                    match obs.observer(BATTEMENTS.load(Ordering::Relaxed), debut.elapsed()) {
                        Some(Constat::Gel(d)) => crate::journal::ecrire(crate::journal::Niveau::Erreur, "gel", &format!("le fil d'interface ne répond plus depuis {} s", d.as_secs())),
                        Some(Constat::Reprise(d)) => crate::journal::ecrire(crate::journal::Niveau::Info, "gel", &format!("le fil d'interface répond de nouveau après {} s", d.as_secs())),
                        None => {}
                    }
                }
            })
            .ok()?;
        Some(Garde { arret: Some(arret), fil: Some(fil) })
    }

    /// Arrête le fil et l'attend (au plus un relevé en cours)
    pub fn arreter(&mut self) {
        // Fermer le canal réveille `recv_timeout` tout de suite
        drop(self.arret.take());
        if let Some(f) = self.fil.take() {
            let _ = f.join();
        }
    }
}

impl Drop for Garde {
    fn drop(&mut self) {
        self.arreter();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(n: u64) -> Duration {
        Duration::from_secs(n)
    }

    #[test]
    fn un_compteur_qui_bouge_ne_declenche_rien() {
        let mut o = Observateur::nouveau(0);
        for (i, t) in (1..=20).enumerate() {
            assert_eq!(o.observer(i as u64 + 1, s(t * 3)), None);
        }
    }

    #[test]
    fn un_gel_est_signale_une_seule_fois_puis_la_reprise() {
        let mut o = Observateur::nouveau(5);
        assert_eq!(o.observer(5, s(3)), None);
        assert_eq!(o.observer(5, s(6)), None);
        assert_eq!(o.observer(5, s(9)), None);
        // 12 s de silence : seuil franchi, une ligne
        assert_eq!(o.observer(5, s(12)), Some(Constat::Gel(s(12))));
        // Le gel continue : rien de plus
        assert_eq!(o.observer(5, s(15)), None);
        assert_eq!(o.observer(5, s(60)), None);
        // Il repart : une ligne de reprise, avec la durée
        assert_eq!(o.observer(6, s(63)), Some(Constat::Reprise(s(63))));
        assert_eq!(o.observer(7, s(66)), None);
        // Un second gel est signalé de nouveau
        assert_eq!(o.observer(7, s(75)), None);
        assert_eq!(o.observer(7, s(78)), Some(Constat::Gel(s(12))));
        assert_eq!(o.observer(7, s(79)), None);
    }

    #[test]
    fn un_silence_sous_le_seuil_n_est_pas_un_gel() {
        let mut o = Observateur::nouveau(0);
        assert_eq!(o.observer(0, s(9)), None);
        assert_eq!(o.observer(1, s(12)), None, "reparti avant d'avoir été signalé : pas de reprise non plus");
    }

    #[test]
    fn un_intervalle_de_veille_n_est_pas_un_gel() {
        assert!(!intervalle_anormal(s(3)) && !intervalle_anormal(s(9)));
        assert!(intervalle_anormal(s(10)) && intervalle_anormal(s(3600)));
        // Après une veille d'une heure, `repartir` remet le silence à zéro : pas de faux gel au relevé suivant
        let mut o = Observateur::nouveau(5);
        assert_eq!(o.observer(5, s(3)), None);
        o.repartir(5, s(3600));
        assert_eq!(o.observer(5, s(3603)), None);
        assert_eq!(o.observer(5, s(3609)), None);
        assert_eq!(o.observer(5, s(3612)), Some(Constat::Gel(s(12))), "un vrai gel après la veille reste vu");
        // `repartir` clôt un gel déjà signalé sans reprise
        o.repartir(5, s(3700));
        assert_eq!(o.observer(6, s(3703)), None);
    }

    #[test]
    fn la_garde_s_arrete_proprement_et_vite() {
        // Un HWND nul : PostMessageW échoue sans conséquence ; le fil ne doit pas rester vivant après l'arrêt
        let debut = std::time::Instant::now();
        let mut g = Garde::demarrer(0).expect("fil créé");
        g.arreter();
        assert!(g.fil.is_none() && g.arret.is_none());
        assert!(debut.elapsed() < Duration::from_secs(2), "l'arrêt n'attend pas la période de 3 s");
    }
}
