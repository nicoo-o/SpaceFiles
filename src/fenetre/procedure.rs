// Procédure de la fenêtre (WndProc) : un gros match sur les messages Win32.

use super::messages;
use crate::*;
pub(crate) extern "system" fn procedure(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // QP5-a (b) : le fil d'interface est vivant (compteur lu par la garde de `gel.rs`)
    crate::gel::battre();
    crate::accessibilite::noter_message(msg, wparam.0);
    unsafe {
        // Une boucle modale (menu du Shell, glisser, « Ouvrir avec… ») distribue nos messages pendant que son appelant peut tenir
        // `&mut Fenetre` : ceux qui prennent l'état attendent ici, avant tout `etat_de` (voir `retenir_si_modale`)
        if let Some(r) = retenir_si_modale(hwnd, msg, wparam, lparam) {
            return r;
        }
        match msg {
            WM_NCCREATE => messages::fenetre::bras_nccreate(hwnd, msg, wparam, lparam),

            // Toute la fenêtre devient zone client : pas de cadre Windows, mais on garde
            // les styles normaux pour conserver l'ancrage (Snap), l'ombre et les animations.
            WM_NCCALCSIZE if wparam.0 != 0 => {
                if IsZoomed(hwnd).as_bool() {
                    // Agrandie, Windows déborde de l'écran de l'épaisseur du cadre : on la retire
                    let p = &mut *(lparam.0 as *mut NCCALCSIZE_PARAMS);
                    let dpi = GetDpiForWindow(hwnd);
                    let bord = GetSystemMetricsForDpi(SM_CXFRAME, dpi) + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi);
                    p.rgrc[0].left += bord;
                    p.rgrc[0].top += bord;
                    p.rgrc[0].right -= bord;
                    p.rgrc[0].bottom -= bord;
                }
                LRESULT(0)
            }

            WM_NCHITTEST => messages::fenetre::bras_nchittest(hwnd, msg, wparam, lparam),

            // Résultat d'une lecture : pour l'onglet qui l'a demandée (les disques, pour tous)
            WM_LECTURE => messages::postes::bras_lecture(hwnd, msg, wparam, lparam),

            // Lot 14b : états mesurés des lignes CLOUD et SERVEURS (le fil de mesure a posté son résultat)
            etats::WM_ETATS => messages::postes::bras_etats(hwnd, msg, wparam, lparam),

            // Résultat de la mesure du nettoyage (fil de fond) ; ignoré si la page n'est plus affichée
            espace::nettoyage::WM_NETTOYAGE => messages::postes::bras_nettoyage(hwnd, msg, wparam, lparam),

            // Les applis du Store sont lues (fil de fond) : elles rejoignent la liste PROGRAMMES
            espace::store::WM_STORE => messages::postes::bras_store(hwnd, msg, wparam, lparam),

            // Un constat (liens, droits, partages) est prêt
            crate::constat::WM_CONSTAT => messages::postes::bras_constat(hwnd, msg, wparam, lparam),

            // Un fil de fond a fini : rapport d'espace (touche X) ou lecture système élevée (touche M)
            espace::rapport::WM_RAPPORT => messages::postes::bras_rapport(hwnd, msg, wparam, lparam),

            // Un élément de plus est parti à la Corbeille : la page redessine son compteur
            espace::nettoyage::WM_NETTOYAGE_PROGRES => messages::systeme::bras_nettoyage_progres(hwnd, msg, wparam, lparam),

            // Fin de la suppression (fil de fond) : bilan au journal et dans l'historique, résultat sous la liste, puis
            // nouvelle mesure. Livré même si la page n'est plus affichée : le bilan ne doit jamais se perdre.
            espace::nettoyage::WM_NETTOYAGE_FINI => messages::postes::bras_nettoyage_fini(hwnd, msg, wparam, lparam),
            espace::automatique::WM_APERCU_REGLE => messages::postes::bras_apercu_regle(hwnd, msg, wparam, lparam),
            espace::automatique::WM_REGLE_FINIE => messages::postes::bras_regle_finie(hwnd, msg, wparam, lparam),
            espace::declencheurs::WM_TOUT_PRET => messages::postes::bras_tout_pret(hwnd, msg, wparam, lparam),
            espace::declencheurs::WM_TOUT_FINI => messages::postes::bras_tout_fini(hwnd, msg, wparam, lparam),

            index::WM_INDEX => messages::postes::bras_index(hwnd, msg, wparam, lparam),

            WM_GIT => messages::postes::bras_git(hwnd, msg, wparam, lparam),

            WM_FOND => messages::postes::bras_fond(hwnd, msg, wparam, lparam),

            WM_OUTIL => messages::postes::bras_outil(hwnd, msg, wparam, lparam),

            // Avancement d'une conversion audio (fil)
            WM_AUDIO => messages::postes::bras_audio(hwnd, msg, wparam, lparam),
            WM_CONVERSION => messages::postes::bras_conversion(hwnd, msg, wparam, lparam),
            crate::ffmpeg::WM_FFMPEG => messages::postes::bras_ffmpeg(hwnd, msg, wparam, lparam),

            // Vérifications du NAS de sauvegarde finies (fil) : la copie part, ou l'échec s'affiche (QX2-a)
            WM_SAUVEGARDE => messages::postes::bras_sauvegarde(hwnd, msg, wparam, lparam),

            // La compression lancée par la palette a fini : message à part de WM_OUTIL, pour qu'une autre tâche (empreinte, OCR…) qui
            // finit pendant ce temps ne passe pas pour la sienne
            WM_PALETTE_TACHE => messages::postes::bras_palette_tache(hwnd, msg, wparam, lparam),

            ocr::WM_OCR => messages::postes::bras_ocr(hwnd, msg, wparam, lparam),

            WM_VIGNETTE => messages::postes::bras_vignette(hwnd, msg, wparam, lparam),

            WM_GALERIE => messages::postes::bras_galerie(hwnd, msg, wparam, lparam),

            // Branchement, retrait ou demande d'éjection d'un disque (bogue B1). Pendant une modale, `Fenetre` est empruntée
            // plus haut : on ne touche alors qu'aux poignées et on programme des relectures (retenues puis rejouées).
            WM_DEVICECHANGE => messages::systeme::bras_devicechange(hwnd, msg, wparam, lparam),

            // Disque à lâcher retenu pendant une modale (S2-07), rejoué à sa fin : wparam = lettre du volume
            crate::fenetre::WM_LACHER_DISQUE => messages::systeme::bras_lacher_disque(hwnd, msg, wparam, lparam),

            // Verrouillage, déverrouillage, déconnexion ou connexion (console ou Bureau à distance) : l'état est noté tout de suite,
            // le travail est fait à `WM_SESSION_CHANGEE` (QC6-02). Sous modale, `retenir_si_modale` a déjà réglé ce message.
            crate::session_windows::WM_WTSSESSION_CHANGE => messages::systeme::bras_wtssession_change(hwnd, msg, wparam, lparam),

            // Session suspendue (verrouillée ou déconnectée) : plus de clignement, surveillance des dossiers coupée ; reprise : le
            // dossier affiché, les disques et les états réseau sont relus, et la surveillance repart. Une opération de fichiers en
            // cours n'est jamais touchée (son fil et sa progression ne passent pas par ici).
            crate::session_windows::WM_SESSION_CHANGEE => messages::systeme::bras_session_changee(hwnd, msg, wparam, lparam),

            // Reprise de veille (ZR-12) : au réveil, les lecteurs réseau, les partages et les clients cloud ont pu changer sans
            // qu'aucun événement le dise (le réseau revient quelques secondes plus tard). Relecture espacée des disques (mêmes retards
            // qu'un branchement) et mesure des états des lieux refaite sans attendre ses 30 s. 0x12 = PBT_APMRESUMEAUTOMATIC (réveil
            // sans l'utilisateur), 0x7 = PBT_APMRESUMESUSPEND (réveil par l'utilisateur ; Windows envoie les deux dans ce cas).
            WM_POWERBROADCAST => messages::systeme::bras_powerbroadcast(hwnd, msg, wparam, lparam),

            // Relecture des disques demandée par `planifier_relecture` : liste du volet, onglets sur CE PC, inscriptions
            crate::amovibles::WM_DISQUES => messages::systeme::bras_disques(hwnd, msg, wparam, lparam),

            WM_CHANGEMENT => messages::postes::bras_changement(hwnd, msg, wparam, lparam),

            // Le fil de l'abonnement au dossier Téléchargements a changé l'état des téléchargements (message posté, sans paramètre :
            // la lecture se fait dans `navigateur`, jamais de disque ici). Pixel et la grille suivent ; une marque NOUVEAU
            // changée repeint la liste, sinon seule la bande des pastilles.
            navigateur::WM_TELECHARGEMENT => messages::postes::bras_telechargement(hwnd, msg, wparam, lparam),

            arbre::WM_ARBRE => messages::postes::bras_arbre(hwnd, msg, wparam, lparam),

            WM_PALETTE_RECHERCHE => messages::postes::bras_palette_recherche(hwnd, msg, wparam, lparam),

            WM_PALETTE_LECTURE => messages::postes::bras_palette_lecture(hwnd, msg, wparam, lparam),

            WM_PROGRES => messages::postes::bras_progres(hwnd, msg, wparam, lparam),

            WM_OPERATION_FINIE => messages::postes::bras_operation_finie(hwnd, msg, wparam, lparam),

            WM_STOCKAGE => messages::postes::bras_stockage(hwnd, msg, wparam, lparam),

            // La session du terminal a écrit ou s'est terminée : on vide ce qu'elle a produit et on redessine seulement si
            // la grille a changé
            WM_TERMINAL => messages::postes::bras_terminal(hwnd, msg, wparam, lparam),

            WM_APERCU => messages::postes::bras_apercu(hwnd, msg, wparam, lparam),

            WM_MOUSEMOVE => messages::souris::bras_mousemove(hwnd, msg, wparam, lparam),

            // Curseur : la main sur les lignes et les puces de la palette, la flèche sur sa carte ; ailleurs celui de la classe
            WM_SETCURSOR if (lparam.0 & 0xFFFF) as u32 == HTCLIENT => {
                if let Some(f) = etat_de(hwnd) {
                    if f.palette.is_some() {
                        let mut p = POINT::default();
                        let _ = GetCursorPos(&mut p);
                        let _ = ScreenToClient(hwnd, &mut p);
                        let cible = f.rendu.zones_palette.borrow().cible(f.dip(p.x), f.dip(p.y));
                        let curseur = LoadCursorW(None, if main_sur_palette(cible) { IDC_HAND } else { IDC_ARROW }).unwrap_or_default();
                        SetCursor(curseur);
                        return LRESULT(1);
                    }
                }
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }

            WM_MOUSELEAVE => messages::souris::bras_mouseleave(hwnd, msg, wparam, lparam),

            WM_LBUTTONDOWN => messages::clics::bras_lbuttondown(hwnd, msg, wparam, lparam),

            WM_RBUTTONDOWN => messages::clics::bras_rbuttondown(hwnd, msg, wparam, lparam),

            // Clic droit relâché, Maj+F10 ou touche Menu
            WM_CONTEXTMENU => messages::clics::bras_contextmenu(hwnd, msg, wparam, lparam),

            // Sous-menus du Shell (Ouvrir avec, Envoyer vers…) pendant que le menu clic droit est ouvert
            WM_INITMENUPOPUP | WM_DRAWITEM | WM_MEASUREITEM | WM_MENUCHAR => {
                coquille::message_menu(msg, wparam, lparam).unwrap_or_else(|| DefWindowProcW(hwnd, msg, wparam, lparam))
            }

            WM_LBUTTONDBLCLK => messages::clics::bras_lbuttondblclk(hwnd, msg, wparam, lparam),

            // T3 : la capture nous est retirée en plein glissement (fenêtre qui prend le focus, menu, Alt+Tab) : le relâchement ne
            // viendra pas. Le programme le reçoit ici, sinon il croirait le bouton tenu pour toujours. Sans glissement en cours
            // (notre propre `ReleaseCapture`, drapeau déjà baissé), rien à faire.
            WM_CAPTURECHANGED => messages::souris::bras_capturechanged(hwnd, msg, wparam, lparam),

            // QUI1-a : perte du focus ou annulation du mode modal (Alt+Tab, boîte système, menu d'une autre application) en plein
            // lasso ou panoramique : le relâchement n'arrivera pas toujours (la capture peut rester ou partir sans WM_CAPTURECHANGED
            // utile). On abandonne le geste ici, sans `ReleaseCapture` (son WM_CAPTURECHANGED rentrerait sur `&mut Fenetre`).
            // Le message est ensuite passé à Windows : le focus et le mode modal suivent leur cours normal.
            WM_KILLFOCUS | WM_CANCELMODE => messages::souris::bras_killfocus(hwnd, msg, wparam, lparam),

            WM_LBUTTONUP => messages::clics::bras_lbuttonup(hwnd, msg, wparam, lparam),

            // Clic du milieu : ouvrir un dossier dans un nouvel onglet, fermer un onglet
            WM_MBUTTONUP => messages::souris::bras_mbuttonup(hwnd, msg, wparam, lparam),

            // Boutons latéraux de la souris : précédent / suivant
            WM_XBUTTONUP => messages::souris::bras_xbuttonup(hwnd, msg, wparam, lparam),

            WM_MOUSEWHEEL => messages::souris::bras_mousewheel(hwnd, msg, wparam, lparam),

            WM_TIMER if wparam.0 == MINUTERIE_DEFILEMENT => minuteries::timer_defilement(hwnd),

            minuteries::WM_IMAGE_ANIMATION => minuteries::image_animation(hwnd),

            WM_TIMER if wparam.0 == MINUTERIE_ANNONCE => minuteries::timer_annonce(hwnd),
            WM_TIMER if wparam.0 == minuteries::MINUTERIE_ANNONCE_UIA => minuteries::timer_annonce_uia(hwnd),

            WM_TIMER if wparam.0 == MINUTERIE_APERCU => minuteries::timer_apercu(hwnd),

            WM_TIMER if wparam.0 == MINUTERIE_RESSORT => minuteries::timer_ressort(hwnd),

            WM_TIMER if wparam.0 == MINUTERIE_SESSION => minuteries::timer_session(hwnd),

            WM_TIMER if wparam.0 == MINUTERIE_ACTIVITE => minuteries::timer_activite(hwnd),

            WM_TIMER if wparam.0 == MINUTERIE_CLIGNEMENT => minuteries::timer_clignement(hwnd),
            WM_TIMER if wparam.0 == MINUTERIE_SANTE => minuteries::timer_sante(hwnd),
            WM_TIMER if wparam.0 == minuteries::MINUTERIE_DECLENCHEURS => minuteries::timer_declencheurs(hwnd),
            WM_TIMER if wparam.0 == minuteries::MINUTERIE_ESSAI_FERMER => minuteries::essai_fermer_espace(hwnd),

            WM_TIMER if wparam.0 == MINUTERIE_PALETTE_CLIGNE => minuteries::timer_clignement_palette(hwnd),

            WM_TIMER if wparam.0 == MINUTERIE_PALETTE_LANCE => minuteries::timer_lancement_palette(hwnd),

            WM_TIMER if wparam.0 == minuteries::MINUTERIE_REPRISE_DESSIN => minuteries::timer_reprise_dessin(hwnd),

            // Windows s'arrête : la session s'écrit tout de suite, sans attendre la minuterie
            // Réponse synchrone, donc non retenable : pendant une modale (qui tient `&mut Fenetre`) l'état n'est pas lu, la session
            // écrite par la minuterie reste celle de la dernière sauvegarde
            WM_QUERYENDSESSION => messages::systeme::bras_queryendsession(hwnd, msg, wparam, lparam),

            // Arrêt confirmé : la session est enregistrée proprement, le marqueur part (le processus peut être tué sans WM_DESTROY).
            // Le marqueur part dans tous les cas : il ne dépend pas de l'état de la fenêtre
            WM_ENDSESSION => messages::systeme::bras_endsession(hwnd, msg, wparam, lparam),

            // Résolution, nombre d'écrans ou disposition changés : l'échelle est relue (un changement de DPI arrive aussi par
            // WM_DPICHANGED, mais pas toujours quand seul l'écran qui porte la fenêtre change) et la cible Direct2D est redessinée
            // tout de suite plutôt qu'au prochain `EndDraw` (S2-09). Retenu pendant une modale (`sort_en_modale`).
            WM_DISPLAYCHANGE => messages::systeme::bras_displaychange(hwnd, msg, wparam, lparam),

            WM_KEYDOWN | WM_SYSKEYDOWN => messages::clavier::bras_keydown(hwnd, msg, wparam, lparam),

            // Saisie : dans le champ de renommage, sinon dans le filtre (la liste se réduit à chaque lettre)
            WM_CHAR => messages::clavier::bras_char(hwnd, msg, wparam, lparam),

            // Alt+lettre : le terminal l'a déjà envoyé au shell depuis WM_SYSKEYDOWN ; sans cette ligne le système le prendrait
            // pour un raccourci de menu et sonnerait
            WM_SYSCHAR => messages::clavier::bras_syschar(hwnd, msg, wparam, lparam),

            WM_SIZE => messages::fenetre::bras_size(hwnd, msg, wparam, lparam),

            WM_DPICHANGED => messages::fenetre::bras_dpichanged(hwnd, msg, wparam, lparam),

            // La fenêtre reprend le focus : l'avis de thème ou de mouvement de `shared.json` a pu changer pendant qu'elle dormait
            // (rien n'est dessiné ni invalidé si le thème effectif est le même)
            WM_ACTIVATE => messages::fenetre::bras_activate(hwnd, msg, wparam, lparam),

            WM_APPARENCE => messages::fenetre::bras_apparence(hwnd, msg, wparam, lparam),

            // Thème Contraste élevé, thème clair ou sombre, effets d'animation activés ou coupés dans Windows : relus tout de
            // suite, sans attendre un réglage de l'app
            WM_SETTINGCHANGE => messages::systeme::bras_settingchange(hwnd, msg, wparam, lparam),

            // Alt relâché seul : pas de « mode menu » (il n'y a pas de barre de menus et il avalerait les touches suivantes)
            WM_SYSCOMMAND if (wparam.0 & 0xFFF0) as u32 == SC_KEYMENU && lparam.0 == 0 => LRESULT(0),

            // Onglets envoyés par une autre fenêtre (RATTACHER) : la charge est relue ici, les dossiers sont vérifiés par un fil
            // court (jamais d'accès disque ni réseau dans ce gestionnaire), puis WM_ONGLETS_COPIES les ouvre
            WM_COPYDATA => messages::systeme::bras_copydata(hwnd, msg, wparam, lparam),

            // Fin de la vérification des dossiers de `recevoir_onglets_copies` : un onglet par dossier, sur le fil d'interface
            WM_ONGLETS_COPIES => messages::systeme::bras_onglets_copies(hwnd, msg, wparam, lparam),

            // Fin de la consultation du disque de `recevoir_ouvrir_ici` : l'onglet s'ouvre ici, sur le fil d'interface
            WM_OUVRIR_ICI => messages::systeme::bras_ouvrir_ici(hwnd, msg, wparam, lparam),

            crate::hote_apercu::WM_HOTE_FOCUS => messages::systeme::bras_hote_focus(hwnd, msg, wparam, lparam),

            accessibilite::WM_UIA_ACTION => messages::systeme::bras_uia_action(hwnd, msg, wparam, lparam),

            WM_GETOBJECT => messages::fenetre::bras_getobject(hwnd, msg, wparam, lparam),

            WM_ERASEBKGND => LRESULT(1),

            WM_PAINT => messages::dessin::bras_paint(hwnd, msg, wparam, lparam),

            // Fermer en pleine copie tuerait le fil de Windows : fichier tronqué, file et Ctrl+Z perdus
            // Une suppression du NETTOYAGE court dans un fil de fond : fermer maintenant le tuerait en pleine opération et son
            // bilan ne serait jamais écrit dans l'historique. Elle dure quelques secondes ; on le dit et on garde la fenêtre.
            // Un second essai ferme quand même : si Windows attend une réponse à sa question, l'auteur ne reste pas coincé.
            // Même garde pour la mise à la Corbeille des règles de la page AUTOMATIQUE (fil `regles-application`)
            WM_CLOSE if (espace::nettoyage::suppression_en_cours() || espace::automatique::application_en_cours()) && !espace::nettoyage::fermeture_deja_refusee() => {
                if let Some(f) = etat_de(hwnd) {
                    f.app.annoncer("SUPPRESSION EN COURS · FERMER ENCORE POUR QUITTER QUAND MÊME", true);
                    let _ = InvalidateRect(hwnd, None, false);
                }
                LRESULT(0)
            }

            // Même garde pour le téléchargement de ffmpeg : fermer l'annulerait
            WM_CLOSE if crate::ffmpeg::en_cours() && !crate::ffmpeg::fermeture_deja_refusee() => {
                if let Some(f) = etat_de(hwnd) {
                    f.app.annoncer("TÉLÉCHARGEMENT DE FFMPEG EN COURS · FERMEZ ENCORE POUR QUITTER", true);
                    let _ = InvalidateRect(hwnd, None, false);
                }
                LRESULT(0)
            }

            WM_CLOSE if etat_de(hwnd).is_some_and(|f| f.tous().any(|a| a.operation.is_some())) => {
                if let Some(f) = etat_de(hwnd) {
                    f.app.annoncer("OPÉRATION EN COURS · ÉCHAP POUR L'ANNULER AVANT DE FERMER", true);
                    let _ = InvalidateRect(hwnd, None, false);
                }
                LRESULT(0)
            }

            // Fermeture animée (lot 12A) : la garde ci-dessus a déjà refusé une fermeture en pleine opération. La sortie dure 240 ms
            // puis la minuterie d'animation détruit la fenêtre. Mouvement réduit, fenêtre réduite ou invisible : fermeture immédiate.
            WM_CLOSE
                if etat_de(hwnd).is_some_and(|f| {
                    f.fermeture.is_some() || (reglages::animations_actives() && !IsIconic(hwnd).as_bool() && IsWindowVisible(hwnd).as_bool())
                }) =>
            {
                if let Some(f) = etat_de(hwnd) {
                    if f.fermeture.is_none() {
                        f.fermeture = Some(mouvement::maintenant_ms());
                        animer(hwnd, f);
                    }
                }
                LRESULT(0)
            }

            WM_DESTROY => messages::fenetre::bras_destroy(hwnd, msg, wparam, lparam),

            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }
}
