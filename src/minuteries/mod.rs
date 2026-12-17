// Minuteries de la fenêtre (animation, annonce, aperçu, ressort) et ce qu'elles déclenchent.

use crate::*;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use windows::Win32::UI::Controls::{BeginBufferedPaint, BufferedPaintInit, BufferedPaintSetAlpha, BufferedPaintUnInit, EndBufferedPaint, BPBF_TOPDOWNDIB, BPPF_ERASE, BP_PAINTPARAMS};

/// Minuterie de l'animation (défilement, apparition en points) : seulement si le fil de synchronisation sur l'écran n'a pas pu partir
pub(crate) const MINUTERIE_DEFILEMENT: usize = 1;

/// Message posté à la fenêtre par le fil de synchronisation à chaque rafraîchissement de l'écran, tant qu'une animation tourne
pub(crate) const WM_IMAGE_ANIMATION: u32 = WM_APP + 40;

/// Un message `WM_IMAGE_ANIMATION` attend déjà dans la file : le fil n'en poste pas un second (une image lente ne s'empile pas)
/// Statique de processus et non champ de `Fenetre` : le fil de synchronisation n'a pas accès à la fenêtre. Un message posté puis
/// supprimé sans être distribué (DestroyWindow vide la file de la fenêtre, ou file pleine au repost d'une modale) laisserait ce
/// drapeau à vrai et couperait toute animation ; `lever_image_en_attente` le remet à faux dans ces deux cas. Une seule fenêtre
/// principale par processus (une « nouvelle fenêtre » est un autre processus), donc rien n'est partagé avec une autre fenêtre.
static IMAGE_EN_ATTENTE: AtomicBool = AtomicBool::new(false);

/// Le message `WM_IMAGE_ANIMATION` en attente ne sera jamais distribué : le fil pourra en poster un autre
pub(crate) fn lever_image_en_attente() {
    IMAGE_EN_ATTENTE.store(false, Ordering::Release);
}

/// Minuterie qui efface l'annonce de la barre d'état quand elle expire
pub(crate) const MINUTERIE_ANNONCE: usize = 2;

/// Petit délai avant de préparer l'aperçu : parcourir la liste aux flèches reste fluide
pub(crate) const MINUTERIE_APERCU: usize = 3;

/// Dossier « à ressort » : survolé pendant un glisser, il s'ouvre après ce délai (ms)
pub(crate) const MINUTERIE_RESSORT: usize = 4;

/// Écriture de la session : à usage unique, posée au premier changement d'onglets et détruite quand elle sonne
pub(crate) const MINUTERIE_SESSION: usize = 5;

/// Libération de l'index du service de recherche (fenêtre du résident) : à usage unique, réarmée à chaque requête
/// (SetTimer sur le même identifiant repart de zéro) et détruite quand elle sonne
pub(crate) const MINUTERIE_LIBERATION: usize = 6;

/// Activité : 100 ms, armée SEULEMENT pendant qu'une opération tourne (glissement de Pixel, grille 3 × 3 des pastilles), détruite
/// quand la dernière finit. N'invalide que la bande de la barre d'état et des pastilles. Jamais armée au repos.
pub(crate) const MINUTERIE_ACTIVITE: usize = 7;

/// Clignement de Pixel : 9 s, armée seulement quand la fenêtre est visible, active et les animations autorisées ; elle
/// déclenche un clignement de 630 ms (`pixel::phase_clignement`), joué par l'animation d'écran existante, sans seconde minuterie.
/// Le numéro 9, ancienne minuterie de fin de clignement, n'est plus utilisé.
pub(crate) const MINUTERIE_CLIGNEMENT: usize = 8;

/// Clignement des yeux de Pixel dans la palette, 120 ms après la dernière frappe (`palBlink`) : à usage unique, réarmée à chaque frappe
/// (SetTimer sur le même identifiant repart de zéro, comme `clearTimeout`) et détruite quand elle sonne. Jamais armée au repos.
pub(crate) const MINUTERIE_PALETTE_CLIGNE: usize = 10;

/// Lancement d'une commande de la palette, 160 ms après Entrée (`palRun`) : les yeux de Pixel sont contents pendant ce délai.
/// À usage unique, détruite quand elle sonne.
pub(crate) const MINUTERIE_PALETTE_LANCE: usize = 11;

/// Identifiants de minuterie dont l'échec d'armement est déjà au journal : un refus de Windows (tas d'objets utilisateur plein)
/// se répéterait à chaque dessin ou chaque frappe, et le journal serait noyé par la même ligne.
static ECHECS_JOURNALISES: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// Arme une minuterie et dit si Windows l'a acceptée. `SetTimer` rend 0 quand il refuse : l'appelant ne doit alors pas laisser
/// un drapeau « armée » à vrai (plus rien ne le remettrait à faux, et la minuterie ne serait jamais réessayée). Le refus est écrit
/// une seule fois par identifiant au journal.
/// Invariant (unsafe) : fil d'interface, `hwnd` est la fenêtre principale vivante ; SetTimer ne garde aucune référence.
pub(crate) unsafe fn armer_minuterie(hwnd: HWND, id: usize, delai_ms: u32) -> bool {
    if SetTimer(hwnd, id, delai_ms, None) != 0 {
        return true;
    }
    let bit = 1u32 << (id.min(31) as u32);
    if ECHECS_JOURNALISES.fetch_or(bit, Ordering::Relaxed) & bit == 0 {
        journal::ecrire(journal::Niveau::Avert, "minuterie", &format!("SetTimer refusé pour la minuterie {id} ({delai_ms} ms) : {}", windows::core::Error::from_win32()));
    }
    false
}

/// Nouvelle tentative de dessin après un échec de Direct2D (cible impossible à créer) : à usage unique, détruite dès qu'un
/// dessin réussit. Jamais armée au repos.
pub(crate) const MINUTERIE_REPRISE_DESSIN: usize = 12;

/// Délai avant de retenter le dessin (ms)
pub(crate) const REPRISE_DESSIN_MS: u32 = 250;

/// Santé du PC (S1) : un relevé par seconde, armée SEULEMENT pendant que la page VUE D'ENSEMBLE est affichée (fenêtre visible,
/// non réduite, session active), détruite à la sortie. Jamais armée au repos.
pub(crate) const MINUTERIE_SANTE: usize = 13;
/// Mode essai seulement (`SPACEFILES_OUVRIR_ESPACE=vue,ferme=S`) : une fois S secondes passées, la page est quittée, pour
/// mesurer la mémoire « page refermée » sans entrée clavier ni souris. Détruite après usage.
pub(crate) const MINUTERIE_ESSAI_FERMER: usize = 14;

