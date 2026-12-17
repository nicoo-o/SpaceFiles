// Page ESPACE (E1) : entrée, synchronisation de l'arbre avec l'emplacement affiché, touches, sortie.
// L'arbre (et le tableau des cumuls, ~22 Mo) n'existe que tant que la page est affichée : `synchroniser_espace` le
// construit à l'arrivée et le libère dès qu'un autre emplacement est montré, quel que soit le chemin pris pour partir.

use crate::*;

/// Ouvre la page ESPACE dans l'onglet affiché
pub(crate) unsafe fn ouvrir_espace(hwnd: HWND, f: &mut Fenetre) {
    if f.app.emplacement != Emplacement::Espace {
        f.espace = espace::Etat::nouveau();
        f.app.naviguer(hwnd, Emplacement::Espace);
    }
    // WM_INDEX quand une reconstruction en cours installe un index plus récent
    index::abonner(hwnd);
    synchroniser_espace(hwnd, f);
}

/// Ouvre la section directement sur la page de rang `k` (entrées Ctrl+K ; NETTOYAGE pour la carte « récupérable » de
/// Ce PC, E9)
pub(crate) unsafe fn ouvrir_page_sante(hwnd: HWND, f: &mut Fenetre, k: usize) {
    ouvrir_espace(hwnd, f);
    f.espace.arriver_sur(k);
    // La page a changé après la première synchronisation : arbre (ANALYSE) ou réglages (AUTOMATIQUE) à préparer
    synchroniser_espace(hwnd, f);
    // NETTOYAGE : la mesure part dès l'arrivée
    lancer_nettoyage(hwnd, f);
}

/// Met l'état de la page d'accord avec l'emplacement : construit l'arbre depuis l'index enregistré (sans jamais
/// parcourir les disques), ou le libère quand la page n'est plus affichée.
pub(crate) unsafe fn synchroniser_espace(hwnd: HWND, f: &mut Fenetre) {
    // Page VUE D'ENSEMBLE : l'échantillonneur et sa minuterie suivent la page affichée (arrêt dès qu'on la quitte, que la
    // fenêtre est réduite ou masquée) ; réglé à chaque dessin, donc aussi après un changement d'emplacement.
    regler_sante(hwnd, f);
    if f.app.emplacement != Emplacement::Espace {
        // Page AUTOMATIQUE quittée : rien ne tourne page non affichée, l'aperçu en cours est coupé
        espace::automatique::abandonner_calculs();
        if f.espace.arbre.is_some() || f.espace.page == espace::PAGE_VUE || f.espace.page == espace::PAGE_AUTOMATIQUE {
            f.espace = espace::Etat::nouveau();
        }
        return;
    }
    // Une autre page que AUTOMATIQUE est affichée : l'aperçu en cours est coupé (rien ne tourne page non affichée)
    if f.espace.page != espace::PAGE_AUTOMATIQUE && f.espace.auto.etape != espace::automatique::Etape::Travail {
        f.espace.auto.abandonner();
    }
    // La Vue d'ensemble n'a pas besoin de l'index : pas d'arbre (~22 Mo) tant qu'elle est la page affichée
    if f.espace.page == espace::PAGE_VUE {
        return;
    }
    // AUTOMATIQUE non plus : ses règles lisent Téléchargements et PROGRAMMES, jamais l'index. Les réglages sont lus une fois
    // par arrivée sur la page ; changer de page coupe l'aperçu en cours.
    if f.espace.page == espace::PAGE_AUTOMATIQUE {
        if !f.espace.auto.lu {
            f.espace.auto.charger(&reglages::actuels());
        }
        return;
    }
    // Un index installé est toujours complet (une reconstruction n'installe le sien qu'à la fin) : on l'affiche
    // même pendant qu'une reconstruction tourne, et on rebâtit l'arbre quand elle en installe un nouveau.
    match index::actuel() {
        Some(i) => {
            if !f.espace.arbre.as_ref().is_some_and(|a| a.est_sur(&i)) {
                // La page NETTOYAGE ne dépend pas de l'index : un index qui s'installe ne doit ni la quitter, ni
                // perdre sa mesure, ni en lancer une seconde (le fil de la première court peut-être encore).
                let ancien = std::mem::replace(&mut f.espace, espace::Etat::nouveau());
                f.espace.reprendre_nettoyage(ancien);
                f.espace.arbre = Some(espace::analyse::Arbre::nouveau(i));
                // La carte est la vue de base (choix de l'auteur, 18/11/2026) ; l'arbre reste à un clic ou à `V`.
                // Elle a besoin de l'arbre, d'où cet appel après l'avoir posé.
                f.espace.choisir_vue(espace::Vue::Carte);
            }
        }
        None => {
            if index::enregistre_existe() {
                index::charger_enregistre(hwnd);
            }
        }
    }
}

