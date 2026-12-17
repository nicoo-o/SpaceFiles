// A5 (étape 11, lot a) : la table de TOUS les raccourcis de l'application, tirée du code et gardée par des tests. Ce module ne sert qu'aux
// tests : il fabrique `docs/ui/table-des-raccourcis.md`, et le test échoue si le fichier committé diffère de ce que le code dit.
// Régénérer : `SPACEFILES_REGENERER_TABLE=1 cargo test --release table_des_raccourcis` (PowerShell : `$env:SPACEFILES_REGENERER_TABLE=1`).
//
// Deux sources : la table `palette::COMMANDES` (touche affichée de chaque commande, modifiable dans RÉGLAGES) et les gestes écrits
// directement dans les gestionnaires de touches (`GESTES_HORS_TABLE`). Chaque geste cite un `motif` qui doit se trouver dans son
// fichier : une touche déplacée ou supprimée sans mise à jour de cette liste fait échouer le test. Ce qui n'est PAS gardé : un geste
// nouveau écrit dans un gestionnaire sans passer par cette liste (rien ne l'y oblige) ; la liste a été relevée par lecture des cinq
// gestionnaires, pas par analyse du code.

use crate::palette::{a_une_touche, Commande, COMMANDES, TOUCHES_FIXES};

/// Un raccourci écrit dans un gestionnaire de touches, hors de la table des commandes
pub struct Geste {
    pub touche: &'static str,
    pub action: &'static str,
    pub portee: &'static str,
    pub fichier: &'static str,
    pub motif: &'static str,
}

const fn g(touche: &'static str, action: &'static str, portee: &'static str, fichier: &'static str, motif: &'static str) -> Geste {
    Geste { touche, action, portee, fichier, motif }
}

const MC: &str = "fenetre/messages/clavier.rs";
const FC: &str = "fenetre/clavier.rs";
const TC: &str = "fenetre/terminal_clavier.rs";

/// Texte d'un fichier source, pour vérifier les motifs
fn source(fichier: &str) -> &'static str {
    match fichier {
        "fenetre/messages/clavier.rs" => include_str!("fenetre/messages/clavier.rs"),
        "fenetre/clavier.rs" => include_str!("fenetre/clavier.rs"),
        "fenetre/terminal_clavier.rs" => include_str!("fenetre/terminal_clavier.rs"),
        "commandes/menus.rs" => include_str!("commandes/menus.rs"),
        "visite.rs" => include_str!("visite.rs"),
        "barre.rs" => include_str!("barre.rs"),
        autre => panic!("fichier inconnu de la table des raccourcis : {autre}"),
    }
}