/// Période des relevés de la page VUE D'ENSEMBLE (ms)
pub(crate) const SANTE_PERIODE_MS: u32 = 1000;

/// Au plus une ligne de journal par minute pour un même message d'échec de dessin
const INTERVALLE_JOURNAL_DESSIN_MS: u64 = 60_000;

/// Dernier échec de dessin écrit au journal (message, heure en ms) : une cible Direct2D qui ne se crée pas échoue à chaque
/// tentative de 250 ms, et le journal serait noyé par la même ligne.
static DERNIER_ECHEC_DESSIN: std::sync::Mutex<Option<(String, u64)>> = std::sync::Mutex::new(None);

/// Faut-il écrire cet échec au journal ? Oui si le message change ou si la dernière ligne identique date d'une minute ou plus.
/// Fonction pure (état et horloge passés) pour être testée sans Direct2D.
fn echec_a_journaliser(dernier: &mut Option<(String, u64)>, message: &str, maintenant_ms: u64) -> bool {
    let ecrire = match dernier {
        Some((m, t)) => m != message || maintenant_ms.saturating_sub(*t) >= INTERVALLE_JOURNAL_DESSIN_MS,
        None => true,
    };
    if ecrire {
        *dernier = Some((message.to_string(), maintenant_ms));
    }
    ecrire
}

/// Une reprise du dessin est en cours (minuterie armée ou dernier échec noté) : `dessin_reussi`, appelée à chaque image, ne
/// touche ni à la minuterie ni au mutex tant que tout va bien (M-3)
static REPRISE_ARMEE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Programme une nouvelle tentative dans 250 ms, sans InvalidateRect immédiat (WM_PAINT bouclerait à pleine vitesse)
/// Invariant (unsafe) : fil d'interface, `hwnd` est la fenêtre principale vivante.
pub(crate) unsafe fn dessin_a_reprendre(hwnd: HWND) {
    REPRISE_ARMEE.store(true, Ordering::Relaxed);
    // Refus de SetTimer : déjà journalisé une fois par `armer_minuterie` ; le prochain message de la fenêtre redessinera
    armer_minuterie(hwnd, MINUTERIE_REPRISE_DESSIN, REPRISE_DESSIN_MS);
}

/// Le dessin Direct2D vient d'échouer : trace au journal (AVERT, jamais ERREUR : le Hub lit les lignes ERREUR), puis, si
/// `peindre_fond` (le rendu n'a plus de cible : la fenêtre resterait blanche, `WM_ERASEBKGND` ne peint rien), fond plein du thème
/// sur `dc`, et nouvelle tentative dans 250 ms. Sans `peindre_fond` (cible gardée, `EndDraw` a échoué) la fenêtre garde sa
/// dernière image : journal et reprise seulement.
/// Invariant (unsafe) : fil d'interface, dans `WM_PAINT` entre `BeginPaint` et `EndPaint` ; `dc` est le DC de `BeginPaint`
/// (valide jusqu'à `EndPaint`) et `ps_rc` son rectangle à repeindre. Le pinceau et le tampon créés ici sont libérés avant de
/// rendre la main.
pub(crate) unsafe fn dessin_echoue(hwnd: HWND, dc: HDC, ps_rc: RECT, erreur: &windows::core::Error, peindre_fond: bool) {
    let message = format!("dessin Direct2D impossible : {erreur}");
    let ecrire = match DERNIER_ECHEC_DESSIN.lock() {
        Ok(mut d) => echec_a_journaliser(&mut d, &message, mouvement::maintenant_ms()),
        Err(mut empoisonne) => echec_a_journaliser(empoisonne.get_mut(), &message, mouvement::maintenant_ms()),
    };
    if ecrire {
        journal::ecrire(journal::Niveau::Avert, "rendu", &message);
    }
    if peindre_fond && !dc.is_invalid() {
        peindre_fond_de_secours(dc, ps_rc);
    }
    dessin_a_reprendre(hwnd);
}

/// Fond plein du thème sur `dc`. La fenêtre a un cadre DWM étendu (`MARGINS` -1) : un `FillRect` GDI écrit un alpha 0, que DWM
/// affiche transparent. La peinture tamponnée (`BPPF_ERASE`, 32 bits) permet de remonter l'alpha à 255 avant la recopie. Si le
/// tampon ne se crée pas, repli sur GDI simple (risque : fond transparent, mieux qu'un fond non peint).
/// Invariant (unsafe) : `dc` valide (DC de `BeginPaint`) ; tampon et pinceau libérés ici, `BufferedPaintUnInit` apparié.
unsafe fn peindre_fond_de_secours(dc: HDC, rc: RECT) {
    let brosse = CreateSolidBrush(COLORREF(theme::fond_fenetre_colorref()));
    if brosse.is_invalid() {
        return;
    }
    let initialise = BufferedPaintInit().is_ok();
    let params = BP_PAINTPARAMS { cbSize: std::mem::size_of::<BP_PAINTPARAMS>() as u32, dwFlags: BPPF_ERASE, prcExclude: std::ptr::null(), pBlendFunction: std::ptr::null() };
    let mut tampon = HDC::default();
    let hbp = if initialise { BeginBufferedPaint(dc, &rc, BPBF_TOPDOWNDIB, Some(&params), &mut tampon) } else { 0 };
    if hbp != 0 && !tampon.is_invalid() {
        FillRect(tampon, &rc, brosse);
        let _ = BufferedPaintSetAlpha(hbp, Some(&rc), 255);
        let _ = EndBufferedPaint(hbp, true);
    } else {
        FillRect(dc, &rc, brosse);
    }
    if initialise {
        let _ = BufferedPaintUnInit();
    }
    let _ = DeleteObject(brosse);
}

/// Un dessin vient de réussir : la reprise n'a plus lieu d'être, et le prochain échec sera de nouveau journalisé
/// Invariant (unsafe) : fil d'interface, `hwnd` est la fenêtre principale vivante ; KillTimer ne garde aucune référence.
pub(crate) unsafe fn dessin_reussi(hwnd: HWND) {
    // Appelée à chaque image : sans reprise en cours, un simple test d'indicateur
    if !REPRISE_ARMEE.swap(false, Ordering::Relaxed) {
        return;
    }
    let _ = KillTimer(hwnd, MINUTERIE_REPRISE_DESSIN);
    if let Ok(mut d) = DERNIER_ECHEC_DESSIN.lock() {
        *d = None;
    }
}