/// Lance la mesure du nettoyage en fil de fond dès qu'on arrive sur la page NETTOYAGE (une seule fois par affichage)
pub(crate) fn lancer_nettoyage(hwnd: HWND, f: &mut Fenetre) {
    // Appelée après chaque touche, clic et changement de page : la page VUE D'ENSEMBLE démarre ou arrête ici son échantillonneur
    // SAFETY : fil d'interface, `hwnd` est la fenêtre principale vivante
    unsafe { regler_sante(hwnd, f) };
    // C'est aussi là que PROGRAMMES lit le registre, une fois
    // par affichage (quelques centaines de clés, sans fil de fond)
    if f.espace.programmes_a_lire() {
        let v = espace::programmes::lister(f.espace.prog_tri);
        f.espace.poser_programmes(v);
        // Les applis du Store demandent un processus PowerShell (~0,5 s) : elles arrivent après, par WM_STORE
        f.espace.prog_store_attente = true;
        espace::store::lancer_lecture(hwnd);
    }
    // DÉMARRAGE (registre et dossiers) et MÉMOIRE (instantané des processus) : lecture directe, une fois par affichage
    if f.espace.liste_a_lire() {
        if f.espace.page == espace::PAGE_DEMARRAGE {
            f.espace.poser_demarrage(espace::demarrage::lister());
        } else {
            f.espace.poser_memoire(espace::memoire::lire());
        }
    }
    // Une suppression court encore (la page a été quittée puis rouverte) : la mesure repartira à sa fin, une mesure
    // faite pendant l'effacement montrerait des éléments en train de disparaître
    if espace::nettoyage::suppression_en_cours() {
        return;
    }
    if f.espace.nettoyage_a_lancer() && !espace::nettoyage::lancer(hwnd) {
        f.espace.nettoyage_en_cours = false;
    }
}

/// Hauteur visible de la liste (DIP), pour les touches Page haut / Page bas et le défilement
pub(crate) fn hauteur_espace(hwnd: HWND, f: &Fenetre) -> f32 {
    let mut r = RECT::default();
    unsafe {
        let _ = GetClientRect(hwnd, &mut r);
    }
    let h = (r.bottom - r.top) as f32 / (f.dpi / 96.0);
    (h - rendu::ESPACE_LISTE_Y - statut_h()).max(espace::LIGNE_H)
}

/// Pas d'une ligne de l'arbre (DIP) selon la taille de ligne choisie
pub(crate) fn pas_espace() -> f32 {
    if reglages::lignes_confort() {
        espace::LIGNE_H
    } else {
        espace::LIGNE_H_COMPACTE
    }
}

/// Quitte la page (Échap) : retour au dossier précédent, ou à Ce PC si la page est la première de l'onglet
pub(crate) unsafe fn quitter_espace(hwnd: HWND, f: &mut Fenetre) {
    if f.app.peut_reculer() {
        f.app.precedent(hwnd);
    } else {
        f.app.naviguer(hwnd, Emplacement::CePC);
    }
}

/// Après une bascule vers l'arbre : centre la ligne choisie dans la liste (l'état ne connaît pas la hauteur affichée)
pub(crate) fn centrer_espace(hwnd: HWND, f: &mut Fenetre) {
    if f.espace.a_centrer && f.espace.vue == espace::Vue::Arbre {
        let (pas, hauteur) = (pas_espace(), hauteur_espace(hwnd, f));
        f.espace.centrer_ligne(pas, hauteur);
    }
}

/// Une touche de la page : exécute ce que l'état demande
pub(crate) unsafe fn touche_espace(hwnd: HWND, f: &mut Fenetre, t: espace::Touche) {
    let (pas, hauteur) = (pas_espace(), hauteur_espace(hwnd, f));
    let action = f.espace.touche(t, pas, hauteur);
    centrer_espace(hwnd, f);
    appliquer_action_espace(hwnd, f, action);
}