/// Raccourcis qui ne viennent pas de `COMMANDES` : relevés dans les gestionnaires de touches. Les touches séparées par « / » sont
/// des alternatives de la même ligne.
pub const GESTES_HORS_TABLE: &[Geste] = &[
    // ── Toute la fenêtre (messages/clavier.rs) ──
    g("F10", "Mettre le focus clavier dans la barre d'actions (F10 ou Échap pour en sortir)", "global", MC, "let entre = vk == VK_F10"),
    g("← / → / TAB / ENTRÉE", "Barre d'actions au clavier : changer de bouton, l'actionner", "barre", "barre.rs", "0x0D | 0x20 | 0x28 => GesteBarre::Activer"),
    g("ALT+F4", "Fermer la fenêtre (convention Windows, jamais détournée)", "global", MC, "est_alt_f4"),
    g("PAUSE", "Mettre en pause ou reprendre l'opération en cours", "global", MC, "VK_PAUSE =>"),
    g("CTRL+TAB", "Onglet suivant", "global", MC, "VK_TAB if ctrl =>"),
    g("CTRL+MAJ+TAB", "Onglet précédent", "global", MC, "if maj { (f.rang + n - 1) % n }"),
    g("ÉCHAP", "Ferme la couche du dessus (menu, palette, coup d'œil, historique, terminal), puis vide le filtre, abandonne une vérification d'empreinte, annule l'opération, désélectionne", "global", MC, "VK_ESCAPE"),
    // ── Liste de fichiers ──
    g("CTRL+MAJ+J", "Journal des opérations dans le panneau terminal (panneau ouvert)", "liste", MC, "vk.0 == 0x4A"),
    g("MAJ+F5", "Copier la sélection vers l'autre panneau (aussi en simple panneau)", "liste", MC, "action_f5(f.second.is_some(), maj, ctrl, alt)"),
    g("MAJ+F6", "Déplacer la sélection vers l'autre panneau", "liste", MC, "VK_F6 if maj =>"),
    g("F3", "Chercher dans tout le PC (depuis la recherche globale : la relancer)", "liste", MC, "VK_F3 => app.rechercher"),
    g("CTRL+F", "Chercher (filtre de la liste)", "liste", MC, "VK_F if ctrl => app.rechercher"),
    g("MAJ+SUPPR", "Supprimer définitivement (carte de confirmation de la palette)", "liste", MC, "VK_DELETE if maj"),
    g("RETOUR ARRIÈRE", "Efface le filtre lettre par lettre, puis remonte au dossier parent", "liste", MC, "VK_BACK =>"),
    g("ALT+GAUCHE", "Dossier précédent", "liste", MC, "VK_LEFT if alt => app.precedent"),
    g("ALT+DROITE", "Dossier suivant", "liste", MC, "VK_RIGHT if alt => app.suivant"),
    g("ALT+HAUT", "Dossier parent", "liste", MC, "VK_UP if alt => app.parent"),
    g("PRÉCÉDENT / SUIVANT (touches du navigateur)", "Dossier précédent / suivant", "liste", MC, "VK_BROWSER_BACK"),
    g("HAUT / BAS", "Déplacer la sélection (Maj : l'étendre)", "liste", MC, "VK_UP => app.deplacer_selection"),
    g("GAUCHE / DROITE", "Grille : élément voisin ; colonnes : remonter / entrer dans le dossier", "liste", MC, "Affichage::Colonnes => app.parent"),
    g("PAGE HAUT / PAGE BAS", "Une page vers le haut / le bas", "liste", MC, "VK_PRIOR => app.deplacer_selection"),
    g("DÉBUT / FIN", "Premier / dernier élément", "liste", MC, "VK_HOME => app.deplacer_selection"),
    g("LETTRES (sans modificateur)", "Taper commence un filtre immédiat de la liste", "liste", MC, "taper_filtre"),
    g("MAJ+F10 / TOUCHE MENU", "Menu contextuel de la sélection", "liste", "commandes/menus.rs", "Maj+F10"),
    // ── Saisie de chemin (Ctrl+L, Alt+D) ──
    g("ENTRÉE", "Aller au chemin tapé", "saisie", MC, "f.app.valider_chemin(hwnd)"),
    g("TAB / MAJ+TAB", "Compléter le chemin (Maj : en arrière)", "saisie", MC, "VK_TAB => f.app.completer_chemin(maj)"),
    g("ÉCHAP", "Annuler la saisie", "saisie", MC, "VK_ESCAPE => f.app.saisie_chemin = None"),
    // ── Champs de texte (palette, lot, formulaires) ──
    g("CTRL+A / CTRL+C / CTRL+X / CTRL+V", "Édition de texte : tout choisir, copier, couper, coller", "saisie", FC, "VK_A if ctrl => ed.tout()"),
    // ── Page SANTÉ DU PC (ESPACE) ──
    g("HAUT / BAS / GAUCHE / DROITE / PAGE HAUT / PAGE BAS / DÉBUT / FIN", "Se déplacer dans la page", "espace", MC, "VK_PRIOR => Some(Touche::PageHaut)"),
    g("ENTRÉE", "Activer la ligne ou la carte", "espace", MC, "VK_RETURN => Some(Touche::Entree)"),
    g("RETOUR ARRIÈRE", "Revenir en arrière dans la page", "espace", MC, "VK_BACK => Some(Touche::Retour)"),
    g("TAB", "Zone suivante de la page", "espace", MC, "VK_TAB => Some(Touche::Tab)"),
    g("ESPACE", "Cocher la ligne", "espace", MC, "VK_SPACE => Some(Touche::Cocher)"),
    g("V", "Basculer la vue", "espace", MC, "VK_V => Some(Touche::Basculer)"),
    g("O", "Ouvrir l'élément", "espace", MC, "VK_O => Some(Touche::Ouvrir)"),
    g("T / N / D", "Page PROGRAMMES : trier par taille, nom, date", "espace", MC, "Touche::Trier(espace::programmes::Tri::Taille)"),
    g("R", "Relire (registre, page PROGRAMMES)", "espace", MC, "VK_R => Some(Touche::Actualiser)"),
    g("E", "Page ANALYSE : exporter la liste en CSV", "espace", MC, "VK_E => Some(Touche::Exporter)"),
    g("X", "Rapport d'espace (lecture seule)", "espace", MC, "VK_X => Some(Touche::Expliquer)"),
    g("M", "Mesurer (lecture système élevée, UAC)", "espace", MC, "VK_M => Some(Touche::Mesurer)"),
    g("J", "Page AUTOMATIQUE : journal des nettoyages", "espace", MC, "VK_J => Some(Touche::Journal)"),
    g("P", "Vue d'ensemble : période de la courbe (7, 30, 90 jours)", "espace", MC, "VK_P => Some(Touche::Periode)"),
    g("1 À 5", "Vue : carte, arbre, types, gros fichiers, âge", "espace", MC, "(0x31..=0x35).contains(&v.0)"),
    g("F", "Page ANALYSE : saisir le filtre des gros fichiers", "espace", MC, "f.espace.commencer_filtre()"),
    g("ÉCHAP", "Annuler la confirmation ou le filtre, sinon quitter la page", "espace", MC, "f.espace.echap_nettoyage()"),
    // ── Page RÉGLAGES ──
    g("TAB / MAJ+TAB", "Catégorie suivante / précédente", "reglages", FC, "VK_TAB if !ctrl && !alt => f.page.changer_categorie"),
    g("CTRL+PAGE HAUT / CTRL+PAGE BAS", "Catégorie précédente / suivante", "reglages", FC, "VK_PRIOR | VK_NEXT if ctrl && !alt"),
    g("HAUT / BAS / PAGE HAUT / PAGE BAS / DÉBUT / FIN", "Choisir une ligne (ou faire défiler une page sans choix)", "reglages", FC, "VK_UP => f.page.deplacer"),
    g("ENTRÉE / ESPACE", "Activer la ligne", "reglages", FC, "VK_RETURN | VK_SPACE => activer_reglage"),
    g("GAUCHE / DROITE", "Changer la valeur d'un choix, d'un interrupteur, de segments", "reglages", FC, "VK_LEFT | VK_RIGHT if !alt"),
    g("SUPPR", "Retirer la ligne ; sur un raccourci : rétablir la touche d'origine", "reglages", FC, "TOUCHE D'ORIGINE RÉTABLIE"),
    g("MAJ+HAUT / MAJ+BAS", "Déplacer un dossier épinglé dans le volet", "reglages", FC, "VK_UP | VK_DOWN if maj"),
    g("ÉCHAP / RETOUR ARRIÈRE / ALT+GAUCHE", "Quitter les réglages", "reglages", FC, "VK_ESCAPE | VK_BACK | VK_BROWSER_BACK => quitter_reglages"),
    // ── Palette ──
    g("ÉCHAP", "Fermer la palette", "palette", FC, "VK_ESCAPE => f.palette = None"),
    g("CTRL+K / CTRL+MAJ+P (ou les touches choisies)", "Fermer la palette (elles l'ouvrent partout ailleurs : lignes de la table)", "palette", FC, "bascule_palette(vk, ctrl, touche(VK_MENU), maj) => f.palette = None"),
    g("ENTRÉE", "Étape suivante, ou lancer la commande", "palette", FC, "VK_RETURN => lancer_palette(hwnd, f, ctrl)"),
    g("CTRL+ENTRÉE", "Valider le dossier visé comme « ici »", "palette", FC, "VK_RETURN => lancer_palette(hwnd, f, ctrl)"),
    g("HAUT / BAS", "Ligne précédente / suivante", "palette", FC, "VK_UP => p.deplacer(-1)"),
    g("TAB / MAJ+TAB", "Ligne suivante / précédente", "palette", FC, "VK_TAB => p.deplacer(if maj"),
    g("PAGE HAUT / PAGE BAS", "Huit lignes plus haut / plus bas", "palette", FC, "VK_PRIOR => p.deplacer(-8)"),
    g("RETOUR ARRIÈRE / GAUCHE (champ vide)", "Étape précédente", "palette", FC, "VK_BACK if p.est_assistant()"),
    g("DROITE (champ vide)", "Étape suivante, comme Entrée", "palette", FC, "VK_RIGHT if p.est_assistant()"),
    g("CTRL+Z", "Sur un résultat : annuler l'opération qui vient de partir", "palette", FC, "VK_Z if ctrl && p.peut_defaire()"),
    // ── Coup d'œil (galerie) ──
    g("ÉCHAP / ESPACE", "Fermer le coup d'œil", "galerie", FC, "VK_ESCAPE | VK_SPACE => f.galerie = None"),
    g("GAUCHE / HAUT / PAGE HAUT", "Élément précédent (ou page précédente d'un document)", "galerie", FC, "VK_LEFT | VK_UP | VK_PRIOR => aller(f, i - 1)"),
    g("DROITE / BAS / PAGE BAS", "Élément suivant (ou page suivante d'un document)", "galerie", FC, "VK_RIGHT | VK_DOWN | VK_NEXT => aller(f, i + 1)"),
    g("DÉBUT / FIN", "Premier / dernier élément", "galerie", FC, "VK_HOME => aller(f, 0)"),
    g("CTRL+DÉBUT / CTRL+FIN", "Première / dernière page d'un document", "galerie", FC, "VK_HOME if ctrl && plusieurs_pages"),
    g("ENTRÉE", "Fermer et ouvrir l'élément", "galerie", FC, "if let Some(k) = f.app.selection {"),
    g("+ (ou =) / PAVÉ NUMÉRIQUE +", "Zoom avant", "galerie", FC, "VK_OEM_PLUS | VK_ADD"),
    g("− (rangée du haut) / PAVÉ NUMÉRIQUE −", "Zoom arrière", "galerie", FC, "est_touche_moins(v, maj)"),
    g("0", "Ajuster l'image à la fenêtre", "galerie", FC, "VK_NUMPAD0 | VIRTUAL_KEY(0x30)"),
    g("MAJ+FLÈCHES", "Déplacer l'image zoomée", "galerie", FC, "VK_LEFT if maj && zoome"),
    g("TAB", "Donner le clavier à l'aperçu d'un gestionnaire Windows", "galerie", FC, "crate::hote_apercu::prendre_le_focus()"),
    // ── Renommage par lot ──
    g("ÉCHAP", "Fermer sans renommer", "lot", FC, "VK_ESCAPE => f.lot = None"),
    g("ENTRÉE", "Appliquer le renommage", "lot", FC, "appliquer_lot"),
    g("TAB / BAS / HAUT", "Champ suivant / précédent", "lot", FC, "VK_TAB | VK_DOWN if !maj"),
    g("PAGE HAUT / PAGE BAS", "Défiler l'aperçu des noms", "lot", FC, "VK_PRIOR => l.defilement"),
    g("CTRL+R", "Basculer le mode expression régulière", "lot", FC, "VK_R if ctrl => l.regex"),
    // ── Carte de conversion ──
    g("ENTRÉE", "Actionner le bouton choisi de la visite guidée", "visite", "visite.rs", "0x0D | 0x20 => return self.activer"),
    g("→", "Écran suivant de la visite guidée (↓ aussi)", "visite", "visite.rs", "0x27 | 0x28 => return self.avancer()"),
    g("←", "Écran précédent de la visite guidée (↑ aussi)", "visite", "visite.rs", "0x25 | 0x26 =>"),
    g("TAB", "Passer d'un bouton à l'autre de la visite guidée", "visite", "visite.rs", "0x09 => self.passer_choisi"),
    g("ÉCHAP", "Passer la visite guidée", "visite", FC, "VK_ESCAPE => f.visite = None"),
    g("ÉCHAP", "Fermer sans convertir", "conversion", FC, "VK_ESCAPE => f.carte_conv = None"),
    g("ENTRÉE", "Convertir (sur ANNULER : fermer)", "conversion", FC, "c.touche(vk.0, maj)"),
    g("TAB / BAS / HAUT", "Élément suivant / précédent", "conversion", FC, "c.touche(vk.0, maj)"),
    g("GAUCHE / DROITE", "Changer la qualité ou le débit, ou passer d'un bouton à l'autre", "conversion", FC, "c.touche(vk.0, maj)"),
    g("ESPACE", "Actionner l'élément (case, bouton, valeur suivante)", "conversion", FC, "c.touche(vk.0, maj)"),
    // ── Carte des conflits de copie ──
    g("R / G / I / N (Maj : pour tous les restants)", "Remplacer, garder les deux, ignorer, le plus récent", "conflit", FC, "conflit::Choix::de_touche"),
    g("GAUCHE / HAUT / DROITE / BAS / TAB", "Passer d'un conflit à l'autre", "conflit", FC, "VK_LEFT | VK_UP => c.deplacer(-1)"),
    g("ÉCHAP", "Abandonner l'opération", "conflit", FC, "VK_ESCAPE => a.abandonner_conflits(hwnd)"),
    // ── Arbre du volet (quand il a le clavier) ──
    g("HAUT / BAS / DÉBUT / FIN", "Se déplacer dans l'arbre", "arbre", FC, "VK_HOME => j = 0"),
    g("DROITE", "Déplier, ou descendre dans le dossier", "arbre", FC, "arbre::deplier(&l.chemin)"),
    g("GAUCHE", "Replier, ou remonter au parent", "arbre", FC, "arbre::replier(&l.chemin)"),
    g("ENTRÉE", "Ouvrir le dossier", "arbre", FC, "VK_RETURN => f.app.naviguer(hwnd, Emplacement::dossier(&l.chemin))"),
    g("ÉCHAP", "Rendre la main à la liste", "arbre", FC, "VK_ESCAPE => f.app.arbre_focus = false"),
    // ── Panneau terminal (quand il a le clavier ; tout le reste va au shell) ──
    g("CTRL+K / CTRL+ALT+T / ALT+F4", "Restent à la fenêtre (palette, fermer le panneau, fermer la fenêtre)", "terminal", TC, "(ctrl && !alt && v == VK_K)"),
    g("CTRL+MAJ+J", "Onglet JOURNAL du panneau", "terminal", TC, "ctrl && maj && !alt && v == VK_J"),
    g("CTRL+MAJ+T", "Nouvel onglet de terminal (ne rouvre pas un onglet de l'explorateur)", "terminal", TC, "(VK_T, true) =>"),
    g("CTRL+MAJ+W", "Fermer l'onglet de terminal", "terminal", TC, "(VK_W, true) =>"),
    g("CTRL+TAB / CTRL+PAGE BAS", "Onglet de terminal suivant", "terminal", TC, "(VK_TAB, false) | (VK_PGBAS, false)"),
    g("CTRL+MAJ+TAB / CTRL+PAGE HAUT", "Onglet de terminal précédent", "terminal", TC, "(VK_TAB, true) | (VK_PGHAUT, false)"),
    g("CTRL+MAJ+F", "Mettre les éléments choisis dans l'explorateur sur la ligne, cités", "terminal", TC, "ctrl && maj && !alt && v == VK_F && p.actif()"),
    g("CTRL+MAJ+B", "Commande épinglée suivante du dossier du terminal", "terminal", TC, "(v == VK_E || v == VK_B)"),
    g("CTRL+MAJ+E", "Épingler la ligne (ou la retirer)", "terminal", TC, "(v == VK_E || v == VK_B)"),
    g("ENTRÉE", "Shell terminé : le relancer", "terminal", TC, "VK_RETOUR =>"),
    g("ÉCHAP", "Shell terminé : fermer l'onglet", "terminal", TC, "VK_ECHAP =>"),
];