/// Minuterie de reprise : détruite d'abord (une nouvelle sera armée si le dessin échoue encore), puis la fenêtre est redessinée
/// Invariant (unsafe) : fil d'interface, `hwnd` est la fenêtre principale vivante ; KillTimer et InvalidateRect ne gardent
/// aucune référence.
pub(crate) unsafe fn timer_reprise_dessin(hwnd: HWND) -> LRESULT {
    let _ = KillTimer(hwnd, MINUTERIE_REPRISE_DESSIN);
    let _ = InvalidateRect(hwnd, None, false);
    LRESULT(0)
}

#[cfg(test)]
mod tests_reprise_dessin {
    use super::*;

    #[test]
    fn un_echec_est_journalise_une_fois_par_minute() {
        let mut d = None;
        assert!(echec_a_journaliser(&mut d, "a", 1_000));
        assert!(!echec_a_journaliser(&mut d, "a", 1_250));
        assert!(!echec_a_journaliser(&mut d, "a", 60_999));
        assert!(echec_a_journaliser(&mut d, "a", 61_000));
        assert!(!echec_a_journaliser(&mut d, "a", 61_250));
    }

    #[test]
    fn un_message_different_est_journalise_tout_de_suite() {
        let mut d = None;
        assert!(echec_a_journaliser(&mut d, "a", 1_000));
        assert!(echec_a_journaliser(&mut d, "b", 1_250));
        assert!(!echec_a_journaliser(&mut d, "b", 1_500));
    }

    #[test]
    fn une_horloge_qui_recule_ne_journalise_pas() {
        let mut d = None;
        assert!(echec_a_journaliser(&mut d, "a", 5_000));
        assert!(!echec_a_journaliser(&mut d, "a", 4_000));
    }

    #[test]
    fn la_repeinte_de_l_apercu_s_arrete_apres_le_delai_d_indisponibilite() {
        use std::time::Duration;
        let grace = crate::rendu::DELAI_GRACE_APERCU;
        let fin = crate::rendu::DELAI_APERCU_INDISPONIBLE;
        assert_eq!(delai_avant_repeinte_apercu(Duration::ZERO), Some(grace));
        assert_eq!(delai_avant_repeinte_apercu(grace), Some(fin - grace));
        assert_eq!(delai_avant_repeinte_apercu(fin), None);
        assert_eq!(delai_avant_repeinte_apercu(Duration::from_secs(60)), None);
    }
}

/// Une frappe vient d'avoir lieu dans la palette : les yeux cligneront dans 120 ms (mouvement réduit ou yeux coupés : jamais)
pub(crate) unsafe fn armer_clignement_palette(hwnd: HWND) {
    if reglages::animations_actives() && reglages::yeux_pixel_actifs() {
        // Échec sans suite : les yeux ne clignent pas cette fois, rien d'autre ne dépend de cette minuterie
        armer_minuterie(hwnd, MINUTERIE_PALETTE_CLIGNE, pixel::CLIGNEMENT_PALETTE_DELAI_MS);
    }
}

/// Minuterie du clignement de la palette : détruite d'abord, puis les yeux clignent (280 ms) sur l'animation d'écran
pub(crate) unsafe fn timer_clignement_palette(hwnd: HWND) -> LRESULT {
    let _ = KillTimer(hwnd, MINUTERIE_PALETTE_CLIGNE);
    if let Some(f) = etat_de(hwnd) {
        if f.palette.is_some() && reglages::animations_actives() && reglages::yeux_pixel_actifs() {
            f.rendu.mouvements.borrow_mut().yeux.cligner_palette(mouvement::maintenant_ms());
            animer(hwnd, f);
        }
    }
    LRESULT(0)
}

/// Minuterie du lancement : détruite d'abord, puis la commande choisie part et la palette se referme
pub(crate) unsafe fn timer_lancement_palette(hwnd: HWND) -> LRESULT {
    let _ = KillTimer(hwnd, MINUTERIE_PALETTE_LANCE);
    if let Some(f) = etat_de(hwnd) {
        if f.palette.as_ref().is_some_and(|p| p.lance) {
            executer_palette(hwnd, f);
            animer(hwnd, f);
        }
    }
    LRESULT(0)
}

/// Une requête vient d'arriver : l'échéance repart pour toute la durée d'inactivité
pub(crate) unsafe fn armer_liberation(hwnd: HWND) {
    // Le message est consommé : le service peut en poster un autre à la prochaine requête
    service_recherche::activite_traitee();
    // Échec : l'index reste en mémoire jusqu'à la prochaine requête qui réarmera la minuterie (refus journalisé)
    armer_minuterie(hwnd, MINUTERIE_LIBERATION, service_recherche::delai_liberation_ms().min(u32::MAX as u64) as u32);
}

/// Minuterie libération : détruite d'abord ; elle ne repart que si l'échéance n'est pas atteinte ou si l'index était occupé
pub(crate) unsafe fn timer_liberation(hwnd: HWND) -> LRESULT {
    let _ = KillTimer(hwnd, MINUTERIE_LIBERATION);
    if let Some(reste) = service_recherche::au_declenchement() {
        armer_minuterie(hwnd, MINUTERIE_LIBERATION, reste.min(u32::MAX as u64) as u32);
    }
    LRESULT(0)
}

/// Compare les onglets à ce qu'on a vu au dernier rendu ; un écart arme la minuterie d'écriture (une seule à la fois)
pub(crate) unsafe fn surveiller_session(hwnd: HWND, f: &mut Fenetre) {
    let vue = vue_session(f);
    if f.session_vue.as_ref() != Some(&vue) {
        f.session_vue = Some(vue);
        if !f.session_armee {
            // Refus de Windows : le drapeau reste faux et la vue retenue est oubliée, pour que la prochaine comparaison (chaque
            // dessin) voie encore un écart et réessaie ; sinon le changement ne serait jamais écrit
            f.session_armee = armer_minuterie(hwnd, MINUTERIE_SESSION, ATTENTE_SESSION_MS);
            if !f.session_armee {
                f.session_vue = None;
            }
        }
    }
}

/// Minuterie session : le calme est venu, la session s'écrit (si elle a changé) et la minuterie disparaît
pub(crate) unsafe fn timer_session(hwnd: HWND) -> LRESULT {
    let _ = KillTimer(hwnd, MINUTERIE_SESSION);
    if let Some(f) = etat_de(hwnd) {
        f.session_armee = false;
        sauver_session(f);
    }
    LRESULT(0)
}

