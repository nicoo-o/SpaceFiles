// Messages du clavier : touche enfoncée (WM_KEYDOWN et WM_SYSKEYDOWN), caractère (WM_CHAR) et caractère d'Alt (WM_SYSCHAR). Un bras
// par fonction (`bras_keydown` couvre deux messages), déplacé tel quel de `procedure.rs` ; `bras_keydown` reste d'un seul tenant (son découpage est un autre lot).
//
// Contrat de sécurité commun aux `unsafe fn` de ce fichier : elles ne s'appellent que depuis `procedure`, sur le fil
// d'interface, après `retenir_si_modale` (donc jamais pendant qu'une modale extérieure tient `&mut Fenetre`). Elles ne
// déréférencent aucun pointeur reçu : `lparam` et `wparam` ne sont lus que comme des entiers (code de touche, bit 29 d'Alt,
// caractère). Réserve connue, conservée par ce déplacement pur : `bras_keydown` relit `f` après des appels qui rentrent
// dans la procédure ou ouvrent une boucle modale, sans toujours de `GardeModale` : `executer` (`coquille::invoquer`),
// `agir_menu` (menu ouvert, Entrée : `UpdateWindow` envoie `WM_PAINT` en direct, puis `action_autre`, `menu_windows`), la
// palette (`touche_palette` → `executer_palette`), la page Réglages (`activer_reglage` → `systeme::choisir`), Échap du terminal
// (`ReleaseCapture` → `WM_CAPTURECHANGED`). Relevé par `rust-reviewer` le 30/11 ; à traiter au lot de découpage de keydown,
// pas ici. Ne pas imiter dans un nouveau bras. Les aides appelées sont dans `fenetre/clavier.rs` (autre module).

use crate::*;

/// Le `WM_CHAR` qui suit une touche traitée par une couche posée par-dessus (palette, carte, lot, galerie) est-il à jeter ? Oui
/// quand la touche l'a fermée (Entrée, Échap, Espace, Ctrl+K…) : le caractère irait au terminal ou au filtre. Oui aussi pour
/// Entrée, Échap et Tab, qui ne sont jamais du texte.
pub(crate) fn avaler_apres_couche(vk: VIRTUAL_KEY, fermee: bool) -> bool {
    fermee || matches!(vk, VK_RETURN | VK_ESCAPE | VK_TAB)
}

