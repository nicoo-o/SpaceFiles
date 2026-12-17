// Messages souris sans clic : déplacement, sortie du pointeur, perte de capture, perte de focus ou annulation de mode, boutons
// du milieu et latéraux, molette. Un bras par message, déplacé tel quel de `procedure.rs`. Le `WM_SETCURSOR` à garde reste dans
// le `match`.
//
// Contrat de sécurité commun aux `unsafe fn` de ce fichier : elles ne s'appellent que depuis `procedure`, sur le fil
// d'interface, après `retenir_si_modale` (donc jamais pendant qu'une modale extérieure tient `&mut Fenetre`). Un bras qui
// rentre lui-même dans la procédure (`ReleaseCapture` → `WM_CAPTURECHANGED`, `coquille::glisser`) ne relit plus `f` après
// l'appel ; il le reprend par `etat_de` au besoin. Elles ne déréférencent aucun pointeur reçu : `lparam` et `wparam` ne sont
// lus que comme des entiers (coordonnées, touches, delta, handle comparé). Aides de hit-test : `fenetre/souris.rs`.

use crate::terminal::souris::{Bouton, Evenement};
use crate::*;

pub(crate) unsafe fn bras_mousemove(hwnd: HWND, _msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if let Some(f) = etat_de(hwnd) {
        if !f.suivi_souris {
            let mut t = TRACKMOUSEEVENT {
                cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: hwnd,
                dwHoverTime: 0,
            };
            let _ = TrackMouseEvent(&mut t);
            f.suivi_souris = true;
        }
        let (x, y) = (f.dip(x_lparam(lparam)), f.dip(y_lparam(lparam)));
        // Centre du reflet : le dernier WM_MOUSEMOVE, sans lissage. Pointeur retrouvé après une touche : le reflet reparaît
        let pointeur_perdu = f.pointeur.is_none();
        f.pointeur = Some((x, y));
        // Les yeux de Pixel suivent le pointeur : repeinte de la bande seulement si le regard (arrondi) change
        f.suivre_regard(hwnd);
        if let Some(m) = f.menu.as_mut() {
            let change = m.survoler(x, y);
            if change || (pointeur_perdu && reflet::actif_maintenant()) {
                let _ = InvalidateRect(hwnd, None, false);
            } else {
                invalider_reflet(hwnd, f);
            }
            return LRESULT(0);
        }
        // Palette ouverte : elle seule reçoit la souris (survol d'une ligne = ligne choisie), rien ne survole dessous.
        // Tiroir Historique : même chose sous son rectangle. Un lasso en cours garde son capteur.
        // Coup d'œil (carte flottante sur voile) : modal, rien ne survole l'explorateur dessous, bulle d'étiquette comprise
        if f.galerie.is_some() {
            // Glissement : l'image zoomée suit le pointeur
            if let Some((px, py)) = f.galerie_glisse {
                // Bouton déjà relâché sans que le relâchement nous soit parvenu : le panoramique se termine (QUI8-a).
                // Drapeau baissé avant `ReleaseCapture`, dont le `WM_CAPTURECHANGED` reprend `&mut Fenetre`
                if !bouton_gauche_tenu(wparam.0) {
                    f.galerie_glisse = None;
                    let _ = ReleaseCapture();
                    return LRESULT(0);
                }
                deplacer_galerie(hwnd, f, x - px, y - py);
                f.galerie_glisse = Some((x, y));
                let _ = InvalidateRect(hwnd, None, false);
                return LRESULT(0);
            }
            if efface_survol(f) {
                let _ = InvalidateRect(hwnd, None, false);
            }
            return LRESULT(0);
        }
        // T3 : glissement bouton gauche tenu dans un programme plein écran : il reçoit la case sous le pointeur
        if f.terminal_glisse_appli {
            let ctrl = wparam.0 & 0x0008 != 0; // MK_CONTROL
            let alt = touche(VK_MENU);
            if wparam.0 & 0x0001 == 0 {
                // Bouton déjà relâché sans que le relâchement nous soit parvenu : le programme le reçoit maintenant
                f.finir_glisse_appli(hwnd, x, y, ctrl, alt, true);
            } else if let Some((rangee, col)) = f.case_terminal_sous(hwnd, x, y, true) {
                if let Some(p) = f.terminal_mut() {
                    p.envoyer_souris(Evenement::Mouvement(Some(Bouton::Gauche)), col, rangee, ctrl, alt);
                }
            }
            return LRESULT(0);
        }
        // T3 : survol sans bouton au-dessus d'un programme qui suit tous les mouvements (?1003, ce que ConPTY demande
        // pour une application console qui lit la souris) ; le reste du traitement du survol continue ensuite.
        // Seulement quand rien ne recouvre la grille (palette, tiroir, coup d'œil : la souris est à eux)
        if f.terminal_affiche() && wparam.0 & 0x0001 == 0 && destinataire(f, x, y) == DestSouris::Explorateur {
            // MK_LBUTTON absent
            let ctrl = wparam.0 & 0x0008 != 0; // MK_CONTROL
            let alt = touche(VK_MENU);
            match f.case_terminal_sous(hwnd, x, y, false) {
                Some((rangee, col)) => {
                    if let Some(p) = f.terminal_mut() {
                        if p.souris_capturee() {
                            p.envoyer_souris(Evenement::Mouvement(None), col, rangee, ctrl, alt);
                        }
                    }
                }
                // Pointeur hors de la grille : la prochaine entrée doit renvoyer sa case même si c'est la même
                None => {
                    if let Some(p) = f.terminal_mut() {
                        p.oublier_case_souris();
                    }
                }
            }
        }
        // Glissement dans la grille du terminal : la sélection suit le pointeur, bornée au bord de la grille
        if f.terminal_glisse {
            if let Some((rangee, col)) = f.case_terminal_sous(hwnd, x, y, true) {
                if let Some(p) = f.terminal_mut() {
                    p.etendre_selection(rangee, col);
                }
                let _ = InvalidateRect(hwnd, None, false);
            }
            return LRESULT(0);
        }
        if f.app.lasso.is_none() {
            let dest = destinataire(f, x, y);
            if dest != DestSouris::Explorateur {
                let change = if dest == DestSouris::Palette { survol_palette(f, x, y) } else { efface_survol(f) };
                if change {
                    lectures_palette(hwnd, f);
                }
                if change || pointeur_perdu {
                    let _ = InvalidateRect(hwnd, None, false);
                    animer(hwnd, f);
                }
                return LRESULT(0);
            }
        }
        // Bouton droit enfoncé sur des éléments choisis et souris qui part : glisser (menu au dépôt)
        if let Some(d) = f.droit_depart {
            let (x, y) = (x_lparam(lparam), y_lparam(lparam));
            if wparam.0 & windows::Win32::System::SystemServices::MK_RBUTTON.0 as usize == 0 {
                f.droit_depart = None;
            } else if (x - d.x).abs() > GetSystemMetrics(SM_CXDRAG) || (y - d.y).abs() > GetSystemMetrics(SM_CYDRAG) {
                f.droit_depart = None;
                let chemins = f.app.chemins_choisis();
                if !chemins.is_empty() {
                    let _ = coquille::glisser(hwnd, &chemins);
                }
                return LRESULT(0);
            }
        }
        if f.app.lasso.is_some() {
            // Bouton déjà relâché sans que le relâchement nous soit parvenu : le lasso se termine (QUI8-a)
            if !bouton_gauche_tenu(wparam.0) {
                f.app.finir_lasso();
                let _ = ReleaseCapture();
                let _ = InvalidateRect(hwnd, None, false);
                return LRESULT(0);
            }
            let (x, y, _) = point_panneau(hwnd, f, x_lparam(lparam), y_lparam(lparam));
            if f.app.etirer_lasso(x, y) {
                let _ = InvalidateRect(hwnd, None, false);
            }
            return LRESULT(0);
        }
        let c = cible_sous(hwnd, f, x_lparam(lparam), y_lparam(lparam));
        // Carrés d'étiquette : la bulle ne change pas la cible (le clic reste celui de la ligne), mais un repaint s'impose
        let sous_etiquette = if f.second.is_none() && matches!(c, Cible::Ligne(_)) {
            f.rendu.zones_etiquettes.borrow().iter().find(|(r, _)| x >= r.left && x < r.right && y >= r.top && y < r.bottom).map(|&(r, n)| (r, n))
        } else {
            None
        };
        let etiquette_change = sous_etiquette.map(|e| e.1) != f.app.survol_etiquette.map(|e| e.1) || sous_etiquette.is_some() != f.app.survol_etiquette.is_some();
        f.app.survol_etiquette = sous_etiquette;
        if etiquette_change && c == f.app.survol {
            let _ = InvalidateRect(hwnd, None, false);
        }
        if c != f.app.survol {
            // Le fondu et le ressort de survol sont suivis au dessin (`mouvement::Survols`), qui arme la minuterie
            f.app.survol = c;
            // Échap avait replié la pastille survolée : elle se redéploie au prochain survol
            if !matches!(c, Cible::Pastille(_) | Cible::BoutonPastille(..)) {
                f.pastille_masquee = false;
            }
            if let Cible::Ligne(i) = c {
                poids_sonore(f, i);
            }
            let _ = InvalidateRect(hwnd, None, false);
        } else if pointeur_perdu && reflet::actif_maintenant() {
            let _ = InvalidateRect(hwnd, None, false);
        } else {
            // Même cible : seul le reflet bouge. Le rectangle de l'élément éclairé (ancien) et celui de l'élément
            // éclairable (nouveau, y compris un bouton de la carte des conflits) décident seulement d'un WM_PAINT,
            // l'image est redessinée en entier ; rien si aucun n'existe
            invalider_reflet(hwnd, f);
        }
    }
    LRESULT(0)
}