/// Démarre la minuterie d'animation si elle ne tourne pas déjà
pub(crate) unsafe fn animer(hwnd: HWND, f: &mut Fenetre) {
    // Mouvement réduit : le défilement et les effets en cours sont réglés tout de suite, sans minuterie ni image intermédiaire
    if !reglages::animations_actives() {
        for a in f.tous() {
            a.animer();
        }
        f.espace.animer();
        // Fenêtre réduite : rien ne se peint, le rétablissement (`WM_APPARENCE`) redemande l'image
        if !(f.reduite && f.fermeture.is_none()) {
            let _ = InvalidateRect(hwnd, None, false);
        }
        return;
    }
    // Fenêtre réduite : rien ne se peint, ni fil de synchro ni minuterie (`WM_APPARENCE` relance au rétablissement). La fermeture
    // en cours fait exception : elle ne se termine que par `timer_defilement`.
    if f.reduite && f.fermeture.is_none() {
        return;
    }
    if !f.anime {
        f.anime = true;
        armer_animation(hwnd, f);
    }
    let _ = InvalidateRect(hwnd, None, false);
}

/// Lance le cadencement des images sur le rafraîchissement de l'écran, le temps d'une animation. Une `WM_TIMER` de 8 ms est arrondie
/// par Windows et bat contre l'écran (images à 15, 20, 31 ms : écart-type de 4 à 5 ms mesuré au lot 12C, y compris avec une horloge
/// de 1 ms). Un petit fil attend donc `DwmFlush` (retour à chaque passe de composition du bureau) et poste `WM_IMAGE_ANIMATION` à la
/// fenêtre, qui dessine l'image aussitôt. Le fil ne vit que pendant l'animation : `arreter_animation` le prévient et il sort au réveil
/// suivant ; au repos, ni fil ni minuterie. Si le fil ne peut pas partir, repli sur la minuterie de 8 ms.
/// Invariant (unsafe) : fil d'interface, `hwnd` est la fenêtre principale vivante ; le fil n'emporte que le numéro du handle (copie
/// de `isize`) et `PostMessageW` sur un handle détruit échoue sans effet.
pub(crate) unsafe fn armer_animation(hwnd: HWND, f: &mut Fenetre) {
    if f.metronome.is_some() {
        return;
    }
    let mesure = mouvement::mesure_demandee();
    let arret = Arc::new(AtomicBool::new(false));
    let copie = arret.clone();
    let cible = hwnd.0 as isize;
    let lance = std::thread::Builder::new().name("synchro-ecran".into()).spawn(move || {
        let mut ticks = 0u32;
        let depart = std::time::Instant::now();
        while !copie.load(Ordering::Acquire) {
            // SAFETY: `DwmFlush` n'a aucun paramètre ; il bloque jusqu'à la prochaine passe de composition. Une erreur (composition
            // coupée) ne doit pas faire tourner le fil à vide : il dort alors un pas de 8 ms.
            if let Err(e) = unsafe { DwmFlush() } {
                journaliser_echec_synchro(&e);
                std::thread::sleep(std::time::Duration::from_millis(8));
            }
            if copie.load(Ordering::Acquire) {
                break;
            }
            ticks += 1;
            if mesure && ticks == 60 {
                journaliser_periode_ecran(depart.elapsed().as_secs_f32() * 1000.0 / 60.0);
            }
            if !IMAGE_EN_ATTENTE.swap(true, Ordering::AcqRel) {
                // SAFETY: handle copié ; si la fenêtre n'existe plus, l'appel échoue et on lève le drapeau
                if unsafe { PostMessageW(HWND(cible as *mut _), WM_IMAGE_ANIMATION, WPARAM(0), LPARAM(0)) }.is_err() {
                    IMAGE_EN_ATTENTE.store(false, Ordering::Release);
                }
            }
        }
    });
    match lance {
        Ok(_) => f.metronome = Some(arret),
        Err(_) => {
            // Repli : si la minuterie est refusée aussi, `anime` reste vrai sans rien qui tourne ; l'animation suivante
            // (`animer` ne réarme que si `anime` est faux) ne reprendrait jamais. On le remet à faux pour qu'elle réessaie.
            if !armer_minuterie(hwnd, MINUTERIE_DEFILEMENT, 8) {
                f.anime = false;
            }
        }
    }
}

/// Dernier échec de `DwmFlush` écrit au journal : le fil retente toutes les 8 ms, la même ligne ne doit paraître qu'une fois par minute
/// (cadence de repli de 125 Hz sans lien avec l'écran : à savoir quand une animation semble saccadée)
static DERNIER_ECHEC_SYNCHRO: std::sync::Mutex<Option<(String, u64)>> = std::sync::Mutex::new(None);

fn journaliser_echec_synchro(erreur: &windows::core::Error) {
    let message = format!("DwmFlush impossible ({erreur}) : cadence de repli à 8 ms");
    let ecrire = match DERNIER_ECHEC_SYNCHRO.lock() {
        Ok(mut d) => echec_a_journaliser(&mut d, &message, mouvement::maintenant_ms()),
        Err(mut empoisonne) => echec_a_journaliser(empoisonne.get_mut(), &message, mouvement::maintenant_ms()),
    };
    if ecrire {
        journal::ecrire(journal::Niveau::Avert, "mouvement", &message);
    }
}

/// Période de rafraîchissement du bureau (mode essai seulement), une fois par processus : la durée moyenne de 60 retours de `DwmFlush`
/// consécutifs, de quoi juger la cadence mesurée. (`DwmGetCompositionTimingInfo` répond « composition indisponible » sur cette machine.)
fn journaliser_periode_ecran(ms: f32) {
    static UNE_FOIS: std::sync::Once = std::sync::Once::new();
    UNE_FOIS.call_once(|| {
        journal::ecrire(journal::Niveau::Info, "mouvement", &format!("PERIODE_ECRAN {ms:.2} ms ({:.1} Hz) sur 60 retours de DwmFlush", 1000.0 / ms));
    });
}

/// Arrête le cadencement : le fil de synchronisation sort à son prochain réveil, la minuterie de repli est détruite
/// Invariant (unsafe) : fil d'interface, `hwnd` est la fenêtre principale vivante.
pub(crate) unsafe fn arreter_animation(hwnd: HWND, f: &mut Fenetre) {
    let _ = KillTimer(hwnd, MINUTERIE_DEFILEMENT);
    f.anime = false;
    if let Some(arret) = f.metronome.take() {
        arret.store(true, Ordering::Release);
    }
}