pub(crate) unsafe fn bras_keydown(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let Some(f) = etat_de(hwnd) else { return LRESULT(0) };
    // Une touche enlève le reflet : la position du curseur ne dit rien d'un élément qui a le focus clavier
    // sauf les modificateurs seuls (Maj, Ctrl, Alt et leurs variantes gauche / droite : 0x10 à 0x12, 0xA0 à 0xA5), qui ne
    // touchent à aucun élément
    let modificateur = matches!(wparam.0 as u16, 0x10..=0x12 | 0xA0..=0xA5);
    let nouveau_focus = !modificateur && !f.focus_clavier;
    if nouveau_focus {
        f.focus_clavier = true;
    }
    if !modificateur && f.pointeur.take().is_some() {
        f.app.survol_etiquette = None;
        invalider_reflet(hwnd, f);
        // Plus de pointeur : les yeux de Pixel reviennent droit devant
        f.suivre_regard(hwnd);
    }
    if nouveau_focus {
        let _ = InvalidateRect(hwnd, None, false);
    }
    let vk = VIRTUAL_KEY(wparam.0 as u16);
    // F10 arrive par WM_SYSKEYDOWN sans Alt : le bit 29 du lparam dit si Alt est vraiment enfoncé
    let alt = (msg == WM_SYSKEYDOWN && (lparam.0 >> 29) & 1 == 1) || touche(VK_MENU);
    let ctrl = touche(VK_CONTROL);
    let maj = touche(VK_SHIFT);

    // Alt+F4 ferme toujours la fenêtre (convention Windows) : avant les couches qui prennent toutes les touches (QUI3-a)
    if msg == WM_SYSKEYDOWN && crate::fenetre::est_alt_f4(vk.0, alt, ctrl) {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    // Fenêtres posées par-dessus : elles prennent toutes les touches
    let mut pris = false;
    if let Some(a) = f.tous().find(|a| a.conflits.is_some()) {
        touche_conflit(hwnd, a, vk, maj, ctrl || alt);
        pris = true;
    }
    if pris {
        // Échap sur la carte abandonne l'opération : la palette qui l'attendait le dit au lieu de rester en progression
        synchroniser_palette(f);
    }
    if !pris {
        if let Some(m) = f.menu.as_mut() {
            let action = m.touche(vk.0);
            agir_menu(hwnd, f, action);
            pris = true;
        }
    }
    f.avaler_caractere = pris;
    if pris {
        animer(hwnd, f);
        return LRESULT(0);
    }
    if f.visite.is_some() {
        touche_visite(hwnd, f, vk);
        f.avaler_caractere = avaler_apres_couche(vk, f.visite.is_none());
        animer(hwnd, f);
        return LRESULT(0);
    }
    if f.palette.is_some() {
        touche_palette(hwnd, f, vk, ctrl, maj);
        f.avaler_caractere = avaler_apres_couche(vk, f.palette.is_none());
        animer(hwnd, f);
        return LRESULT(0);
    }
    if f.carte_conv.is_some() {
        touche_carte(hwnd, f, vk, maj);
        f.avaler_caractere = avaler_apres_couche(vk, f.carte_conv.is_none());
        animer(hwnd, f);
        return LRESULT(0);
    }
    if f.lot.is_some() {
        touche_lot(hwnd, f, vk, ctrl, maj);
        f.avaler_caractere = avaler_apres_couche(vk, f.lot.is_none());
        animer(hwnd, f);
        return LRESULT(0);
    }
    if f.galerie.is_some() {
        touche_galerie(hwnd, f, vk, ctrl);
        f.avaler_caractere = avaler_apres_couche(vk, f.galerie.is_none());
        animer(hwnd, f);
        return LRESULT(0);
    }
    // Chemin en cours de saisie : Entrée y va, Tab complète, Échap annule
    if f.app.saisie_chemin.is_some() {
        match vk {
            VK_ESCAPE => f.app.saisie_chemin = None,
            VK_RETURN => {
                if let Some(q) = f.app.valider_chemin(hwnd) {
                    index::demarrer();
                    f.palette = Some(Palette::avec_texte(&q));
                    f.remplir_palette();
                }
            }
            VK_TAB => f.app.completer_chemin(maj),
            _ => {
                if let Some(ed) = &mut f.app.saisie_chemin {
                    editer(hwnd, ed, vk, ctrl, maj);
                }
            }
        }
        animer(hwnd, f);
        return LRESULT(0);
    }
    // Page ANALYSE, filtre en cours de saisie (touche F) : Entrée applique, Échap vide, le reste édite le champ ;
    // les lettres arrivent par WM_CHAR. Pris avant les commandes de la page (E, T, N… sont des lettres du filtre).
    if f.app.emplacement == Emplacement::Espace && f.espace.filtre_saisie.is_some() {
        match vk {
            VK_ESCAPE => f.espace.retirer_filtre(),
            VK_RETURN => {
                f.espace.valider_filtre();
                // Le sous-titre peut être coupé sur une fenêtre étroite : un motif refusé se lit aussi dans la barre d'état
                if f.espace.filtre_saisie.is_some() {
                    if let Some(m) = f.espace.analyse_message.clone() {
                        f.app.annoncer(format!("FILTRE {m}"), false);
                    }
                }
            }
            _ => {
                if let Some(ed) = &mut f.espace.filtre_saisie {
                    editer(hwnd, ed, vk, ctrl, maj);
                }
            }
        }
        let _ = InvalidateRect(hwnd, None, false);
        animer(hwnd, f);
        return LRESULT(0);
    }
    // Page Raccourcis, une ligne attend sa touche : toute touche lui revient (avant les raccourcis, qui la lanceraient)
    if f.page.capture.is_some() && f.app.emplacement == Emplacement::Reglages && f.page.formulaire.is_none() {
        capturer_touche(f, vk, ctrl, maj, alt);
        let _ = InvalidateRect(hwnd, None, false);
        animer(hwnd, f);
        return LRESULT(0);
    }
    // Panneau terminal avec le focus : le clavier va au shell (sauf Ctrl+K, Ctrl+Alt+T, Alt+F4)
    if f.terminal_a_le_clavier() {
        match touche_terminal(hwnd, f, vk, ctrl, alt, maj) {
            SuiteTouche::Explorateur => {}
            suite => {
                // Une touche traduite ici ne doit pas être renvoyée une seconde fois par son WM_CHAR
                f.avaler_caractere = suite == SuiteTouche::Pris;
                animer(hwnd, f);
                return LRESULT(0);
            }
        }
    }
    // Barre d'actions au clavier (F2) : F10 y entre, les flèches la parcourent. Après le terminal, qui garde F10.
    if touche_barre(hwnd, f, vk, ctrl, alt, maj) {
        f.avaler_caractere = matches!(vk, VK_RETURN | VK_ESCAPE | VK_TAB | VK_SPACE);
        animer(hwnd, f);
        return LRESULT(0);
    }
    // Panneau Historique (lot 15B) : Échap rentre le tiroir avant tout autre geste, sauf pendant une saisie ou une fenêtre modale
    // (déjà traitées plus haut)
    if vk == VK_ESCAPE && f.historique && !f.modale() && f.app.edition.is_none() && f.page.formulaire.is_none() {
        f.historique = false;
        let _ = InvalidateRect(hwnd, None, false);
        animer(hwnd, f);
        return LRESULT(0);
    }
    // Le panneau terminal est une couche de la liste : sans le focus, Échap le ferme avant les autres gestes
    // (avec le focus, Échap va au shell, plus haut). Un shell encore actif n'est jamais tué par un Échap perdu
    // (vider le filtre de la liste, par exemple) : il se ferme par Ctrl+Alt+T ou le bouton du panneau.
    if vk == VK_ESCAPE
        && f.terminal_affiche()
        && !f.terminal_ref().is_some_and(|p| p.actif())
        && !f.modale()
        && f.app.edition.is_none()
        && f.page.formulaire.is_none()
    {
        f.fermer_terminal_pour_de_bon();
        let _ = InvalidateRect(hwnd, None, false);
        animer(hwnd, f);
        return LRESULT(0);
    }
    if f.app.arbre_focus && !ctrl && !alt && f.app.edition.is_none() && touche_arbre(hwnd, f, vk) {
        animer(hwnd, f);
        return LRESULT(0);
    }
    // Raccourcis choisis dans les réglages : la nouvelle touche lance la commande, l'ancienne ne fait plus rien
    if f.app.edition.is_none() {
        if let Some(combo) = combinaison(vk, ctrl, alt, maj) {
            if let Some(c) = reglages::commande_de_touche(&combo).and_then(|n| palette::commande_nommee(&n)) {
                executer(hwnd, f, c);
                animer(hwnd, f);
                return LRESULT(0);
            }
            let abandonnee = palette::COMMANDES.iter().any(|x| x.2 == combo && reglages::touche_de_commande(&format!("{:?}", x.0).to_uppercase()).is_some());
            if abandonnee {
                return LRESULT(0);
            }
        }
    }
    // Ctrl+L, Alt+D : taper un chemin (comme dans l'Explorateur)
    if (vk == VK_L && ctrl && !alt && !maj) || (vk == VK_D && alt && !ctrl) {
        f.app.commencer_saisie_chemin();
        animer(hwnd, f);
        return LRESULT(0);
    }

    // Onglets, aperçu, sons : valables partout
    match vk {
        _ if bascule_palette(vk, ctrl, alt, maj) => {
            ouvrir_palette(f);
            animer(hwnd, f);
            return LRESULT(0);
        }
        VK_F6 if !maj => {
            f.double_panneau(hwnd);
            animer(hwnd, f);
            return LRESULT(0);
        }
        // Dans les réglages, Tab change de catégorie (touche_page) : il ne bascule pas le double panneau
        VK_TAB if !ctrl && f.second.is_some() && reglages::touche_de_commande("BASCULERPANNEAU").is_none() && f.app.edition.is_none() && f.page.formulaire.is_none() && !f.app.emplacement.est_page() => {
            f.basculer_panneau();
            animer(hwnd, f);
            return LRESULT(0);
        }
        VK_B if ctrl && maj && !alt => {
            // T14 : le terminal affiché avec une épingle pour son dossier prend ce raccourci (rappel), l'arbre sinon
            if f.rappel_epingle_depuis_explorateur(hwnd) {
                animer(hwnd, f);
                return LRESULT(0);
            }
            basculer_arbre(f);
            animer(hwnd, f);
            return LRESULT(0);
        }
        VK_T if ctrl && maj && !alt => {
            f.rouvrir_onglet(hwnd);
            animer(hwnd, f);
            return LRESULT(0);
        }
        // Ctrl+Alt+T est réservé au terminal (plus bas) : ne pas créer un onglet à sa place.
        VK_T if ctrl && !alt => {
            let emp = f.app.emplacement.clone();
            f.nouvel_onglet(hwnd, emp);
            animer(hwnd, f);
            return LRESULT(0);
        }
        VK_W if ctrl => {
            let k = f.rang;
            f.fermer_onglet(hwnd, k);
            animer(hwnd, f);
            return LRESULT(0);
        }
        VK_TAB if ctrl => {
            let n = f.nb_onglets();
            let k = if maj { (f.rang + n - 1) % n } else { (f.rang + 1) % n };
            f.aller_onglet(k);
            animer(hwnd, f);
            return LRESULT(0);
        }
        VK_P if alt => {
            f.apercu_visible = !f.apercu_visible;
            f.apercu_demande = None;
            let _ = InvalidateRect(hwnd, None, false);
            return LRESULT(0);
        }
        // Ctrl+Z : défaire la dernière action (aussi depuis les réglages)
        VK_Z if ctrl && !alt && f.app.edition.is_none() && f.page.formulaire.is_none() => {
            f.app.annuler_derniere(hwnd);
            animer(hwnd, f);
            return LRESULT(0);
        }
        VK_Y if ctrl && !alt && f.app.edition.is_none() && f.page.formulaire.is_none() => {
            f.app.refaire(hwnd);
            animer(hwnd, f);
            return LRESULT(0);
        }
        VK_PAUSE => {
            f.app.basculer_pause();
            let _ = InvalidateRect(hwnd, None, false);
            return LRESULT(0);
        }
        // Ctrl+, : réglages
        VK_OEM_COMMA if ctrl => {
            ouvrir_reglages(hwnd, f);
            animer(hwnd, f);
            return LRESULT(0);
        }
        VK_M if ctrl => {
            let actifs = !sons::ACTIFS.load(Ordering::Relaxed);
            reglages::modifier(|r| r.sons = actifs);
            f.app.annoncer(if actifs { "SONS ACTIVÉS" } else { "SONS COUPÉS" }, false);
            sons::jouer(sons::Son::Tic);
            let _ = InvalidateRect(hwnd, None, false);
            return LRESULT(0);
        }
        _ => {}
    }

    if f.app.emplacement == Emplacement::Reglages {
        if touche_page(hwnd, f, vk, ctrl, maj, alt) {
            animer(hwnd, f);
            return LRESULT(0);
        }
        return if alt { DefWindowProcW(hwnd, msg, wparam, lparam) } else { LRESULT(0) };
    }

    // Page ESPACE : flèches, Page haut / bas, Début / Fin, Entrée, Tab, Retour arrière, Échap
    if f.app.emplacement == Emplacement::Espace {
        use espace::Touche;
        let t = match vk {
            VK_UP => Some(Touche::Haut),
            VK_DOWN => Some(Touche::Bas),
            VK_RIGHT => Some(Touche::Droite),
            VK_LEFT => Some(Touche::Gauche),
            VK_RETURN => Some(Touche::Entree),
            VK_BACK => Some(Touche::Retour),
            VK_HOME => Some(Touche::Debut),
            VK_END => Some(Touche::Fin),
            VK_PRIOR => Some(Touche::PageHaut),
            VK_NEXT => Some(Touche::PageBas),
            VK_TAB => Some(Touche::Tab),
            VK_SPACE => Some(Touche::Cocher),
            VK_V => Some(Touche::Basculer),
            VK_O => Some(Touche::Ouvrir),
            // Page PROGRAMMES : tri par taille, nom ou date, et relecture du registre
            VK_T => Some(Touche::Trier(espace::programmes::Tri::Taille)),
            VK_N => Some(Touche::Trier(espace::programmes::Tri::Nom)),
            VK_D => Some(Touche::Trier(espace::programmes::Tri::Date)),
            VK_R => Some(Touche::Actualiser),
            // Page ANALYSE : export CSV de la liste affichée (E11)
            VK_E => Some(Touche::Exporter),
            // Rapport d'espace en lecture seule (X) ; lecture système élevée, UAC à l'écran (M)
            VK_X => Some(Touche::Expliquer),
            VK_M => Some(Touche::Mesurer),
            // Page AUTOMATIQUE : journal des nettoyages
            VK_J => Some(Touche::Journal),
            // Vue d'ensemble, tuile ESPACE LIBRE : période de la courbe (7, 30, 90 jours)
            VK_P => Some(Touche::Periode),
            // 1 à 5 (rangée du haut) : carte, arbre, types, gros fichiers, âge
            v if (0x31..=0x35).contains(&v.0) => Some(Touche::Vue((v.0 - 0x31) as usize)),
            _ => None,
        };
        // Page ANALYSE : F ouvre la zone de saisie du filtre de « Gros fichiers » (E11). Le WM_CHAR de la lettre est avalé :
        // sans cela, un « f » serait tapé dans le champ qui vient de s'ouvrir.
        if vk == VK_F && !ctrl && !alt && !maj {
            f.focus_clavier = true;
            f.avaler_caractere = f.espace.commencer_filtre();
            let _ = InvalidateRect(hwnd, None, false);
            animer(hwnd, f);
            return LRESULT(0);
        }
        if vk == VK_ESCAPE && !ctrl && !alt {
            // Échap annule d'abord une confirmation de nettoyage ; il ne quitte la page qu'ensuite
            if !f.espace.echap_filtre() && !f.espace.echap_nettoyage() && !f.espace.echap_programmes() && !f.espace.echap_memoire() && !f.espace.echap_outils() && !f.espace.echap_auto() {
                quitter_espace(hwnd, f);
            }
            let _ = InvalidateRect(hwnd, None, false);
            animer(hwnd, f);
            return LRESULT(0);
        }
        if let (Some(t), false, false) = (t, ctrl, alt) {
            f.focus_clavier = true;
            touche_espace(hwnd, f, t);
            animer(hwnd, f);
            return LRESULT(0);
        }
        return if alt { DefWindowProcW(hwnd, msg, wparam, lparam) } else { LRESULT(0) };
    }

    // Ctrl+Maj+J : le journal des opérations dans le panneau terminal (T4c), quand le panneau est ouvert. Le terminal
    // qui a le clavier le réserve de la même façon (`touche_terminal`) ; ici, c'est le cas où le journal est affiché.
    if ctrl && maj && !alt && vk.0 == 0x4A && f.terminal_affiche() {
        f.basculer_journal_terminal();
        let _ = InvalidateRect(hwnd, None, false);
        return LRESULT(0);
    }

    // Raccourcis des commandes (E15–E18)
    // AltGr arrive comme Ctrl+Alt sur un clavier AZERTY/QWERTZ : sans ce test, taper un caractère
    // d'AltGr (@, #, €…) lancerait Terminal, VS Code, etc. On exige donc un Alt gauche (VK_LMENU)
    // et on écarte la touche Alt droite (VK_RMENU), qui est l'AltGr.
    let ctrl_alt = ctrl && alt && GetKeyState(VK_RMENU.0 as i32) >= 0;
    let commande = commande_par_defaut(vk, ctrl, alt, maj, ctrl_alt);
    if let Some(c) = commande.filter(|_| f.app.edition.is_none()) {
        executer(hwnd, f, c);
        animer(hwnd, f);
        return LRESULT(0);
    }
    if f.app.edition.is_none() {
        match vk {
            // Maj+F5 (toujours) et F5 (double panneau seulement, comme la maquette) : copier vers l'autre panneau ;
            // Maj+F6 : déplacer. En simple panneau F5 reste « actualiser » (plus bas).
            VK_F5 if action_f5(f.second.is_some(), maj, ctrl, alt) == ActionF5::Copier => {
                f.vers_autre(hwnd, false);
                animer(hwnd, f);
                return LRESULT(0);
            }
            VK_F6 if maj => {
                f.vers_autre(hwnd, true);
                animer(hwnd, f);
                return LRESULT(0);
            }
            // Espace sur des dossiers : leur taille (comme Total Commander)
            VK_SPACE if !ctrl && f.app.filtre.is_empty() && f.app.dossiers_choisis() && f.app.dossier().is_some() => {
                f.app.calculer_tailles(hwnd);
                animer(hwnd, f);
                return LRESULT(0);
            }
            // Espace (sans filtre en cours) : coup d'œil
            VK_SPACE if !ctrl && f.app.filtre.is_empty() => {
                ouvrir_galerie(hwnd, f);
                animer(hwnd, f);
                return LRESULT(0);
            }
            // F2 sur plusieurs éléments : renommage par lot
            VK_F2 if f.app.marques.len() > 1 => {
                ouvrir_lot(f);
                animer(hwnd, f);
                return LRESULT(0);
            }
            _ => {}
        }
    }

    let nb_pastilles = f.pastilles().len();
    let app = &mut f.app;
    let (par, _) = app.pas();
    let affichage = app.affichage;

    // Renommage en cours : les touches vont au champ de saisie
    if let Some(ed) = &mut app.edition {
        match vk {
            VK_RETURN => app.valider_renommage(),
            VK_ESCAPE => app.annuler_renommage(),
            VK_LEFT => ed.gauche(maj),
            VK_RIGHT => ed.droite(maj),
            VK_HOME => ed.aller(0, maj),
            VK_END => ed.aller(ed.texte.len(), maj),
            VK_BACK => ed.effacer_arriere(),
            VK_DELETE => ed.effacer_avant(),
            VK_A if ctrl => ed.tout(),
            VK_C if ctrl => operations::copier_texte(hwnd, &ed.texte_choisi()),
            VK_X if ctrl => {
                let s = ed.couper();
                operations::copier_texte(hwnd, &s);
            }
            VK_V if ctrl => {
                if let Some(s) = operations::lire_texte(hwnd) {
                    ed.inserer(&s);
                }
            }
            _ => return LRESULT(0),
        }
        let _ = InvalidateRect(hwnd, None, false);
        return LRESULT(0);
    }

    match vk {
        VK_LEFT if alt => app.precedent(hwnd),
        VK_RIGHT if alt => app.suivant(hwnd),
        VK_UP if alt => app.parent(hwnd),
        // Retour arrière : efface le filtre lettre par lettre, puis remonte au dossier parent
        VK_BACK => {
            if !app.effacer_filtre() {
                app.parent(hwnd);
            }
        }
        VK_BROWSER_BACK => app.precedent(hwnd),
        VK_BROWSER_FORWARD => app.suivant(hwnd),
        // Grille : haut / bas changent de rangée, gauche / droite d'élément
        VK_UP => app.deplacer_selection(-(par as i64), maj),
        VK_DOWN => app.deplacer_selection(par as i64, maj),
        VK_LEFT if affichage == Affichage::Grille => app.deplacer_selection(-1, maj),
        VK_RIGHT if affichage == Affichage::Grille => app.deplacer_selection(1, maj),
        // Colonnes : gauche remonte, droite entre dans le dossier choisi
        VK_LEFT if affichage == Affichage::Colonnes => app.parent(hwnd),
        VK_RIGHT if affichage == Affichage::Colonnes => {
            if let Some(i) = app.selection.filter(|&i| app.entrees.get(i).is_some_and(|e| e.est_conteneur())) {
                app.ouvrir(hwnd, i);
            }
        }
        VK_PRIOR => app.deplacer_selection(-app.lignes_par_page(), maj),
        VK_NEXT => app.deplacer_selection(app.lignes_par_page(), maj),
        VK_HOME => app.deplacer_selection(i64::MIN / 2, maj),
        VK_END => app.deplacer_selection(i64::MAX / 2, maj),
        VK_RETURN => {
            if let Some(i) = app.selection {
                app.ouvrir(hwnd, i);
            }
        }
        VK_F5 => app.charger(hwnd),
        VK_F2 => app.commencer_renommage(),
        VK_F3 | VK_F if (vk == VK_F3 || ctrl) && matches!(app.emplacement, Emplacement::Globale { .. }) => {
            let motif = app.filtre.trim().to_string();
            if !motif.is_empty() {
                app.naviguer(hwnd, Emplacement::Globale { motif });
            }
        }
        VK_F3 => app.rechercher(hwnd),
        VK_F if ctrl => app.rechercher(hwnd),
        // QS10-a : Maj+Suppr ouvre d'abord la carte de confirmation de la palette (le Suppr simple va à la corbeille)
        VK_DELETE if maj => {
            if let Some(sujet) = app.sujet_suppression_definitive() {
                f.palette = Some(crate::palette::Palette::suppression_definitive(sujet));
                f.remplir_palette();
            }
        }
        VK_DELETE => crate::commandes::supprimer(hwnd, f),
        VK_ESCAPE => {
            // Une pastille ouverte (fixée par un clic, ou survolée) se referme d'abord ; l'annulation de l'opération
            // ne vient qu'à l'Échap suivant
            let fixee_valide = f.pastille_fixee.is_some_and(|i| i < nb_pastilles);
            f.pastille_fixee = None;
            if fixee_valide {
            } else if matches!(app.survol, Cible::Pastille(_) | Cible::BoutonPastille(..)) && !f.pastille_masquee {
                f.pastille_masquee = true;
            } else if !app.vider_filtre() && !app.annuler_verification() && !app.annuler_operation() {
                app.rien_choisir();
            }
        }
        // Ctrl+H : afficher ou masquer les fichiers cachés
        VK_H if ctrl => {
            app.caches = !app.caches;
            app.charger(hwnd);
        }
        VK_A if ctrl => app.tout_choisir(),
        VK_C if ctrl && maj => app.copier_chemin(hwnd),
        VK_C if ctrl => app.copier(hwnd, false),
        VK_X if ctrl => app.copier(hwnd, true),
        VK_V if ctrl => app.coller(hwnd),
        VK_N if ctrl && maj => app.nouveau_dossier(),
        _ => return if alt { DefWindowProcW(hwnd, msg, wparam, lparam) } else { LRESULT(0) },
    }
    animer(hwnd, f);
    LRESULT(0)
}

/// Focus clavier de la barre d'actions. Vrai : la touche est prise.
unsafe fn touche_barre(hwnd: HWND, f: &mut Fenetre, vk: VIRTUAL_KEY, ctrl: bool, alt: bool, maj: bool) -> bool {
    use crate::barre::GesteBarre;
    let places: Vec<crate::barre::Outil> = f.app.zones.barre.iter().map(|p| p.outil).collect();
    let rang = f.app.barre_focus.and_then(|o| places.iter().position(|&x| x == o));
    let Some(k) = rang else {
        f.app.barre_focus = None;
        let entre = vk == VK_F10 && !ctrl && !alt && !maj && f.app.edition.is_none() && f.page.formulaire.is_none();
        if entre && !places.is_empty() {
            f.app.barre_focus = Some(places[0]);
            let _ = InvalidateRect(hwnd, None, false);
        }
        return entre;
    };
    // Un modificateur seul (Maj avant Tab) ne fait pas sortir de la barre
    if matches!(vk.0, 0x10..=0x12 | 0x5B | 0x5C | 0xA0..=0xA5) {
        return false;
    }
    let geste = if ctrl || alt { GesteBarre::Laisser } else { crate::barre::geste_barre(vk.0, maj, k, places.len()) };
    let _ = InvalidateRect(hwnd, None, false);
    match geste {
        GesteBarre::Aller(i) => f.app.barre_focus = places.get(i).copied(),
        GesteBarre::Quitter => f.app.barre_focus = None,
        GesteBarre::Activer => {
            // Un bouton grisé garde le focus (sa bulle dit ce qu'il est) ; sinon la barre rend le clavier, puis agit
            if f.app.outil_possible(places[k]) {
                f.app.barre_focus = None;
                clic_outil(hwnd, f, places[k]);
            }
        }
        GesteBarre::Laisser => {
            f.app.barre_focus = None;
            return false;
        }
    }
    true
}

/// Commandes de l'explorateur parties d'une touche (hors raccourcis choisis dans les réglages, traités avant). Fonction pure : le
/// test de `palette.rs` vérifie que chaque raccourci affiché par la palette mène bien à sa commande. `ctrl_alt` écarte AltGr.
pub(crate) fn commande_par_defaut(vk: VIRTUAL_KEY, ctrl: bool, alt: bool, maj: bool, ctrl_alt: bool) -> Option<Commande> {
    match vk {
        VK_RETURN if alt && !ctrl => Some(Commande::Proprietes),
        VK_T if ctrl_alt => Some(Commande::Terminal),
        VK_C if ctrl_alt => Some(Commande::VsCode),
        VK_L if ctrl_alt => Some(Commande::CheminWsl),
        VK_U if ctrl_alt => Some(Commande::CheminUnix),
        VK_H if ctrl_alt => Some(Commande::Sha256),
        VK_H if ctrl && maj => Some(Commande::Historique),
        VK_F6 if ctrl && maj => Some(Commande::Comparer),
        VK_F9 if !ctrl && !alt => Some(Commande::Essentiel),
        VK_F1 if !ctrl && !alt && !maj => Some(Commande::Aide),
        VK_Z if ctrl_alt => Some(Commande::Zip),
        VK_X if ctrl_alt => Some(Commande::Extraire),
        VK_D if ctrl && !alt => Some(Commande::Epingler),
        VK_F if ctrl && maj => Some(Commande::RechercheGlobale),
        VK_1 if ctrl && maj => Some(Commande::VueListe),
        VK_2 if ctrl && maj => Some(Commande::VueGrille),
        VK_3 if ctrl && maj => Some(Commande::VueColonnes),
        VK_4 if ctrl && maj => Some(Commande::VueTailles),
        VK_1 if ctrl && !alt => Some(Commande::BaliseRouge),
        VK_2 if ctrl && !alt => Some(Commande::BaliseBlanche),
        VK_3 if ctrl && !alt => Some(Commande::BaliseGrise),
        VK_0 if ctrl && !alt => Some(Commande::SansBalise),
        // Ctrl+1/2/3 posent déjà les balises de couleur, Ctrl+Maj+1/2/3 changent la vue : les étiquettes (carrés) prennent Alt+1/2/3
        VK_1 if alt && !ctrl && !maj => Some(Commande::Etiquette1),
        VK_2 if alt && !ctrl && !maj => Some(Commande::Etiquette2),
        VK_3 if alt && !ctrl && !maj => Some(Commande::Etiquette3),
        VK_G if ctrl && !alt => Some(Commande::NouveauGroupe),
        VK_A if ctrl && maj => Some(Commande::Administrateur),
        VK_O if ctrl && maj && !alt => Some(Commande::OuvrirDestination),
        // F2 : la palette annonçait Ctrl+Maj+E sans qu'aucune touche ne le fasse (le panneau terminal garde la sienne, traitée avant)
        VK_E if ctrl && maj && !alt => Some(Commande::BasculerProfil),
        _ => None,
    }
}

pub(crate) unsafe fn bras_char(hwnd: HWND, _msg: u32, wparam: WPARAM, _lparam: LPARAM) -> LRESULT {
    if let Some(f) = etat_de(hwnd) {
        if std::mem::take(&mut f.avaler_caractere) {
            return LRESULT(0);
        }
        // Le panneau terminal avec le focus prend tout, caractères de contrôle compris (Ctrl+C = 0x03)
        if f.terminal_a_le_clavier() && caractere_terminal(hwnd, f, wparam.0 as u16) {
            return LRESULT(0);
        }
        if let Some(c) = char::from_u32(wparam.0 as u32) {
            if !c.is_control() && !(touche(VK_CONTROL) && !touche(VK_MENU)) {
                if f.galerie.is_some() || f.carte_conv.is_some() || f.visite.is_some() {
                    // Espace et lettres ne vont nulle part pendant le coup d'œil ni sur la carte de conversion
                } else if f.palette.is_some() {
                    if let Some(p) = f.palette.as_mut().filter(|p| !p.lance && p.accepte_saisie()) {
                        p.saisie.inserer(c.encode_utf8(&mut [0; 4]));
                        p.choix = 0;
                        f.remplir_palette();
                        lectures_palette(hwnd, f);
                        // Les yeux de Pixel clignent 120 ms après la frappe
                        minuteries::armer_clignement_palette(hwnd);
                    }
                    animer(hwnd, f);
                } else if let Some(l) = &mut f.lot {
                    let k = l.focus;
                    l.champs[k].inserer(c.encode_utf8(&mut [0; 4]));
                    let _ = InvalidateRect(hwnd, None, false);
                } else if f.app.emplacement == Emplacement::Reglages {
                    // Saisie dans le formulaire ; la page elle-même n'a pas de filtre
                    if let Some(fo) = &mut f.page.formulaire {
                        if let Some(ed) = fo.champ() {
                            ed.inserer(c.encode_utf8(&mut [0; 4]));
                            fo.forcer = false;
                        }
                    }
                    let _ = InvalidateRect(hwnd, None, false);
                } else if f.app.emplacement == Emplacement::Espace {
                    // Seule la zone du filtre de la page ANALYSE (touche F) prend des lettres ; sinon elles ne vont nulle part
                    if let Some(ed) = &mut f.espace.filtre_saisie {
                        ed.inserer(c.encode_utf8(&mut [0; 4]));
                        let _ = InvalidateRect(hwnd, None, false);
                    }
                } else if let Some(ed) = &mut f.app.saisie_chemin {
                    ed.inserer(c.encode_utf8(&mut [0; 4]));
                    f.app.completion = None;
                    let _ = InvalidateRect(hwnd, None, false);
                } else if let Some(ed) = &mut f.app.edition {
                    ed.inserer(c.encode_utf8(&mut [0; 4]));
                    let _ = InvalidateRect(hwnd, None, false);
                } else if !(c == ' ' && f.app.filtre.is_empty()) {
                    f.app.taper_filtre(c);
                    animer(hwnd, f);
                }
            }
        }
    }
    LRESULT(0)
}

pub(crate) unsafe fn bras_syschar(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let pris = char::from_u32(wparam.0 as u32).is_some_and(|c| c.is_ascii_alphanumeric());
    if pris && etat_de(hwnd).is_some_and(|f| f.terminal_a_le_clavier()) {
        return LRESULT(0);
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

#[cfg(test)]
mod tests_caractere {
    use super::*;

    #[test]
    fn caractere_avale_apres_une_couche() {
        // Ce qui ferme la couche : Entrée, Échap, Espace (bouton de la carte), Ctrl+K (palette)
        for vk in [VK_RETURN, VK_ESCAPE, VK_SPACE, VK_K] {
            assert!(avaler_apres_couche(vk, true), "{vk:?}");
        }
        // Couche restée ouverte : Entrée, Échap, Tab avalés ; le texte (lettres, espace) passe
        for vk in [VK_RETURN, VK_ESCAPE, VK_TAB] {
            assert!(avaler_apres_couche(vk, false), "{vk:?}");
        }
        for vk in [VK_SPACE, VK_K, VK_BACK] {
            assert!(!avaler_apres_couche(vk, false), "{vk:?}");
        }
        // Chaque couche appelle la règle
        let source = include_str!("clavier.rs");
        for appel in ["f.palette.is_none())", "f.visite.is_none())", "f.carte_conv.is_none())", "f.lot.is_none())", "f.galerie.is_none())"] {
            assert!(source.contains(&format!("avaler_apres_couche(vk, {appel}")), "{appel}");
        }
    }
}
