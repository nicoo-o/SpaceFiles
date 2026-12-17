// Messages internes postés à la fenêtre par les fils de fond et les minuteries (lecture, Git, outils, palette, aperçu,
// terminal…) : un bras par message, déplacé tel quel de `procedure.rs`. Aucun n'est une entrée de l'utilisateur ; chacun
// reprend la boîte postée (`Box::from_raw`) puis met l'état à jour. L'ordre des bras reste celui du `match` de la procédure.
//
// Contrat de sécurité commun aux `unsafe fn` de ce fichier : elles ne s'appellent que depuis `procedure`, sur le fil
// d'interface, après `retenir_si_modale`. Quand un bras reprend une boîte, `lparam` est le pointeur `Box::into_raw` du
// type attendu, posté une seule fois par le fil émetteur : un second appel avec le même `lparam` libérerait deux fois.

use crate::*;

/// Résultat d'une lecture : pour l'onglet qui l'a demandée (les disques, pour tous)
pub(crate) unsafe fn bras_lecture(hwnd: HWND, _msg: u32, _wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let l = Box::from_raw(lparam.0 as *mut Lecture);
    crate::chrono_demarrage::reperer(if l.volet { "disques_lus" } else { "dossier_lu" });
    // Fin d'une lecture de dossier : moment où `shared.json` est contrôlé (au plus une fois par seconde)
    // pour le mouvement réduit et le thème, avant que la lecture ne démarre l'apparition en points
    rafraichir_apparence(hwnd);
    if let Some(f) = etat_de(hwnd) {
        // QC7-03 : un repointage du registre fait au lancement (fil) est dit une fois, dès qu'une fenêtre peut l'afficher
        if let Some(t) = crate::defaut::prendre_annonce() {
            f.app.annoncer(t, false);
        }
        if l.volet {
            if let Ok(v) = &l.resultat {
                for a in f.tous() {
                    a.disques = v.clone();
                }
                // Cloud détecté : calculé dans le fil de lecture (ZR-02), jamais ici
                f.detectes = l.detectes.clone();
                f.rafraichir_lieux();
                f.mesurer_etats(hwnd);
            }
        } else if let Some(a) = f.tous().find(|a| a.generation() == l.generation) {
            let debut = std::time::Instant::now();
            a.recevoir(hwnd, *l);
            crate::mesure_defilement::noter_reception(debut);
        }
        // La sélection par motif compte sur les noms affichés : une relecture les a peut-être changés
        if f.palette.as_ref().is_some_and(|p| matches!(p.mode, crate::palette::Mode::Motif(_))) {
            f.remplir_palette();
        }
        animer(hwnd, f);
    }
    LRESULT(0)
}

/// Lot 14b : états mesurés des lignes CLOUD et SERVEURS (le fil de mesure a posté son résultat)
pub(crate) unsafe fn bras_etats(hwnd: HWND, _msg: u32, _wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let m = Box::from_raw(lparam.0 as *mut Vec<(String, etats::Etat)>);
    if let Some(f) = etat_de(hwnd) {
        f.recevoir_etats(*m);
        let _ = InvalidateRect(hwnd, None, false);
    }
    LRESULT(0)
}

/// Résultat de la mesure du nettoyage (fil de fond) ; ignoré si la page n'est plus affichée
pub(crate) unsafe fn bras_nettoyage(hwnd: HWND, _msg: u32, _wparam: WPARAM, _lparam: LPARAM) -> LRESULT {
    if let Some(f) = etat_de(hwnd) {
        // Toujours livré, même si la page n'est plus affichée : jeter le résultat laisserait le drapeau
        // « en cours » levé et « Mesure en cours… » à l'écran pour toujours au retour (Alt+Gauche).
        if let Some(res) = espace::nettoyage::prendre() {
            f.espace.recevoir_nettoyage(res);
        }
        let _ = InvalidateRect(hwnd, None, false);
    }
    LRESULT(0)
}

/// Les applis du Store sont lues (fil de fond) : elles rejoignent la liste PROGRAMMES
pub(crate) unsafe fn bras_store(hwnd: HWND, _msg: u32, _wparam: WPARAM, _lparam: LPARAM) -> LRESULT {
    if let Some(f) = etat_de(hwnd) {
        if let Some(v) = espace::store::prendre() {
            f.espace.ajouter_store(v);
        }
        let _ = InvalidateRect(hwnd, None, false);
    }
    LRESULT(0)
}

