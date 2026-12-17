// Commandes : exécution d'une commande (palette, barre, raccourcis), disponibilité et libellés, verbes du shell.

use crate::*;
use crate::carte_conversion::Sortie;

mod espace_page;
mod etapes;
mod fichiers;
mod menus;
mod reglages_page;

pub(crate) use espace_page::*;
pub(crate) use etapes::*;
pub(crate) use fichiers::*;
pub(crate) use menus::*;
pub(crate) use reglages_page::*;
/// Lance une autre fenêtre SpaceFiles avec ces arguments
/// Renvoie `false` si le lancement a échoué : `ShellExecuteW` signale l'échec par une valeur ≤ 32, pas par une erreur (QFN5-i)
pub(crate) fn lancer_soi(arguments: &str) -> bool {
    let Ok(exe) = std::env::current_exe() else { return false };
    // SAFETY : les deux HSTRING vivent jusqu'à la fin de l'appel ; le retour n'est qu'un code, jamais un handle à libérer
    let r = unsafe { ShellExecuteW(None, None, &HSTRING::from(exe.as_os_str()), &HSTRING::from(arguments), None, SW_SHOWNORMAL) };
    r.0 as isize > 32
}

pub(crate) unsafe fn executer_palette(hwnd: HWND, f: &mut Fenetre) {
    let Some(p) = f.palette.take() else { return };
    let Some(it) = p.items.get(p.choix) else { return };
    // Pixel se plisse (chevrons) à l'instant où la commande part, pendant qu'il revient dans la barre d'état
    f.plisse_depuis = Some(std::time::Instant::now());
    match it.action.clone() {
        palette::Action::Commande(c) => executer(hwnd, f, c),
        palette::Action::Aller(emp) => f.app.naviguer(hwnd, emp),
        // « Créer un nouveau groupe… » : la palette reste ouverte et attend le nom
        palette::Action::NouveauGroupe => {
            let mut p = p;
            p.demander_nom_groupe();
            f.palette = Some(p);
            f.remplir_palette();
        }
        // Ligne d'information (« Tapez le nom ») : Entrée ne ferme pas la palette
        palette::Action::Rien => f.palette = Some(p),
        palette::Action::MettreDansGroupe(nom) => {
            let chemins = if let palette::Mode::Groupe(c) = &p.mode { c.clone() } else { Vec::new() };
            if let Some(nom) = groupes::creer(&nom) {
                let n = groupes::ajouter(&nom, &chemins);
                f.app.annoncer(format!("{nom} · {n} AJOUTE{}", if n > 1 { "S" } else { "" }), false);
                crate::app::toaster(crate::app::phrase_ajoute(n, &nom));
                sons::jouer(sons::Son::Tic);
            }
            rafraichir_groupes(hwnd, f);
        }
        palette::Action::EnregistrerSession(nom) => {
            // Onglets enregistrables, dans l'ordre de la barre : chemin, vue, et s'il est l'onglet actif
            let ordre = f.fond[..f.rang].iter().chain(std::iter::once(&f.app)).chain(&f.fond[f.rang..]);
            let gardes: Vec<(String, Affichage, bool)> = ordre.enumerate().filter_map(|(k, a)| Some((vers_session(&a.emplacement)?, a.affichage, k == f.rang))).collect();
            let onglets: Vec<String> = gardes.iter().map(|g| g.0.clone()).collect();
            let n = onglets.len();
            // Champs facultatifs (N-05, N11) : l'onglet actif, la vue de chaque onglet, le volet d'aperçu, le second panneau
            let mut champs = vec![
                format!("@vues={}", gardes.iter().map(|g| char::from(b'0' + g.1 as u8)).collect::<String>()),
                format!("@apercu={}", u8::from(f.apercu_visible)),
            ];
            if let Some(k) = gardes.iter().position(|g| g.2) {
                champs.push(format!("@actif={k}"));
            }
            if let Some(d) = f.second.as_ref().and_then(|o| o.dossier()) {
                champs.push(format!("@face={d}"));
            }
            let ligne = std::iter::once(nom.clone()).chain(onglets).chain(champs).collect::<Vec<_>>().join("|");
            reglages::modifier(|r| {
                r.sessions.retain(|x| x.split('|').next() != Some(nom.as_str()));
                r.sessions.insert(0, ligne);
            });
            f.app.annoncer(format!("ESPACE « {nom} » ENREGISTRÉ · {n} ONGLET{}", if n > 1 { "S" } else { "" }), false);
            sons::jouer(sons::Son::Tic);
        }
        palette::Action::OuvrirSession(nom) => ouvrir_session(hwnd, f, &nom),
        palette::Action::RenommerEspace(ancien, nouveau) => {
            let mut fait = false;
            reglages::modifier(|r| fait = reglages::renommer_session(&mut r.sessions, &ancien, &nouveau));
            if fait {
                f.app.annoncer(format!("ESPACE « {ancien} » RENOMMÉ EN « {nouveau} »"), false);
            } else {
                f.app.annoncer("ESPACE NON RENOMMÉ : NOM DÉJÀ PRIS OU ESPACE OUBLIÉ, RÉESSAYEZ", true);
            }
        }
        palette::Action::OublierEspace(nom) => {
            reglages::modifier(|r| r.sessions.retain(|x| x.split('|').next() != Some(nom.as_str())));
            f.app.annoncer(format!("ESPACE « {nom} » OUBLIÉ"), false);
        }
        // Lecture et écriture hors du fil d'interface : le dossier peut être sur le réseau
        palette::Action::CreerDepuisModele(parent, nom) => {
            if let Some(d) = crate::modeles::dossier() {
                crate::app::tache(hwnd, move || fini(crate::modeles::creer(&d, &parent, &nom)));
            }
        }
        palette::Action::EnregistrerModele(source, nom) => {
            if let Some(d) = crate::modeles::dossier() {
                f.app.annoncer("LECTURE DU DOSSIER…", false);
                crate::app::tache(hwnd, move || fini(crate::modeles::enregistrer(&d, &source, &nom)));
            }
        }
        palette::Action::Suivre(chemin, filtre) => {
            f.apercu_visible = true;
            f.apercu_numero += 1;
            f.apercu_attente = None;
            f.apercu_demande_le = None;
            f.apercu_demande = Some(chemin.clone());
            f.suivi = Some(crate::suivi::lancer(hwnd, f.apercu_numero, chemin, filtre));
        }
        palette::Action::ArreterSuivi => {
            f.suivi = None;
            f.apercu_demande = None;
            f.app.annoncer("SUIVI ARRÊTÉ", false);
        }
        palette::Action::AllerOnglet(k) => f.aller_onglet(k),
        palette::Action::AllerReglage(cat, rang) => aller_reglage(hwnd, f, cat, rang),
        // Centre d'opérations : l'ordre part, puis la liste est refaite (la palette reste ouverte pour voir l'effet)
        palette::Action::PauseOperation(k) | palette::Action::AnnulerOperation(k) => {
            let arret = matches!(it.action, palette::Action::AnnulerOperation(_));
            if let Some(a) = f.tous().nth(k) {
                if arret {
                    a.annuler_operation();
                } else {
                    a.basculer_pause();
                }
            }
            f.palette = Some(Palette::operations(f.lignes_operations()));
            f.remplir_palette();
        }
        palette::Action::AjouterRegle(ligne) => {
            reglages::modifier(|r| {
                if !r.regles.contains(&ligne) {
                    r.regles.push(ligne);
                }
            });
            f.app.annoncer("RÈGLE AJOUTÉE · PALETTE › RANGER CE DOSSIER POUR APPLIQUER", false);
            sons::jouer(sons::Son::Tic);
        }
        palette::Action::ChoisirGlyphe(dossiers, rang) => {
            glyphes::choisir(&dossiers, rang);
            let n = dossiers.len();
            f.app.annoncer(match rang {
                Some(k) => format!("GLYPH {} · {n} DOSSIER{}", glyphes::MOTIFS[k].0, if n > 1 { "S" } else { "" }),
                None => "GLYPH ENLEVÉ".to_string(),
            }, false);
            sons::jouer(sons::Son::Tic);
        }
        palette::Action::EnregistrerNote(dossier, texte) => {
            reglages::noter_dossier(&dossier, &texte);
            let note = reglages::note_du_dossier(&dossier);
            for a in f.tous() {
                if a.emplacement == Emplacement::Dossier(dossier.clone()) {
                    a.note = note.clone();
                }
            }
            sons::jouer(sons::Son::Tic);
        }
        palette::Action::RenommerGroupe(ancien, nouveau) => {
            if let Some(n) = groupes::renommer(&ancien, &nouveau) {
                for a in f.tous() {
                    if a.emplacement == Emplacement::Groupe(ancien.clone()) {
                        a.emplacement = Emplacement::Groupe(n.clone());
                    }
                }
            }
            rafraichir_groupes(hwnd, f);
        }
        // T13 : `>commande` : posée sur la ligne du terminal, jamais lancée (D-T9)
        palette::Action::ExecuterTerminal(modele) => poser_dans_terminal(hwnd, f, &modele),
        palette::Action::VerifierEmpreinte(chemin, nom, attendue) => f.app.verifier_empreinte(hwnd, chemin, nom, attendue),
        palette::Action::SelectionnerMotif(motif) => f.app.selectionner_motif(&motif),
        // N29 : la création peut attendre un disque, elle part dans un fil de fond
        palette::Action::CreerLien(sorte, cible, lien) => crate::app::tache(hwnd, move || {
            fini(crate::liens::creer(sorte, &cible, &lien).map(|()| format!("{} CRÉÉ : {}", sorte.nom(), crate::dossier::nom_affiche(&lien).to_uppercase())))
        }),
        // Les actions d'étape (élément, commande, destination…) passent par `Palette::entrer`, jamais par ici
        _ => {}
    }
}

