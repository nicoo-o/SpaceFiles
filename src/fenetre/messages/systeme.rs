// Messages de système et de session (disques, verrouillage, veille, arrêt de Windows, affichage, réglages, copies de
// données entre fenêtres, hôte d'aperçu, accessibilité) : un bras par message, déplacé tel quel de `procedure.rs`. L'ordre
// des bras reste celui du `match` de la procédure.
//
// Contrat de sécurité commun aux `unsafe fn` de ce fichier : elles ne s'appellent que depuis `procedure`, sur le fil
// d'interface, après `retenir_si_modale`. `bras_copydata` lit `lparam` comme un `COPYDATASTRUCT` valide pendant le message
// (garanti par Windows pour `WM_COPYDATA`) ; `bras_devicechange` passe `lparam` à `amovibles::volume_a_lacher`, qui le lit
// comme un `DEV_BROADCAST_HDR` valable pendant le message (contrat de Windows pour `WM_DEVICECHANGE`) ; les autres bras
// ne déréférencent aucun pointeur reçu. `bras_nettoyage_progres` est un message interne posté (famille de `postes.rs`),
// resté ici parce que le lot 1 l'avait laissé dans le `match`.

use crate::*;

/// Un élément de plus est parti à la Corbeille : la page redessine son compteur
pub(crate) unsafe fn bras_nettoyage_progres(hwnd: HWND, _msg: u32, _wparam: WPARAM, _lparam: LPARAM) -> LRESULT {
    let _ = InvalidateRect(hwnd, None, false);
    LRESULT(0)
}

/// Branchement, retrait ou demande d'éjection d'un disque (bogue B1). Pendant une modale, `Fenetre` est empruntée
/// plus haut : on ne touche alors qu'aux poignées et on programme des relectures (retenues puis rejouées).
pub(crate) unsafe fn bras_devicechange(hwnd: HWND, _msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let evenement = wparam.0 as u32;
    if evenement == 0x8001 || evenement == 0x8002 || evenement == 0x8004 {
        // DBT_DEVICEQUERYREMOVE / QUERYREMOVEFAILED / REMOVECOMPLETE d'un de nos volumes : fermer la poignée (ou, si le
        // retrait est refusé, oublier le suivi pour que la relecture le rouvre), lâcher le dossier
        if let Some(lettre) = crate::amovibles::volume_a_lacher(evenement, lparam) {
            if crate::fenetre::modale_en_cours() {
                // S2-07 : on ne peut pas toucher à l'état maintenant ; le disque est lâché à la fin de la modale
                crate::fenetre::differer_lacher_disque(lettre);
            } else if let Some(f) = etat_de(hwnd) {
                for a in f.tous() {
                    a.lacher_disque(hwnd, lettre);
                }
            }
        }
    }
    if evenement == 0x8001 {
        // Accord pour l'éjection (TRUE) ; la relecture suit quand le retrait est fait
        return LRESULT(1);
    }
    if crate::amovibles::evenement_relit(wparam.0) {
        crate::amovibles::planifier_relecture(hwnd);
    }
    LRESULT(1)
}

/// Disque à lâcher retenu pendant une modale (S2-07), rejoué à sa fin : wparam = lettre du volume
pub(crate) unsafe fn bras_lacher_disque(hwnd: HWND, _msg: u32, wparam: WPARAM, _lparam: LPARAM) -> LRESULT {
    if let (Some(lettre), Some(f)) = (char::from_u32(wparam.0 as u32), etat_de(hwnd)) {
        for a in f.tous() {
            a.lacher_disque(hwnd, lettre);
        }
    }
    LRESULT(0)
}

/// Verrouillage, déverrouillage, déconnexion ou connexion (console ou Bureau à distance) : l'état est noté tout de suite,
/// le travail est fait à `WM_SESSION_CHANGEE` (QC6-02). Sous modale, `retenir_si_modale` a déjà réglé ce message.
pub(crate) unsafe fn bras_wtssession_change(hwnd: HWND, _msg: u32, wparam: WPARAM, _lparam: LPARAM) -> LRESULT {
    session_changee(hwnd, wparam.0);
    LRESULT(0)
}

