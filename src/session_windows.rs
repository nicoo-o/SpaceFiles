// Session Windows : verrouillage, déconnexion, Bureau à distance (QC6-02, QC6-03).
// Verrouillée ou déconnectée, personne ne regarde la fenêtre : on cesse de relire le dossier à chaque changement, de mesurer les
// états réseau et de faire cligner Pixel, puis tout reprend (dossier affiché et disques relus) au retour. Une opération de fichiers
// (copie, déplacement) n'est JAMAIS touchée : elle tourne dans son propre fil et finit toute seule.
// En session distante, seules les animations sont coupées (le rendu Direct2D y est sans accélération matérielle).

use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};

use windows::Win32::Foundation::HWND;
use windows::Win32::System::RemoteDesktop::{WTSRegisterSessionNotification, WTSUnRegisterSessionNotification, NOTIFY_FOR_THIS_SESSION};
use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_REMOTESESSION, WM_APP};

/// Windows prévient la fenêtre d'un changement de session (`wparam` = code `WTS_*`)
pub(crate) const WM_WTSSESSION_CHANGE: u32 = 0x02B1;

/// Posé par la procédure à chaque changement de session : la fenêtre règle ses minuteries et, au retour, relit. Sans paramètre :
/// l'état se lit dans les atomiques de ce module (un message retenu pendant une modale n'est donc jamais « dans le mauvais ordre »).
pub(crate) const WM_SESSION_CHANGEE: u32 = WM_APP + 69;

const WTS_CONSOLE_CONNECT: usize = 1;
const WTS_CONSOLE_DISCONNECT: usize = 2;
const WTS_REMOTE_CONNECT: usize = 3;
const WTS_REMOTE_DISCONNECT: usize = 4;
const WTS_SESSION_LOCK: usize = 7;
const WTS_SESSION_UNLOCK: usize = 8;

/// État de la session vu par la fenêtre. Deux drapeaux et non un seul : une reconnexion Bureau à distance arrive sur l'écran de
/// verrouillage (connexion avant déverrouillage), et la reprise ne doit pas avoir lieu tant que l'un des deux tient.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub(crate) struct EtatSession {
    pub verrouillee: bool,
    pub deconnectee: bool,
}

impl EtatSession {
    /// Personne ne regarde : le travail d'agrément se met en pause
    pub(crate) fn suspendue(self) -> bool {
        self.verrouillee || self.deconnectee
    }
}

/// Ce que change un code `WTS_*`
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Transition {
    pub etat: EtatSession,
    /// La session était suspendue et ne l'est plus : relire le dossier affiché et les disques
    pub reprise: bool,
    /// Connexion ou déconnexion (console ou distance) : `SM_REMOTESESSION` est à relire
    pub distance_a_relire: bool,
}

/// Fonction pure (testée) : le nouvel état après un code `WTS_*` ; un code inconnu ne change rien
pub(crate) fn transition(avant: EtatSession, code: usize) -> Transition {
    let mut etat = avant;
    let mut distance_a_relire = false;
    match code {
        WTS_SESSION_LOCK => etat.verrouillee = true,
        WTS_SESSION_UNLOCK => etat.verrouillee = false,
        // Console ou distance : SM_REMOTESESSION change dans les deux sens (un RDP qui se reconnecte à la console le fait retomber à 0)
        WTS_REMOTE_DISCONNECT | WTS_CONSOLE_DISCONNECT => {
            etat.deconnectee = true;
            distance_a_relire = true;
        }
        WTS_REMOTE_CONNECT | WTS_CONSOLE_CONNECT => {
            etat.deconnectee = false;
            distance_a_relire = true;
        }
        _ => {}
    }
    Transition { etat, reprise: avant.suspendue() && !etat.suspendue(), distance_a_relire }
}

// Bits de `ETAT` : 1 = verrouillée, 2 = déconnectée. Un atomique de processus (une seule fenêtre principale) : `minuteries`, `app`
// et `mesurer_etats` le lisent sans passer par `Fenetre`, donc aussi pendant une modale où l'état de la fenêtre est interdit.
static ETAT: AtomicU8 = AtomicU8::new(0);
/// Une reprise attend d'être jouée par la fenêtre (consommée par `prendre_reprise`)
static REPRISE_EN_ATTENTE: AtomicBool = AtomicBool::new(false);
/// Session de Bureau à distance : lue à l'inscription et à chaque connexion ou déconnexion à distance
static DISTANTE: AtomicBool = AtomicBool::new(false);

fn lire_etat() -> EtatSession {
    let b = ETAT.load(Ordering::Acquire);
    EtatSession { verrouillee: b & 1 != 0, deconnectee: b & 2 != 0 }
}

/// Session verrouillée ou déconnectée : relire, mesurer et faire cligner attendent
pub(crate) fn suspendue() -> bool {
    lire_etat().suspendue()
}

/// Session de Bureau à distance : les animations sont coupées (voir `reglages::animations_actives_avec`)
pub(crate) fn distante() -> bool {
    DISTANTE.load(Ordering::Relaxed)
}

/// Prend note d'un code `WTS_*` ; dit si la valeur de `distante` a changé. Ne touche à aucune fenêtre : appelable sous modale.
pub(crate) fn noter(code: usize) -> bool {
    let t = transition(lire_etat(), code);
    ETAT.store(t.etat.verrouillee as u8 | (t.etat.deconnectee as u8) << 1, Ordering::Release);
    if t.reprise {
        REPRISE_EN_ATTENTE.store(true, Ordering::Release);
    }
    t.distance_a_relire && relire_distante()
}

