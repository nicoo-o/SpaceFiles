// Messages de clic : bouton gauche (appui, relâchement, double-clic), bouton droit et menu contextuel. Un bras par message,
// déplacé tel quel de `procedure.rs`.
//
// Contrat de sécurité commun aux `unsafe fn` de ce fichier : elles ne s'appellent que depuis `procedure`, sur le fil
// d'interface, après `retenir_si_modale` (donc jamais pendant qu'une modale extérieure tient `&mut Fenetre`). Un bras qui
// rentre lui-même dans la procédure (`ReleaseCapture`, `UpdateWindow`, `DragDetect`, `coquille::glisser`, `menu_contextuel`)
// ne devrait plus relire `f` après l'appel ; il le reprend par `etat_de` au besoin. Exception relevée le 30/11 : `agir_menu`
// (`UpdateWindow` → `WM_PAINT`, puis `action_autre`), conservée par le déplacement pur. Elles ne déréférencent aucun pointeur
// reçu : `lparam` et `wparam` ne sont lus que comme des entiers (coordonnées, touches).

use crate::*;

pub(crate) unsafe fn bras_lbuttondown(hwnd: HWND, _msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let _ = SetFocus(hwnd);
    if let Some(f) = etat_de(hwnd) {
        // Un clic déplace le focus : l'anneau clavier disparaît.
        for a in f.tous() {
            a.barre_focus = None;
        }
        for a in f.tous() {
            a.barre_focus = None;
        }
        if f.focus_clavier {
            f.focus_clavier = false;
            let _ = InvalidateRect(hwnd, None, false);
        }
        // Appui : le chrome revient tout de suite à sa place, même avant le relâchement.
        f.survol_appui = true;
        // Menu ouvert : un clic dedans choisit, ailleurs il ferme (et ne fait rien d'autre)
        let (x, y) = (f.dip(x_lparam(lparam)), f.dip(y_lparam(lparam)));
        if let Some(m) = f.menu.as_mut() {
            let action = m.cliquer(x, y);
            f.avaler_clic = true;
            agir_menu(hwnd, f, action);
            return LRESULT(0);
        }
        // Carte des conflits : seuls ses boutons répondent
        if f.tous().any(|a| a.conflits.is_some()) {
            let (x, y) = (f.dip(x_lparam(lparam)), f.dip(y_lparam(lparam)));
            let choix = f.rendu.zones_conflit.borrow().iter().find(|(r, _)| x >= r.left && x <= r.right && y >= r.top && y <= r.bottom).map(|z| z.1);
            let maj = wparam.0 & 0x0004 != 0; // MK_SHIFT
            if let (Some(c), Some(a)) = (choix, f.tous().find(|a| a.conflits.is_some())) {
                choisir_conflit(hwnd, a, c, maj);
            }
            synchroniser_palette(f);
            // Le relâchement ne doit rien faire sur ce qui était dessous (une pastille, par exemple)
            f.avaler_clic = true;
            animer(hwnd, f);
            return LRESULT(0);
        }
        // Visite guidée : seuls ses deux boutons répondent
        if f.visite.is_some() {
            let (x, y) = (f.dip(x_lparam(lparam)), f.dip(y_lparam(lparam)));
            let passer = f.rendu.zones_visite.borrow().iter().find(|(r, _)| x >= r.left && x <= r.right && y >= r.top && y <= r.bottom).map(|z| z.1);
            f.avaler_clic = true;
            if let (Some(passer), Some(v)) = (passer, f.visite.as_mut()) {
                if v.activer(passer) {
                    f.visite = None;
                }
                let _ = InvalidateRect(hwnd, None, false);
            }
            animer(hwnd, f);
            return LRESULT(0);
        }
        // Carte de conversion : seuls ses éléments répondent ; un clic à côté ne la ferme pas (Échap ou ANNULER)
        if f.carte_conv.is_some() {
            let (x, y) = (f.dip(x_lparam(lparam)), f.dip(y_lparam(lparam)));
            let element = f.rendu.zones_carte.borrow().iter().find(|(r, _)| x >= r.left && x <= r.right && y >= r.top && y <= r.bottom).map(|z| z.1);
            f.avaler_clic = true;
            if let (Some(e), Some(c)) = (element, f.carte_conv.as_mut()) {
                let effet = c.activer(e);
                agir_carte(hwnd, f, effet);
            }
            animer(hwnd, f);
            return LRESULT(0);
        }
        // Palette : un clic sur une puce change de catégorie, sur une ligne lance la commande, hors de la carte la ferme
        if f.palette.is_some() {
            let (x, y) = (f.dip(x_lparam(lparam)), f.dip(y_lparam(lparam)));
            let cible = f.rendu.zones_palette.borrow().cible(x, y);
            f.avaler_clic = true;
            match cible {
                rendu::CiblePalette::Puce(rang) => {
                    if f.palette.as_mut().filter(|p| !p.lance).is_some_and(|p| p.aller_etape(rang)) {
                        f.remplir_palette();
                        lectures_palette(hwnd, f);
                    }
                }
                rendu::CiblePalette::Ligne(i) => {
                    // Le rang vient de la dernière image ; la liste a pu changer depuis (des résultats arrivent). On retrouve la
                    // ligne vue par sa clé : si elle n'y est plus, le clic est perdu plutôt que d'agir sur une autre ligne.
                    let vue = f.rendu.zones_palette.borrow().cle_de(i).map(str::to_string);
                    if let Some(p) = f.palette.as_mut().filter(|p| !p.lance) {
                        if let Some(k) = vue.and_then(|c| p.items.iter().position(|it| it.cle() == c)) {
                            p.choix = k;
                            lancer_palette(hwnd, f, false);
                        }
                    }
                }
                rendu::CiblePalette::Carte => {}
                rendu::CiblePalette::Dehors => {
                    if f.palette.as_ref().is_some_and(|p| !p.lance) {
                        f.palette = None;
                    }
                }
            }
            animer(hwnd, f);
            return LRESULT(0);
        }
        // Tiroir Historique : « Annuler » défait l'action de son entrée, ailleurs dans le tiroir le clic ne traverse pas
        if f.historique {
            let (x, y) = (f.dip(x_lparam(lparam)), f.dip(y_lparam(lparam)));
            let cible = f.rendu.zones_historique.borrow().cible(x, y);
            match cible {
                rendu::CibleHistorique::Annuler(id) => {
                    f.avaler_clic = true;
                    f.app.defaire_entree(hwnd, id);
                    let _ = InvalidateRect(hwnd, None, false);
                    animer(hwnd, f);
                    return LRESULT(0);
                }
                rendu::CibleHistorique::Tiroir => {
                    f.avaler_clic = true;
                    return LRESULT(0);
                }
                rendu::CibleHistorique::Dehors => {}
            }
        }
        // Coup d'œil : un clic dans la carte commence un glissement (déplace l'image zoomée), un clic dehors le ferme
        if f.galerie.is_some() {
            let (l, h) = taille_client(hwnd);
            let [cx, cy, cw, ch] = rendu::Rendu::rect_galerie(f.dip(l as i32), f.dip(h as i32));
            let (x, y) = (f.dip(x_lparam(lparam)), f.dip(y_lparam(lparam)));
            if x >= cx && x < cx + cw && y >= cy && y < cy + ch {
                f.galerie_glisse = Some((x, y));
                SetCapture(hwnd);
                return LRESULT(0);
            }
        }
        // Un clic ferme le coup d'œil (le renommage par lot se ferme avec Échap)
        if f.galerie.take().is_some() || f.lot.is_some() {
            f.avaler_clic = true;
            let _ = InvalidateRect(hwnd, None, false);
            return LRESULT(0);
        }
        let mut cible = cible_sous(hwnd, f, x_lparam(lparam), y_lparam(lparam));
        // Un clic ailleurs abandonne le chemin en cours de saisie
        if f.app.saisie_chemin.is_some() && cible != Cible::Chemin {
            f.app.saisie_chemin = None;
        }
        // Clic dans l'autre panneau : il prend le focus, puis le clic s'y applique
        if cible == Cible::AutrePanneau {
            f.basculer_panneau();
            cible = cible_sous(hwnd, f, x_lparam(lparam), y_lparam(lparam));
        }
        // Panneau terminal : un clic dans la grille lui donne le clavier et commence une sélection ; n'importe où
        // ailleurs (hors croix et bouton externe) le clavier revient à l'explorateur
        if f.terminal_affiche() {
            let (x, y) = (f.dip(x_lparam(lparam)), f.dip(y_lparam(lparam)));
            // Le journal est en lecture seule : un clic dessus ne donne le clavier à personne et ne sélectionne rien
            if cible == Cible::TerminalPanneau && f.terminal_journal {
                return LRESULT(0);
            }
            if cible == Cible::TerminalPanneau {
                f.terminal_focus = true;
                // T3 : un programme qui a demandé la souris reçoit le clic ; Maj garde la sélection de texte
                let (maj, ctrl) = (wparam.0 & 0x0004 != 0, wparam.0 & 0x0008 != 0); // MK_SHIFT, MK_CONTROL
                if f.appui_vers_programme(hwnd, x, y, maj, ctrl, touche(VK_MENU)) {
                    let _ = InvalidateRect(hwnd, None, false);
                    return LRESULT(0);
                }
                // T9 : Ctrl+clic sur un chemin de la sortie (existant) l'ouvre dans SpaceFiles
                if ctrl && !maj {
                    if let Some((rangee, col)) = f.case_terminal_sous(hwnd, x, y, false) {
                        let lien = f.terminal_mut().and_then(|p| p.lien_sous_case(rangee, col));
                        if let Some((chemin, _ligne)) = lien {
                            if crate::operations::est_dossier(&chemin) {
                                f.app.naviguer(hwnd, Emplacement::Dossier(chemin));
                            } else {
                                f.app.montrer(hwnd, &chemin);
                            }
                            let _ = InvalidateRect(hwnd, None, false);
                            return LRESULT(0);
                        }
                    }
                }
                if let Some((rangee, col)) = f.case_terminal_sous(hwnd, x, y, false) {
                    if let Some(p) = f.terminal_mut() {
                        p.commencer_selection(rangee, col);
                    }
                    f.terminal_glisse = true;
                    SetCapture(hwnd);
                }
                let _ = InvalidateRect(hwnd, None, false);
                return LRESULT(0);
            }
            if !matches!(cible, Cible::TerminalFermer | Cible::TerminalExterne | Cible::TerminalOnglet(_) | Cible::TerminalOngletFermer(_) | Cible::TerminalNouveau | Cible::TerminalJournal)
                && f.terminal_focus
            {
                f.terminal_focus = false;
                let _ = InvalidateRect(hwnd, None, false);
            }
        }
        // Un clic ailleurs que sur la ligne en cours de renommage valide le nouveau nom
        if let Some(ed) = &f.app.edition {
            if cible == Cible::Ligne(ed.index) {
                return LRESULT(0);
            }
            f.app.valider_renommage();
        }
        let ctrl = wparam.0 & 0x0008 != 0; // MK_CONTROL
        let maj = wparam.0 & 0x0004 != 0; // MK_SHIFT
        // En-tête de section : le chevron replie, le reste choisit toute la section
        if let Cible::Section(s) = cible {
            let (px, _, lp) = point_panneau(hwnd, f, x_lparam(lparam), y_lparam(lparam));
            if px < colonnes(lp)[0].1 + 26.0 {
                f.app.replier(s);
            } else {
                f.app.choisir_section(s, ctrl || maj);
            }
            sons::jouer(sons::Son::Tic);
            let _ = InvalidateRect(hwnd, None, false);
            return LRESULT(0);
        }
        // Lasso : depuis le vide de la liste, ou (vue liste) depuis n'importe quel endroit d'une ligne
        // hors de son icône et de son nom, comme dans l'Explorateur (une liste pleine n'a pas de vide)
        let (px, py, lp) = point_panneau(hwnd, f, x_lparam(lparam), y_lparam(lparam));
        let hors_nom = |i: usize| {
            f.app.affichage == Affichage::Liste
                && f.app.entrees.get(i).is_some_and(|e| px > colonnes(lp)[0].1 + 28.0 + f.rendu.largeur_nom(&e.nom) + 16.0)
        };
        let lasso = match cible {
            Cible::FondListe => f.app.affichage != Affichage::Colonnes,
            Cible::Ligne(i) => hors_nom(i) && !ctrl && !maj,
            _ => false,
        };
        // Case à cocher (à la place de l'icône au survol) : ajoute ou retire l'élément, sans Ctrl
        if let Cible::Ligne(i) = cible {
            let case = match f.app.affichage {
                Affichage::Liste => {
                    let x0 = colonnes(lp)[0].1;
                    px >= x0 - 4.0 && px <= x0 + 24.0
                }
                Affichage::Grille => {
                    let (par, hr) = f.app.pas();
                    let x = grille_x0() + (i % par) as f32 * (f.app.cote_grille + app::GRILLE_ECART);
                    let y = liste_y() + (i / par) as f32 * hr - f.app.defilement;
                    px >= x && px <= x + 26.0 && py >= y + 6.0 && py <= y + 32.0
                }
                Affichage::Colonnes => false,
            };
            if case && !ctrl && !maj {
                f.app.basculer(i);
                let _ = InvalidateRect(hwnd, None, false);
                return LRESULT(0);
            }
        }
        // Clic sur une ligne déjà choisie : on garde la sélection, qu'on va peut-être glisser
        let mut differe = None;
        match cible {
            Cible::Ligne(i) if ctrl => f.app.basculer(i),
            Cible::Ligne(i) if maj => f.app.etendre(i),
            Cible::Ligne(i) if f.app.marques.contains(&i) => {
                f.app.selection = Some(i);
                differe = Some(i);
            }
            Cible::Ligne(i) => f.app.choisir_seul(i),
            Cible::FondListe if !ctrl && !maj => f.app.rien_choisir(),
            _ => {}
        }
        let _ = InvalidateRect(hwnd, None, false);
        if lasso {
            // Clic simple dans le vide d'une ligne déjà choisie : elle seule reste choisie
            if let Some(i) = differe {
                f.app.choisir_seul(i);
            }
            f.app.commencer_lasso(px, py, ctrl || maj);
            SetCapture(hwnd);
            return LRESULT(0);
        }

        // Glisser : vers une autre application ou un dossier de la liste
        if let Cible::Ligne(i) = cible {
            if f.app.marques.contains(&i) {
                // `UpdateWindow` envoie WM_PAINT en synchrone et `DragDetect` laisse passer les messages envoyés par un
                // autre processus (WM_COPYDATA…) : ces deux appels rentrent dans la procédure, qui reprend `etat_de`.
                // `f` n'est donc plus lu après eux ; tout ce qu'il faut est lu avant, l'état est repris après.
                let chemins = f.app.chemins_choisis();
                let _ = UpdateWindow(hwnd);
                let mut pt = POINT { x: x_lparam(lparam), y: y_lparam(lparam) };
                let _ = ClientToScreen(hwnd, &mut pt);
                let glisse = DragDetect(hwnd, pt).as_bool();
                if glisse {
                    if !chemins.is_empty() {
                        let _ = coquille::glisser(hwnd, &chemins);
                    }
                } else if let Some(f) = etat_de(hwnd) {
                    if let Some(i) = differe {
                        f.app.choisir_seul(i);
                    }
                    // Réglage « ouvrir en un clic »
                    if !ctrl && !maj && reglages::actuels().un_clic {
                        f.app.ouvrir(hwnd, i);
                        animer(hwnd, f);
                    }
                }
                if let Some(f) = etat_de(hwnd) {
                    efface_survol(f);
                }
                let _ = InvalidateRect(hwnd, None, false);
            }
        }
    }
    LRESULT(0)
}