/// Le plateau (Z10) est un groupe ordinaire de ce nom : zone de passage où l'on pose des éléments de plusieurs dossiers
pub(crate) const PLATEAU: &str = "PLATEAU";

/// Ouvre ou ferme le panneau terminal. Ouvrir lance un vrai shell (PowerShell, ConPTY) dans le dossier courant ;
/// fermer le détruit, donc tue la session : aucun shell ne tourne tant que le panneau est fermé.
/// L'ouverture dans Windows Terminal reste une action séparée du panneau.
pub(crate) unsafe fn basculer_terminal(hwnd: HWND, f: &mut Fenetre) {
    // T11 : aucune session en Simple, quel que soit le chemin d'entrée (raccourci, bouton, palette, `--terminal`)
    if !crate::profil::terminal_permis(crate::profil::actuel()) {
        f.app.annoncer("TERMINAL : MODE EXPERT SEULEMENT (CTRL+MAJ+E)", true);
        return;
    }
    if !f.terminaux.is_empty() {
        f.fermer_terminal_pour_de_bon();
        return;
    }
    // T18 : la première ouverture depuis le lancement rouvre les onglets de la dernière session (dossiers seulement : des
    // shells neufs, aucune commande rejouée) ; sans session utilisable, un onglet dans le dossier courant comme avant
    let sauvee = f.session_terminal_a_rouvrir();
    if !sauvee.dossiers.is_empty() {
        let (colonnes, lignes) = f.dimensions_terminal(hwnd);
        for d in &sauvee.dossiers {
            let p = crate::terminal::panneau::Panneau::ouvrir(crate::terminal::session::Shell::PowerShell, d, colonnes, lignes, notifier_terminal(hwnd));
            if !f.ajouter_onglet_terminal(p) {
                break;
            }
        }
        if !f.terminaux.is_empty() {
            let rang = sauvee.actif.min(f.terminaux.len() - 1);
            f.choisir_onglet_terminal(rang);
            annoncer_onglets_ecartes(f);
            return;
        }
    }
    nouvel_onglet_terminal(hwnd, f);
    annoncer_onglets_ecartes(f);
}

/// Dit dans la barre d'état combien d'onglets réseau de la session sauvée n'ont pas été rouverts (sans réponse à temps)
fn annoncer_onglets_ecartes(f: &mut Fenetre) {
    if f.terminal_ecartes > 0 {
        let n = f.terminal_ecartes;
        f.app.annoncer(&format!("{n} ONGLET{} RÉSEAU NON ROUVERT{} (SESSION CONSERVÉE)", if n > 1 { "S" } else { "" }, if n > 1 { "S" } else { "" }), true);
    }
}

/// T4a : ouvre un onglet de terminal de plus (un autre shell PowerShell dans le dossier courant) et l'affiche. Le premier
/// onglet ouvre le panneau. Refusé, avec un message, quand l'en-tête n'a plus de place ou que le maximum est atteint.
pub(crate) unsafe fn nouvel_onglet_terminal(hwnd: HWND, f: &mut Fenetre) {
    if !f.terminaux.is_empty() && !f.terminal_peut_ajouter(hwnd) {
        f.app.annoncer("TROP D'ONGLETS", true);
        return;
    }
    match f.app.dossier_ici() {
        Some(dossier) => {
            let (colonnes, lignes) = f.dimensions_terminal(hwnd);
            let p = crate::terminal::panneau::Panneau::ouvrir(crate::terminal::session::Shell::PowerShell, &dossier, colonnes, lignes, notifier_terminal(hwnd));
            f.ajouter_onglet_terminal(p);
        }
        None => f.app.annoncer("PAS DE DOSSIER ICI", true),
    }
}