/// Ce que l'aperçu doit montrer : l'élément qui a le focus, sinon le dossier ouvert
pub(crate) fn sujet_apercu(app: &App) -> Option<(String, Option<Entree>)> {
    match app.selection.and_then(|i| app.entrees.get(i)) {
        Some(e) => app.chemin_de(e).map(|c| (c, Some(e.clone()))),
        None => app.dossier().map(|d| (d.to_string(), None)),
    }
}

/// Un rafraîchissement de l'écran, signalé par le fil de synchronisation : même travail que la minuterie de repli
pub(crate) unsafe fn image_animation(hwnd: HWND) -> LRESULT {
    IMAGE_EN_ATTENTE.store(false, Ordering::Release);
    // Message resté dans la file après l'arrêt de l'animation : rien à faire
    if let Some(f) = etat_de(hwnd).filter(|f| f.anime) {
        // Seuls les yeux de Pixel bougent (clignement toutes les 9 s, regard) : 30 images par seconde, pas la cadence de l'écran
        // (mesuré : un clignement à 237 Hz coûtait ~340 ms de processeur, soit 3 % d'un cœur)
        let t = mouvement::maintenant_ms();
        let seuls = f.apps().all(|a| !a.en_mouvement()) && !f.espace.en_mouvement() && !pixel_en_vol(f) && !f.mouvement_hors_yeux(t);
        if !mouvement::peindre_cette_image(seuls, &mut f.image_yeux, t) {
            return LRESULT(0);
        }
        return timer_defilement(hwnd);
    }
    LRESULT(0)
}

/// Pixel glisse vers la palette ou se plisse : ces mouvements-là veulent toute la cadence de l'écran
fn pixel_en_vol(f: &Fenetre) -> bool {
    f.relais_depuis.is_some_and(|t| t.elapsed().as_millis() < RELAIS_MS) || f.plisse_depuis.is_some_and(|t| t.elapsed().as_millis() < RELAIS_MS)
}

/// Minuterie defilement : corps déplacé tel quel de la branche WM_TIMER de la procédure
pub(crate) unsafe fn timer_defilement(hwnd: HWND) -> LRESULT {
    if let Some(f) = etat_de(hwnd) {
        // Le glissement de Pixel vers la palette (0,5 s), le pli d'une commande lancée et le ressort de survol du chrome
        // tournent sur cette même minuterie
        let pixel_en_vol = pixel_en_vol(f);
        let maintenant = mouvement::maintenant_ms();
        // Ouverture finie : plus d'état à dessiner. Fermeture finie : la fenêtre se détruit (ne plus toucher à `f` ensuite).
        // La cascade des lignes (600 ms au plus) finit après la fenêtre (560 ms) : l'ouverture dure jusque-là
        if f.ouverture.is_some_and(|d| maintenant >= d + mouvement::OUVERTURE_MS.max(mouvement::CASCADE_TOTAL_MS)) {
            f.ouverture = None;
        }
        if f.fermeture.is_some_and(|d| mouvement::fermeture_finie(d, maintenant)) || (f.fermeture.is_some() && !reglages::animations_actives()) {
            arreter_animation(hwnd, f);
            let _ = DestroyWindow(hwnd);
            return LRESULT(0);
        }
        // Les deux défilements avancent à chaque image : pas de court-circuit
        let espace_en_vol = f.espace.animer();
        if !f.app.animer() && !espace_en_vol && !pixel_en_vol && !f.mouvement_en_cours(maintenant) {
            arreter_animation(hwnd, f);
            if let Some(bilan) = f.cadence.vider() {
                mouvement::journaliser_cadence(&bilan);
            }
        }
        let _ = InvalidateRect(hwnd, None, false);
    }
    LRESULT(0)
}

/// Minuterie annonce : corps déplacé tel quel de la branche WM_TIMER de la procédure
pub(crate) unsafe fn timer_annonce(hwnd: HWND) -> LRESULT {
    if let Some(f) = etat_de(hwnd) {
        // Pastilles de fin (5 s), d'erreur et d'annulation (10 s) : elles s'effacent par cette même minuterie, tant qu'il en reste
        let temporaires = f.pastilles_temporaires();
        if f.app.annonce.as_ref().is_none_or(|(_, _, t)| t.elapsed() >= app::DUREE_ANNONCE) {
            f.app.annonce = None;
        }
        if f.app.annonce.is_none() && !temporaires {
            f.annonce_armee = false;
            let _ = KillTimer(hwnd, MINUTERIE_ANNONCE);
        }
        let _ = InvalidateRect(hwnd, None, false);
    } else {
        // Plus d'état (`etat_de` rend `None` avant WM_NCCREATE et après WM_DESTROY) : la minuterie de 500 ms sonnerait sans fin pour rien
        let _ = KillTimer(hwnd, MINUTERIE_ANNONCE);
    }
    LRESULT(0)
}

/// Temps à attendre avant la prochaine repeinte du volet d'aperçu, `depuis` étant l'âge de la demande en cours : fin du délai de
/// grâce, puis seuil d'indisponibilité ; `None` quand les deux sont passés (plus aucune repeinte à prévoir).
pub(crate) fn delai_avant_repeinte_apercu(depuis: std::time::Duration) -> Option<std::time::Duration> {
    [crate::rendu::DELAI_GRACE_APERCU, crate::rendu::DELAI_APERCU_INDISPONIBLE].into_iter().find(|s| *s > depuis).map(|s| s - depuis)
}

/// Minuterie apercu : corps déplacé tel quel de la branche WM_TIMER de la procédure
pub(crate) unsafe fn timer_apercu(hwnd: HWND) -> LRESULT {
    let _ = KillTimer(hwnd, MINUTERIE_APERCU);
    if let Some(f) = etat_de(hwnd) {
        if let Some((chemin, entree)) = f.apercu_attente.take() {
            f.apercu_numero += 1;
            apercu::charger(hwnd, f.apercu_numero, chemin, entree);
            f.apercu_demande_le = Some(std::time::Instant::now());
            // Même minuterie, réarmée au délai de grâce : à son retour sans demande en attente, elle repeint le volet (l'ancien
            // aperçu cède la place à « … »), puis une dernière fois à l'indisponibilité. `armer_minuterie` journalise un refus.
            let _ = armer_minuterie(hwnd, MINUTERIE_APERCU, delai_avant_repeinte_apercu(std::time::Duration::ZERO).map_or(1, |d| d.as_millis() as u32));
        } else {
            let _ = InvalidateRect(hwnd, None, false);
            // L'aperçu n'est pas encore arrivé : prochaine échéance de repeinte, puis plus rien (WM_APERCU arrête aussi la minuterie)
            if let Some(d) = f.apercu_demande_le.and_then(|t| delai_avant_repeinte_apercu(t.elapsed())) {
                let _ = armer_minuterie(hwnd, MINUTERIE_APERCU, (d.as_millis() as u32).max(1));
            }
        }
    }
    LRESULT(0)
}