pub(crate) unsafe fn bras_rbuttondown(hwnd: HWND, _msg: u32, _wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let _ = SetFocus(hwnd);
    if let Some(f) = etat_de(hwnd) {
        if f.focus_clavier {
            f.focus_clavier = false;
            let _ = InvalidateRect(hwnd, None, false);
        }
        // Palette ouverte, ou tiroir Historique sous le pointeur : le clic droit ne traverse pas
        if !souris_pour_explorateur(f, lparam) {
            return LRESULT(0);
        }
        fermer_menu(f);
        if f.app.edition.is_some() {
            f.app.valider_renommage();
        }
        f.droit_depart = None;
        match cible_sous(hwnd, f, x_lparam(lparam), y_lparam(lparam)) {
            Cible::Ligne(i) if !f.app.marques.contains(&i) => f.app.choisir_seul(i),
            Cible::Ligne(i) => f.app.selection = Some(i),
            Cible::FondListe => f.app.rien_choisir(),
            _ => {}
        }
        if matches!(cible_sous(hwnd, f, x_lparam(lparam), y_lparam(lparam)), Cible::Ligne(_)) && !f.app.sans_fichiers() {
            f.droit_depart = Some(POINT { x: x_lparam(lparam), y: y_lparam(lparam) });
        }
        let _ = InvalidateRect(hwnd, None, false);
        let _ = UpdateWindow(hwnd);
    }
    LRESULT(0)
}