/// Touches de Windows que l'application ne prend à aucune commande (hors `TOUCHES_FIXES`, qui en détourne une, voir plus bas)
pub const RESERVEES_WINDOWS: [(&str, &str); 6] = [
    ("ALT+F4", "Fermer la fenêtre : traité avant tout par la procédure (`est_alt_f4`), même la palette ne le prend pas"),
    ("ALT+TAB", "Changer de fenêtre"),
    ("ALT+ÉCHAP", "Fenêtre suivante"),
    ("CTRL+ÉCHAP", "Menu Démarrer"),
    ("CTRL+MAJ+ÉCHAP", "Gestionnaire des tâches"),
    ("CTRL+ALT+SUPPR", "Écran de sécurité"),
];

/// Touches dont le sens diffère de celui de l'Explorateur de Windows 11 (connaissance générale de Windows, non revérifiée sur ce PC) :
/// la touche est bien une commande de la table, c'est le sens qui change
pub const SENS_DIFFERENT_DE_WINDOWS: [(&str, &str, &str); 4] = [
    ("CTRL+D", "Explorateur : supprimer", "SpaceFiles : épingler ou désépingler le dossier"),
    ("F6", "Explorateur : passer d'une zone à l'autre", "SpaceFiles : double panneau"),
    ("CTRL+MAJ+E", "Explorateur : déplier le volet jusqu'au dossier ouvert", "SpaceFiles : passer en mode Simple ou Expert"),
    ("F9", "Explorateur : aucun sens", "SpaceFiles : mode Essentiel (libre de conflit, noté pour mémoire)"),
];