/// Minuterie ressort : corps déplacé tel quel de la branche WM_TIMER de la procédure
pub(crate) unsafe fn timer_ressort(hwnd: HWND) -> LRESULT {
    let _ = KillTimer(hwnd, MINUTERIE_RESSORT);
    if let Some(f) = etat_de(hwnd) {
        let zone = f.app.depot;
        ouvrir_ressort(hwnd, f, zone);
    }
    LRESULT(0)
}

/// Repeint la bande de la barre d'état (Pixel) et des pastilles posées au dernier dessin, plus 34 DIP au-dessus (infobulle de
/// destination). Si les pastilles à montrer ne sont pas celles du dernier dessin (une vient d'apparaître), tout est repeint.
/// Invariant (unsafe) : fil d'interface, `hwnd` est la fenêtre principale vivante ; aucune référence n'est gardée après l'appel.
pub(crate) unsafe fn invalider_bande(hwnd: HWND, f: &Fenetre) {
    let (l, h) = taille_client(hwnd);
    let posees = f.rendu.zones_pastilles.borrow();
    let attendues = f.pastilles().len();
    let posees_n = posees.places.len() + usize::from(posees.plus.is_some());
    // Les pastilles posées au dernier dessin sont « 3 au plus » plus le « +N » : on compare au nombre qui doit l'être
    let attendu_n = attendues.min(pastilles::MAX_VISIBLES) + usize::from(attendues > pastilles::MAX_VISIBLES);
    if posees_n != attendu_n {
        let _ = InvalidateRect(hwnd, None, false);
        return;
    }
    let echelle = f.dpi / 96.0;
    let mut haut = f.dip(h as i32) - statut_h();
    if let Some(e) = posees.enveloppe() {
        haut = haut.min(e.y - 34.0);
    }
    let r = RECT { left: 0, top: (haut.max(0.0) * echelle).floor() as i32, right: l as i32, bottom: h as i32 };
    let _ = InvalidateRect(hwnd, Some(&r), false);
}

/// Une opération vient de démarrer : demande un dessin, dont `vue_pixel` appelle `regler_activite`, seule à armer la minuterie
/// d'activité. Armer ici directement (appelée depuis `App`, qui ne peut pas toucher `Fenetre::activite_armee` sans second
/// `&mut Fenetre`) laissait le drapeau faux : `regler_activite` réarmait pour rien et, à la fin, ne détruisait rien. Mouvement
/// réduit : pas de minuterie, la grille est fixe et Pixel immobile ; seules les progressions (WM_PROGRES) repeignent.
/// Invariant (unsafe) : fil d'interface, `hwnd` est la fenêtre principale vivante ; aucune référence n'est gardée après l'appel.
pub(crate) unsafe fn armer_activite(hwnd: HWND) {
    let _ = InvalidateRect(hwnd, None, false);
}

/// Quelque chose bouge-t-il (opération en cours et pas en pause, ou téléchargement du navigateur qui avance) et la fenêtre est-elle visible, non réduite, animée ?
fn activite_voulue(hwnd: HWND, f: &Fenetre) -> bool {
    // SAFETY: IsWindowVisible lit l'état de `hwnd`, fenêtre principale vivante (fil d'interface)
    let visible = unsafe { IsWindowVisible(hwnd).as_bool() };
    // Un téléchargement du navigateur qui avance fait tourner la grille et glisser Pixel comme une opération ; à sa fin ou en
    // pause (`avance` est faux) la minuterie se désarme au prochain réglage
    visible && !f.reduite && reglages::animations_actives() && (f.apps().any(|a| a.en_activite() && !a.en_pause()) || navigateur::avance())
}

/// Arme ou détruit la minuterie d'activité selon `activite_voulue` : pas en pause, pas réduite, pas cachée, animations permises
/// Invariant (unsafe) : fil d'interface, `hwnd` est la fenêtre principale vivante ; aucune référence n'est gardée après l'appel.
pub(crate) unsafe fn regler_activite(hwnd: HWND, f: &mut Fenetre) {
    let veut = activite_voulue(hwnd, f);
    if veut && !f.activite_armee {
        // Refus de Windows (journalisé) : drapeau faux, le prochain dessin réessaie
        f.activite_armee = armer_minuterie(hwnd, MINUTERIE_ACTIVITE, 100);
    } else if !veut && f.activite_armee {
        f.activite_armee = false;
        let _ = KillTimer(hwnd, MINUTERIE_ACTIVITE);
    }
}

/// Minuterie activité : repeint la bande ; elle se détruit dès que rien ne bouge plus
/// Invariant (unsafe) : fil d'interface, `hwnd` est la fenêtre principale vivante ; aucune référence n'est gardée après l'appel.
pub(crate) unsafe fn timer_activite(hwnd: HWND) -> LRESULT {
    if let Some(f) = etat_de(hwnd) {
        if !activite_voulue(hwnd, f) {
            f.activite_armee = false;
            let _ = KillTimer(hwnd, MINUTERIE_ACTIVITE);
        }
        invalider_bande(hwnd, f);
    } else {
        let _ = KillTimer(hwnd, MINUTERIE_ACTIVITE);
    }
    LRESULT(0)
}

/// Analyse de `SPACEFILES_OUVRIR_ESPACE` : `vue` ouvre la Vue d'ensemble, `auto` la page Automatique, avec `,ferme=S` pour la
/// quitter S secondes après. Rend (page, délai). `None` : rien à faire (variable absente ou valeur inconnue). Fonction pure.
pub(crate) fn lire_ouvrir_espace(v: Option<&str>) -> Option<(usize, Option<u32>)> {
    let mut parties = v?.split(',').map(str::trim);
    let page = match parties.next()? {
        "vue" => espace::PAGE_VUE,
        "auto" => espace::PAGE_AUTOMATIQUE,
        _ => return None,
    };
    match parties.next() {
        None => Some((page, None)),
        Some(p) => p.strip_prefix("ferme=")?.parse().ok().map(|s| (page, Some(s))),
    }
}