pub(crate) unsafe fn bras_contextmenu(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let Some(f) = etat_de(hwnd) else { return LRESULT(0) };
    let (x, y) = (x_lparam(lparam), y_lparam(lparam));
    // Palette ouverte : pas de menu de l'explorateur, ni à la souris ni au clavier
    if f.palette.is_some() || f.carte_conv.is_some() || f.visite.is_some() {
        return LRESULT(0);
    }
    if !(x == -1 && y == -1) {
        let mut c = POINT { x, y };
        let _ = ScreenToClient(hwnd, &mut c);
        if destinataire(f, f.dip(c.x), f.dip(c.y)) != DestSouris::Explorateur {
            return LRESULT(0);
        }
    }
    if x == -1 && y == -1 {
        // Au clavier : sous la ligne qui a le focus
        let (cible, ligne) = match f.app.selection {
            Some(i) if f.app.marques.contains(&i) => (Cible::Ligne(i), f.app.rang_de(i) as f32 + 1.0),
            _ => (Cible::FondListe, 0.0),
        };
        let echelle = f.dpi / 96.0;
        let (lt, _) = taille_client(hwnd);
        let decalage = if f.double_panneau_affiche() && f.focus_droite { largeur_panneau(largeur_liste(f.dip(lt as i32), f.apercu_visible), true) - largeur_volet() } else { 0.0 };
        let mut pt = POINT {
            x: ((largeur_volet() + 60.0 + decalage) * echelle) as i32,
            y: ((liste_y() + ligne * hauteur_ligne() - f.app.defilement) * echelle) as i32,
        };
        let _ = ClientToScreen(hwnd, &mut pt);
        menu_contextuel(hwnd, cible, pt.x, pt.y);
    } else {
        let mut c = POINT { x, y };
        let _ = ScreenToClient(hwnd, &mut c);
        let cible = cible_sous(hwnd, f, c.x, c.y);
        match cible {
            Cible::Ligne(_)
            | Cible::FondListe
            | Cible::Favori(_)
            | Cible::Epingle(_)
            | Cible::Disque(_)
            | Cible::Segment(_)
            | Cible::Nuage(_)
            | Cible::Serveur(_)
            | Cible::Groupe(_)
            | Cible::Arbre(_)
            | Cible::Entete(_) => menu_contextuel(hwnd, cible, x, y),
            _ => return DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }
    LRESULT(0)
}

pub(crate) unsafe fn bras_lbuttondblclk(hwnd: HWND, _msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if let Some(f) = etat_de(hwnd) {
        if !souris_pour_explorateur(f, lparam) {
            return LRESULT(0);
        }
        // T3 : le second appui d'un double-clic arrive ici (CS_DBLCLKS) : le programme plein écran le reçoit comme un
        // appui de plus, sans quoi un double-clic dans vim ou htop perdrait son deuxième clic
        if f.terminal_affiche() && cible_sous(hwnd, f, x_lparam(lparam), y_lparam(lparam)) == Cible::TerminalPanneau {
            let (x, y) = (f.dip(x_lparam(lparam)), f.dip(y_lparam(lparam)));
            let (maj, ctrl) = (wparam.0 & 0x0004 != 0, wparam.0 & 0x0008 != 0); // MK_SHIFT, MK_CONTROL
            if f.appui_vers_programme(hwnd, x, y, maj, ctrl, touche(VK_MENU)) {
                let _ = InvalidateRect(hwnd, None, false);
                return LRESULT(0);
            }
        }
        match cible_sous(hwnd, f, x_lparam(lparam), y_lparam(lparam)) {
            Cible::Ligne(i) => f.app.ouvrir(hwnd, i),
            // Page ESPACE : le double-clic sur un dossier l'ouvre (le relâchement qui suit ne doit rien faire de plus)
            Cible::EspaceLigne(i) => {
                // (dans un bilan : le dossier qui contient le gros fichier)
                if let Some(c) = f.espace.chemin_a_ouvrir(i) {
                    f.avaler_clic = true;
                    f.app.naviguer(hwnd, Emplacement::Dossier(c));
                }
            }
            // Carte : un seul clic descend déjà (au relâchement du premier). Le second appui d'un double-clic tombe
            // alors sur le contenu du dossier ouvert : son relâchement ne doit pas descendre une fois de plus.
            Cible::EspaceCellule(_) | Cible::EspaceChemin(_) => f.avaler_clic = true,
            // NETTOYAGE : le premier clic a déjà choisi la ligne (ou coché la case) ; le double-clic sur la ligne la
            // coche, comme la case. Le second relâchement ne doit pas recommencer.
            Cible::NettoyageLigne(k) => {
                f.avaler_clic = true;
                crate::commandes::cliquer_nettoyage(hwnd, f, k, false, true);
            }
            Cible::NettoyageCase(_) | Cible::NettoyageBouton(_) => f.avaler_clic = true,
            // Double-clic dans le vide de la barre d'onglets : nouvel onglet
            Cible::Rien if f.dip(y_lparam(lparam)) < HAUTEUR_TITRE => {}
            _ => {}
        }
        let _ = InvalidateRect(hwnd, None, false);
    }
    LRESULT(0)
}

pub(crate) unsafe fn bras_lbuttonup(hwnd: HWND, _msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if let Some(f) = etat_de(hwnd) {
        f.survol_appui = false;
        if f.terminal_glisse_appli {
            // Le programme reçoit le relâchement même si le pointeur est sorti de la grille (case bornée)
            let (x, y) = (f.dip(x_lparam(lparam)), f.dip(y_lparam(lparam)));
            let ctrl = wparam.0 & 0x0008 != 0; // MK_CONTROL
            f.finir_glisse_appli(hwnd, x, y, ctrl, touche(VK_MENU), true);
            return LRESULT(0);
        }
        if std::mem::take(&mut f.terminal_glisse) {
            let _ = ReleaseCapture();
            let _ = InvalidateRect(hwnd, None, false);
            return LRESULT(0);
        }
        if f.galerie_glisse.take().is_some() {
            let _ = ReleaseCapture();
            return LRESULT(0);
        }
        // Relâchement sur un élément chrome encore survolé : il remonte de 2 DIP au ressort (suivi au dessin)
        if f.app.survol.est_chrome() {
            let _ = InvalidateRect(hwnd, None, false);
        }
        if std::mem::take(&mut f.avaler_clic) {
            return LRESULT(0);
        }
        if f.app.lasso.is_some() {
            f.app.finir_lasso();
            let _ = ReleaseCapture();
            let _ = InvalidateRect(hwnd, None, false);
            return LRESULT(0);
        }
        // Le relâchement d'un clic fait sur la palette ou le tiroir ne touche pas à ce qui est dessous
        if !souris_pour_explorateur(f, lparam) {
            return LRESULT(0);
        }
        match cible_sous(hwnd, f, x_lparam(lparam), y_lparam(lparam)) {
            Cible::Reduire => {
                let _ = ShowWindow(hwnd, SW_MINIMIZE);
            }
            Cible::Agrandir => {
                let _ = ShowWindow(hwnd, if IsZoomed(hwnd).as_bool() { SW_RESTORE } else { SW_MAXIMIZE });
            }
            Cible::Fermer => {
                let _ = PostMessageW(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0));
            }
            Cible::Precedent => f.app.precedent(hwnd),
            Cible::Suivant => f.app.suivant(hwnd),
            Cible::Parent => f.app.parent(hwnd),
            Cible::Segment(i) => {
                if let Some((_, emp, _)) = f.app.zones.segments.get(i).cloned() {
                    f.app.naviguer(hwnd, emp);
                }
            }
            Cible::Entete(col) => f.app.trier_par(col),
            Cible::Favori(i) => f.app.ouvrir_favori(hwnd, i),
            Cible::Epingle(i) => f.app.ouvrir_epingle(hwnd, i),
            Cible::Disque(i) => f.app.ouvrir_disque(hwnd, i),
            Cible::Onglet(k) => f.aller_onglet(k),
            Cible::FermerOnglet(k) => f.fermer_onglet(hwnd, k),
            Cible::NouvelOnglet => {
                let emp = f.app.emplacement.clone();
                f.nouvel_onglet(hwnd, emp);
            }
            Cible::Nuage(_) | Cible::Serveur(_) => {
                let c = cible_sous(hwnd, f, x_lparam(lparam), y_lparam(lparam));
                f.app.ouvrir_lieu(hwnd, c);
            }
            // Le bouton bascule : sur la page des réglages, un second appui la referme (comme la croix)
            Cible::Reglages => {
                if f.app.emplacement == Emplacement::Reglages {
                    quitter_reglages(hwnd, f)
                } else {
                    ouvrir_reglages(hwnd, f)
                }
            }
            Cible::ReglagesFermer => quitter_reglages(hwnd, f),
            // Un clic sur le rail affiche la page de la catégorie (il ne fait plus défiler)
            Cible::ReglagesNav(k) => {
                let lignes = f.lignes();
                f.page.aller_categorie(&lignes, k);
            }
            Cible::EspaceFermer => crate::commandes::quitter_espace(hwnd, f),
            Cible::EspaceNav(k) => {
                f.espace.choisir_page(k);
                crate::commandes::lancer_nettoyage(hwnd, f);
            }
            // Le rang du segment est celui de `espace::VUES`
            Cible::EspaceVue(k) => {
                if let Some(v) = espace::Vue::depuis_rang(k) {
                    f.espace.choisir_vue(v);
                }
                centrer_espace(hwnd, f);
            }
            // Un clic sur un dossier de la carte y descend ; sur un fichier ou « autres », il le choisit seulement
            Cible::EspaceCellule(i) => {
                f.espace.cliquer_cellule(i);
                f.espace.descendre(i);
            }
            // Fil d'Ariane : remonte au dossier cliqué
            Cible::EspaceChemin(n) => {
                f.espace.aller_niveau(n);
            }
            // NETTOYAGE : la ligne se choisit, sa case se coche, un bouton fait ce que sa touche fait (avec la
            // même confirmation avant d'effacer quoi que ce soit)
            Cible::NettoyageLigne(k) => crate::commandes::cliquer_nettoyage(hwnd, f, k, false, false),
            Cible::NettoyageCase(k) => crate::commandes::cliquer_nettoyage(hwnd, f, k, true, false),
            Cible::NettoyageBouton(k) => crate::commandes::bouton_nettoyage(hwnd, f, k),
            // Un clic choisit la ligne ; sur sa flèche, il ouvre ou ferme le dossier
            Cible::EspaceLigne(i) => {
                let x = f.dip(x_lparam(lparam));
                let niveau = f.espace.lignes().get(i).map_or(0, |l| l.niveau);
                let x_nom = page::gauche() + niveau as f32 * 18.0;
                f.espace.cliquer_ligne(i, x >= x_nom - 4.0 && x < x_nom + 22.0);
                let (pas, hauteur) = (pas_espace(), crate::commandes::hauteur_espace(hwnd, f));
                f.espace.montrer(pas, hauteur);
            }
            Cible::CePc => f.app.naviguer(hwnd, Emplacement::CePC),
            Cible::EspaceVolet => crate::commandes::ouvrir_espace(hwnd, f),
            Cible::EssentielHaut => executer(hwnd, f, Commande::Essentiel),
            Cible::Terminal => executer(hwnd, f, Commande::Terminal),
            Cible::TerminalFermer => f.fermer_terminal_pour_de_bon(),
            Cible::TerminalExterne => crate::commandes::terminal_externe(f),
            Cible::TerminalOnglet(i) => {
                f.choisir_onglet_terminal(i);
                f.terminal_focus = true;
            }
            Cible::TerminalOngletFermer(i) => f.fermer_onglet_terminal(i),
            Cible::TerminalNouveau => crate::commandes::nouvel_onglet_terminal(hwnd, f),
            Cible::TerminalJournal => f.basculer_journal_terminal(),
            Cible::TerminalPanneau => {},
            Cible::Groupe(k) => {
                if let Some(g) = f.app.groupes.get(k).map(|g| g.nom.clone()) {
                    f.app.naviguer(hwnd, Emplacement::Groupe(g));
                }
            }
            Cible::Pastille(i) => f.pastille_fixee = if f.pastille_fixee == Some(i) { None } else { Some(i) },
            Cible::BoutonPastille(i, b) => f.clic_bouton_pastille(hwnd, i, b),
            Cible::PlusPastilles => {}
            Cible::Chemin => f.app.commencer_saisie_chemin(),
            Cible::Section(_) => {}
            Cible::TitreVolet(k) => {
                // Section repliée d'office par la fenêtre (pas par l'auteur) : un clic la rouvre et le milieu défile
                // à sa place ; sinon, un clic la replie ou la rouvre dans les réglages
                let bit = 1u32 << k;
                let repliee = dispo_volet(&f.app).ouverture_cible[k as usize] < 0.5;
                let choisie = reglages::VOLET_REPLIE.load(Ordering::Relaxed) & bit != 0;
                f.app.volet_force &= !bit;
                if repliee && !choisie {
                    f.app.volet_force |= bit;
                } else if repliee {
                    reglages::modifier(|r| r.volet_replie &= !bit);
                } else {
                    reglages::modifier(|r| r.volet_replie |= bit);
                }
            }
            Cible::Arbre(i) => clic_arbre(hwnd, f, i, f.dip(x_lparam(lparam))),
            Cible::Jour(j) => f.app.choisir_jour(j),
            Cible::Note => ouvrir_note(f),
            Cible::Puce(k) => f.app.ajouter_jeton(crate::rendu::PUCES_FILTRE[k.min(crate::rendu::PUCES_FILTRE.len() - 1)]),
            Cible::Corbeille => f.app.naviguer(hwnd, Emplacement::Corbeille),
            Cible::StockageCePc(k) => {
                let emp = f.app.nuages.iter().chain(&f.app.serveurs).nth(k).map(|l| l.emplacement.clone());
                if let Some(emp) = emp {
                    f.app.naviguer(hwnd, emp);
                }
            }
            Cible::AjouterStockage => crate::commandes::formulaire_stockage(hwnd, f),
            Cible::OuvrirEspace => crate::commandes::ouvrir_espace(hwnd, f),
            Cible::OuvrirNettoyage => crate::commandes::ouvrir_page_sante(hwnd, f, crate::espace::PAGE_NETTOYAGE),
            Cible::Statut => {
                menu_statut(hwnd, f, f.dip(x_lparam(lparam)), f.dip(y_lparam(lparam)));
                return LRESULT(0);
            }
            Cible::Outil(o) => {
                clic_outil(hwnd, f, o);
                let _ = InvalidateRect(hwnd, None, false);
                return LRESULT(0);
            }
            Cible::Densite(k) => {
                let confort = k == 0;
                let lignes = u32::from(confort);
                if let Some(d) = f.app.dossier().map(str::to_string) {
                    reglages::memoriser_disposition(&d, reglages::COLONNES.load(Ordering::Relaxed), lignes);
                } else {
                    reglages::modifier(|r| r.taille_lignes = lignes);
                }
                f.app.annoncer(if confort { "DENSITÉ CONFORT · LIGNES DE 40 PX" } else { "DENSITÉ COMPACTE · LIGNES DE 30 PX" }, false);
            }
            Cible::Reglage(k) => {
                f.page.focus = k;
                // Contrôle segmenté : le clic choisit le segment visé, pas le suivant
                let (largeur, _) = taille_client(hwnd);
                let (cx, cy) = (f.dip(x_lparam(lparam)), f.dip(y_lparam(lparam)));
                match segment_vise(f, f.dip(largeur as i32), k, cx, cy) {
                    Some(s) => choisir_segment(hwnd, f, k, s),
                    None => activer_reglage(hwnd, f, k, 0),
                }
            }
            Cible::Champ(k) => {
                if let Some(fo) = &mut f.page.formulaire {
                    match k {
                        page::F_GENRE => fo.changer_sorte(1),
                        page::F_AJOUTER => soumettre(hwnd, f),
                        page::F_ANNULER => fermer_formulaire(f),
                        _ => fo.focus = k,
                    }
                }
            }
            Cible::Ligne(_) | Cible::FondListe | Cible::Rien | Cible::AutrePanneau => {}
        }
        let _ = InvalidateRect(hwnd, None, false);
    }
    LRESULT(0)
}