/// Un constat (liens, droits, partages) est prêt : la palette qui l'attend se remplit ; fermée, rien à faire
pub(crate) unsafe fn bras_constat(hwnd: HWND, _msg: u32, _wparam: WPARAM, _lparam: LPARAM) -> LRESULT {
    if let Some(f) = etat_de(hwnd) {
        if f.palette.as_ref().is_some_and(|p| matches!(p.mode, crate::palette::Mode::Constat(_))) {
            f.remplir_palette();
            let _ = InvalidateRect(hwnd, None, false);
        }
    }
    LRESULT(0)
}

/// Un fil de fond a fini : rapport d'espace (touche X) ou lecture système élevée (touche M)
pub(crate) unsafe fn bras_rapport(hwnd: HWND, _msg: u32, _wparam: WPARAM, _lparam: LPARAM) -> LRESULT {
    if let Some(f) = etat_de(hwnd) {
        recevoir_rapport(hwnd, f);
        let _ = InvalidateRect(hwnd, None, false);
    }
    LRESULT(0)
}

/// Fin de la suppression (fil de fond) : bilan au journal et dans l'historique, résultat sous la liste, puis
/// nouvelle mesure. Livré même si la page n'est plus affichée : le bilan ne doit jamais se perdre.
pub(crate) unsafe fn bras_nettoyage_fini(hwnd: HWND, _msg: u32, _wparam: WPARAM, _lparam: LPARAM) -> LRESULT {
    if let Some(bilan) = espace::nettoyage::prendre_bilan() {
        espace::nettoyage::journaliser(&bilan);
        if let Some(f) = etat_de(hwnd) {
            f.espace.finir_suppression(bilan.message());
            lancer_nettoyage(hwnd, f);
        }
    }
    let _ = InvalidateRect(hwnd, None, false);
    LRESULT(0)
}

/// Aperçu d'une règle de la page AUTOMATIQUE prêt (fil de fond) : jeté si la page l'a abandonné
pub(crate) unsafe fn bras_apercu_regle(hwnd: HWND, _msg: u32, _wparam: WPARAM, _lparam: LPARAM) -> LRESULT {
    if let Some((g, r)) = espace::automatique::prendre_apercu() {
        if let Some(f) = etat_de(hwnd) {
            f.espace.auto.poser_apercu(g, r);
        }
    }
    let _ = InvalidateRect(hwnd, None, false);
    LRESULT(0)
}

/// Fin de l'application d'une règle de fichiers : le journal est déjà écrit par le fil, le bilan se dit sous le titre
/// de la page. Livré même page quittée : le bilan ne doit jamais se perdre.
pub(crate) unsafe fn bras_regle_finie(hwnd: HWND, _msg: u32, _wparam: WPARAM, _lparam: LPARAM) -> LRESULT {
    if let Some(bilan) = espace::automatique::prendre_bilan() {
        if let Some(f) = etat_de(hwnd) {
            f.espace.auto.finir_application(bilan.message());
        }
    }
    let _ = InvalidateRect(hwnd, None, false);
    LRESULT(0)
}

/// Un aperçu préparé par un déclencheur ou par « Tout nettoyer » est prêt (fil de fond) : « Tout nettoyer » le pose sur la page,
/// un déclencheur le signale (barre d'état) et l'aperçu attend le clic
pub(crate) unsafe fn bras_tout_pret(hwnd: HWND, _msg: u32, _wparam: WPARAM, _lparam: LPARAM) -> LRESULT {
    use espace::declencheurs::Livraison;
    if let Some(l) = espace::declencheurs::prendre_livraison() {
        if let Some(f) = etat_de(hwnd) {
            match l {
                Livraison::Manuel(g, r) => f.espace.auto.poser_tout(g, r),
                Livraison::Auto(texte) => f.app.annoncer(texte, false),
            }
        }
    }
    let _ = InvalidateRect(hwnd, None, false);
    LRESULT(0)
}