/// Crochet d'essai : ouvre la Vue d'ensemble au démarrage (et la quitte au bout de S secondes si demandé). Inactif hors du mode
/// essai (`SPACEFILES_SANS_REGISTRE=1`) : un utilisateur ne peut pas l'activer par erreur.
/// Invariant (unsafe) : fil d'interface, `hwnd` est la fenêtre principale vivante.
pub(crate) unsafe fn essai_ouvrir_espace(hwnd: HWND) {
    if !crate::defaut::sans_registre() {
        return;
    }
    let Some((page, ferme)) = lire_ouvrir_espace(std::env::var("SPACEFILES_OUVRIR_ESPACE").ok().as_deref()) else { return };
    let Some(f) = etat_de(hwnd) else { return };
    crate::commandes::ouvrir_espace(hwnd, f);
    f.espace.choisir_page(page);
    // Le clavier va à la liste (pas au rail) : les touches d'une capture visent la page elle-même
    f.espace.zone = espace::Zone::Liste;
    crate::commandes::synchroniser_espace(hwnd, f);
    if let Some(s) = ferme {
        armer_minuterie(hwnd, MINUTERIE_ESSAI_FERMER, s.saturating_mul(1000).max(1));
    }
    let _ = InvalidateRect(hwnd, None, false);
}

/// Fin du délai du crochet d'essai : quitte la page ESPACE (l'échantillonneur s'arrête par `synchroniser_espace`)
pub(crate) unsafe fn essai_fermer_espace(hwnd: HWND) -> LRESULT {
    let _ = KillTimer(hwnd, MINUTERIE_ESSAI_FERMER);
    if let Some(f) = etat_de(hwnd).filter(|f| f.app.emplacement == Emplacement::Espace) {
        crate::commandes::quitter_espace(hwnd, f);
        crate::commandes::synchroniser_espace(hwnd, f);
    }
    LRESULT(0)
}

/// La page VUE D'ENSEMBLE doit-elle échantillonner ? Seulement affichée : page choisie sur l'emplacement ESPACE, fenêtre
/// visible, non réduite, session non suspendue (verrouillage). Fonction pure, testée sans fenêtre.
pub(crate) fn sante_voulue(page_vue: bool, emplacement_espace: bool, visible: bool, reduite: bool, suspendue: bool) -> bool {
    page_vue && emplacement_espace && visible && !reduite && !suspendue
}

fn sante_voulue_fenetre(hwnd: HWND, f: &Fenetre) -> bool {
    // SAFETY: IsWindowVisible lit l'état de `hwnd`, fenêtre principale vivante (fil d'interface)
    let visible = unsafe { IsWindowVisible(hwnd).as_bool() };
    sante_voulue(
        f.espace.page == espace::PAGE_VUE,
        f.app.emplacement == Emplacement::Espace,
        visible,
        f.reduite,
        crate::session_windows::suspendue(),
    )
}

/// Arme (et démarre l'échantillonneur) ou détruit (et libère tout) la minuterie de 1 s de la page VUE D'ENSEMBLE selon
/// `sante_voulue`. Appelée à chaque dessin, après chaque touche ou clic, et quand la fenêtre se réduit, se masque ou que la
/// session change : l'échantillonneur n'existe donc que page affichée (plan § 4 ter). Aucun fil.
/// Invariant (unsafe) : fil d'interface, `hwnd` est la fenêtre principale vivante ; aucune référence n'est gardée après l'appel.
pub(crate) unsafe fn regler_sante(hwnd: HWND, f: &mut Fenetre) {
    let veut = sante_voulue_fenetre(hwnd, f);
    if veut && !f.sante_armee {
        f.espace.ensemble.demarrer();
        // Refus de Windows (journalisé) : drapeau faux, le prochain réglage réessaie
        f.sante_armee = armer_minuterie(hwnd, MINUTERIE_SANTE, SANTE_PERIODE_MS);
        if !f.sante_armee {
            f.espace.ensemble.arreter();
        }
    } else if veut && !f.espace.ensemble.actif() {
        // Minuterie armée mais échantillonneur perdu (état d'ESPACE remplacé) : on le recrée
        f.espace.ensemble.demarrer();
    } else if !veut && (f.sante_armee || f.espace.ensemble.actif()) {
        f.sante_armee = false;
        let _ = KillTimer(hwnd, MINUTERIE_SANTE);
        f.espace.ensemble.arreter();
    }
}

/// Minuterie santé (1 s) : un relevé, puis un dessin de la page. Elle se détruit d'elle-même si la page n'est plus affichée.
/// Invariant (unsafe) : fil d'interface, `hwnd` est la fenêtre principale vivante ; aucune référence n'est gardée après l'appel.
pub(crate) unsafe fn timer_sante(hwnd: HWND) -> LRESULT {
    match etat_de(hwnd) {
        Some(f) if sante_voulue_fenetre(hwnd, f) => {
            f.espace.ensemble.tick();
            let _ = InvalidateRect(hwnd, None, false);
        }
        Some(f) => {
            f.sante_armee = false;
            let _ = KillTimer(hwnd, MINUTERIE_SANTE);
            f.espace.ensemble.arreter();
        }
        None => {
            let _ = KillTimer(hwnd, MINUTERIE_SANTE);
        }
    }
    LRESULT(0)
}

/// Déclencheurs du nettoyage (S4) : UNE minuterie lente (minutes), armée seulement si un déclencheur est activé dans les
/// réglages, détruite sinon. Elle ne fait que préparer un aperçu en fond : jamais d'effacement sans clic (sauf « caches seuls »).
pub(crate) const MINUTERIE_DECLENCHEURS: usize = 15;

/// Historique de l'espace libre (S2), sur la fenêtre du RÉSIDENT : une seule minuterie lente, réarmée sur l'échéance du
/// prochain relevé (`espace::releve`), détruite quand le réglage est coupé
pub(crate) const MINUTERIE_HISTORIQUE: usize = 16;

/// Annonce différée de la sortie du terminal au lecteur d'écran (voir `accessibilite::dire_terminal`), armée seulement quand un
/// lecteur écoute, détruite au premier coup
pub(crate) const MINUTERIE_ANNONCE_UIA: usize = 17;