/// Touches de ponctuation lues par `VK_OEM_*` dans les gestionnaires, avec le résultat mesuré sur la disposition AZERTY français
/// (voir le document généré). Un nouveau `VK_OEM_*` dans `fenetre/` fait échouer le test tant qu'il n'est pas relevé ici.
pub const PONCTUATION_AZERTY: [(&str, &str, &str); 3] = [
    ("VK_OEM_COMMA", "CTRL+, (réglages)", "OK : la touche « , » donne 0xBC sans Maj"),
    ("VK_OEM_PLUS", "+ du coup d'œil (zoom avant)", "OK : la touche « = / + » donne 0xBB, avec ou sans Maj"),
    ("VK_OEM_MINUS", "− du coup d'œil (zoom arrière)", "CORRIGÉ le 12/12 : « - » est sur la touche 6 (0x36) en AZERTY ; `est_touche_moins` lit la disposition en cours"),
];

/// Portée (où la touche agit) d'une commande de la table. « simple » et « double » s'excluent (F5 : actualiser ou copier selon le mode,
/// `fenetre/mod.rs::action_f5`) ; ce qui n'est pas listé agit dans la liste de fichiers.
fn portee_de(c: Commande) -> &'static str {
    use Commande::*;
    match c {
        Palette | PaletteSecondaire | NouvelOnglet | FermerOnglet | RouvrirOnglet | Reglages | Sons | Apercu | Annuler | Refaire | DoublePanneau | Arbre | Terminal => "global",
        BasculerPanneau | CopierVersAutre => "double",
        Actualiser => "simple",
        _ => "liste",
    }
}