/// Relit `SM_REMOTESESSION` ; vrai si la valeur a changé
pub(crate) fn relire_distante() -> bool {
    // SAFETY: GetSystemMetrics n'a aucun paramètre pointeur ni effet de bord
    let v = unsafe { GetSystemMetrics(SM_REMOTESESSION) } != 0;
    DISTANTE.swap(v, Ordering::Relaxed) != v
}

/// Vrai une seule fois par reprise : la fenêtre relit alors le dossier affiché et les disques
pub(crate) fn prendre_reprise() -> bool {
    REPRISE_EN_ATTENTE.swap(false, Ordering::AcqRel)
}

/// Demande les messages de session pour la session de cette fenêtre, et lit l'état distant de départ. Un refus (service
/// indisponible) est sans suite : l'application marche comme avant, sans pause.
/// Invariant (unsafe) : `hwnd` est la fenêtre principale vivante, sur le fil d'interface ; `inscrire` et `desinscrire` vont par paire.
pub(crate) unsafe fn inscrire(hwnd: HWND) {
    // Lancé dans une session de Bureau à distance : les animations sont coupées dès la première image
    if relire_distante() {
        crate::reglages::rafraichir_mouvement();
    }
    if let Err(e) = WTSRegisterSessionNotification(hwnd, NOTIFY_FOR_THIS_SESSION) {
        crate::journal::ecrire(crate::journal::Niveau::Avert, "session", &format!("notifications de session refusées : {e}"));
    }
}

/// À la destruction de la fenêtre (une inscription non retirée garde un lien vers une fenêtre morte jusqu'à la fin du processus)
pub(crate) unsafe fn desinscrire(hwnd: HWND) {
    let _ = WTSUnRegisterSessionNotification(hwnd);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn apres(mut e: EtatSession, codes: &[usize]) -> (EtatSession, bool) {
        let mut reprise = false;
        for &c in codes {
            let t = transition(e, c);
            e = t.etat;
            reprise |= t.reprise;
        }
        (e, reprise)
    }

    #[test]
    fn verrouiller_suspend_deverrouiller_reprend() {
        let t = transition(EtatSession::default(), WTS_SESSION_LOCK);
        assert!(t.etat.verrouillee && t.etat.suspendue() && !t.reprise);
        let t = transition(t.etat, WTS_SESSION_UNLOCK);
        assert!(!t.etat.suspendue() && t.reprise);
    }

    #[test]
    fn reconnecter_sur_l_ecran_verrouille_ne_reprend_pas() {
        // Verrouillée, puis déconnectée (RDP fermé), puis reconnectée : encore verrouillée, donc pas de reprise
        let (e, reprise) = apres(EtatSession::default(), &[WTS_SESSION_LOCK, WTS_REMOTE_DISCONNECT, WTS_REMOTE_CONNECT]);
        assert!(e.suspendue() && !reprise);
        let (e, reprise) = apres(e, &[WTS_SESSION_UNLOCK]);
        assert!(!e.suspendue() && reprise);
    }

    #[test]
    fn deconnexion_console_puis_reconnexion() {
        let (e, reprise) = apres(EtatSession::default(), &[WTS_CONSOLE_DISCONNECT, WTS_CONSOLE_CONNECT]);
        assert!(!e.suspendue() && reprise);
    }

    #[test]
    fn un_code_inconnu_ou_un_doublon_ne_change_rien() {
        let t = transition(EtatSession::default(), 99);
        assert_eq!(t, Transition { etat: EtatSession::default(), reprise: false, distance_a_relire: false });
        // Deux verrouillages de suite : toujours verrouillée, aucune reprise
        let (e, reprise) = apres(EtatSession::default(), &[WTS_SESSION_LOCK, WTS_SESSION_LOCK]);
        assert!(e.verrouillee && !reprise);
        // Déverrouiller sans avoir verrouillé : pas de reprise à jouer
        assert!(!transition(EtatSession::default(), WTS_SESSION_UNLOCK).reprise);
    }

    #[test]
    fn les_quatre_codes_de_connexion_font_relire_la_session_distante() {
        for (code, attendu) in [(WTS_REMOTE_CONNECT, true), (WTS_REMOTE_DISCONNECT, true), (WTS_CONSOLE_CONNECT, true), (WTS_CONSOLE_DISCONNECT, true), (WTS_SESSION_LOCK, false), (WTS_SESSION_UNLOCK, false)] {
            assert_eq!(transition(EtatSession::default(), code).distance_a_relire, attendu, "code {code}");
        }
    }

    #[test]
    fn verrouiller_deverrouiller_verrouiller_reste_suspendue() {
        // Suite fusionnée sous modale : une reprise est signalée au déverrouillage, mais l'état final est suspendu ;
        // la procédure ne joue la reprise que si `suspendue()` est faux, puis le vrai déverrouillage la signale de nouveau
        let (e, reprise) = apres(EtatSession::default(), &[WTS_SESSION_LOCK, WTS_SESSION_UNLOCK, WTS_SESSION_LOCK]);
        assert!(e.suspendue() && reprise);
        let t = transition(e, WTS_SESSION_UNLOCK);
        assert!(!t.etat.suspendue() && t.reprise);
    }
}