/// Hauteur de la fenêtre (DIP), pour la plage de lignes de la page NETTOYAGE
fn hauteur_fenetre(hwnd: HWND, f: &Fenetre) -> f32 {
    let mut r = RECT::default();
    unsafe {
        let _ = GetClientRect(hwnd, &mut r);
    }
    (r.bottom - r.top) as f32 / (f.dpi / 96.0)
}

/// Première ligne que la page NETTOYAGE montre à cet instant (la souris vise ces lignes-là)
fn debut_nettoyage(hwnd: HWND, f: &Fenetre) -> usize {
    let n = f.espace.nettoyage.as_ref().map_or(0, |c| c.len());
    rendu::net_plage(n, f.espace.net_focus, f.espace.net_debut, hauteur_fenetre(hwnd, f)).0
}

/// Première ligne que la page PROGRAMMES montre à cet instant
fn debut_programmes(hwnd: HWND, f: &Fenetre) -> usize {
    let n = f.espace.prog.as_ref().map_or(0, |v| v.len());
    rendu::net_plage(n, f.espace.prog_focus, f.espace.prog_debut, hauteur_fenetre(hwnd, f)).0
}

/// Première ligne que DÉMARRAGE ou MÉMOIRE montre à cet instant
fn debut_liste(hwnd: HWND, f: &Fenetre) -> usize {
    let (n, vue) = if f.espace.page == espace::PAGE_DEMARRAGE {
        (f.espace.dem.as_ref().map_or(0, |v| v.len()), &f.espace.dem_vue)
    } else if f.espace.page == espace::PAGE_OUTILS {
        (espace::outils::OUTILS.len(), &f.espace.out_vue)
    } else {
        (f.espace.mem.as_ref().map_or(0, |v| v.len()), &f.espace.mem_vue)
    };
    rendu::net_plage(n, vue.focus, vue.debut, hauteur_fenetre(hwnd, f)).0
}

/// Première ligne que la page AUTOMATIQUE montre à cet instant (règles ou aperçu)
fn debut_auto(hwnd: HWND, f: &Fenetre) -> usize {
    let a = &f.espace.auto;
    let vue = if a.etape == espace::automatique::Etape::Regles { &a.vue } else { &a.liste };
    rendu::net_plage(a.nb_lignes(), vue.focus, vue.debut, hauteur_fenetre(hwnd, f)).0
}

fn page_liste(f: &Fenetre) -> bool {
    f.espace.page == espace::PAGE_DEMARRAGE || f.espace.page == espace::PAGE_MEMOIRE || f.espace.page == espace::PAGE_OUTILS
}

/// Clic sur la page NETTOYAGE : une ligne la choisit, sa case la coche ; `cocher` force la coche (double-clic sur la ligne)
pub(crate) fn cliquer_nettoyage(hwnd: HWND, f: &mut Fenetre, k: usize, case: bool, cocher: bool) {
    // Les tuiles de la VUE D'ENSEMBLE partagent la cible `NettoyageLigne` : un clic choisit la tuile
    if f.espace.page == espace::PAGE_VUE {
        f.espace.ensemble.choisir_tuile(k);
        f.espace.zone = espace::Zone::Liste;
        return;
    }
    // Les lignes de PROGRAMMES partagent la géométrie et les cibles de NETTOYAGE (sans case à cocher)
    if f.espace.page == espace::PAGE_PROGRAMMES {
        let debut = debut_programmes(hwnd, f);
        f.espace.prog_cliquer(k, debut);
        return;
    }
    if page_liste(f) {
        let debut = debut_liste(hwnd, f);
        f.espace.liste_cliquer(k, debut);
        return;
    }
    if f.espace.page == espace::PAGE_AUTOMATIQUE {
        let debut = debut_auto(hwnd, f);
        f.espace.zone = espace::Zone::Liste;
        let action = f.espace.auto.cliquer(k, case || cocher, debut);
        // SAFETY : fil d'interface (clic traité par la procédure de fenêtre), `hwnd` est la fenêtre principale vivante
        unsafe { appliquer_action_espace(hwnd, f, action) };
        return;
    }
    let debut = debut_nettoyage(hwnd, f);
    f.espace.net_cliquer(k, case || cocher, debut);
}