fn nom_portee(p: &str) -> &'static str {
    match p {
        "global" => "Toute la fenêtre",
        "liste" => "Liste de fichiers",
        "simple" => "Liste, simple panneau",
        "double" => "Liste, double panneau",
        "saisie" => "Saisie de chemin ou champ de texte",
        "espace" => "Page SANTÉ DU PC",
        "reglages" => "Page RÉGLAGES",
        "palette" => "Palette Ctrl+K",
        "galerie" => "Coup d'œil",
        "lot" => "Renommage par lot",
        "conversion" => "Carte de conversion",
        "visite" => "Visite guidée",
        "barre" => "Barre d'actions (focus clavier)",
        "conflit" => "Carte des conflits de copie",
        "arbre" => "Arbre du volet",
        "terminal" => "Panneau terminal (focus)",
        _ => panic!("portée inconnue : {p}"),
    }
}

/// Deux portées peuvent-elles recevoir la même touche en même temps ? (sinon, la plus étroite l'emporte : « ombrage », pas conflit)
fn se_recouvrent(a: &str, b: &str) -> bool {
    let large = |p: &str| matches!(p, "global" | "liste" | "simple" | "double");
    if a == b {
        return true;
    }
    if (a == "simple" && b == "double") || (a == "double" && b == "simple") {
        return false;
    }
    large(a) && large(b)
}

/// Une ligne de la table fusionnée : touche (une seule alternative), action, portée, source
#[derive(Clone)]
pub struct Ligne {
    pub touche: String,
    pub action: String,
    pub portee: &'static str,
    /// Vient de la table des commandes (modifiable dans RÉGLAGES) ?
    pub modifiable: bool,
}

/// Les touches d'une commande de la table : « ESPACE · DOSSIER » (touche, puis le contexte) et « CLIC MILIEU · CTRL+K » sont des
/// textes d'affichage, pas des combinaisons : on y garde la ou les combinaisons clavier.
fn touches_de_table(texte: &str) -> Vec<String> {
    match texte {
        "ESPACE · DOSSIER" => vec!["ESPACE".into()],
        "F2 · PLUSIEURS" => vec!["F2".into()],
        t if t.starts_with("CLIC") => t.split(" · ").filter(|x| !x.starts_with("CLIC")).map(str::to_string).collect(),
        t => vec![t.to_string()],
    }
}

/// Toutes les lignes (commandes de la table, puis gestes hors table), une par alternative de touche
pub fn lignes() -> Vec<Ligne> {
    let mut v = Vec::new();
    for c in COMMANDES.iter().enumerate().filter(|(i, _)| a_une_touche(*i)).map(|(_, c)| c) {
        for t in touches_de_table(c.2) {
            v.push(Ligne { touche: t, action: c.1.to_string(), portee: portee_de(c.0), modifiable: true });
        }
    }
    for geste in GESTES_HORS_TABLE {
        for t in geste.touche.split(" / ") {
            v.push(Ligne { touche: t.to_string(), action: geste.action.to_string(), portee: geste.portee, modifiable: false });
        }
    }
    v
}

