// Message de dessin : WM_PAINT (WM_ERASEBKGND reste une ligne dans `procedure.rs`). Le bras est déplacé tel quel de
// `procedure.rs` : préparation de l'état (aperçu, progression, pastilles, animations), appel de `rendu.dessiner`, puis suites
// du dessin (minuteries, vignettes, annonce).
//
// Contrat de sécurité de `bras_paint` : il ne s'appelle que depuis `procedure`, sur le fil d'interface, après
// `retenir_si_modale` (donc jamais pendant qu'une modale extérieure tient `&mut Fenetre`, sauf glisser-déposer interne :
// `sort_en_glisse` laisse passer WM_PAINT et l'appelant ne réutilise plus son `&mut`). Il ne déréférence aucun pointeur
// reçu : `wparam` et `lparam` ne sont pas lus. `BeginPaint` et `EndPaint` sont appariés dans le bras (une seule sortie,
// aucun `return` entre les deux). Réserve connue, conservée par ce déplacement pur : le bras garde `f` (`etat_de`) pendant des
// appels dont la réentrance n'est pas démontrée exclue : `glyph::progression` (barre des tâches, COM), `f.rendu.dessiner`
// (Direct2D) ; `synchroniser_web` : `webvue::fermer` appelle `SetFocus(parent)`, qui envoie en direct WM_SETFOCUS puis, si la
// fenêtre était inactive, WM_NCACTIVATE et WM_ACTIVATE (ces bras ne lisent pas l'état ; `bras_activate` poste WM_APPARENCE
// exprès) ; `accessibilite::maj` : seul scénario dangereux, un WM_GETOBJECT reçu pendant l'appel (`bras_getobject` → `etat_de`
// donnerait un second `&mut Fenetre`), dépendant de Windows et non démontré. `BeginPaint`, lui, envoie WM_ERASEBKGND en direct,
// avant `etat_de` (le bras de ce message ne touche pas à l'état). Ne pas imiter dans un nouveau bras.

use crate::*;