pub(crate) unsafe fn bras_mouseleave(hwnd: HWND, _msg: u32, _wparam: WPARAM, _lparam: LPARAM) -> LRESULT {
    if let Some(f) = etat_de(hwnd) {
        f.suivi_souris = false;
        f.pastille_masquee = false;
        f.pointeur = None;
        f.suivre_regard(hwnd);
        f.survol_appui = false;
        // T3 : le pointeur quitte la fenêtre, la case mémorisée n'est plus la sienne
        if let Some(p) = f.terminal_mut() {
            p.oublier_case_souris();
        }
        // `efface_survol` retire aussi la bulle d'étiquette : sinon elle reste peinte après la sortie du pointeur
        if efface_survol(f) {
            let _ = InvalidateRect(hwnd, None, false);
        } else {
            invalider_reflet(hwnd, f);
        }
    }
    LRESULT(0)
}

pub(crate) unsafe fn bras_capturechanged(hwnd: HWND, _msg: u32, _wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if let Some(f) = etat_de(hwnd) {
        if lparam.0 != hwnd.0 as isize {
            // QUI8-a : le panoramique de la galerie et le lasso ne recevront plus leur relâchement non plus
            f.galerie_glisse = None;
            if f.app.lasso.is_some() {
                f.app.finir_lasso();
                let _ = InvalidateRect(hwnd, None, false);
            }
            f.terminal_glisse = false;
            if f.terminal_glisse_appli {
                let mut p = POINT::default();
                let (x, y) = if GetCursorPos(&mut p).is_ok() && ScreenToClient(hwnd, &mut p).as_bool() {
                    (f.dip(p.x), f.dip(p.y))
                } else {
                    (0.0, 0.0)
                };
                f.finir_glisse_appli(hwnd, x, y, false, touche(VK_MENU), false);
            }
        }
    }
    LRESULT(0)
}