/// Paires de commandes de la table qui partagent une touche, mais dont le contexte les sépare dans le code : (touche, action A, action B,
/// pourquoi, fichier, motif du code qui choisit). Une paire de plus, ou une paire dont le motif a disparu, fait échouer les tests.
pub const PAIRES_CONTEXTUELLES: [(&str, &str, &str, &str, &str, &str); 3] = [
    ("F2", "RENOMMER", "RENOMMER PAR LOT", "F2 renomme par lot s'il y a plus d'un élément marqué, sinon renomme l'élément", MC, "VK_F2 if f.app.marques.len() > 1"),
    ("ESPACE", "CALCULER LA TAILLE DES DOSSIERS", "COUP D'ŒIL · GALERIE PHOTO", "Espace calcule la taille quand la sélection est un dossier, sinon ouvre le coup d'œil", MC, "VK_SPACE if !ctrl && f.app.filtre.is_empty() && f.app.dossiers_choisis()"),
    ("F5", "ACTUALISER", "COPIER VERS L'AUTRE PANNEAU", "F5 actualise en simple panneau et copie en double panneau (`fenetre/mod.rs`, `action_f5`)", MC, "action_f5(f.second.is_some(), maj, ctrl, alt)"),
];

fn paire_contextuelle(touche: &str, a: &str, b: &str) -> bool {
    PAIRES_CONTEXTUELLES.iter().any(|(t, x, y, ..)| *t == touche && ((*x == a && *y == b) || (*x == b && *y == a)))
}

/// Conflits : même touche, portées qui se recouvrent, deux lignes. Les touches fixes (`TOUCHES_FIXES`) comptent pour toute la fenêtre.
pub fn conflits() -> Vec<String> {
    let l = lignes();
    let mut v = Vec::new();
    for (k, a) in l.iter().enumerate() {
        for b in &l[k + 1..] {
            // Les ÉCHAP / ENTRÉE / flèches de plusieurs couches ne se recouvrent jamais : une seule couche est active
            if a.touche == b.touche && se_recouvrent(a.portee, b.portee) && !paire_contextuelle(&a.touche, &a.action, &b.action) {
                v.push(format!("{} : « {} » ({}) et « {} » ({})", a.touche, a.action, nom_portee(a.portee), b.action, nom_portee(b.portee)));
            }
        }
        if let Some((_, quoi)) = TOUCHES_FIXES.iter().find(|(t, _)| *t == a.touche) {
            v.push(format!("{} : « {} » prend la touche fixe de « {quoi} »", a.touche, a.action));
        }
    }
    v
}

/// Touches de la table (portée large) qu'une couche plus étroite reprend à son compte tant qu'elle est affichée
fn ombrages() -> Vec<(String, Vec<String>)> {
    let l = lignes();
    let mut v: Vec<(String, Vec<String>)> = Vec::new();
    for a in l.iter().filter(|a| a.modifiable || a.portee == "global") {
        let mut autres: Vec<String> = Vec::new();
        for b in l.iter().filter(|b| b.touche == a.touche && !se_recouvrent(a.portee, b.portee)) {
            let s = format!("{} : {}", nom_portee(b.portee), b.action);
            if !autres.contains(&s) {
                autres.push(s);
            }
        }
        if !autres.is_empty() && !v.iter().any(|(t, _)| *t == a.touche) {
            let mut tous = vec![format!("{} : {}", nom_portee(a.portee), a.action)];
            tous.extend(autres);
            v.push((a.touche.clone(), tous));
        }
    }
    v.sort();
    v
}

