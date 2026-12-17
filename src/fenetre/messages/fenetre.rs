// Messages de fenêtre et de DPI sans garde (création, zone de clic, taille, changement d'échelle, activation, apparence,
// accessibilité, destruction) : un bras par message, déplacé tel quel de `procedure.rs`. Les bras à garde (`WM_NCCALCSIZE`,
// les trois `WM_CLOSE`) restent dans le `match`, car leur ordre décide du bras choisi.
//
// Contrat de sécurité commun aux `unsafe fn` de ce fichier : elles ne s'appellent que depuis `procedure`, sur le fil
// d'interface, après `retenir_si_modale`. `bras_nccreate` lit `lparam` comme un `CREATESTRUCTW` valide pendant le message
// (garanti par Windows pour `WM_NCCREATE`) ; `bras_dpichanged` lit `lparam` comme un `RECT` valable pendant l'appel (contrat
// de Windows, nul écarté d'abord) ; `bras_getobject` passe `lparam` à `accessibilite::demande` ; `bras_destroy` libère la
// `Fenetre` de `GWLP_USERDATA` (une seule fois, jamais sous une modale) ; les autres bras ne déréférencent aucun pointeur reçu.

use crate::*;

pub(crate) unsafe fn bras_nccreate(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let cs = &*(lparam.0 as *const CREATESTRUCTW);
    SetWindowLongPtrW(hwnd, GWLP_USERDATA, cs.lpCreateParams as isize);
    ETAT_REPRIS.store(true, std::sync::atomic::Ordering::SeqCst);
    arbre::lier(hwnd);
    if let Some(f) = etat_de(hwnd) {
        f.dpi = dpi_de(hwnd) as f32;
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

pub(crate) unsafe fn bras_nchittest(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let Some(f) = etat_de(hwnd) else { return DefWindowProcW(hwnd, msg, wparam, lparam) };
    let mut pt = POINT { x: x_lparam(lparam), y: y_lparam(lparam) };
    let _ = ScreenToClient(hwnd, &mut pt);
    let (l, h) = taille_client(hwnd);
    let bord = (BORD_REDIM * f.dpi / 96.0) as i32;
    if !IsZoomed(hwnd).as_bool() {
        let gauche = pt.x < bord;
        let droite = pt.x >= l as i32 - bord;
        let haut = pt.y < bord;
        let bas = pt.y >= h as i32 - bord;
        let zone = crate::fenetre::logique::zone_de_bord(gauche, droite, haut, bas);
        if zone != HTNOWHERE {
            return LRESULT(zone as isize);
        }
    }
    if f.dip(pt.y) < HAUTEUR_TITRE && cible_sous(hwnd, f, pt.x, pt.y) == Cible::Rien {
        return LRESULT(HTCAPTION as isize);
    }
    LRESULT(HTCLIENT as isize)
}

pub(crate) unsafe fn bras_size(hwnd: HWND, _msg: u32, _wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if let Some(f) = etat_de(hwnd) {
        f.rendu.redimensionner((lparam.0 & 0xFFFF) as u32, ((lparam.0 >> 16) & 0xFFFF) as u32);
        // Le responsive doit être juste avant le prochain message souris, même sans attente du dessin.
        crate::theme::memoriser_largeur(f.dip((lparam.0 & 0xFFFF) as i32));
        // Réduction ou rétablissement : posté (WM_SIZE peut arriver pendant un traitement qui tient `f`, comme
        // ShowWindow(SW_MINIMIZE) du bouton Réduire) ; le message posté règle les minuteries
        let _ = PostMessageW(hwnd, WM_APPARENCE, WPARAM(0), LPARAM(0));
        let _ = InvalidateRect(hwnd, None, false);
    }
    LRESULT(0)
}

pub(crate) unsafe fn bras_dpichanged(hwnd: HWND, _msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // Pendant une modale ce bras n'est pas atteint : `retenir_si_modale` replace la fenêtre et laisse `WM_APPARENCE`
    // appliquer l'échelle (voir `ECHELLE_EN_ATTENTE`)
    // Un message forgé par un autre processus peut porter un pointeur nul (`panic = abort`) : écarté en entier, comme
    // dans le bras des modales (`mod.rs`), sans quoi un `wparam` nul poserait un DPI de 0
    if lparam.0 == 0 {
        return LRESULT(0);
    }
    if let Some(f) = etat_de(hwnd) {
        f.dpi = if dpi_force().is_some() { dpi_de(hwnd) } else { (wparam.0 & 0xFFFF) as u32 } as f32;
        f.rendu.changer_dpi();
        // Les coordonnées du pointeur sont en DIP d'une échelle qui change : le reflet attend le prochain WM_MOUSEMOVE
        f.pointeur = None;
        // SAFETY: pour WM_DPICHANGED, `lparam` pointe sur un RECT valable pendant l'appel (contrat de Windows)
        let r = &*(lparam.0 as *const RECT);
        let _ = SetWindowPos(hwnd, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
    }
    LRESULT(0)
}

pub(crate) unsafe fn bras_activate(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // Envoyé de façon synchrone (fermeture d'un dialogue modal, pendant un traitement de la fenêtre) : posté. Le message
    // posté relit l'activité et la réduction et règle les minuteries de Pixel (activation comme désactivation).
    let _ = PostMessageW(hwnd, WM_APPARENCE, WPARAM(0), LPARAM(0));
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

pub(crate) unsafe fn bras_apparence(hwnd: HWND, _msg: u32, _wparam: WPARAM, _lparam: LPARAM) -> LRESULT {
    rafraichir_apparence(hwnd);
    // Activité, réduction, mouvement réduit (Windows, shared.json) : relus ici, hors de tout traitement qui tient `f`
    if let Some(f) = etat_de(hwnd) {
        // Changement d'échelle reçu pendant une modale : la fenêtre a déjà été replacée, l'état le rattrape ici
        if ECHELLE_EN_ATTENTE.swap(false, std::sync::atomic::Ordering::SeqCst) {
            f.dpi = dpi_de(hwnd) as f32;
            f.rendu.changer_dpi();
            f.pointeur = None;
            let _ = InvalidateRect(hwnd, None, false);
        }
        f.active = GetActiveWindow() == hwnd;
        let etait_reduite = f.reduite;
        f.reduite = IsIconic(hwnd).as_bool();
        // Fenêtre réduite : plus rien n'est peint, le fil `synchro-ecran` et ses `InvalidateRect` plein écran s'arrêtent tout
        // de suite (sinon ils couraient jusqu'à ~600 ms de plus). Pas pendant la fermeture : elle se termine par ce fil.
        // Au rétablissement l'animation repart : `animer` ne garde que ce qui bouge encore et s'éteint seule.
        // Le panneau sortant (F6, 240 ms) n'était lâché qu'au dessin : réduite, plus rien ne se peint, son `App` et sa
        // surveillance de dossier resteraient en mémoire
        if f.reduite && !etait_reduite {
            f.lacher_second_sortant();
        }
        if f.reduite && !etait_reduite && f.fermeture.is_none() {
            arreter_animation(hwnd, f);
        } else if !f.reduite && etait_reduite {
            animer(hwnd, f);
        }
        // Mouvement réduit changé (Windows, shared.json) : le halo apparaît ou disparaît sans attendre la souris
        let reflet_actif = reflet::actif_maintenant();
        if reflet_actif != f.reflet_actif {
            f.reflet_actif = reflet_actif;
            let _ = InvalidateRect(hwnd, None, false);
        }
        regler_clignement(hwnd, f);
        regler_activite(hwnd, f);
        // Fenêtre réduite, masquée ou rétablie : la page VUE D'ENSEMBLE s'arrête ou reprend (rien ne tourne hors page)
        regler_sante(hwnd, f);
        // Retour de la fenêtre au premier plan : les serveurs et clients cloud ont pu changer d'état
        if f.active {
            f.mesurer_etats(hwnd);
        }
    }
    LRESULT(0)
}

pub(crate) unsafe fn bras_getobject(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match accessibilite::demande(hwnd, wparam, lparam) {
        Some(r) => {
            // Premier lecteur d'écran : l'instantané n'existait pas, il se remplit tout de suite (sans événement : ce message peut
            // arriver pendant qu'on en lève un) puis à chaque dessin
            if let Some(f) = etat_de(hwnd) {
                let noms = accessibilite::PastilleLue::lues(f.pastilles().iter().map(|(p, _)| p));
                accessibilite::pastilles_cachees(f.modale());
                let lue = f.page_lue();
                accessibilite::remplir(hwnd, &f.app, &noms, lue.as_ref(), f.geo_accessible(hwnd), &|| f.arbre_uia());
            }
            let _ = InvalidateRect(hwnd, None, false);
            r
        }
        None => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

pub(crate) unsafe fn bras_destroy(hwnd: HWND, _msg: u32, _wparam: WPARAM, _lparam: LPARAM) -> LRESULT {
    // Une ouverture déposée juste avant la destruction ne doit pas occuper la file (16 places, toutes fenêtres)
    eco::reutiliser::vider(&OUVERTURES, hwnd.0 as isize);
    // Le contrôle WebView2 se ferme avec la fenêtre vivante, pas au destructeur du fil (après la boucle de messages)
    crate::webvue::fermer(hwnd);
    crate::hote_apercu::fermer();
    crate::session_windows::desinscrire(hwnd);
    // UI Automation lâche les fournisseurs de cette fenêtre : plus d'appel vers un état détruit
    accessibilite::deconnecter(hwnd);
    let _ = RevokeDragDrop(hwnd);
    // L'abonnement au dossier Téléchargements est coupé avec la fenêtre : le fil s'arrête dès qu'il le voit (une lecture en
    // cours peut finir, son résultat est jeté par la génération)
    navigateur::arreter();
    // Session : onglets ouverts et dernier dossier, pour la prochaine ouverture
    // Défense : WM_CLOSE est retenu pendant une modale, donc on n'arrive ici sous une modale que par un DestroyWindow
    // venu d'ailleurs. L'appelant de la modale tient encore `&mut Fenetre` : on n'y touche pas et on ne la libère pas
    // (fuite voulue, le processus s'arrête avec la fenêtre)
    let sous_modale = modale_en_cours();
    if let Some(f) = if sous_modale { None } else { etat_de(hwnd) } {
        fermer_formulaire(f);
        sauver_session(f);
        // Le shell du panneau terminal est tué avec la fenêtre
        f.fermer_terminal();
        // Fenêtre détruite en pleine animation : le fil de synchronisation sur l'écran s'arrête
        if let Some(arret) = f.metronome.take() {
            arret.store(true, std::sync::atomic::Ordering::Release);
        }
        // Fermeture normale : le marqueur part avec la dernière fenêtre principale
    }
    // Un WM_IMAGE_ANIMATION posté et jamais distribué (la file de la fenêtre est vidée à la destruction) laisserait le
    // drapeau du fil de synchronisation à vrai
    minuteries::lever_image_en_attente();
    lever_marqueur();
    glyph::progression(hwnd, None);
    let p = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut Fenetre;
    if !p.is_null() {
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
        if !sous_modale {
            drop(Box::from_raw(p));
        }
    }
    PostQuitMessage(0);
    LRESULT(0)
}