/// Invariant (unsafe) : fil d'interface, `hwnd` est la fenêtre principale vivante.
pub(crate) unsafe fn timer_annonce_uia(hwnd: HWND) -> LRESULT {
    let _ = KillTimer(hwnd, MINUTERIE_ANNONCE_UIA);
    crate::accessibilite::dire_terminal(hwnd);
    LRESULT(0)
}

static DECLENCHEURS_ARMES: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Arme ou détruit la minuterie selon les réglages courants (appelé au démarrage et à chaque sauvegarde des règles).
/// Invariant (unsafe) : fil d'interface, `hwnd` est la fenêtre principale vivante.
pub(crate) unsafe fn regler_declencheurs(hwnd: HWND) {
    use crate::espace::declencheurs::{Config, PERIODE_MS};
    let voulu = Config::depuis(&reglages::actuels()).actif();
    if voulu {
        // SetTimer sur un id existant le remplace : on ne ré-arme que si besoin
        if !DECLENCHEURS_ARMES.load(Ordering::Relaxed) {
            DECLENCHEURS_ARMES.store(armer_minuterie(hwnd, MINUTERIE_DECLENCHEURS, PERIODE_MS as u32), Ordering::Relaxed);
        }
    } else if DECLENCHEURS_ARMES.swap(false, Ordering::Relaxed) {
        let _ = KillTimer(hwnd, MINUTERIE_DECLENCHEURS);
    }
}

/// Un coup de minuterie lente : décide, puis prépare l'aperçu en fond si un déclencheur tombe.
/// Invariant (unsafe) : fil d'interface, `hwnd` est la fenêtre principale vivante.
pub(crate) unsafe fn timer_declencheurs(hwnd: HWND) -> LRESULT {
    use crate::espace::{automatique::Auto, declencheurs};
    let r = reglages::actuels();
    let cfg = declencheurs::Config::depuis(&r);
    if !cfg.actif() {
        regler_declencheurs(hwnd);
        return LRESULT(0);
    }
    let m = declencheurs::mesurer();
    if let Some(d) = declencheurs::decider(&cfg, &m) {
        // Le départ n'est noté que si le fil a démarré : un refus (suppression en cours) ne consomme ni le délai ni le planning
        if declencheurs::lancer_preparation(hwnd, d, Auto::depuis(&r).params, r.caches_auto, None) {
            declencheurs::noter_depart(d, m.maintenant);
        }
    }
    LRESULT(0)
}

/// Au démarrage de la fenêtre : un premier coup immédiat (c'est lui qui voit « ouverture de session » et un disque déjà plein),
/// ou le crochet d'essai des captures. Sans déclencheur actif, ne fait rien.
pub(crate) unsafe fn demarrage_declencheurs(hwnd: HWND) {
    use crate::espace::{automatique::Auto, declencheurs};
    if let Some(d) = declencheurs::essai_declencheur() {
        let r = reglages::actuels();
        let _ = declencheurs::lancer_preparation(hwnd, d, Auto::depuis(&r).params, false, None);
        return;
    }
    if declencheurs::Config::depuis(&reglages::actuels()).actif() {
        let _ = timer_declencheurs(hwnd);
    }
}

#[cfg(test)]
mod tests_sante {
    use super::{lire_ouvrir_espace, sante_voulue};
    use crate::espace;

    #[test]
    fn essai_ouvrir_espace_analyse_la_variable() {
        assert_eq!(lire_ouvrir_espace(None), None);
        assert_eq!(lire_ouvrir_espace(Some("vue")), Some((espace::PAGE_VUE, None)));
        assert_eq!(lire_ouvrir_espace(Some("vue,ferme=20")), Some((espace::PAGE_VUE, Some(20))));
        assert_eq!(lire_ouvrir_espace(Some("auto")), Some((espace::PAGE_AUTOMATIQUE, None)));
        assert_eq!(lire_ouvrir_espace(Some("auto,ferme=5")), Some((espace::PAGE_AUTOMATIQUE, Some(5))));
        assert_eq!(lire_ouvrir_espace(Some("vue,ferme=x")), None);
        assert_eq!(lire_ouvrir_espace(Some("autre")), None);
    }

    #[test]
    fn sante_minuterie_seulement_page_affichee() {
        assert!(sante_voulue(true, true, true, false, false));
        assert!(!sante_voulue(false, true, true, false, false), "autre page");
        assert!(!sante_voulue(true, false, true, false, false), "autre emplacement");
        assert!(!sante_voulue(true, true, false, false, false), "fenêtre masquée");
        assert!(!sante_voulue(true, true, true, true, false), "fenêtre réduite");
        assert!(!sante_voulue(true, true, true, false, true), "session verrouillée");
    }
}

/// Règle le clignement : armé seulement si la fenêtre est visible, non réduite, active et les animations autorisées
/// Invariant (unsafe) : fil d'interface, `hwnd` est la fenêtre principale vivante ; aucune référence n'est gardée après l'appel.
pub(crate) unsafe fn regler_clignement(hwnd: HWND, f: &mut Fenetre) {
    let veut = f.active && !f.reduite && IsWindowVisible(hwnd).as_bool() && reglages::animations_actives() && !crate::session_windows::suspendue();
    if veut && !f.clignement_arme {
        // Refus de Windows (journalisé) : drapeau faux, le prochain réglage réessaie
        f.clignement_arme = armer_minuterie(hwnd, MINUTERIE_CLIGNEMENT, pixel::CLIGNEMENT_PERIODE_MS);
    } else if !veut && f.clignement_arme {
        f.clignement_arme = false;
        let _ = KillTimer(hwnd, MINUTERIE_CLIGNEMENT);
        invalider_bande(hwnd, f);
    }
}

/// Minuterie clignement (9 s) : les yeux se ferment puis se rouvrent (630 ms) sur l'animation d'écran, qui s'arrête d'elle-même
/// avec le dernier mouvement. Mouvement réduit : rien (la minuterie n'est de toute façon pas armée).
/// Invariant (unsafe) : fil d'interface, `hwnd` est la fenêtre principale vivante ; aucune référence n'est gardée après l'appel.
pub(crate) unsafe fn timer_clignement(hwnd: HWND) -> LRESULT {
    if let Some(f) = etat_de(hwnd) {
        if reglages::animations_actives() && reglages::yeux_pixel_actifs() {
            f.rendu.mouvements.borrow_mut().yeux.cligner(mouvement::maintenant_ms());
            animer(hwnd, f);
        }
    }
    LRESULT(0)
}