/// T13 : pose sur la ligne du terminal la commande `modele` (palette `>`, ou « EXÉCUTER DANS LE TERMINAL » du menu d'un
/// fichier), `{fichier}` remplacé par les éléments choisis et cité selon le shell visé (`terminal::relais`). Rien n'est lancé
/// (D-T9) : l'auteur relit puis valide par Entrée. Sans terminal, un onglet s'ouvre et la ligne attend son invite.
pub(crate) unsafe fn poser_dans_terminal(hwnd: HWND, f: &mut Fenetre, modele: &str) {
    if !crate::profil::terminal_permis(crate::profil::actuel()) {
        f.app.annoncer("TERMINAL : MODE EXPERT SEULEMENT (CTRL+MAJ+E)", true);
        return;
    }
    let ligne = match crate::terminal::relais::preparer(modele, &f.app.chemins_choisis()) {
        Ok(l) => l,
        Err(refus) => {
            f.app.annoncer(refus.message(), true);
            return;
        }
    };
    f.charger_historique_terminal();
    if f.terminaux.is_empty() {
        nouvel_onglet_terminal(hwnd, f);
        if f.terminaux.is_empty() {
            return;
        }
    } else {
        // Le journal affiché ou le clavier à l'explorateur : l'onglet shell actif reprend la place et le clavier
        let actif = f.terminal_actif;
        f.choisir_onglet_terminal(actif);
        f.terminal_focus = true;
    }
    let actif = f.terminal_actif;
    let posee = match f.terminaux.get_mut(actif) {
        Some(p) => p.poser_quand_prete(&ligne, &f.historique_terminal),
        None => return,
    };
    f.app.annoncer(if posee { "COMMANDE POSÉE · ENTRÉE POUR LANCER" } else { "COMMANDE POSÉE À LA PROCHAINE INVITE" }, false);
    let _ = InvalidateRect(hwnd, None, false);
}

/// « Ouvrir dans Windows Terminal » depuis le panneau : ouvre le vrai terminal dans le dossier courant.
pub(crate) fn terminal_externe(f: &mut Fenetre) {
    match f.app.dossier_ici() {
        Some(d) if outils::terminal(&d) => {
            f.app.annoncer("TERMINAL OUVERT ICI", false);
            crate::app::toaster("Terminal ouvert ici");
        }
        Some(_) => f.app.annoncer("LE TERMINAL NE DÉMARRE PAS : VÉRIFIEZ QUE POWERSHELL EST PRÉSENT", true),
        None => f.app.annoncer("PAS DE DOSSIER ICI", true),
    }
}

/// Suppr, menu et barre : à la Corbeille. Dans la vue des orphelins (N1), la carte de confirmation passe d'abord.
pub(crate) fn supprimer(hwnd: HWND, f: &mut Fenetre) {
    if !matches!(f.app.emplacement, Emplacement::Orphelins(_)) {
        f.app.supprimer(hwnd, false);
    } else if let Some(sujet) = f.app.sujet_suppression_definitive() {
        f.palette = Some(crate::palette::Palette::mise_a_la_corbeille(sujet));
        f.remplir_palette();
    }
}

/// L'élément unique choisi et son chemin sur le PC, avec « c'est un dossier »
fn element_choisi(f: &Fenetre) -> Option<(String, bool)> {
    let e = f.app.selection.filter(|_| f.app.marques.len() <= 1).and_then(|i| f.app.entrees.get(i))?;
    Some((f.app.chemin_de(e)?, e.est_conteneur()))
}

/// Ouvre la palette sur un constat en cours
fn ouvrir_constat(f: &mut Fenetre, d: crate::constat::Demande) {
    f.palette = Some(Palette::demande(palette::Mode::Constat(d), ""));
    f.remplir_palette();
}

/// Résultat d'un travail de fond sur les modèles, tel que la barre d'état l'attend
fn fini(r: std::result::Result<String, String>) -> crate::app::Fini {
    let (message, erreur) = match r {
        Ok(m) => (m, false),
        Err(m) => (m, true),
    };
    crate::app::Fini { message, erreur, copier: None, lancer: None }
}