/// Session suspendue (verrouillée ou déconnectée) : plus de clignement, surveillance des dossiers coupée ; reprise : le
/// dossier affiché, les disques et les états réseau sont relus, et la surveillance repart. Une opération de fichiers en
/// cours n'est jamais touchée (son fil et sa progression ne passent pas par ici).
pub(crate) unsafe fn bras_session_changee(hwnd: HWND, _msg: u32, _wparam: WPARAM, _lparam: LPARAM) -> LRESULT {
    if let Some(f) = etat_de(hwnd) {
        let suspendue = crate::session_windows::suspendue();
        if suspendue {
            for a in f.tous() {
                a.suspendre_surveillance();
            }
        }
        regler_clignement(hwnd, f);
        regler_sante(hwnd, f);
        // Suite LOCK, UNLOCK, LOCK fusionnée sous modale : la reprise reste en attente jusqu'au vrai déverrouillage
        if !suspendue && crate::session_windows::prendre_reprise() {
            crate::amovibles::planifier_relecture(hwnd);
            f.etats_mesure = None;
            f.mesurer_etats(hwnd);
            for a in f.tous() {
                a.reprendre_surveillance(hwnd);
            }
        }
    }
    // Session distante entrée ou sortie : le halo et les animations sont réévalués au prochain dessin
    let _ = InvalidateRect(hwnd, None, false);
    LRESULT(0)
}

/// Reprise de veille (ZR-12) : au réveil, les lecteurs réseau, les partages et les clients cloud ont pu changer sans
/// qu'aucun événement le dise (le réseau revient quelques secondes plus tard). Relecture espacée des disques (mêmes retards
/// qu'un branchement) et mesure des états des lieux refaite sans attendre ses 30 s. 0x12 = PBT_APMRESUMEAUTOMATIC (réveil
/// sans l'utilisateur), 0x7 = PBT_APMRESUMESUSPEND (réveil par l'utilisateur ; Windows envoie les deux dans ce cas).
pub(crate) unsafe fn bras_powerbroadcast(hwnd: HWND, _msg: u32, wparam: WPARAM, _lparam: LPARAM) -> LRESULT {
    if wparam.0 == 0x12 || wparam.0 == 0x7 {
        crate::amovibles::planifier_relecture(hwnd);
        if !crate::fenetre::modale_en_cours() {
            if let Some(f) = etat_de(hwnd) {
                f.etats_mesure = None;
                f.mesurer_etats(hwnd);
            }
        }
    }
    // TRUE : on ne s'oppose à aucune demande d'alimentation
    LRESULT(1)
}

/// Relecture des disques demandée par `planifier_relecture` : liste du volet, onglets sur CE PC, inscriptions
pub(crate) unsafe fn bras_disques(hwnd: HWND, _msg: u32, _wparam: WPARAM, _lparam: LPARAM) -> LRESULT {
    if let Some(f) = etat_de(hwnd) {
        f.app.charger_disques(hwnd);
        for a in f.tous() {
            if a.emplacement == Emplacement::CePC {
                a.actualiser(hwnd);
            }
        }
    }
    crate::amovibles::inscrire(hwnd);
    LRESULT(0)
}

/// Windows s'arrête : la session s'écrit tout de suite, sans attendre la minuterie
/// Réponse synchrone, donc non retenable : pendant une modale (qui tient `&mut Fenetre`) l'état n'est pas lu, la session
/// écrite par la minuterie reste celle de la dernière sauvegarde
pub(crate) unsafe fn bras_queryendsession(hwnd: HWND, _msg: u32, _wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if !modale_en_cours() {
        if let Some(f) = etat_de(hwnd) {
            sauver_session(f);
        }
    }
    // L'écrivain d'historique tourne dans un fil à part : sans cette attente (2 s au plus, nulle s'il est au repos) la
    // dernière action pouvait ne pas être écrite quand Windows tue le processus (S2-08). Ne touche pas à `Fenetre`.
    journal_historique::attendre_ecriture();
    // Une opération de fichiers ou une conversion tourne : répondre FALSE fait attendre Windows (écran « fermer quand même »),
    // au lieu de couper une écriture. Jamais pour un arrêt critique (batterie, coupure), qu'on ne peut pas refuser.
    let actives = crate::app::operations_actives() + usize::from(crate::audio::en_cours());
    if crate::app::bloquer_l_arret(actives, lparam.0) { LRESULT(0) } else { LRESULT(1) }
}

/// Arrêt confirmé : la session est enregistrée proprement, le marqueur part (le processus peut être tué sans WM_DESTROY).
/// Le marqueur part dans tous les cas : il ne dépend pas de l'état de la fenêtre
pub(crate) unsafe fn bras_endsession(hwnd: HWND, _msg: u32, wparam: WPARAM, _lparam: LPARAM) -> LRESULT {
    if wparam.0 != 0 {
        if !modale_en_cours() {
            if let Some(f) = etat_de(hwnd) {
                sauver_session(f);
            }
        }
        // Le fil de conversion audio meurt avec le processus : annulé et attendu (3 s au plus) pour ne pas laisser un fichier partiel
        crate::audio::arreter_et_attendre();
        crate::ffmpeg::arreter_et_attendre();
        // Même attente qu'à WM_QUERYENDSESSION : une action faite entre les deux messages doit être sur le disque avant
        // que le processus puisse être tué (sa boucle de messages ne finira peut-être jamais)
        journal_historique::attendre_ecriture();
        lever_marqueur();
    }
    LRESULT(0)
}