/// Clic sur un bouton du bas de la page NETTOYAGE : la même chose que la touche correspondante
pub(crate) unsafe fn bouton_nettoyage(hwnd: HWND, f: &mut Fenetre, k: usize) {
    let action = if f.espace.page == espace::PAGE_AUTOMATIQUE {
        f.espace.auto.bouton(k)
    } else if f.espace.page == espace::PAGE_PROGRAMMES {
        f.espace.prog_bouton(k)
    } else if page_liste(f) {
        f.espace.liste_bouton(k)
    } else {
        f.espace.net_bouton(k)
    };
    appliquer_action_espace(hwnd, f, action);
}

/// Exécute ce que l'état de la page demande après une touche ou un clic
unsafe fn appliquer_action_espace(hwnd: HWND, f: &mut Fenetre, action: espace::Action) {
    match action {
        espace::Action::Rien => {}
        espace::Action::Ouvrir(chemin) => {
            f.app.naviguer(hwnd, Emplacement::Dossier(chemin));
        }
        espace::Action::Quitter => quitter_espace(hwnd, f),
        espace::Action::Desinstaller(p) => {
            if !espace::programmes::desinstaller(hwnd, &p) {
                f.espace.prog_message = Some(format!("Le désinstalleur de {} n'a pas pu démarrer", p.nom));
            }
        }
        espace::Action::SupprimerRestes(restes) => {
            let sauvegarde = std::env::var_os("LOCALAPPDATA").map(|d| std::path::PathBuf::from(d).join("SpaceFiles").join("sauvegardes-reg")).unwrap_or_default();
            let (mut faits, mut echecs) = (0, Vec::new());
            for r in restes {
                // La garde est revérifiée ici, au dernier moment : la liste a pu changer depuis la recherche
                if !espace::restes::permis(&r) {
                    echecs.push("refusé par la liste blanche".to_string());
                    continue;
                }
                match &r {
                    espace::restes::Reste::Dossier(d) => {
                        // SAFETY : fil d'interface, COM initialisé ; l'élément part à la Corbeille, récupérable
                        if espace::nettoyage::vers_corbeille(hwnd, d) {
                            faits += 1;
                        } else {
                            echecs.push(format!("{} (en cours d'usage ?)", d.display()));
                        }
                    }
                    espace::restes::Reste::Cle(c) => match espace::restes::supprimer_cle(c, &sauvegarde) {
                        Ok(_) => faits += 1,
                        Err(m) => echecs.push(format!("{c} : {m}")),
                    },
                }
            }
            f.espace.restes_supprimes(faits, echecs);
        }
        espace::Action::ExporterCsv { vue, contenu, filtre } => {
            // Fichier neuf à chaque export (jamais d'écrasement), dans un dossier à nous ; l'heure est celle de l'export en UTC
            let maintenant = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
            let horodatage = espace::filtres::date_utc((maintenant + 11_644_473_600) * 10_000_000).replace(':', "-");
            let nom_vue: String = vue.chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '-' }).collect();
            let dossier = crate::reglages::dossier_donnees(true).map(|d| d.join("exports"));
            f.espace.analyse_message = Some(match dossier {
                None => "Export impossible : dossier des données introuvable".to_string(),
                Some(d) => {
                    let fichier = d.join(format!("analyse-{nom_vue}-{horodatage}.csv"));
                    match std::fs::create_dir_all(&d).and_then(|_| std::fs::write(&fichier, contenu.as_bytes())) {
                        // Une liste réduite par le filtre s'exporte réduite : le message le dit
                        Ok(()) => match &filtre {
                            Some(t) => format!("Exporté (liste filtrée « {t} ») : {}", fichier.display()),
                            None => format!("Exporté : {}", fichier.display()),
                        },
                        Err(e) => format!("Export impossible : {e}"),
                    }
                }
            });
        }
        espace::Action::ExpliquerEspace(analyse) => espace::rapport::lancer_rapport(hwnd, analyse),
        espace::Action::LancerAdmin => espace::rapport::lancer_admin(hwnd),
        espace::Action::LancerOutil(o) => espace::rapport::lancer_outil(hwnd, o),
        espace::Action::BasculerDemarrage(e) => {
            let etat = espace::demarrage::basculer(&e);
            f.espace.demarrage_bascule(&e.nom, e.origine, etat);
        }
        espace::Action::FermerGroupe(g) => {
            let (fermes, echecs) = espace::memoire::fermer(&g);
            f.espace.memoire_fermee(&g.nom(), fermes, echecs);
        }
        espace::Action::ApercuRegle(regle) => {
            let (params, g) = (f.espace.auto.params_de(regle).clone(), f.espace.auto.generation);
            if !espace::automatique::lancer_apercu(hwnd, regle, params, g) {
                f.espace.auto.poser_apercu(g, Err("L'aperçu n'a pas pu démarrer · réessayez".into()));
            }
        }
        espace::Action::ChoisirDossierDoublons => {
            // Sélecteur modal sur le fil d'interface : le dossier choisi est celui que la règle analysera, jamais un disque entier
            if let Some(d) = systeme::choisir(hwnd, true) {
                match espace::regles::racine_doublons_valide(std::path::Path::new(&d), espace::regles::Contexte::systeme().racines.profil.as_deref()) {
                    Ok(()) => {
                        f.espace.auto.params[2].dossier = Some(d.into());
                        reglages::modifier(|r| f.espace.auto.ecrire_dans(r));
            // Un aperçu préparé avec les anciens réglages ne doit plus pouvoir être appliqué ni signalé
            espace::declencheurs::vider_pret();
                    }
                    Err(m) => f.espace.auto.vue.message = Some(m),
                }
            }
        }
        espace::Action::AppliquerRegle(regle) => {
            let (params, candidats) = f.espace.auto.demande_application(regle);
            if espace::nettoyage::suppression_en_cours() || !espace::automatique::lancer_application(hwnd, regle, params, candidats) {
                f.espace.auto.finir_application("La mise à la Corbeille n'a pas pu démarrer · attendez la fin du nettoyage en cours puis réessayez".into());
            }
        }
        espace::Action::SauverRegles => {
            reglages::modifier(|r| f.espace.auto.ecrire_dans(r));
            // Un déclencheur activé ou coupé arme ou détruit la minuterie lente
            crate::minuteries::regler_declencheurs(hwnd);
        }
        espace::Action::PreparerTout => {
            let (g, params) = (f.espace.auto.generation, f.espace.auto.params.clone());
            if !espace::declencheurs::lancer_preparation(hwnd, espace::regles::Declencheur::Manuel, params, false, Some(g)) {
                f.espace.auto.poser_tout(g, Err("L'aperçu n'a pas pu démarrer · une préparation est déjà en cours, réessayez".into()));
            }
        }
        espace::Action::AppliquerTout => {
            // Les réglages d'AUJOURD'HUI font foi : une règle désactivée depuis l'aperçu n'efface plus rien
            let params = f.espace.auto.params.clone();
            match f.espace.auto.tout.as_ref().map(|p| p.avec_reglages(&params)) {
                Some(p) if !p.est_vide() => {
                    if !espace::declencheurs::lancer_tout(hwnd, p) {
                        f.espace.auto.finir_application("Le nettoyage n'a pas pu démarrer · attendez la fin du nettoyage en cours puis réessayez".into());
                    }
                }
                Some(_) => f.espace.auto.finir_application("Rien à nettoyer · les règles ont changé depuis l'aperçu".into()),
                None => f.espace.auto.finir_application("Le nettoyage n'a pas pu démarrer · aucun aperçu à appliquer".into()),
            }
        }
        espace::Action::LireJournal => {
            let v = espace::declencheurs::lignes_journal(&crate::journal_historique::instantane(), espace::declencheurs::JOURNAL_LIGNES);
            f.espace.auto.poser_journal(v);
        }
        espace::Action::Effacer(demandes) => {
            // Un seul fil à la fois ; s'il ne peut pas partir, on le dit plutôt que de laisser la page figée
            if !espace::nettoyage::lancer_suppression(hwnd, demandes) {
                f.espace.finir_suppression("La suppression n'a pas pu démarrer".to_string());
            }
        }
    }
    lancer_nettoyage(hwnd, f);
}