pub(crate) unsafe fn bras_killfocus(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if let Some(f) = etat_de(hwnd) {
        let mut dessiner = false;
        if f.galerie_glisse.take().is_some() {
            dessiner = true;
        }
        if f.app.lasso.is_some() {
            f.app.finir_lasso();
            dessiner = true;
        }
        f.survol_appui = false;
        if dessiner {
            let _ = InvalidateRect(hwnd, None, false);
        }
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

pub(crate) unsafe fn bras_mbuttonup(hwnd: HWND, _msg: u32, _wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if let Some(f) = etat_de(hwnd) {
        if !souris_pour_explorateur(f, lparam) {
            return LRESULT(0);
        }
        match cible_sous(hwnd, f, x_lparam(lparam), y_lparam(lparam)) {
            Cible::Onglet(k) | Cible::FermerOnglet(k) => f.fermer_onglet(hwnd, k),
            // T4a : clic du milieu sur un onglet du terminal = le fermer (le dernier ferme le panneau)
            Cible::TerminalOnglet(k) => f.fermer_onglet_terminal(k),
            c @ (Cible::Ligne(_) | Cible::Favori(_) | Cible::Epingle(_) | Cible::Disque(_) | Cible::Segment(_) | Cible::Nuage(_) | Cible::Serveur(_) | Cible::Groupe(_) | Cible::CePc | Cible::Arbre(_)) => {
                let emp = match c {
                    Cible::Groupe(k) => f.app.groupes.get(k).map(|g| Emplacement::Groupe(g.nom.clone())),
                    Cible::CePc => Some(Emplacement::CePC),
                    Cible::Segment(i) => f.app.zones.segments.get(i).map(|s| s.1.clone()),
                    Cible::Nuage(i) => f.app.nuages.get(i).map(|l| l.emplacement.clone()),
                    Cible::Serveur(i) => f.app.serveurs.get(i).map(|l| l.emplacement.clone()),
                    _ => f.app.chemin_cible(c).map(|ch| Emplacement::dossier(&ch)),
                };
                if let Some(emp) = emp {
                    f.nouvel_onglet(hwnd, emp);
                }
            }
            _ => {}
        }
        let _ = InvalidateRect(hwnd, None, false);
    }
    LRESULT(0)
}

pub(crate) unsafe fn bras_xbuttonup(hwnd: HWND, _msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if let Some(f) = etat_de(hwnd) {
        if !souris_pour_explorateur(f, lparam) {
            return LRESULT(1);
        }
        if (wparam.0 >> 16) & 0xFFFF == 1 {
            f.app.precedent(hwnd);
        } else {
            f.app.suivant(hwnd);
        }
    }
    LRESULT(1)
}

pub(crate) unsafe fn bras_mousewheel(hwnd: HWND, _msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if let Some(f) = etat_de(hwnd) {
        let crans = crate::fenetre::logique::crans_molette(wparam.0);
        let ctrl = crate::fenetre::logique::ctrl_tenue(wparam.0);
        if let Some(m) = f.menu.as_mut() {
            // Un menu plus haut que la fenêtre défile (QUI3-b) ; la molette ne fait pas défiler la liste sous le menu
            if m.defiler(-crans * menu::PAS_MOLETTE) {
                let _ = InvalidateRect(hwnd, None, false);
            }
        } else if f.carte_conv.is_some() || f.visite.is_some() {
            // Carte de conversion : la molette ne fait rien défiler dessous
        } else if f.galerie.is_some() {
            // Coup d'œil : Ctrl + molette = zoom autour du pointeur ; molette seule = pages (un cran = une page)
            if ctrl {
                let mut p = POINT { x: x_lparam(lparam), y: y_lparam(lparam) };
                let _ = ScreenToClient(hwnd, &mut p);
                zoomer_galerie(hwnd, f, 1.25f32.powf(crans), Some((f.dip(p.x), f.dip(p.y))));
            } else if crans != 0.0 {
                page_galerie(hwnd, f, |p, n| crate::fenetre::logique::page_apres_molette(p, n, crans));
            }
            let _ = InvalidateRect(hwnd, None, false);
        } else if let Some(l) = &mut f.lot {
            l.defilement = crate::fenetre::logique::defilement_lot(l.defilement, crans, l.noms.len());
        } else if let Some(p) = &mut f.palette {
            p.deplacer(-(crans as i64));
        } else if f.historique && {
            let mut p = POINT { x: x_lparam(lparam), y: y_lparam(lparam) };
            let _ = ScreenToClient(hwnd, &mut p);
            f.rendu.zones_historique.borrow().cible(f.dip(p.x), f.dip(p.y)) != rendu::CibleHistorique::Dehors
        } {
            // Molette sur le tiroir Historique : il défile, la liste dessous reste en place
            let (l, h) = taille_client(hwnd);
            let zone = rendu::zone_tiroir(f.dip(l as i32), f.dip(h as i32));
            let entrees = journal_historique::instantane();
            let max = rendu::historique_defilement_max(entrees.len(), &zone, entrees.iter().any(|e| e.id == 0));
            f.historique_defilement = (f.historique_defilement - crans * rendu::HIST_RANG).clamp(0.0, max);
            let _ = InvalidateRect(hwnd, None, false);
        } else if f.terminal_affiche() && {
            let mut p = POINT { x: x_lparam(lparam), y: y_lparam(lparam) };
            let _ = ScreenToClient(hwnd, &mut p);
            matches!(cible_sous(hwnd, f, p.x, p.y), Cible::TerminalPanneau | Cible::TerminalFermer | Cible::TerminalExterne | Cible::TerminalOnglet(_) | Cible::TerminalOngletFermer(_) | Cible::TerminalNouveau | Cible::TerminalJournal)
        } {
            // T3 : un programme plein écran reçoit la molette (boutons 64/65 s'il suit la souris, sinon des
            // flèches sur l'écran alterné) ; sur l'écran principal, trois lignes par cran dans l'historique du shell
            let mut pt = POINT { x: x_lparam(lparam), y: y_lparam(lparam) };
            let _ = ScreenToClient(hwnd, &mut pt);
            let (rangee, col) = f.case_terminal_sous(hwnd, f.dip(pt.x), f.dip(pt.y), true).unwrap_or((0, 0));
            // Un pavé tactile envoie des fractions de cran : on les cumule jusqu'à un cran entier
            let entier = crate::fenetre::logique::crans_entiers(&mut f.terminal_molette_reste, crans);
            let alt = touche(VK_MENU);
            // Maj + molette : l'historique du shell défile quoi que demande le programme (comme Maj garde la sélection)
            let maj = wparam.0 & 0x0004 != 0; // MK_SHIFT
            let consommee = f.terminal_journal
                || (!maj && f.terminal_mut().is_some_and(|p| p.molette_vers_programme(entier, col, rangee, ctrl, alt)));
            if !consommee && f.terminal_mut().is_some_and(|p| p.defiler((crans * 3.0) as isize)) {
                let _ = InvalidateRect(hwnd, None, false);
            }
        } else if ctrl && f.app.affichage == Affichage::Grille {
            // Ctrl+molette : taille des vignettes
            f.app.zoomer(crans);
        } else if ctrl && f.app.affichage == Affichage::Liste {
            f.app.choisir_vue(hwnd, Affichage::Grille);
        } else if (reglages::ARBRE.load(Ordering::Relaxed) || volet_defilable(&f.app)) && {
            let mut p = POINT { x: x_lparam(lparam), y: y_lparam(lparam) };
            let _ = ScreenToClient(hwnd, &mut p);
            f.dip(p.x) < largeur_volet() && f.dip(p.y) > HAUTEUR_TITRE
        } {
            defiler_volet(hwnd, f, -crans * 64.0);
        } else if f.app.emplacement == Emplacement::Reglages {
            let (lignes, hauteur) = (f.lignes(), hauteur_page(hwnd, f));
            f.page.defiler(&lignes, -crans * 2.0 * page::LIGNE_H, hauteur);
        } else if f.app.emplacement == Emplacement::Espace {
            molette_espace(hwnd, f, crans);
        } else {
            f.app.defiler(-crans * 3.0 * hauteur_ligne());
        }
        animer(hwnd, f);
    }
    LRESULT(0)
}