/// Exécute une commande (palette ou raccourci)
pub(crate) unsafe fn executer(hwnd: HWND, f: &mut Fenetre, c: Commande) {
    // Sauvegarde NAS et MTP : fermés tant que `experimental` est faux, même par un raccourci choisi dans les réglages
    if !crate::profil::commande_visible(crate::profil::actuel(), c) {
        f.app.annoncer("FONCTION DU MODE EXPERT : CTRL+MAJ+E POUR Y PASSER", true);
        return;
    }
    if !palette::commande_permise(reglages::experimental(), c) {
        f.app.annoncer(reglages::MESSAGE_EXPERIMENTAL, true);
        return;
    }
    let mut echec = false;
    match c {
        Commande::NouvelOnglet => {
            let emp = f.app.emplacement.clone();
            f.nouvel_onglet(hwnd, emp);
        }
        Commande::FermerOnglet => {
            let k = f.rang;
            f.fermer_onglet(hwnd, k);
        }
        Commande::RouvrirOnglet => f.rouvrir_onglet(hwnd),
        Commande::Reglages => ouvrir_reglages(hwnd, f),
        Commande::Espace => ouvrir_espace(hwnd, f),
        Commande::PageSante(k) => ouvrir_page_sante(hwnd, f, k),
        Commande::Terminal => basculer_terminal(hwnd, f),
        Commande::VsCode => {
            // Le fichier choisi s'il y en a un, sinon le dossier
            let cible = f.app.selection.and_then(|i| f.app.entrees.get(i)).filter(|e| !e.est_conteneur() && f.app.marques.len() == 1).and_then(|e| f.app.chemin_de(e));
            match cible.or_else(|| f.app.dossier_ici()) {
                Some(d) if outils::vscode(&d) => {
                    f.app.annoncer("OUVERT DANS VS CODE", false);
                    crate::app::toaster("Ouvert dans VS Code");
                }
                Some(_) => f.app.annoncer("VS CODE INTROUVABLE (COMMANDE « code »)", true),
                None => f.app.annoncer("PAS DE DOSSIER ICI", true),
            }
        }
        Commande::CheminWsl => f.app.copier_chemin_format(hwnd, true),
        Commande::CheminUnix => f.app.copier_chemin_format(hwnd, false),
        Commande::CopierChemin => f.app.copier_chemin(hwnd),
        Commande::Sha256 => f.app.empreinte(hwnd),
        Commande::CheminUrl => f.app.copier_chemin_converti(hwnd, false),
        Commande::CheminUnc => f.app.copier_chemin_converti(hwnd, true),
        Commande::VerifierEmpreinte => {
            let cible = f.app.selection.and_then(|i| f.app.entrees.get(i)).filter(|e| matches!(e.genre, crate::dossier::Genre::Fichier)).and_then(|e| Some((f.app.chemin_de(e)?, e.nom.to_string())));
            match cible {
                Some((chemin, nom)) => {
                    let presse = operations::lire_texte(hwnd);
                    f.palette = Some(Palette::empreinte(chemin, nom, presse.as_deref()));
                    f.remplir_palette();
                }
                None => f.app.annoncer("CHOISISSEZ UN FICHIER", true),
            }
        }
        Commande::SelectionMotif if f.app.entrees.is_empty() => f.app.annoncer("RIEN À SÉLECTIONNER ICI : OUVREZ UN DOSSIER REMPLI", true),
        Commande::SelectionMotif => {
            f.palette = Some(Palette::motif(f.app.entrees.iter().map(|e| e.nom.to_string()).collect()));
            f.remplir_palette();
        }
        Commande::OuvrirIci(p) => match f.app.dossier_a_ouvrir() {
            Some(d) if crate::idees::ouvrir(p, &d) => f.app.annoncer(format!("{} OUVERT ICI", p.nom()), false),
            Some(_) => f.app.annoncer(format!("{} NE DÉMARRE PAS : VÉRIFIEZ QU'IL EST INSTALLÉ", p.nom()), true),
            None => f.app.annoncer("PAS DE DOSSIER ICI : OUVREZ UN DOSSIER DU PC", true),
        },
        Commande::Debloquer => f.app.debloquer(),
        Commande::QuiUtilise => f.app.qui_utilise(hwnd),
        Commande::CreerDepuisModele => match (f.app.dossier().map(str::to_string), crate::modeles::dossier()) {
            (Some(ici), Some(d)) => {
                f.palette = Some(Palette::demande(palette::Mode::Modeles(ici, crate::modeles::noms(&d)), ""));
                f.remplir_palette();
            }
            _ => f.app.annoncer("OUVREZ UN DOSSIER DU PC POUR Y CRÉER UN DOSSIER DEPUIS UN MODÈLE", true),
        },
        Commande::EnregistrerModele => match (f.app.dossier_a_ouvrir(), crate::modeles::dossier()) {
            (Some(source), Some(d)) => {
                let nom = dossier::nom_affiche(&source);
                f.palette = Some(Palette::demande(palette::Mode::NouveauModele(source, crate::modeles::noms(&d)), &nom));
                f.remplir_palette();
            }
            _ => f.app.annoncer("CHOISISSEZ OU OUVREZ UN DOSSIER DU PC", true),
        },
        Commande::SuivreJournal => {
            let choisi = f.app.selection.and_then(|i| f.app.entrees.get(i)).filter(|e| matches!(e.genre, crate::dossier::Genre::Fichier));
            // Un fichier en ligne seulement serait téléchargé en entier pour être lu ; un dossier non fiable n'est pas lu
            let cible = choisi.filter(|e| e.nuage == crate::dossier::Nuage::Aucun).and_then(|e| f.app.chemin_de(e));
            match cible {
                Some(c) if !reglages::non_fiable(crate::dossier::dossier_de(&c)) => {
                    let en_cours = f.suivi.as_ref().filter(|s| s.chemin == c);
                    let filtre = en_cours.map(|s| s.filtre.clone()).unwrap_or_default();
                    let actif = en_cours.is_some();
                    f.palette = Some(Palette::demande(palette::Mode::Suivi(c, actif), &filtre));
                    f.remplir_palette();
                }
                Some(_) => f.app.annoncer("DOSSIER NON FIABLE : SES FICHIERS NE SONT PAS LUS", true),
                None => f.app.annoncer("CHOISISSEZ UN FICHIER PRÉSENT SUR LE PC", true),
            }
        }
        // N29 : voir et créer des liens ; la lecture part dans un fil de fond
        Commande::VoirLiens => match element_choisi(f) {
            Some((chemin, _)) => ouvrir_constat(f, crate::constat::lancer(hwnd.0 as isize, "LIENS DE L'ÉLÉMENT", move |_| crate::liens::constat(&chemin))),
            None => f.app.annoncer("CHOISISSEZ UN SEUL ÉLÉMENT DU PC", true),
        },
        Commande::CreerLien => match element_choisi(f) {
            Some((chemin, dossier)) => {
                let ici = f.app.dossier().map_or_else(|| crate::dossier::dossier_de(&chemin).to_string(), str::to_string);
                let nom = crate::liens::nom_propose(&chemin, dossier);
                f.palette = Some(Palette::demande(palette::Mode::Lien(chemin, dossier, ici), &nom));
                f.remplir_palette();
            }
            None => f.app.annoncer("CHOISISSEZ UN SEUL ÉLÉMENT DU PC", true),
        },
        // N5 : lecture seule, fermer la palette annule le parcours
        Commande::DroitsEcriture => match f.app.dossier().map(str::to_string) {
            Some(d) => ouvrir_constat(f, crate::constat::lancer(hwnd.0 as isize, "OÙ « TOUT LE MONDE » PEUT ÉCRIRE", move |annule| crate::droits::constat(&d, annule))),
            None => f.app.annoncer("OUVREZ UN DOSSIER DU PC POUR EN LIRE LES DROITS", true),
        },
        Commande::Partages => ouvrir_constat(f, crate::constat::lancer(hwnd.0 as isize, "PARTAGES DE CE PC ET SESSIONS ENTRANTES", |_| crate::partages::constat())),
        Commande::Aide => ouvrir_aide(hwnd, f),
        Commande::ChercherReglage => chercher_reglage(f),
        Commande::Journal => {
            f.palette = Some(Palette::journal(crate::journal::dernieres_traces(30)));
            f.remplir_palette();
        }
        // N53 : écrit et ouvert dans un fil de fond ; la barre d'état reçoit le résultat par `WM_RAPPORT`
        Commande::DossierProbleme => crate::diagnostic::lancer(hwnd.0 as isize),
        Commande::Operations => {
            f.palette = Some(Palette::operations(f.lignes_operations()));
            f.remplir_palette();
        }
        // « CONVERTIR EN … » ouvre la carte ; rien n'est écrit avant Entrée
        Commande::ImageJpg => f.carte_conv = f.app.ouvrir_conversion(Sortie::Image(images::Traitement::Jpg)),
        Commande::ImagePng => f.carte_conv = f.app.ouvrir_conversion(Sortie::Image(images::Traitement::Png)),
        Commande::ImageVers(k) => f.carte_conv = f.app.ouvrir_conversion(Sortie::Image(images::Traitement::Vers(k))),
        Commande::AudioVers(k) => f.carte_conv = f.app.ouvrir_conversion(Sortie::Audio(k)),
        Commande::MediaVers(k) => f.carte_conv = f.app.ouvrir_conversion(Sortie::Media(k)),
        Commande::Document(d) => f.carte_conv = f.app.ouvrir_conversion(Sortie::Document(d)),
        Commande::ImageReduire => f.app.traiter_images(hwnd, images::Traitement::Reduire(1920)),
        Commande::ImageSansMeta => f.app.traiter_images(hwnd, images::Traitement::SansMeta),
        // Rien n'est téléchargé ni supprimé avant le choix explicite dans la carte
        Commande::FfmpegTelecharger => f.carte_conv = Some(crate::carte_conversion::Carte::nouvelle(Sortie::Ffmpeg(crate::ffmpeg::Action::Telecharger), Vec::new())),
        Commande::FfmpegSupprimer => f.carte_conv = Some(crate::carte_conversion::Carte::nouvelle(Sortie::Ffmpeg(crate::ffmpeg::Action::Supprimer), Vec::new())),
        Commande::FfmpegAnnuler => {
            if crate::ffmpeg::annuler() {
                f.app.annoncer("ANNULATION DU TÉLÉCHARGEMENT…", false);
            } else {
                f.app.annoncer("AUCUN TÉLÉCHARGEMENT EN COURS", true);
            }
        }
        Commande::AudioAnnuler => {
            if audio::annuler() {
                f.app.annoncer("ANNULATION DE LA CONVERSION…", false);
            } else {
                f.app.annoncer("AUCUNE CONVERSION EN COURS", true);
            }
        }
        Commande::Zip => f.app.compresser(hwnd, "zip"),
        Commande::SeptZip => f.app.compresser(hwnd, "7z"),
        Commande::Extraire => f.app.extraire(hwnd),
        Commande::RenommerLot => ouvrir_lot(f),
        Commande::Epingler => f.epingler(),
        Commande::BaliseRouge => f.app.baliser(Some(Balise::Rouge)),
        Commande::BaliseBlanche => f.app.baliser(Some(Balise::Blanc)),
        Commande::BaliseGrise => f.app.baliser(Some(Balise::Gris)),
        Commande::SansBalise => f.app.baliser(None),
        Commande::Etiquette1 => f.app.etiqueter(1),
        Commande::Etiquette2 => f.app.etiqueter(2),
        Commande::Etiquette3 => f.app.etiqueter(3),
        Commande::VueListe => {
            f.app.choisir_vue(hwnd, Affichage::Liste);
            if f.app.tailles {
                f.app.basculer_tailles(hwnd);
            }
        }
        Commande::VueGrille => f.app.choisir_vue(hwnd, Affichage::Grille),
        Commande::VueColonnes => f.app.choisir_vue(hwnd, Affichage::Colonnes),
        Commande::VueTailles => {
            // Les tailles se lisent dans la liste
            if !f.app.tailles {
                f.app.changer_affichage(hwnd, Affichage::Liste);
            }
            f.app.basculer_tailles(hwnd);
        }
        Commande::Couper => f.app.copier(hwnd, true),
        Commande::Copier => f.app.copier(hwnd, false),
        Commande::Coller => f.app.coller(hwnd),
        Commande::Renommer => {
            if f.app.choisis().len() > 1 {
                ouvrir_lot(f);
            } else {
                f.app.commencer_renommage();
            }
        }
        Commande::Supprimer => supprimer(hwnd, f),
        Commande::Orphelins => match f.app.dossier().map(str::to_string) {
            Some(d) => match crate::orphelins::refus(&d) {
                Some(m) => f.app.annoncer(m, true),
                None => f.app.naviguer(hwnd, Emplacement::Orphelins(d)),
            },
            None => f.app.annoncer("OUVREZ UN DOSSIER DU PC POUR Y CHERCHER LES ORPHELINS", true),
        },
        Commande::Ouvrir => {
            if let Some(i) = f.app.selection {
                f.app.ouvrir(hwnd, i);
            }
        }
        Commande::OuvrirOnglet => {
            if let Some(ch) = f.app.selection.and_then(|i| f.app.chemin_cible(Cible::Ligne(i))) {
                f.nouvel_onglet(hwnd, Emplacement::dossier(&ch));
            }
        }
        Commande::Melanger => f.app.basculer_melange(),
        Commande::Historique => basculer_historique(hwnd, f),
        Commande::Comparer => comparer_panneaux(hwnd, f, false),
        Commande::Synchroniser => comparer_panneaux(hwnd, f, true),
        Commande::EnregistrerSession => {
            let n = f.emplacements().iter().filter_map(vers_session).count();
            if n == 0 {
                f.app.annoncer("AUCUN ONGLET À ENREGISTRER : OUVREZ UN DOSSIER", true);
            } else {
                f.palette = Some(Palette::session(n));
                f.remplir_palette();
            }
        }
        Commande::Sessions => menu_sessions(hwnd, f),
        Commande::Note => ouvrir_note(f),
        Commande::RegleRangement => {
            f.palette = Some(Palette::regle());
            f.remplir_palette();
        }
        Commande::Ranger => f.app.ranger_ici(hwnd),
        Commande::Ejecter => {
            // Le disque du dossier ouvert s'il est amovible, sinon le premier amovible du volet
            let racines = f.app.disques.iter().filter_map(|d| match &d.genre {
                dossier::Genre::Disque { racine, .. } => Some(racine.clone()),
                _ => None,
            });
            let ici = f.app.dossier().map(str::to_string).filter(|d| operations::amovible(d));
            let Some(racine) = ici.or_else(|| racines.into_iter().find(|r| operations::amovible(r))) else {
                f.app.annoncer("AUCUN DISQUE AMOVIBLE À ÉJECTER", true);
                return;
            };
            let Some(lettre) = outils::lettre_lecteur(&racine) else { return };
            // Nos propres onglets tiennent le disque (surveillance du dossier) : ils le quittent d'abord
            let accueil = std::env::var("USERPROFILE").unwrap_or_else(|_| "C:\\".into());
            for a in f.tous() {
                if a.dossier().and_then(outils::lettre_lecteur) == Some(lettre) {
                    a.naviguer(hwnd, Emplacement::dossier(&accueil));
                }
            }
            app::tache(hwnd, move || match outils::ejecter(lettre) {
                Ok(()) => app::Fini { message: format!("{lettre}: ÉJECTÉ : TU PEUX LE RETIRER"), erreur: false, copier: None, lancer: None },
                Err(m) => app::Fini { message: m, erreur: true, copier: None, lancer: None },
            });
        }
        Commande::NonFiable => {
            let Emplacement::Dossier(d) = f.app.emplacement.clone() else {
                f.app.annoncer("NON FIABLE : OUVRIR UN DOSSIER", true);
                return;
            };
            let exact = reglages::actuels().non_fiables.iter().any(|x| x.eq_ignore_ascii_case(&d));
            if !exact && reglages::non_fiable(&d) {
                f.app.annoncer("DÉJÀ NON FIABLE : UN DOSSIER PARENT L'EST", false);
                return;
            }
            reglages::modifier(|r| {
                if exact {
                    r.non_fiables.retain(|x| !x.eq_ignore_ascii_case(&d));
                } else {
                    r.non_fiables.push(d.clone());
                }
            });
            // L'aperçu déjà affiché est refait (ou remplacé par l'avis) sans attendre un changement de sélection
            f.apercu_demande = None;
            f.app.actualiser(hwnd);
            f.app.annoncer(if exact { "DOSSIER REDEVENU FIABLE" } else { "DOSSIER NON FIABLE : PAS D'APERÇU, DE VIGNETTES, DE PROPRIÉTÉS NI DE GIT" }, false);
        }
        Commande::Arbre => basculer_arbre(f),
        Commande::Essentiel => {
            let oui = !app::ESSENTIEL.load(Ordering::Relaxed);
            app::ESSENTIEL.store(oui, Ordering::Relaxed);
            for a in f.tous() {
                a.rebatir_garder();
            }
            f.app.annoncer(if oui { "MODE ESSENTIEL · 7 DERNIERS JOURS ET ÉPINGLES · F9 POUR TOUT REVOIR" } else { "MODE ESSENTIEL COUPÉ" }, false);
            sons::jouer(sons::Son::Tic);
        }
        Commande::GlyphDossier => {
            let mut dossiers: Vec<String> = f.app.chemins_choisis().into_iter().filter(|c| operations::est_dossier(c)).collect();
            if dossiers.is_empty() {
                dossiers.extend(f.app.dossier().map(str::to_string));
            }
            if dossiers.is_empty() {
                f.app.annoncer("GLYPH : CHOISIR UN DOSSIER", true);
            } else {
                f.palette = Some(Palette::glyphe(dossiers));
                f.remplir_palette();
            }
        }
        Commande::ViderCorbeille => vider_corbeille(hwnd, f),
        Commande::LignesDossier => {
            let Some(d) = f.app.dossier().map(str::to_string) else {
                f.app.annoncer("TAILLE DES LIGNES : OUVRIR UN DOSSIER", true);
                return;
            };
            let k = if reglages::lignes_confort() { 0 } else { 1 };
            reglages::memoriser_disposition(&d, reglages::COLONNES.load(Ordering::Relaxed), k);
            f.app.annoncer(format!("LIGNES {} DANS CE DOSSIER", reglages::TAILLES_LIGNES[k as usize]), false);
        }
        Commande::DossierParDefaut => {
            if let Some(d) = f.app.dossier().map(str::to_string) {
                reglages::oublier_disposition(&d);
                f.app.annoncer("CE DOSSIER REPREND LES COLONNES ET LES LIGNES PAR DÉFAUT", false);
            }
        }
        Commande::VoirPanneau => f.app.naviguer(hwnd, Emplacement::Panneau),
        Commande::AjouterPlateau => {
            let chemins = if f.app.sans_fichiers() { Vec::new() } else { f.app.chemins_choisis() };
            if chemins.is_empty() {
                f.app.annoncer("CHOISISSEZ D'ABORD DES ÉLÉMENTS", true);
            } else if let Some(nom) = groupes::creer(PLATEAU) {
                let n = groupes::ajouter(&nom, &chemins);
                f.rafraichir_lieux();
                f.app.annoncer(format!("{n} AJOUTE{} AU PLATEAU · {} EN TOUT", if n > 1 { "S" } else { "" }, groupes::membres(&nom).len()), false);
            }
        }
        Commande::ComparerTextes => comparer_textes(hwnd, f),
        Commande::ExporterEcarts => exporter_ecarts(hwnd, f, false),
        Commande::ExporterEcartsCsv => exporter_ecarts(hwnd, f, true),
        Commande::ArracherOnglet => match (&f.app.emplacement, f.nb_onglets() > 1) {
            (Emplacement::Dossier(c), true) => {
                // `argument_cite` double la barre finale : `C:\` ne devient pas `C:` (répertoire courant du lecteur)
                // L'onglet n'est fermé que si la nouvelle fenêtre est partie : sinon il disparaîtrait sans être rouvert nulle part
                if lancer_soi(&crate::outils::argument_cite(c)) {
                    let k = f.rang;
                    f.fermer_onglet(hwnd, k);
                } else {
                    f.app.annoncer("IMPOSSIBLE DE LANCER UNE NOUVELLE FENÊTRE", true);
                    echec = true;
                }
            }
            (_, false) => f.app.annoncer("IL N'Y A QU'UN ONGLET", true),
            _ => f.app.annoncer("SEUL UN DOSSIER SE DÉTACHÉ", true),
        },
        Commande::RattacherFenetre => {
            let dossiers: Vec<String> = f.emplacements().into_iter().filter_map(|e| if let Emplacement::Dossier(c) = e { Some(c) } else { None }).collect();
            if dossiers.is_empty() {
                f.app.annoncer("AUCUN DOSSIER À ENVOYER", true);
            } else if envoyer_onglets(hwnd, &dossiers) {
                let _ = PostMessageW(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0));
            } else {
                f.app.annoncer("AUCUNE AUTRE FENÊTRE SPACEFILES OUVERTE · OUVREZ-EN UNE PUIS RÉESSAYEZ", true);
            }
        }
        Commande::SauvegardeDestination => {
            if let Some(d) = systeme::choisir(hwnd, true) {
                reglages::modifier(|r| r.sauvegarde_dest = d.clone());
                f.app.annoncer(format!("DESTINATION DE SAUVEGARDE : {}", d.to_uppercase()), false);
            }
        }
        Commande::SauvegardeAjouter => match &f.app.emplacement {
            Emplacement::Dossier(c) => {
                let c = c.clone();
                reglages::modifier(|r| {
                    if !r.sauvegarde.contains(&c) {
                        r.sauvegarde.push(c.clone());
                    }
                });
                f.app.annoncer(format!("{} DOSSIER(S) DANS LA LISTE DE SAUVEGARDE", reglages::actuels().sauvegarde.len()), false);
            }
            _ => f.app.annoncer("OUVREZ UN DOSSIER POUR L'AJOUTER", true),
        },
        Commande::SauvegardeVider => {
            reglages::modifier(|r| r.sauvegarde.clear());
            f.app.annoncer("LISTE DE SAUVEGARDE VIDÉE", false);
        }
        Commande::LireTexteImage => lire_texte_image(hwnd, f),
        Commande::ListerTelephones => match mtp::appareils() {
            Ok(n) if n.is_empty() => f.app.annoncer("AUCUN TÉLÉPHONE OU APPAREIL MTP BRANCHE", false),
            Ok(n) => f.app.annoncer(format!("APPAREILS : {}", n.join(" · ").to_uppercase()), false),
            Err(e) => f.app.annoncer(e, true),
        },
        Commande::SauvegardeLancer => f.app.sauvegarder(hwnd),
        Commande::ActiverRapportsPlantage => espace::rapport::lancer_rapports_plantage(hwnd, true),
        Commande::DesactiverRapportsPlantage => espace::rapport::lancer_rapports_plantage(hwnd, false),
        Commande::ModeCapture => {
            let actif = !reglages::MODE_CAPTURE.fetch_xor(true, std::sync::atomic::Ordering::Relaxed);
            f.app.annoncer(if actif { "MODE CAPTURE : NOMS CHOISIS MASQUÉS" } else { "MODE CAPTURE ARRÊTÉ" }, false);
        }
        Commande::EpinglerAccesRapide => {
            let dossiers = reglages::actuels().epingles;
            // Le verbe Shell attend parfois un dossier réseau ou une extension lente : sur un fil de fond, le bilan revient par `tache` (ZR-05)
            f.app.annoncer("ÉPINGLAGE À L'ACCÈS RAPIDE EN COURS", false);
            app::tache(hwnd, move || {
                let n = systeme::epingler_acces_rapide(&dossiers);
                app::Fini { message: format!("{n} DOSSIER(S) ÉPINGLÉ(S) À L'ACCÈS RAPIDE DE WINDOWS"), erreur: n == 0 && !dossiers.is_empty(), copier: None, lancer: None }
            });
        }
        Commande::OuvrirJournalOperations => match journal::fichier_operations().filter(|p| p.exists()) {
            Some(p) => systeme::lancer(hwnd, &p.to_string_lossy()),
            None => f.app.annoncer("AUCUNE OPÉRATION JOURNALISÉE POUR L'INSTANT", false),
        },
        Commande::VoirPlateau =>f.app.naviguer(hwnd, Emplacement::Groupe(PLATEAU.into())),
        Commande::DeposerPlateau => f.app.deposer_plateau(hwnd, false),
        Commande::DeplacerPlateau => f.app.deposer_plateau(hwnd, true),
        Commande::ViderPlateau => {
            groupes::supprimer(PLATEAU);
            f.rafraichir_lieux();
            f.app.annoncer("PLATEAU VIDE (LES FICHIERS NE SONT PAS TOUCHES)", false);
        }
        Commande::VoirCorbeille => f.app.naviguer(hwnd, Emplacement::Corbeille),
        Commande::Restaurer => {
            if f.app.emplacement != Emplacement::Corbeille {
                f.app.annoncer("RESTAURER : OUVRIR D'ABORD LA CORBEILLE", true);
                return;
            }
            let origines: Vec<String> = f.app.choisis().into_iter().filter_map(|i| f.app.entrees.get(i)).filter_map(|e| Some(dossier::joindre(e.parent.as_deref()?, &e.nom))).collect();
            if origines.is_empty() {
                f.app.annoncer("CHOISISSEZ CE QU'IL FAUT RESTAURER", true);
                return;
            }
            let (mut faits, mut erreur) = (0, None);
            for o in &origines {
                match corbeille::restaurer(o) {
                    Ok(()) => faits += 1,
                    Err(m) => erreur = Some(m),
                }
            }
            f.app.actualiser(hwnd);
            let s = if faits > 1 { "S" } else { "" };
            f.app.annoncer(erreur.map_or(format!("{faits} ÉLÉMENT{s} RESTAURÉ{s}"), |m| format!("{faits} RESTAURÉ · {m}")), faits == 0);
        }
        Commande::PoidsSonore => {
            reglages::modifier(|r| r.poids_sonore = !r.poids_sonore);
            let oui = reglages::actuels().poids_sonore;
            f.app.annoncer(if oui { "POIDS SONORE : UN TIC AU SURVOL DES DOSSIERS" } else { "POIDS SONORE COUPÉ" }, false);
        }
        Commande::PartageProche => partage_proche(hwnd, f),
        Commande::Chronologie => {
            reglages::modifier(|r| r.chronologie = !r.chronologie);
            let oui = reglages::actuels().chronologie;
            for a in f.tous() {
                if !oui && a.jour.is_some() {
                    a.jour = None;
                    a.rebatir_garder();
                }
            }
            f.app.annoncer(if oui { "CHRONOLOGIE EN POINTS · CLIC SUR UN JOUR POUR LE FILTRER" } else { "CHRONOLOGIE MASQUÉE" }, false);
        }
        Commande::Doublons => {
            if let Some(d) = f.app.dossier().map(str::to_string) {
                f.app.naviguer(hwnd, Emplacement::Doublons(d));
            }
        }
        Commande::Regrouper(k) => {
            if f.app.affichage != Affichage::Liste {
                f.app.changer_affichage(hwnd, Affichage::Liste);
            }
            f.app.regrouper(hwnd, dossier::Regroupement::TOUS[k as usize]);
        }
        Commande::NouveauGroupe => demander_groupe(f),
        Commande::TaillesDossiers => f.app.calculer_tailles(hwnd),
        Commande::Administrateur => {
            // Une nouvelle fenêtre élevée sur le même dossier (Windows demande la confirmation)
            let dossier = f.app.dossier().map(str::to_string).unwrap_or_default();
            if !crate::outils::dossier_local_pour_argument(&dossier) {
                // `argument_cite` n'échappe pas les guillemets d'une adresse : seule une vraie adresse de fichiers locale passe
                f.app.annoncer("ADMINISTRATEUR : SEULEMENT SUR UN DOSSIER LOCAL (PAS SFTP / WEBDAV)", true);
            } else if let Ok(exe) = std::env::current_exe() {
                // Le SHA-256 de l'exe (plusieurs Mo) et l'attente de l'UAC se font dans un fil : rien de bloquant sur le fil d'interface.
                // QS1-a : exe inchangé depuis le premier usage de la session, sinon pas d'UAC (limite TOCTOU : voir `espace/admin.rs`)
                let h = hwnd.0 as isize;
                let args = crate::outils::argument_cite(&dossier);
                let parti = std::thread::Builder::new().name("elevation".into()).spawn(move || {
                    use crate::espace::rapport::{livrer, Livraison};
                    if let Err(r) = crate::espace::admin::verifier_avant_elevation() {
                        livrer(h, Livraison::Annonce { texte: r.message(), erreur: true });
                        return;
                    }
                    // SAFETY : initialisation COM propre à ce fil (le Shell veut un appartement STA), libérée avant la fin ; les HSTRING
                    // vivent pendant l'appel ; `h` est la fenêtre propriétaire de l'invite UAC (un HWND invalide fait seulement perdre
                    // le propriétaire, pas la sûreté). Le fil d'interface reste libre pendant que l'utilisateur répond.
                    unsafe {
                        let com = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED | windows::Win32::System::Com::COINIT_DISABLE_OLE1DDE).is_ok();
                        ShellExecuteW(windows::Win32::Foundation::HWND(h as *mut _), w!("runas"), &HSTRING::from(exe.as_os_str()), &HSTRING::from(args), windows::core::PCWSTR::null(), SW_SHOWNORMAL);
                        if com {
                            windows::Win32::System::Com::CoUninitialize();
                        }
                    }
                });
                if parti.is_err() {
                    f.app.annoncer("ADMINISTRATEUR : LE FIL N'A PAS PU DÉMARRER", true);
                }
            }
        }
        Commande::OuvrirAvec => action_autre(hwnd, f, menu::Autre::ChoisirApplication),
        Commande::Partager => verbe_shell(hwnd, f, "Windows.ModernShare"),
        Commande::Proprietes => verbe_shell(hwnd, f, "properties"),
        Commande::NouveauFichier => f.app.nouveau_fichier(),
        Commande::TrierNom => f.app.trier(dossier::Colonne::Nom, f.app.tri.1),
        Commande::TrierDate => f.app.trier(dossier::Colonne::Date, f.app.tri.1),
        Commande::TrierType => f.app.trier(dossier::Colonne::Type, f.app.tri.1),
        Commande::TrierTaille => f.app.trier(dossier::Colonne::Taille, f.app.tri.1),
        Commande::TrierCroissant => f.app.trier(f.app.tri.0, true),
        Commande::TrierDecroissant => f.app.trier(f.app.tri.0, false),
        Commande::ToutChoisir => f.app.tout_choisir(),
        Commande::InverserSelection => f.app.inverser_selection(),
        Commande::Palette | Commande::PaletteSecondaire => ouvrir_palette(f),
        Commande::SaisirChemin | Commande::SaisirCheminSecondaire => f.app.commencer_saisie_chemin(),
        Commande::BasculerPanneau => {
            if f.second.is_some() {
                f.basculer_panneau();
            }
        }
        Commande::DoublePanneau => f.double_panneau(hwnd),
        Commande::CopierVersAutre => f.vers_autre(hwnd, false),
        Commande::Galerie => ouvrir_galerie(hwnd, f),
        Commande::RechercheGlobale => recherche_globale(hwnd, f),
        Commande::ReconstruireIndex => {
            index::reconstruire();
            f.app.annoncer("RECONSTRUCTION DE L'INDEX EN ARRIÈRE-PLAN", false);
        }
        Commande::ExclureRecherche => {
            if let Some(d) = f.app.dossier().map(str::to_string) {
                let x = reglages::forme_exclu(&d);
                reglages::modifier(|r| {
                    if !r.exclus.contains(&x) {
                        r.exclus.push(x.clone());
                    }
                });
                f.app.annoncer(format!("{} EXCLU DE LA RECHERCHE · RÉGLAGES › RECHERCHE POUR LE REMETTRE", dossier::nom_affiche(&d).to_uppercase()), false);
            }
        }
        Commande::Caches => {
            f.app.caches = !f.app.caches;
            f.app.charger(hwnd);
        }
        Commande::Apercu => {
            f.apercu_visible = !f.apercu_visible;
            f.apercu_demande = None;
        }
        Commande::NouveauDossier => f.app.nouveau_dossier(),
        Commande::Actualiser => f.app.charger(hwnd),
        Commande::Annuler => f.app.annuler_derniere(hwnd),
        Commande::Refaire => f.app.refaire(hwnd),
        Commande::RevoirVisite => f.visite = Some(Default::default()),
        Commande::BasculerProfil => {
            let nouveau = crate::profil::actuel().autre();
            // T11 : passer en Simple ferme le terminal ; si un programme y tourne, on prévient d'abord (seconde demande = accord)
            if nouveau == crate::profil::Profil::Simple && !f.terminaux.is_empty() {
                let occupe = f.terminaux.iter().any(|p| p.occupe());
                if crate::profil::passage_en_simple(occupe, std::mem::take(&mut f.simple_attend)) == crate::profil::PassageSimple::Avertir {
                    f.simple_attend = true;
                    f.app.annoncer("UN PROGRAMME TOURNE DANS LE TERMINAL : CTRL+MAJ+E DE NOUVEAU POUR LE FERMER ET PASSER EN SIMPLE", true);
                    return;
                }
                f.fermer_terminal();
            }
            f.simple_attend = false;
            reglages::modifier(|r| r.profil = nouveau);
            // Le double panneau n'existe pas en Simple : on le ferme pour ne pas laisser un volet sans commande
            if nouveau == crate::profil::Profil::Simple && f.second.is_some() {
                f.double_panneau(hwnd);
            }
            // Le tiroir Historique n'a plus de commande pour s'ouvrir ni se fermer en Simple : on le rentre
            if nouveau == crate::profil::Profil::Simple && f.historique {
                menus::basculer_historique(hwnd, f);
            }
            f.app.annoncer(if nouveau == crate::profil::Profil::Simple { "MODE SIMPLE" } else { "MODE EXPERT" }, false);
        }
        Commande::OuvrirDestination => {
            if !f.ouvrir_destination(hwnd) {
                f.app.annoncer("AUCUN DOSSIER À OUVRIR", false);
            }
        }
        Commande::Sons => {
            let actifs = !sons::ACTIFS.load(Ordering::Relaxed);
            reglages::modifier(|r| r.sons = actifs);
            f.app.annoncer(if actifs { "SONS ACTIVÉS" } else { "SONS COUPÉS" }, false);
        }
    }
    // Le Tic confirme une réussite : pas après un échec annoncé
    if !echec {
        sons::jouer(sons::Son::Tic);
    }
}