/// Le document `docs/ui/table-des-raccourcis.md`, entièrement déduit du code
pub fn generer() -> String {
    let l = lignes();
    let mut o = String::new();
    o.push_str("# Table des raccourcis de SpaceFiles\n\n");
    o.push_str("**Ce fichier est généré par un test** (`table_raccourcis.rs`) : ne pas l'éditer à la main. Le test `table_des_raccourcis_est_a_jour` échoue si le code et ce fichier diffèrent ; pour le régénérer : `$env:SPACEFILES_REGENERER_TABLE=1; cargo test --release table_des_raccourcis` (PowerShell).\n\n");
    o.push_str("Sources : la table `COMMANDES` de `src/palette.rs` (touche montrée par la palette, les menus et la page Raccourcis ; modifiable dans RÉGLAGES) et les gestes écrits dans les gestionnaires de touches (`src/fenetre/clavier.rs`, `src/fenetre/messages/clavier.rs`, `src/fenetre/terminal_clavier.rs`, `src/commandes/menus.rs`). Aucun raccourci n'est exigé pour chaque commande : seules les actions principales en ont un, le reste passe par Ctrl+K.\n\n");
    let n_table = l.iter().filter(|x| x.modifiable).count();
    o.push_str(&format!("Comptes : {} touches de commandes (table), {} touches de gestes hors table, {} touches fixes.\n\n", n_table, l.len() - n_table, TOUCHES_FIXES.len()));

    o.push_str("## 1. Commandes de la table (modifiables dans RÉGLAGES > RACCOURCIS)\n\n| Touche | Commande | Portée |\n|---|---|---|\n");
    let mut t: Vec<&Ligne> = l.iter().filter(|x| x.modifiable).collect();
    t.sort_by(|a, b| (&a.touche, &a.action).cmp(&(&b.touche, &b.action)));
    for x in t {
        o.push_str(&format!("| {} | {} | {} |\n", x.touche, x.action, nom_portee(x.portee)));
    }

    o.push_str("\n## 2. Touches fixes (non modifiables)\n\n| Touche | À qui elle appartient |\n|---|---|\n");
    for (t, q) in TOUCHES_FIXES {
        o.push_str(&format!("| {t} | {q} |\n"));
    }

    o.push_str("\n## 3. Gestes écrits dans les gestionnaires de touches (hors table, non modifiables)\n\nChaque ligne cite le fichier où le test vérifie que le geste existe encore.\n\n| Portée | Touche | Action | Fichier |\n|---|---|---|---|\n");
    for geste in GESTES_HORS_TABLE {
        o.push_str(&format!("| {} | {} | {} | `{}` |\n", nom_portee(geste.portee), geste.touche, geste.action, geste.fichier));
    }

    o.push_str("\n## 4. Conflits entre raccourcis de l'application\n\n");
    let c = conflits();
    if c.is_empty() {
        o.push_str("**0 conflit** : aucune touche n'est donnée à deux actions qui peuvent agir en même temps (le test `zero_conflit_entre_raccourcis_de_l_app` le tient). Trois touches de la table sont partagées par deux commandes que le contexte sépare dans le code (`PAIRES_CONTEXTUELLES`) :\n\n| Touche | Commandes | Ce qui les sépare |\n|---|---|---|\n");
        for (t, a, b, why, ..) in PAIRES_CONTEXTUELLES {
            o.push_str(&format!("| {t} | {a} / {b} | {why} |\n"));
        }
        o.push('\n');
    } else {
        for x in &c {
            o.push_str(&format!("- {x}\n"));
        }
        o.push('\n');
    }
    o.push_str("### Ombrages : une touche de la table reprise par une couche affichée par-dessus\n\nTant que la couche est affichée, elle a la priorité ; ce n'est pas un conflit mais l'utilisateur doit le savoir.\n\n| Touche | Usages |\n|---|---|\n");
    for (t, usages) in ombrages() {
        o.push_str(&format!("| {t} | {} |\n", usages.join(" ; ")));
    }

    o.push_str("\n## 5. Windows\n\nTouches de Windows qu'aucune commande ne prend (le test `touches_de_windows_et_de_spacenotch_jamais_prises` le garde) :\n\n| Touche | Sens dans Windows |\n|---|---|\n");
    for (t, s) in RESERVEES_WINDOWS {
        o.push_str(&format!("| {t} | {s} |\n"));
    }
    o.push_str("\nTouche de Windows détournée volontairement : **Win+E** ouvre SpaceFiles à la place de l'Explorateur (`defaut.rs`, touche fixe).\n\nTouches de la table dont le sens diffère de celui de l'Explorateur de Windows 11 (sens d'Explorateur : connaissance générale, non revérifiée sur ce PC) :\n\n| Touche | Dans Windows | Dans SpaceFiles |\n|---|---|---|\n");
    for (t, w, s) in SENS_DIFFERENT_DE_WINDOWS {
        o.push_str(&format!("| {t} | {w} | {s} |\n"));
    }

    o.push_str("\n## 6. SpaceNotch\n\n**Alt+Espace appartient à SpaceNotch** (lanceur ; décision D-01). C'est une touche fixe de SpaceFiles (section 2) : la page Raccourcis la refuse, et le test refuse toute commande qui la prendrait. Ici, la palette est sur Ctrl+K.\n");

    o.push_str("\n## 7. Clavier AZERTY (français)\n\nMesure du 11/12/2026 avec `VkKeyScanEx` et `ToUnicodeEx` sur la disposition « Français » (0000040C), sans toucher au clavier : la touche physique, son code virtuel et ce qu'elle donne avec et sans Maj.\n\n");
    o.push_str("| Caractère | Code virtuel | Maj nécessaire |\n|---|---|---|\n| , | 0xBC (VK_OEM_COMMA) | non |\n| - | 0x36 (VK_6) | non |\n| = | 0xBB (VK_OEM_PLUS) | non |\n| + | 0xBB (VK_OEM_PLUS) | oui |\n| ; | 0xBE (VK_OEM_PERIOD) | non |\n| : | 0xBF (VK_OEM_2) | non |\n| ! | 0xDF (VK_OEM_8) | non |\n| 0 | 0x30 (VK_0) | oui |\n| 1 | 0x31 (VK_1) | oui |\n\n");
    o.push_str("Un chiffre se tape avec Maj sur AZERTY, mais le code virtuel est le même : Ctrl+1, Ctrl+Maj+1, Alt+1 et les touches 1 à 5 de la page SANTÉ DU PC fonctionnent sans Maj ; la touche porte seulement le symbole `&`, `é`, `\"`… en capuchon principal (gêne de lecture, pas de panne).\n\nPonctuation lue par code `VK_OEM_*` dans les gestionnaires :\n\n| Code | Où | Résultat sur AZERTY |\n|---|---|---|\n");
    for (c, ou, r) in PONCTUATION_AZERTY {
        o.push_str(&format!("| {c} | {ou} | {r} |\n"));
    }
    o.push_str("\nTouches de la table qui contiennent de la ponctuation ou un chiffre (relevées par le test) :\n\n");
    let mut p: Vec<String> = l.iter().filter(|x| x.modifiable && x.touche.split('+').any(|t| t.chars().count() == 1 && !t.chars().next().is_some_and(|c| c.is_ascii_uppercase()))).map(|x| format!("{} ({})", x.touche, x.action)).collect();
    p.sort();
    p.dedup();
    for x in p {
        o.push_str(&format!("- {x}\n"));
    }
    o.push_str("\nLa saisie d'un raccourci dans RÉGLAGES (`fenetre::combinaison`) ne reconnaît que les lettres, les chiffres, F1 à F12, Entrée, Suppr, Espace et Tab : une ponctuation ne peut pas être choisie comme nouvelle touche (Ctrl+, existe, mais seulement en dur).\n");
    o
}