/// Réception de `WM_RAPPORT` (fil d'interface) : le rapport est écrit dans le dossier des exports (fichier neuf, jamais
/// d'écrasement) et sa ligne de résumé va dans le sous-titre ; l'issue d'une lecture élevée est dite telle quelle.
pub(crate) unsafe fn recevoir_rapport(hwnd: HWND, f: &mut Fenetre) {
    use espace::rapport::Livraison;
    let Some(l) = espace::rapport::prendre() else { return };
    match l {
        Livraison::Outil(m) => {
            f.espace.outil_fini(m);
            return;
        }
        Livraison::Annonce { texte, erreur } => {
            f.app.annoncer(texte, erreur);
            return;
        }
        Livraison::Comparaison { dossier, fichier } => {
            f.app.a_reselectionner = vec![fichier];
            f.apercu_visible = true;
            f.app.naviguer(hwnd, Emplacement::Dossier(dossier));
            return;
        }
        _ => {}
    }
    f.espace.analyse_message = Some(match l {
        Livraison::Outil(_) | Livraison::Annonce { .. } | Livraison::Comparaison { .. } => unreachable!(),
        Livraison::Admin(espace::admin::Issue::Fait(_)) => "Lecture système faite : touche X pour le rapport avec ces chiffres".to_string(),
        Livraison::Admin(espace::admin::Issue::Refuse) => "Demande Windows refusée : rien n'a été lu".to_string(),
        Livraison::Admin(espace::admin::Issue::Echec(m)) => format!("Lecture système impossible : {m}"),
        Livraison::Rapport { texte, resume } => {
            let maintenant = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
            let horodatage = espace::filtres::date_utc((maintenant + 11_644_473_600) * 10_000_000).replace(':', "-");
            match crate::reglages::dossier_donnees(true).map(|d| d.join("exports")) {
                None => format!("{resume} (rapport non écrit : dossier des données introuvable)"),
                Some(d) => {
                    let fichier = d.join(format!("espace-{horodatage}.txt"));
                    match std::fs::create_dir_all(&d).and_then(|_| std::fs::write(&fichier, texte.as_bytes())) {
                        Ok(()) => format!("{resume} · {}", fichier.display()),
                        Err(e) => format!("{resume} (rapport non écrit : {e})"),
                    }
                }
            }
        }
    });
}