/// Partager, Propriétés : verbe du menu Windows sur les éléments choisis (Propriétés : le dossier s'il n'y en a pas)
pub(crate) unsafe fn verbe_shell(hwnd: HWND, f: &mut Fenetre, verbe: &str) {
    let mut chemins = if f.app.sans_fichiers() { Vec::new() } else { f.app.chemins_choisis() };
    if chemins.is_empty() && verbe == "properties" {
        chemins.extend(f.app.dossier().map(str::to_string));
    }
    if chemins.is_empty() {
        f.app.annoncer("CHOISISSEZ D'ABORD UN ÉLÉMENT", true);
        return;
    }
    if let Err(e) = coquille::invoquer(hwnd, &chemins, verbe) {
        f.app.annoncer(operations::message_com(&e), true);
    }
}

/// Libellé « TEXTE\tRACCOURCI » d'une commande, pris dans la table de la palette
pub(crate) fn libelle_commande(c: Commande) -> String {
    if c == Commande::Palette {
        return "PALETTE DE COMMANDES\tCTRL+K".into();
    }
    match palette::COMMANDES.iter().find(|x| x.0 == c) {
        Some((_, l, r, _)) if !r.is_empty() => format!("{l}\t{}", palette::raccourci_affiche(c, r)),
        Some((_, l, _, _)) => l.to_string(),
        None => format!("{c:?}").to_uppercase(),
    }
}