/// « Tout nettoyer » a fini : le journal est déjà écrit par le fil, le bilan s'affiche. Livré même page quittée.
pub(crate) unsafe fn bras_tout_fini(hwnd: HWND, _msg: u32, _wparam: WPARAM, _lparam: LPARAM) -> LRESULT {
    if let Some(b) = espace::declencheurs::prendre_bilan_tout() {
        if let Some(f) = etat_de(hwnd) {
            f.espace.auto.finir_tout(b);
        }
    }
    let _ = InvalidateRect(hwnd, None, false);
    LRESULT(0)
}

pub(crate) unsafe fn bras_index(hwnd: HWND, _msg: u32, _wparam: WPARAM, _lparam: LPARAM) -> LRESULT {
    if let Some(f) = etat_de(hwnd) {
        for a in f.tous().filter(|a| matches!(a.emplacement, Emplacement::Globale { .. })) {
            a.charger(hwnd);
        }
        let _ = InvalidateRect(hwnd, None, false);
    }
    LRESULT(0)
}

pub(crate) unsafe fn bras_git(hwnd: HWND, _msg: u32, _wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let b = Box::from_raw(lparam.0 as *mut (u64, Option<Git>));
    if let Some(f) = etat_de(hwnd) {
        let (n, g) = *b;
        if let Some(a) = f.tous().find(|a| a.possede_git(n)) {
            a.recevoir_git(n, g);
        }
        let _ = InvalidateRect(hwnd, None, false);
    }
    LRESULT(0)
}

pub(crate) unsafe fn bras_fond(hwnd: HWND, _msg: u32, _wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let m = Box::from_raw(lparam.0 as *mut MessageFond);
    if let Some(f) = etat_de(hwnd) {
        if let Some(a) = f.tous().find(|a| a.possede_fond(m.numero)) {
            a.recevoir_fond(*m);
            a.ranger_telechargements(hwnd);
            a.nettoyer_telechargements(hwnd);
        }
        let _ = InvalidateRect(hwnd, None, false);
    }
    LRESULT(0)
}

pub(crate) unsafe fn bras_outil(hwnd: HWND, _msg: u32, _wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let r = Box::from_raw(lparam.0 as *mut Fini);
    if let Some(f) = etat_de(hwnd) {
        if let Some(t) = &r.copier {
            operations::copier_texte(hwnd, t);
        }
        if let Some(c) = &r.lancer {
            systeme::lancer(hwnd, c);
        }
        f.app.annoncer(r.message.clone(), r.erreur);
        sons::jouer(if r.erreur { sons::Son::Erreur } else { sons::Son::Fini });
        let _ = InvalidateRect(hwnd, None, false);
    }
    LRESULT(0)
}

/// Avancement d'une conversion (audio ou images) : la barre d'état seule (la fin arrive par `WM_CONVERSION`, posté après par
/// le même fil)
pub(crate) unsafe fn bras_audio(hwnd: HWND, _msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if let Some(f) = etat_de(hwnd) {
        let (i, total) = ((lparam.0 as usize) >> 16, (lparam.0 as usize) & 0xFFFF);
        let part = if wparam.0 == crate::app::SANS_POURCENTAGE { String::new() } else { format!(" · {} %", wparam.0) };
        f.app.annoncer(format!("CONVERSION · {i} SUR {total}{part} · Ctrl+K « ANNULER » POUR ARRÊTER"), false);
        let _ = InvalidateRect(hwnd, None, false);
    }
    LRESULT(0)
}

/// Téléchargement de ffmpeg : avancement (`lparam` nul), puis fin
pub(crate) unsafe fn bras_ffmpeg(hwnd: HWND, _msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // La boîte est reprise même sans état de fenêtre : elle ne doit pas fuir
    let fin = (lparam.0 != 0).then(|| Box::from_raw(lparam.0 as *mut crate::ffmpeg::Fin));
    if let Some(f) = etat_de(hwnd) {
        match fin {
            Some(fin) => {
                let erreur = fin.erreur;
                f.app.annoncer(fin.message, erreur);
                sons::jouer(if erreur { sons::Son::Erreur } else { sons::Son::Fini });
            }
            // « FERMEZ ENCORE POUR QUITTER » reste lisible : l'avancement reprend ensuite
            None if crate::ffmpeg::question_de_fermeture_affichee() => return LRESULT(0),
            None if wparam.0 >= 100 => f.app.annoncer("VÉRIFICATION ET INSTALLATION DE FFMPEG…", false),
            None => f.app.annoncer(format!("TÉLÉCHARGEMENT DE FFMPEG · {} % · Ctrl+K « ANNULER » POUR ARRÊTER", wparam.0), false),
        }
        let _ = InvalidateRect(hwnd, None, false);
    }
    LRESULT(0)
}