/// Molette : règle la position voulue de `delta` crans (positif = vers le haut, fractionnaire sur un pavé tactile), sans
/// toucher à la ligne choisie ; le dessin la rejoint en glissant (`Etat::animer`), comme la liste de fichiers
pub(crate) fn molette_espace(hwnd: HWND, f: &mut Fenetre, delta: f32) {
    // La Vue d'ensemble tient dans la page : rien à faire défiler
    if f.espace.page == espace::PAGE_VUE {
        return;
    }
    if f.espace.page == espace::PAGE_PROGRAMMES {
        let debut = debut_programmes(hwnd, f);
        let visibles = rendu::net_visibles(hauteur_fenetre(hwnd, f));
        f.espace.molette_programmes(delta, debut, visibles);
        return;
    }
    if page_liste(f) {
        let debut = debut_liste(hwnd, f);
        let visibles = rendu::net_visibles(hauteur_fenetre(hwnd, f));
        f.espace.liste_molette(delta, debut, visibles);
        return;
    }
    if f.espace.page == espace::PAGE_AUTOMATIQUE {
        let debut = debut_auto(hwnd, f);
        let visibles = rendu::net_visibles(hauteur_fenetre(hwnd, f));
        f.espace.auto.molette(delta, debut, visibles);
        return;
    }
    if f.espace.page == espace::PAGE_NETTOYAGE {
        let debut = debut_nettoyage(hwnd, f);
        let visibles = rendu::net_visibles(hauteur_fenetre(hwnd, f));
        f.espace.molette_nettoyage(delta, debut, visibles);
        return;
    }
    // La carte tient dans la page : rien à faire défiler
    if f.espace.vue == espace::Vue::Carte {
        return;
    }
    let (pas, hauteur) = (pas_espace(), hauteur_espace(hwnd, f));
    let n = f.espace.lignes().len();
    let maxi = (n as f32 * pas - hauteur).max(0.0);
    f.espace.defilement = (f.espace.defilement - delta * pas * 3.0).clamp(0.0, maxi);
}