/// Résolution, nombre d'écrans ou disposition changés : l'échelle est relue (un changement de DPI arrive aussi par
/// WM_DPICHANGED, mais pas toujours quand seul l'écran qui porte la fenêtre change) et la cible Direct2D est redessinée
/// tout de suite plutôt qu'au prochain `EndDraw` (S2-09). Retenu pendant une modale (`sort_en_modale`).
pub(crate) unsafe fn bras_displaychange(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if let Some(f) = etat_de(hwnd) {
        let dpi = dpi_de(hwnd) as f32;
        if dpi != f.dpi {
            f.dpi = dpi;
            f.rendu.changer_dpi();
            f.pointeur = None;
        }
    }
    let _ = InvalidateRect(hwnd, None, false);
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

/// Thème Contraste élevé, thème clair ou sombre, effets d'animation activés ou coupés dans Windows : relus tout de
/// suite, sans attendre un réglage de l'app
pub(crate) unsafe fn bras_settingchange(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let ancienne = reglages::echelle_texte_pour_cent();
    let mut texte = reglages::relire_echelle_texte();
    if texte {
        // S6-04 : seuls les formats de texte sont refaits ; cible, vignettes et mouvements restent. En cas d'échec,
        // l'ancien rendu est gardé (rien n'a été remplacé) : l'ancienne échelle est rétablie pour rester cohérente
        // avec les formats, et la prochaine relecture la verra changée et retentera. L'erreur est journalisée.
        if let Some(f) = etat_de(hwnd) {
            if let Err(e) = f.rendu.reconstruire_formats() {
                reglages::retablir_echelle_texte(ancienne);
                texte = false;
                crate::journal::ecrire(crate::journal::Niveau::Avert, "rendu", &format!("échelle de texte : formats non reconstruits, ancienne échelle rétablie ({e})"));
            }
        }
    }
    if reglages::relire_contraste_windows() || texte {
        let _ = InvalidateRect(hwnd, None, false);
    }
    rafraichir_apparence(hwnd);
    // Le mouvement réduit a pu changer : les minuteries de Pixel sont réévaluées par le message posté
    let _ = PostMessageW(hwnd, WM_APPARENCE, WPARAM(0), LPARAM(0));
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

/// Onglets envoyés par une autre fenêtre (RATTACHER) : la charge est relue ici, les dossiers sont vérifiés par un fil
/// court (jamais d'accès disque ni réseau dans ce gestionnaire), puis WM_ONGLETS_COPIES les ouvre
pub(crate) unsafe fn bras_copydata(hwnd: HWND, _msg: u32, _wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if lparam.0 == 0 {
        return LRESULT(0);
    }
    // SAFETY: lparam non nul vérifié ci-dessus ; pour WM_COPYDATA il pointe sur un COPYDATASTRUCT valide pendant le message
    let cd = &*(lparam.0 as *const windows::Win32::System::DataExchange::COPYDATASTRUCT);
    // Un chemin à ouvrir dans un nouvel onglet (`explorer.open {reuse}`) : 1 = acceptée, 0 = refusée
    if cd.dwData == eco::reutiliser::OUVRIR_ICI {
        return LRESULT(recevoir_ouvrir_ici(hwnd, cd) as isize);
    }
    if cd.dwData != ONGLETS_COPIES || cd.lpData.is_null() {
        return LRESULT(0);
    }
    // Une modale tient `&mut Fenetre` en dessous : refusé (l'expéditeur lit 0 et garde ses onglets)
    if modale_en_cours() {
        return LRESULT(0);
    }
    // 1 = charge valide et vérification lancée, 0 = refusée (l'expéditeur garde ses onglets)
    LRESULT(recevoir_onglets_copies(hwnd, cd) as isize)
}

/// Fin de la vérification des dossiers de `recevoir_onglets_copies` : un onglet par dossier, sur le fil d'interface
pub(crate) unsafe fn bras_onglets_copies(hwnd: HWND, _msg: u32, _wparam: WPARAM, _lparam: LPARAM) -> LRESULT {
    // Aucun pointeur : un message forgé ne fait que vider la file plus tôt
    let dossiers = prendre_onglets_recus(hwnd.0 as isize);
    if !dossiers.is_empty() {
        if let Some(f) = etat_de(hwnd) {
            ouvrir_onglets_copies(hwnd, f, dossiers);
        }
    }
    LRESULT(0)
}

/// Fin de la consultation du disque de `recevoir_ouvrir_ici` : l'onglet s'ouvre ici, sur le fil d'interface
pub(crate) unsafe fn bras_ouvrir_ici(hwnd: HWND, _msg: u32, _wparam: WPARAM, _lparam: LPARAM) -> LRESULT {
    // Aucun pointeur dans ce message : un message forgé ne fait que vider la file plus tôt (voir `OUVERTURES`)
    let a_ouvrir = eco::reutiliser::vider(&OUVERTURES, hwnd.0 as isize);
    if let Some(f) = etat_de(hwnd) {
        for (dossier, nom, tick) in a_ouvrir {
            // Le résident attend une confirmation (voir `reutiliser::confirmer`) : trop tard, il s'est replié sur
            // une nouvelle fenêtre et ouvrir ici aussi donnerait deux ouvertures
            if eco::reutiliser::trop_tard_pour_ouvrir(tick, eco::reutiliser::maintenant_ms()) {
                continue;
            }
            // L'événement s'ouvre AVANT : absent ou refusé, le résident ne l'attend plus (ou ne peut pas être
            // prévenu) et ouvre sa propre fenêtre : ouvrir ici donnerait deux ouvertures
            let Some(confirmation) = eco::reutiliser::ouvrir_confirmation(tick) else { continue };
            ouvrir_ici(hwnd, f, (dossier, nom));
            // Seulement APRÈS l'ouverture réelle de l'onglet : « acceptée » ne suffit pas au résident
            confirmation.lever();
        }
    }
    LRESULT(0)
}

pub(crate) unsafe fn bras_hote_focus(hwnd: HWND, _msg: u32, _wparam: WPARAM, _lparam: LPARAM) -> LRESULT {
    // Le gestionnaire d'aperçu rend le clavier (Tab, Échap) : seul le fil de la fenêtre peut reprendre le focus
    let _ = SetFocus(hwnd);
    LRESULT(0)
}

pub(crate) unsafe fn bras_uia_action(hwnd: HWND, _msg: u32, _wparam: WPARAM, _lparam: LPARAM) -> LRESULT {
    // Action d'un lecteur d'écran (motifs Selection et Invoke), postée par le fil de UI Automation
    // Retenu pendant une modale (il n'arrive donc ici qu'une fois l'état libre). Un message retenu en double ne compte
    // qu'une fois (voir `FileRetenue`) : la file d'actions se vide donc en boucle, sans en laisser
    while let Some((action, k, nom)) = accessibilite::prendre_action() {
        let Some(f) = etat_de(hwnd) else { break };
        // Sur la page des réglages la liste du dossier n'est pas affichée ; la ligne doit porter encore le nom que le lecteur a lu
        if f.page_lue().is_none() && f.app.entrees.get(k).is_some_and(|e| e.nom == nom) {
            match action {
                accessibilite::ACTION_CHOISIR => f.app.choisir_seul(k),
                accessibilite::ACTION_AJOUTER => {
                    if !f.app.marques.contains(&k) {
                        f.app.basculer(k);
                    }
                    f.app.selection = Some(k);
                }
                accessibilite::ACTION_RETIRER => {
                    f.app.marques.remove(&k);
                }
                accessibilite::ACTION_OUVRIR => {
                    f.app.choisir_seul(k);
                    f.app.ouvrir(hwnd, k);
                }
                _ => {}
            }
            let _ = InvalidateRect(hwnd, None, false);
        }
    }
    // Boutons des pastilles (Invoke) : retrouvés par clé et libellé, jamais par rang
    while let Some((cle, libelle, occurrence, bouton)) = accessibilite::prendre_action_pastille() {
        let Some(f) = etat_de(hwnd) else { break };
        // Refusée (pastille disparue, modale ouverte) : le lecteur d'écran a déjà reçu « fait », la barre d'état le dit
        if !f.bouton_pastille_uia(hwnd, cle, &libelle, occurrence, bouton) {
            f.app.annoncer("ACTION IMPOSSIBLE · FERMEZ LA FENÊTRE OUVERTE PUIS RÉESSAYEZ", false);
        }
        let _ = InvalidateRect(hwnd, None, false);
    }
    // Couches (palette, menus, onglets) : nœud revérifié par son identité, jamais par son rang seul
    while let Some((action, identite)) = accessibilite::prendre_action_couche() {
        let Some(f) = etat_de(hwnd) else { break };
        if !f.action_couche_uia(hwnd, action, &identite) {
            f.app.annoncer("ACTION IMPOSSIBLE · LA FENÊTRE A CHANGÉ, RÉESSAYEZ", false);
        }
        let _ = InvalidateRect(hwnd, None, false);
    }
    LRESULT(0)
}