/// Commande grisée dans un menu de la barre (même règle que les boutons)
pub(crate) fn commande_possible(a: &App, c: Commande) -> bool {
    use barre::Outil;
    match c {
        Commande::NouveauDossier | Commande::NouveauFichier => a.dossier().is_some(),
        Commande::Couper => a.outil_possible(Outil::Couper),
        Commande::Renommer => a.outil_possible(Outil::Renommer),
        Commande::Partager => a.outil_possible(Outil::Partager),
        Commande::Proprietes => a.outil_possible(Outil::Proprietes),
        Commande::Epingler => a.dossier().is_some() || matches!(a.emplacement, Emplacement::Globale { .. }),
        Commande::Coller => a.outil_possible(Outil::Coller),
        Commande::Supprimer => a.outil_possible(Outil::Supprimer),
        Commande::Copier => a.outil_possible(Outil::Copier),
        // Grisée sans ffmpeg : la ligne « FFMPEG REQUIS » au-dessus propose de le télécharger (la palette, elle, ouvre la carte)
        Commande::MediaVers(_) => crate::ffmpeg::situation().0,
        c => palette::commande_permise(reglages::experimental(), c),
    }
}

/// Clic sur un bouton de la barre d'actions : commande directe, ou menu sous le bouton
pub(crate) unsafe fn clic_outil(hwnd: HWND, f: &mut Fenetre, o: barre::Outil) {
    if !f.app.outil_possible(o) {
        return;
    }
    if let Some(c) = o.commande() {
        executer(hwnd, f, c);
        return;
    }
    let Some(p) = f.app.zones.barre.iter().find(|p| p.outil == o).copied() else { return };
    // Sous le bouton (panneau de droite : décalé)
    let (lt, _) = taille_client(hwnd);
    let decalage = if f.double_panneau_affiche() && f.focus_droite { largeur_panneau(largeur_liste(f.dip(lt as i32), f.apercu_visible), true) - largeur_volet() } else { 0.0 };
    let choix = choix_barre(f, o);
    let m = ouvrir_menu(hwnd, f, choix, p.zone.left + decalage, p.zone.bottom + 4.0);
    m.outil = Some(o);
    f.app.menu_barre = Some(o);
    let _ = InvalidateRect(hwnd, None, false);
}

/// Ctrl+Maj+F : le filtre tapé est cherché dans tout le PC (index)
pub(crate) unsafe fn recherche_globale(hwnd: HWND, f: &mut Fenetre) {
    let motif = f.app.filtre.trim().to_string();
    if motif.is_empty() {
        index::demarrer();
        f.app.annoncer("TAPEZ CE QUE VOUS CHERCHEZ, PUIS CTRL+MAJ+F · FILTRES : EXT:PDF TAILLE>10MO MODIF:7 DOSSIER: DANS:\"MES DOCUMENTS\" CONTENU:…", false);
        return;
    }
    f.app.naviguer(hwnd, Emplacement::Globale { motif });
}