/// Une conversion est finie : fichiers créés sélectionnés, originaux à la Corbeille si demandé et vérifiés, bilan affiché
pub(crate) unsafe fn bras_conversion(hwnd: HWND, _msg: u32, _wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let fin = Box::from_raw(lparam.0 as *mut crate::carte_conversion::FinConversion);
    if let Some(f) = etat_de(hwnd) {
        let erreur = fin.erreur;
        f.app.fin_conversion(hwnd, *fin);
        sons::jouer(if erreur { sons::Son::Erreur } else { sons::Son::Fini });
        let _ = InvalidateRect(hwnd, None, false);
    }
    LRESULT(0)
}

/// Vérifications du NAS de sauvegarde finies (fil) : la copie part, ou l'échec s'affiche (QX2-a)
pub(crate) unsafe fn bras_sauvegarde(hwnd: HWND, _msg: u32, _wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let prete = Box::from_raw(lparam.0 as *mut std::result::Result<(Vec<String>, String), &'static str>);
    if let Some(f) = etat_de(hwnd) {
        f.app.sauvegarde_prete(hwnd, *prete);
        let _ = InvalidateRect(hwnd, None, false);
    }
    LRESULT(0)
}

/// La compression lancée par la palette a fini : message à part de WM_OUTIL, pour qu'une autre tâche (empreinte, OCR…) qui
/// finit pendant ce temps ne passe pas pour la sienne
pub(crate) unsafe fn bras_palette_tache(hwnd: HWND, _msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let r = Box::from_raw(lparam.0 as *mut Fini);
    if let Some(f) = etat_de(hwnd) {
        f.app.annoncer(r.message.clone(), r.erreur);
        if let Some(res) = resume_tache(f, &r, wparam.0 as u64) {
            if let Some(p) = f.palette.as_mut() {
                p.finir(res);
            }
            f.remplir_palette();
        }
        sons::jouer(if r.erreur { sons::Son::Erreur } else { sons::Son::Fini });
        let _ = InvalidateRect(hwnd, None, false);
    }
    LRESULT(0)
}

pub(crate) unsafe fn bras_ocr(hwnd: HWND, _msg: u32, _wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let r = ocr::recevoir(Box::from_raw(lparam.0 as *mut ocr::Resultat));
    if let Some(f) = etat_de(hwnd) {
        texte_lu(hwnd, f, r);
        let _ = InvalidateRect(hwnd, None, false);
    }
    LRESULT(0)
}

pub(crate) unsafe fn bras_vignette(hwnd: HWND, _msg: u32, _wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let b = Box::from_raw(lparam.0 as *mut (String, Option<Image>));
    if let Some(f) = etat_de(hwnd) {
        let (c, img) = *b;
        f.rendu.recevoir_vignette(c, img);
        let _ = InvalidateRect(hwnd, None, false);
    }
    LRESULT(0)
}

pub(crate) unsafe fn bras_galerie(hwnd: HWND, _msg: u32, _wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let b = Box::from_raw(lparam.0 as *mut crate::apercu::PageGalerie);
    if let Some(f) = etat_de(hwnd) {
        let s = *b;
        // Une page dépassée (on a tourné plus vite que le décodage) est ignorée ; une page demandée au-delà de la fin
        // est ramenée dans les bornes par le fil, ce que `g.page >= s.pages` reconnaît
        // Une image rendue à une autre échelle que la dernière demandée (le zoom a bougé depuis) est ignorée aussi
        if let Some(g) = f.galerie.as_mut().filter(|g| g.numero == s.numero && (g.page == s.page || g.page >= s.pages) && s.echelle == g.echelle_demandee) {
            g.echelle = s.echelle;
            g.image = s.image;
            g.page = s.page;
            g.pages = s.pages;
            g.nature = s.nature;
            g.version = g.version.wrapping_add(1);
            g.charge = true;
            let _ = InvalidateRect(hwnd, None, false);
        }
    }
    LRESULT(0)
}

pub(crate) unsafe fn bras_changement(hwnd: HWND, _msg: u32, wparam: WPARAM, _lparam: LPARAM) -> LRESULT {
    if let Some(f) = etat_de(hwnd) {
        for a in f.tous() {
            a.changement(hwnd, wparam.0 as u64);
        }
    }
    LRESULT(0)
}

/// Le fil de l'abonnement au dossier Téléchargements a changé l'état des téléchargements (message posté, sans paramètre :
/// la lecture se fait dans `navigateur`, jamais de disque ici). Pixel et la grille suivent ; une marque NOUVEAU
/// changée repeint la liste, sinon seule la bande des pastilles.
pub(crate) unsafe fn bras_telechargement(hwnd: HWND, _msg: u32, _wparam: WPARAM, _lparam: LPARAM) -> LRESULT {
    if let Some(f) = etat_de(hwnd) {
        regler_activite(hwnd, f);
        if navigateur::marques_modifiees() {
            let _ = InvalidateRect(hwnd, None, false);
        } else {
            invalider_bande(hwnd, f);
        }
    }
    LRESULT(0)
}

pub(crate) unsafe fn bras_arbre(hwnd: HWND, _msg: u32, _wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // SAFETY : la boîte vient de `arbre::lire_en_fond`, qui l'a donnée à ce message et ne la reprend plus
    let r = Box::from_raw(lparam.0 as *mut (String, Vec<(String, String)>));
    arbre::recevoir(r.0, r.1);
    let _ = InvalidateRect(hwnd, None, false);
    LRESULT(0)
}

pub(crate) unsafe fn bras_palette_recherche(hwnd: HWND, _msg: u32, _wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let b = Box::from_raw(lparam.0 as *mut (String, Option<Vec<palette::Trouve>>));
    if let Some(f) = etat_de(hwnd) {
        let (requete, trouves) = *b;
        recevoir_recherche(hwnd, f, requete, trouves);
        let _ = InvalidateRect(hwnd, None, false);
    }
    LRESULT(0)
}

pub(crate) unsafe fn bras_palette_lecture(hwnd: HWND, _msg: u32, _wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let b = Box::from_raw(lparam.0 as *mut assistant::Lecture);
    if let Some(f) = etat_de(hwnd) {
        recevoir_lecture(hwnd, f, *b);
        let _ = InvalidateRect(hwnd, None, false);
    }
    LRESULT(0)
}

pub(crate) unsafe fn bras_progres(hwnd: HWND, _msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if let Some(f) = etat_de(hwnd) {
        // Le numéro d'opération évite que la copie d'un onglet fasse avancer la barre d'un autre
        for a in f.tous() {
            if a.possede(lparam.0 as u64) {
                a.progres(wparam.0);
            }
        }
        // La palette à étapes montre la barre d'avancement de SON opération (numéro), pas celle d'un nettoyage ou d'un rangement
        // de fond : toute la fenêtre est repeinte tant qu'elle attend
        let numero = lparam.0 as u64;
        let de_la_palette = f.apps().any(|a| a.est_palette(numero));
        if let Some(p) = f.palette.as_mut().filter(|p| de_la_palette && p.etape == assistant::Etape::Progression) {
            p.progression = (wparam.0 as f32 / 1000.0).clamp(0.0, 1.0);
            let _ = InvalidateRect(hwnd, None, false);
        } else {
            // Sinon la progression ne change que les pastilles et la barre d'état
            invalider_bande(hwnd, f);
        }
    }
    LRESULT(0)
}

pub(crate) unsafe fn bras_operation_finie(hwnd: HWND, _msg: u32, _wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let b = Box::from_raw(lparam.0 as *mut Bilan);
    if let Some(f) = etat_de(hwnd) {
        // La palette qui attendait cette opération en montre le résultat (lu avant que le bilan ne soit consommé)
        let resultat = resume_fin(f, &b);
        let genre = b.genre;
        // L'entrée d'historique que cette opération a notée en finissant : « Annuler » du résultat défera celle-là
        let mut entree = None;
        if let Some(a) = f.tous().find(|a| a.possede(b.numero)) {
            a.fin_operation(hwnd, *b);
            entree = a.palette_entree.take();
        } else {
            // L'App porteuse a été fermée pendant la copie : la place au plafond se rend ici (QUI4-a)
            crate::app::fin_operation_orpheline(hwnd);
        }
        // Une place vient de se libérer sous le plafond d'opérations : les onglets qui attendaient peuvent partir
        for a in f.tous() {
            a.suivante(hwnd);
        }
        // Une opération de la palette qui attendait dans la file et qui n'est jamais partie (Échap a vidé la file, tout ignoré) :
        // plus rien ne tourne, la palette le dit au lieu de rester en progression
        if resultat.is_none() {
            synchroniser_palette(f);
        }
        if let Some(r) = resultat {
            let r = r.avec_entree(genre, entree);
            if let Some(p) = f.palette.as_mut() {
                p.finir(r);
            }
            f.remplir_palette();
            lectures_palette(hwnd, f);
        }
        let _ = InvalidateRect(hwnd, None, false);
    }
    LRESULT(0)
}

pub(crate) unsafe fn bras_stockage(hwnd: HWND, _msg: u32, _wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let r = Box::from_raw(lparam.0 as *mut std::result::Result<String, String>);
    if let Some(f) = etat_de(hwnd) {
        let en_cours = f.page.formulaire.as_ref().is_some_and(|fo| fo.en_cours);
        if en_cours {
            match *r {
                Ok(adresse) => ajouter_stockage(f, adresse),
                Err(e) => {
                    if let Some(fo) = &mut f.page.formulaire {
                        fo.en_cours = false;
                        fo.erreur = Some(e);
                        fo.forcer = true;
                        fo.focus = page::F_AJOUTER;
                    }
                    sons::jouer(sons::Son::Erreur);
                }
            }
        }
        let _ = InvalidateRect(hwnd, None, false);
    }
    LRESULT(0)
}

/// La session du terminal a écrit ou s'est terminée : on vide ce qu'elle a produit et on redessine seulement si
/// la grille a changé
pub(crate) unsafe fn bras_terminal(hwnd: HWND, _msg: u32, _wparam: WPARAM, _lparam: LPARAM) -> LRESULT {
    if let Some(f) = etat_de(hwnd) {
        // Tous les onglets : un shell en arrière-plan qui écrit doit être vidé aussi (sinon son tube se remplit
        // et il se bloque) ; `fold` plutôt que `any`, qui s'arrêterait au premier changement
        // On ne repeint que si l'onglet affiché a changé, ou si l'étiquette d'un onglet caché a changé (dossier
        // annoncé, shell terminé) : un `cargo build` caché ne doit pas redessiner toute la fenêtre à chaque ligne
        let actif = f.terminal_actif;
        let mut change = false;
        for (i, p) in f.terminaux.iter_mut().enumerate() {
            let avant = (i != actif).then(|| (p.dossier().to_owned(), p.terminal().dossier().map(str::to_owned), p.fini()));
            let mut a_change = p.pomper();
            // T13 : une commande de la palette ou du menu attendait l'invite d'un shell tout juste ouvert
            if p.poser_en_attente(&f.historique_terminal) {
                a_change = true;
            }
            change |= match avant {
                None => a_change,
                Some(a) => a_change && a != (p.dossier().to_owned(), p.terminal().dossier().map(str::to_owned), p.fini()),
            };
        }
        // T4b : un dossier annoncé par un shell, ou un nouveau dossier de la liste (`charger` poste aussi ce message)
        f.synchroniser_terminal(hwnd);
        if change {
            let _ = InvalidateRect(hwnd, None, false);
        }
    }
    LRESULT(0)
}

pub(crate) unsafe fn bras_apercu(hwnd: HWND, _msg: u32, _wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let a = Box::from_raw(lparam.0 as *mut Apercu);
    if let Some(f) = etat_de(hwnd) {
        if a.numero == f.apercu_numero {
            f.apercu = Some(*a);
            f.apercu_demande_le = None;
            // La minuterie de repeinte (délai de grâce, indisponibilité) n'a plus d'objet ; sans demande en attente
            // (`apercu_attente`), c'est elle seule qui tournait : la 70 ms d'une demande suivante reste armée
            if f.apercu_attente.is_none() {
                let _ = KillTimer(hwnd, MINUTERIE_APERCU);
            }
            let _ = InvalidateRect(hwnd, None, false);
        }
    }
    LRESULT(0)
}