pub(crate) unsafe fn bras_paint(hwnd: HWND, _msg: u32, _wparam: WPARAM, _lparam: LPARAM) -> LRESULT {
    crate::chrono_demarrage::reperer("paint");
    let mut ps = PAINTSTRUCT::default();
    BeginPaint(hwnd, &mut ps);
    if let Some(f) = etat_de(hwnd) {
        // N20 : le suivi s'arrête dès que le volet se ferme ou montre autre chose que ce fichier
        if let Some(s) = &f.suivi {
            let meme_demande = s.numero == f.apercu_numero;
            if meme_demande && f.apercu_visible && sujet_apercu(&f.app).is_some_and(|(c, _)| c == s.chemin) {
                f.apercu_demande = Some(s.chemin.clone());
            } else {
                f.suivi = None;
                if meme_demande {
                    f.apercu_demande = None;
                }
            }
        }
        // L'élément montré par l'aperçu a changé : on le prépare (après un court délai)
        if f.apercu_visible {
            if let Some((chemin, entree)) = sujet_apercu(&f.app) {
                if f.apercu_demande.as_deref() != Some(chemin.as_str()) {
                    f.apercu_demande = Some(chemin.clone());
                    f.apercu_attente = Some((chemin, entree));
                    // Refus de Windows : `apercu_demande` est déjà posé ; on le vide pour que le prochain dessin réessaie
                    if !minuteries::armer_minuterie(hwnd, MINUTERIE_APERCU, 70) {
                        f.apercu_demande = None;
                    }
                }
            }
        }
        // Progression d'une copie : bouton de la barre des tâches
        let op = f.tous().find_map(|a| a.operation.as_ref().map(|o| glyph::Avancement { part: o.avancement }));
        glyph::progression(hwnd, op);

        montrer_dossier_arbre(hwnd, f);
        synchroniser_web(hwnd, f);
        // Capture sans souris (mode essai seulement) : `SPACEFILES_REFLET=x,y` pose le pointeur et la cible survolée
        if let Some((ex, ey)) = reflet::pointeur_d_essai() {
            let cible = cible_sous(hwnd, f, (ex * f.dpi / 96.0) as i32, (ey * f.dpi / 96.0) as i32);
            f.app.survol = cible;
            f.pointeur = Some((ex, ey));
        }
        // Pastilles d'opération et Pixel : calculés avant l'emprunt de la vue (et avant que la carte des conflits
        // quitte son onglet, car Pixel en dépend)
        synchroniser_espace(hwnd, f);
        let pas_espace = pas_espace();
        let maintenant_s = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let pixel = f.vue_pixel(hwnd);
        let liste_pastilles: Vec<pastilles::Pastille> = f.pastilles().into_iter().map(|(p, _)| p).collect();
        // Un rang fixé par un clic et devenu périmé (la liste a raccourci) est oublié
        if f.pastille_fixee.is_some_and(|i| i >= liste_pastilles.len()) {
            f.pastille_fixee = None;
        }
        let pastille_ouverte = f.pastille_ouverte(liste_pastilles.len());
        let noms = accessibilite::PastilleLue::lues(&liste_pastilles);
        accessibilite::pastilles_cachees(f.modale());
        let lue = f.page_lue();
        accessibilite::poser_lecture_vue(f.lecture_vue());
        // La grille du terminal suit la taille du panneau (fenêtre, volet d'aperçu) ; sans changement, rien ne se passe. Avant le
        // lecteur d'écran, qui lit la grille et le journal tels qu'ils vont être dessinés.
        f.ajuster_terminal(hwnd);
        f.actualiser_operations_terminal();
        // Pendant une animation, les couches ne se relisent que si un message a pu changer l'état ; la dernière image relit toujours
        let relire = accessibilite::a_relire() || !f.anime;
        accessibilite::maj(hwnd, &f.app, &noms, lue.as_ref(), f.geo_accessible(hwnd), &|| relire.then(|| f.arbre_uia()));
        let (l, h) = taille_client(hwnd);
        let dpi = f.dpi;
        let titres = f.titres();
        let lignes = if f.app.emplacement == Emplacement::Reglages { f.lignes() } else { Vec::new() };
        // Colonnes Miller : le contenu de l'élément choisi est demandé quand il change
        for a in std::iter::once(&mut f.app).chain(f.second.iter_mut()) {
            if a.affichage == Affichage::Colonnes {
                a.demander_miller_enfant(hwnd);
            }
        }
        let n = f.app.entrees.len();
        let position = f.app.selection.unwrap_or(0);
        // Carte des conflits (de n'importe quel onglet) : sortie de son onglet le temps du dessin
        let conflits = f.tous().enumerate().find_map(|(k, a)| a.conflits.take().map(|c| (k, c)));
        // Lot 12C : fondus de survol et soulèvement du chrome, mis à jour une fois par image avant le dessin
        let t_maj = mouvement::maintenant_ms();
        let animer = reglages::animations_actives();
        let soulevements = {
            let mut m = f.rendu.mouvements.borrow_mut();
            m.survols.maj(f.app.survol, f.survol_appui, t_maj, animer);
            m.survols.maj_etiquette(f.app.survol_etiquette.map(|e| e.1), t_maj);
            m.survols.soulevements(t_maj)
        };
        // Second panneau fermé : sa sortie finie (ou le mouvement réduit), il est lâché ; sinon il reste dessiné
        if f.second_sortant.as_ref().is_some_and(|(_, d)| !animer || !mouvement::sortie_second_en_cours(*d, t_maj)) {
            f.lacher_second_sortant();
        }
        let sortie_second = f.second.is_none() && f.second_sortant.is_some();
        // La page des Réglages qu'on vient de quitter reste dessinée 160 ms (fondu de sortie)
        let ouvert_ici = f.app.emplacement == Emplacement::Reglages;
        let page_sortie_voulue = animer && f.second.is_none() && f.rendu.mouvements.borrow().page.sortie_voulue(ouvert_ici, t_maj);
        let lignes_sortie = if page_sortie_voulue { f.lignes() } else { Vec::new() };
        // Ouverture : la fenêtre part de l'état caché dès le premier dessin (sans quoi une image pleine précéderait le fondu)
        // Fermeture demandée avant ce premier dessin : elle part de l'état caché, pas de la fenêtre pleine
        let fenetre = mouvement::etat_fenetre_au_dessin(f.ouverture_attend, f.ouverture, f.fermeture, t_maj, animer);
        let cascade = if !animer { None } else if f.ouverture_attend { Some(0) } else { f.ouverture.map(|d| t_maj.saturating_sub(d)).filter(|e| *e < mouvement::CASCADE_TOTAL_MS) };
        // Panneau Historique : les entrées sont lues (et le fichier chargé) seulement tant que le tiroir est sorti ou rentre
        let hist_visible = f.historique || f.rendu.mouvements.borrow().tiroir_visible(t_maj);
        let hist_entrees = if hist_visible { journal_historique::instantane() } else { Vec::new() };
        let hist_maintenant = if hist_visible { journal_historique::maintenant() } else { String::new() };
        // Dossier de chaque onglet du terminal : celui que le shell annonce (OSC 9;9), sinon celui du lancement
        let dossiers_terminal: Vec<String> =
            f.terminaux.iter().map(|p| p.terminal().dossier().unwrap_or(p.dossier()).to_string()).collect();
        crate::chrono_demarrage::reperer("paint_prepare");
        let mut vue = Vue {
            historique: rendu::VueHistorique { ouvert: f.historique, entrees: &hist_entrees, defilement: f.historique_defilement, maintenant: hist_maintenant },
            pointeur: f.pointeur,
            soulevements: &soulevements,
            fenetre,
            cascade,
            page_sortie: page_sortie_voulue.then(|| VuePage { lignes: &lignes_sortie, page: &f.page, focus_clavier: f.focus_clavier }),
            onglets: &titres,
            actif: f.rang,
            apercu_visible: f.apercu_visible && !f.app.emplacement.est_page(),
            apercu: f.apercu.as_ref(),
            apercu_depuis: f.apercu_demande_le.map(|t| t.elapsed()),
            apercu_numero: f.apercu_numero,
            terminal: f.terminaux.get(f.terminal_actif).filter(|_| !f.app.emplacement.est_page()).map(|p| rendu::VueTerminal { panneau: &**p, focus: f.terminal_focus, onglets: dossiers_terminal, actif: f.terminal_actif, journal: f.terminal_journal.then_some(&f.terminal_operations[..]), ligne: if f.terminal_journal { None } else { p.vue_ligne(&f.historique_terminal) } }),
            page: (f.app.emplacement == Emplacement::Reglages).then_some(VuePage { lignes: &lignes, page: &f.page, focus_clavier: f.focus_clavier }),
            espace: (f.app.emplacement == Emplacement::Espace).then_some(rendu::VueEspace {
                etat: &f.espace,
                focus_clavier: f.focus_clavier,
                pas: pas_espace,
                maintenant: maintenant_s,
                index_enregistre: index::actuel().is_some() || index::enregistre_existe(),
            }),
            double: f.double_panneau_affiche(),
            sortie_second,
            focus_droite: f.focus_droite,
            focus_clavier: f.focus_clavier,
            palette: f.palette.as_ref(),
            lot: f.lot.as_ref(),
            carte_conv: f.carte_conv.as_ref(),
            visite: f.visite,
            galerie: f.galerie.as_ref().map(|g| (g, position, n)),
            conflits: conflits.as_ref().map(|c| &c.1),
            menu: f.menu.as_ref(),
            pastilles: &liste_pastilles,
            pastille_ouverte,
            pixel,
        };
        // Mesure de coût du reflet (mode essai : `SPACEFILES_MESURE_REFLET=n`) : n images sans reflet puis n avec, deux fois,
        // après un échauffement ; le résultat va au journal. Une seule fois par fenêtre.
        // Au premier dessin les zones (barre d'actions…) n'existent pas encore : la cible d'essai n'est trouvée qu'au suivant
        let cible_trouvee = reflet::pointeur_d_essai().is_none() || f.app.survol != Cible::Rien;
        if let (Some(n), false, true) = (reflet::mesure_demandee(), f.mesure_reflet_faite, cible_trouvee) {
            f.mesure_reflet_faite = true;
            let pointeur = vue.pointeur;
            for _ in 0..5 {
                let _ = f.rendu.dessiner(hwnd, l, h, dpi, &mut f.app, f.second.as_mut().or_else(|| f.second_sortant.as_mut().map(|(a, _)| a)), &vue);
            }
            let mut total_ms = [0.0f64; 2];
            let mut eclaire = false;
            for _ in 0..2 {
                for (k, avec) in [false, true].into_iter().enumerate() {
                    vue.pointeur = if avec { pointeur } else { None };
                    let debut = std::time::Instant::now();
                    for _ in 0..n {
                        let _ = f.rendu.dessiner(hwnd, l, h, dpi, &mut f.app, f.second.as_mut().or_else(|| f.second_sortant.as_mut().map(|(a, _)| a)), &vue);
                    }
                    total_ms[k] += debut.elapsed().as_secs_f64() * 1000.0;
                    eclaire |= avec && f.rendu.zone_reflet.get().is_some();
                }
            }
            vue.pointeur = pointeur;
            let par_image = |t: f64| t / (2 * n) as f64;
            journal::ecrire(
                journal::Niveau::Info,
                "reflet",
                &format!("MESURE n={n} sans={:.3} ms/image avec={:.3} ms/image ecart={:.3} ms zone_eclairee={eclaire}", par_image(total_ms[0]), par_image(total_ms[1]), par_image(total_ms[1]) - par_image(total_ms[0])),
            );
        }
        // Mesure du défilement (mode essai : `SPACEFILES_MESURE_DEFILEMENT`) : dessin chronométré puis image suivante demandée
        let mesure = mesure_defilement::demandee().filter(|d| mesure_defilement::avant_image(&mut f.app, *d));
        // Un échec n'est plus jeté (S6-01) : sans cible Direct2D la fenêtre restait blanche et muette
        match f.rendu.dessiner(hwnd, l, h, dpi, &mut f.app, f.second.as_mut().or_else(|| f.second_sortant.as_mut().map(|(a, _)| a)), &vue) {
            Ok(true) => minuteries::dessin_reussi(hwnd),
            // Cible perdue : rien peint, pas de `dessin_reussi` ; reprise à 250 ms (pas d'InvalidateRect ici : boucle)
            Ok(false) => minuteries::dessin_a_reprendre(hwnd),
            Err(e) => minuteries::dessin_echoue(hwnd, ps.hdc, ps.rcPaint, &e, !f.rendu.a_cible()),
        }
        if let Some(d) = mesure {
            mesure_defilement::apres_image(hwnd, &mut f.app, d, f.rendu.phases.get());
        }
        // Ouverture animée : l'horloge démarre après le premier dessin (la cible Direct2D vient d'être créée)
        let maintenant = mouvement::maintenant_ms();
        if std::mem::take(&mut f.ouverture_attend) && reglages::animations_actives() {
            f.ouverture = Some(maintenant);
            f.mesure_ouverture = mouvement::mesure_demandee().then_some((maintenant, 0));
        }
        if let Some((debut, images)) = f.mesure_ouverture.as_mut() {
            *images += 1;
            if f.ouverture.is_none() {
                journal::ecrire(journal::Niveau::Info, "mouvement", &format!("OUVERTURE du premier au dernier dessin : {} ms, {} images", maintenant - *debut, images));
                f.mesure_ouverture = None;
            }
        }
        // Mesure de cadence (mode essai) : intervalle entre deux dessins d'une même animation
        if mouvement::mesure_demandee() && f.mouvement_en_cours(maintenant) {
            if let Some(bilan) = f.cadence.noter(mouvement::maintenant_us()) {
                mouvement::journaliser_cadence(&bilan);
            }
        }
        // Un glissement vient de commencer (ou continue) : la minuterie d'animation existante le porte jusqu'à sa fin
        if (f.ouverture.is_some() || f.rendu.mouvements.borrow().en_cours(maintenant)) && !f.anime {
            f.anime = true;
            armer_animation(hwnd, f);
        }
        if let Some((k, c)) = conflits {
            if let Some(a) = f.tous().nth(k) {
                a.conflits = Some(c);
            }
        }
        // Vignettes de la grille à préparer
        let demandes: Vec<String> = f.rendu.a_demander.borrow_mut().drain(..).collect();
        if !demandes.is_empty() {
            // Les vignettes passent par des décodeurs du Shell : pas dans un dossier non fiable
            let non_fiables = reglages::actuels().non_fiables;
            let demandes: Vec<String> = demandes.into_iter().filter(|c| !reglages::est_sous(dossier::dossier_de(c), &non_fiables)).collect();
            let oubliees = f.vignettes.get_or_insert_with(|| Vignettes::nouveau(hwnd)).demander(demandes);
            f.rendu.oublier(&oubliees);
        }
        // La même minuterie efface l'annonce et les pastilles de fin, d'erreur et d'annulation
        // Tous les onglets : une fin d'opération d'un onglet masqué arme aussi la minuterie qui l'efface
        let temporaires = f.pastille_temporaire_presente();
        if (f.app.annonce.is_some() || temporaires) && !f.annonce_armee {
            // Refus de Windows (journalisé) : drapeau faux, le prochain dessin réessaie
            f.annonce_armee = minuteries::armer_minuterie(hwnd, MINUTERIE_ANNONCE, 500);
        }
        surveiller_session(hwnd, f);
    }
    let _ = EndPaint(hwnd, &ps);
    LRESULT(0)
}