/// Ce geste est-il recensé ? (les tests des autres modules qui affichent une touche fixe s'en assurent)
pub fn geste_hors_table(touche: &str) -> bool {
    GESTES_HORS_TABLE.iter().any(|x| x.touche == touche)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chemin_du_document() -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("docs").join("ui").join("table-des-raccourcis.md")
    }

    /// A5 : le fichier committé est exactement ce que le code dit. Une touche changée dans `COMMANDES` ou dans `GESTES_HORS_TABLE` sans
    /// régénérer le document fait échouer ce test.
    #[test]
    fn table_des_raccourcis_est_a_jour() {
        let attendu = generer();
        let chemin = chemin_du_document();
        if std::env::var_os("SPACEFILES_REGENERER_TABLE").is_some() {
            std::fs::write(&chemin, &attendu).expect("écriture de la table des raccourcis");
            return;
        }
        // Version publiée sur GitHub : docs/ui n'en fait pas partie, il n'y a rien à comparer
        if !chemin.parent().is_some_and(|d| d.exists()) {
            return;
        }
        let lu = std::fs::read_to_string(&chemin).unwrap_or_default().replace("\r\n", "\n");
        assert!(
            lu == attendu,
            "docs/ui/table-des-raccourcis.md ne correspond plus au code : le régénérer avec `$env:SPACEFILES_REGENERER_TABLE=1; cargo test --release table_des_raccourcis`"
        );
    }

    /// A5 : 0 conflit entre les raccourcis de l'application (touche donnée deux fois dans des portées qui se recouvrent, ou prise à une touche fixe)
    #[test]
    fn zero_conflit_entre_raccourcis_de_l_app() {
        let c = conflits();
        assert!(c.is_empty(), "{} conflit(s) :\n{}", c.len(), c.join("\n"));
    }

    /// Les gestes de la liste existent encore dans leur fichier (sinon la table mentirait)
    #[test]
    fn gestes_hors_table_existent_dans_le_code() {
        let mut fautes = Vec::new();
        for geste in GESTES_HORS_TABLE {
            if !source(geste.fichier).contains(geste.motif) {
                fautes.push(format!("{} ({}) : motif « {} » introuvable dans {}", geste.touche, geste.action, geste.motif, geste.fichier));
            }
            // Portée connue : `nom_portee` panique sinon
            let _ = nom_portee(geste.portee);
        }
        assert!(fautes.is_empty(), "{}", fautes.join("\n"));
        for (t, a, b, _, f, m) in PAIRES_CONTEXTUELLES {
            assert!(source(f).contains(m), "paire contextuelle {t} ({a} / {b}) : motif « {m} » introuvable dans {f}");
        }
        // Les « sens différents » sont bien des touches de la table
        for (t, ..) in SENS_DIFFERENT_DE_WINDOWS {
            assert!(lignes().iter().any(|x| x.modifiable && x.touche == t), "{t} n'est plus une touche de la table");
        }
    }

    /// Windows et SpaceNotch : aucune commande ne prend une touche réservée de Windows, ni Alt+Espace (lanceur de SpaceNotch), ni Win+...
    #[test]
    fn touches_de_windows_et_de_spacenotch_jamais_prises() {
        for l in lignes().iter().filter(|x| x.modifiable) {
            assert!(RESERVEES_WINDOWS.iter().all(|(t, _)| *t != l.touche), "{} prend la touche de Windows {}", l.action, l.touche);
            assert!(!l.touche.starts_with("WIN+"), "{} prend une touche Windows : {}", l.action, l.touche);
            assert_ne!(l.touche, "ALT+ESPACE", "{} prend Alt+Espace, qui appartient à SpaceNotch", l.action);
        }
        // Alt+F4 reste à la fenêtre : aucun geste hors table ne le détourne, sauf ceux qui disent le laisser passer
        assert!(TOUCHES_FIXES.iter().any(|(t, q)| *t == "ALT+ESPACE" && q.contains("SPACENOTCH")));
    }

    /// AZERTY : toute touche de ponctuation lue par code `VK_OEM_*` dans le code des fenêtres doit avoir été relevée (mesure ci-dessus)
    #[test]
    fn ponctuation_azerty_connue() {
        let mut vus: Vec<String> = Vec::new();
        for f in ["fenetre/messages/clavier.rs", "fenetre/clavier.rs", "fenetre/terminal_clavier.rs", "commandes/menus.rs"] {
            let mut reste = source(f);
            while let Some(i) = reste.find("VK_OEM_") {
                let fin = reste[i..].find(|c: char| !(c.is_ascii_uppercase() || c == '_' || c.is_ascii_digit())).map_or(reste.len() - i, |k| k);
                let nom = reste[i..i + fin].to_string();
                if !vus.contains(&nom) {
                    vus.push(nom);
                }
                reste = &reste[i + fin..];
            }
        }
        for v in &vus {
            assert!(PONCTUATION_AZERTY.iter().any(|(c, ..)| c == v), "{v} est lu par le code : le mesurer sur AZERTY et l'ajouter à PONCTUATION_AZERTY");
        }
    }
}
