//! T5 : la ligne de saisie du terminal. Tant que le shell attend une commande (invite affichée, aucun programme plein écran),
//! SpaceFiles garde lui-même la ligne en cours (`Saisie`) au lieu de tout envoyer au shell touche par touche : c'est ce qui
//! permet la suggestion grise tirée de l'historique de SpaceFiles et le rappel par ↑ / ↓. La ligne n'est envoyée qu'à Entrée.
//!
//! Règle de prudence : dès qu'une touche sort de ce que l'éditeur sait faire (Tab, F1-F12, Alt+lettre, Ctrl+R…), la ligne en
//! cours part au shell, la touche aussi, et la ligne **appartient au shell** jusqu'à la prochaine invite annoncée : aucune
//! suggestion, aucun enregistrement dans l'historique pour cette ligne. Mieux vaut perdre un confort qu'une frappe.
//!
//! Le cœur (`EtatLigne`) ne connaît ni le shell ni la fenêtre : il se teste sans écran. Les méthodes de `Panneau` en bas
//! l'appliquent au vrai panneau (envoi des octets, invite prête).

use super::{touche_vers_octets, Mods, Panneau, VK_F1};
use std::sync::{Arc, Mutex};
use crate::terminal::completion::{completer_complet, Candidat, Genre, Proposition};
use crate::terminal::explication::{self, DemandeAide};
use crate::terminal::apercu::{self, Apercu};
use crate::terminal::erreurs;
use std::time::Duration;

/// Attente maximale du moteur PowerShell sur le fil d'interface : à chaque frappe (liste automatique), puis pour Tab (geste
/// volontaire, on attend un peu plus). Mesuré : 6 à 30 ms une fois chaud ; au-delà, la table maison répond seule.
const DELAI_AUTO: Duration = Duration::from_millis(60);
const DELAI_TAB: Duration = Duration::from_millis(150);
use crate::terminal::historique::Historique;
use crate::terminal::melange::decider;
use crate::terminal::saisie::{Saisie, LONGUEUR_MAX};
use crate::terminal::session::Shell;

const VK_BACK: u32 = 0x08;
const VK_TAB: u32 = 0x09;
/// Rangées du menu de complétion visibles à la fois (le reste défile)
pub const MENU_RANGEES: usize = 8;
/// T8 : lignes de texte visibles à la fois dans la bulle d'explication (le reste défile)
pub const AIDE_RANGEES: usize = 10;
const VK_PRIOR: u32 = 0x21;
const VK_NEXT: u32 = 0x22;
/// Maj, Ctrl, Alt, Verr. Maj et leurs variantes gauche / droite : les presser ne ferme pas le menu (Maj+Tab commence par Maj)
fn est_modificateur(vk: u32) -> bool {
    matches!(vk, 0x10 | 0x11 | 0x12 | 0x14 | 0xA0..=0xA5)
}
const VK_RETURN: u32 = 0x0D;
const VK_ESCAPE: u32 = 0x1B;
const VK_END: u32 = 0x23;
const VK_HOME: u32 = 0x24;
const VK_LEFT: u32 = 0x25;
const VK_UP: u32 = 0x26;
const VK_RIGHT: u32 = 0x27;
const VK_DOWN: u32 = 0x28;
const VK_DELETE: u32 = 0x2E;
const VK_A: u32 = 0x41;
const VK_C: u32 = 0x43;
const VK_E: u32 = 0x45;
const VK_U: u32 = 0x55;
const VK_W: u32 = 0x57;

/// Un rappel par ↑ / ↓ en cours
#[derive(Clone, Debug, PartialEq, Eq)]
struct Rappel {
    /// Rang de la ligne montrée parmi celles qui commencent par `filtre` (0 = la plus récente)
    rang: usize,
    /// Ce qui était tapé quand on a pressé ↑ la première fois : filtre du rappel, et retour de ↓ au bout
    filtre: String,
}

/// Ce que devient une touche ou un caractère pour la ligne
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Effet {
    /// La ligne n'en veut pas : le chemin habituel (octets bruts vers le shell) s'applique
    Passer,
    /// Comme `Passer`, mais la ligne en cours doit d'abord partir au shell et lui appartenir ensuite
    Deleguer,
    /// Réglé par la ligne (édition, rappel, suggestion acceptée) : rien à envoyer
    Pris,
    /// Entrée : la ligne est prise ; l'appelant l'envoie au shell
    Soumettre(String),
}

/// T7 : le menu de complétion ouvert par Tab (plusieurs candidats)
#[derive(Clone, Debug, PartialEq, Eq)]
struct Menu {
    /// La ligne avant le premier Tab : Échap la rétablit, et chaque candidat remplace le jeton à partir d'elle
    origine: String,
    proposition: Proposition,
    /// Le candidat inséré dans la ligne ; `None` tant que seul le début commun a été ajouté (ou, en liste automatique, tant
    /// que rien n'est choisi)
    rang: Option<usize>,
    /// La liste automatique (rafraîchie à chaque frappe, sans Tab) et non le menu ouvert par Tab
    auto: bool,
}

impl Menu {
    /// La ligne que donne le choix du candidat `rang` : une commande de l'historique remplace toute la ligne, les autres
    /// candidats remplacent le jeton
    fn ligne_du(&self, rang: usize) -> String {
        let c = &self.proposition.candidats[rang];
        if c.genre == Genre::Historique {
            c.brut.clone()
        } else {
            remplacer_jeton(&self.origine, self.proposition.debut, &self.proposition.texte_de(c))
        }
    }
}

/// Lignes d'historique au plus dans la liste automatique
const AUTO_HISTORIQUE: usize = 3;
/// Candidats au plus dans la liste automatique (historique compris) : la liste défile par fenêtres de `MENU_RANGEES`
const AUTO_MAX: usize = 24;
/// Caractères tapés au moins (espaces de tête exclus) avant que la liste automatique apparaisse
const AUTO_MIN: usize = 2;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EtatLigne {
    saisie: Saisie,
    rappel: Option<Rappel>,
    completion: Option<Menu>,
    /// T8 : la bulle d'explication ouverte par F1
    aide: Option<Aide>,
}

/// T8 : le texte de la bulle d'explication, déjà enroulé, et ce que F1 un deuxième coup irait chercher
#[derive(Clone, Debug, PartialEq, Eq)]
struct Aide {
    lignes: Vec<String>,
    /// Première ligne visible
    defil: usize,
    /// L'aide réelle à lire au prochain F1 ; `None` une fois demandée (ou s'il n'y en a pas)
    demande: Option<DemandeAide>,
    /// La bulle montre l'aide réelle du programme (ou l'erreur de sa lecture)
    reelle: bool,
    /// L'aide réelle est en cours de lecture dans un fil
    attente: bool,
}

impl EtatLigne {
    pub fn saisie(&self) -> &Saisie {
        &self.saisie
    }

    pub fn vide(&self) -> bool {
        self.saisie.vide()
    }

    fn oublier_rappel(&mut self) {
        self.rappel = None;
    }

    /// La fin que la suggestion grise ajouterait à la ligne ; rien pendant un rappel ni dans un menu de Tab, ni quand la liste
    /// automatique a un candidat choisi (la ligne montre alors ce choix), ni curseur au milieu du texte. La liste automatique
    /// sans choix la laisse : la grise est sa première ligne d'historique.
    pub fn suggestion(&self, hist: &Historique, dossier: &str) -> Option<String> {
        let menu_muet = self.completion.as_ref().is_some_and(|m| !m.auto || m.rang.is_some());
        if self.rappel.is_some() || menu_muet || self.saisie.vide() || !self.saisie.curseur_a_la_fin() {
            return None;
        }
        hist.suggerer(&self.saisie.texte(), dossier).map(str::to_string)
    }

    fn accepter_suggestion(&mut self, hist: &Historique, dossier: &str) {
        if let Some(fin) = self.suggestion(hist, dossier) {
            self.saisie.inserer(&fin);
        }
    }

    /// ↑ : la commande précédente qui commence par ce qui était tapé
    /// `false` si rien n'a été trouvé (historique vide ou épuisé)
    fn rappeler_plus_ancien(&mut self, hist: &Historique) -> bool {
        let courant = self.saisie.texte();
        let (mut rang, filtre) = match &self.rappel {
            Some(r) => (r.rang + 1, r.filtre.clone()),
            None => (0, courant.clone()),
        };
        // Au premier ↑, la ligne identique à ce qui est tapé ne compte pas (elle ne changerait rien à l'écran)
        let trouvee = loop {
            match hist.rappeler(rang, &filtre) {
                Some(l) if self.rappel.is_none() && l == courant => rang += 1,
                autre => break autre.map(str::to_string),
            }
        };
        match trouvee {
            Some(l) => {
                self.saisie.remplacer(&l);
                self.rappel = Some(Rappel { rang, filtre });
                true
            }
            None => false,
        }
    }

    /// ↓ : une commande plus récente, puis le brouillon d'avant le premier ↑
    fn rappeler_plus_recent(&mut self, hist: &Historique) {
        let Some(r) = self.rappel.clone() else { return };
        if r.rang > 0 {
            if let Some(l) = hist.rappeler(r.rang - 1, &r.filtre).map(str::to_string) {
                self.saisie.remplacer(&l);
                self.rappel = Some(Rappel { rang: r.rang - 1, filtre: r.filtre });
                return;
            }
        }
        self.saisie.remplacer(&r.filtre);
        self.rappel = None;
    }

    /// Une touche enfoncée. `deleguable` : le chemin habituel saurait en faire quelque chose (`touche_vers_octets`).
    pub fn touche(&mut self, vk: u32, m: Mods, hist: &Historique, dossier: &str, deleguable: bool) -> Effet {
        let sortie_libre = if deleguable { Effet::Deleguer } else { Effet::Passer };
        // Alt seul ou AltGr (Ctrl+Alt) : un caractère d'AltGr arrive par WM_CHAR, une touche Alt+x est pour le shell
        if m.alt {
            return sortie_libre;
        }
        // T8 : la bulle d'explication prend Échap et le défilement ; tout autre geste la ferme puis fait son travail
        if self.aide.is_some() {
            match vk {
                VK_ESCAPE => {
                    self.aide = None;
                    return Effet::Pris;
                }
                VK_DOWN | VK_UP | VK_NEXT | VK_PRIOR if !m.ctrl && !m.maj => {
                    self.defiler_aide(vk);
                    return Effet::Pris;
                }
                _ if est_modificateur(vk) => {}
                _ => self.aide = None,
            }
        }
        // T7 : Tab complète (Ctrl+Tab reste au shell) ; le menu ouvert prend Échap et les flèches, tout autre geste le ferme
        if vk == VK_TAB && !m.ctrl {
            self.oublier_rappel();
            // Liste automatique sans choix : Tab fait son travail habituel (début commun, puis menu), la liste s'efface
            if self.completion.as_ref().is_some_and(|m| m.auto && m.rang.is_none()) {
                self.completion = None;
            }
            self.tabulation(m.maj, dossier);
            return Effet::Pris;
        }
        if self.completion.is_some() && !m.ctrl && !m.maj {
            match vk {
                VK_ESCAPE => {
                    if let Some(menu) = self.completion.take() {
                        self.saisie.remplacer(&menu.origine);
                    }
                    return Effet::Pris;
                }
                // Liste automatique, un candidat choisi : Entrée le valide (la ligne reste, la liste se ferme) sans exécuter ;
                // une seconde Entrée exécute. Sans choix, ou après Tab (la ligne complétée s'exécute comme toujours), Entrée
                // soumet la ligne.
                VK_RETURN if self.completion.as_ref().is_some_and(|m| m.auto && m.rang.is_some()) => {
                    self.completion = None;
                    return Effet::Pris;
                }
                VK_DOWN => {
                    self.cycler(1);
                    return Effet::Pris;
                }
                VK_UP => {
                    self.cycler(-1);
                    return Effet::Pris;
                }
                _ => {}
            }
        }
        if !est_modificateur(vk) {
            self.completion = None;
        }
        if !matches!(vk, VK_UP | VK_DOWN) {
            self.oublier_rappel();
        }
        let s = &mut self.saisie;
        match (vk, m.ctrl, m.maj) {
            (VK_RETURN, false, _) => return Effet::Soumettre(s.prendre()),
            (VK_BACK, false, _) => {
                s.retour_arriere();
            }
            (VK_BACK, true, false) | (VK_W, true, false) => {
                s.supprimer_mot_gauche();
            }
            (VK_DELETE, false, false) => {
                s.supprimer();
            }
            (VK_DELETE, true, false) => {
                s.supprimer_mot_droite();
            }
            (VK_LEFT, false, false) => {
                s.gauche();
            }
            (VK_LEFT, true, false) => {
                s.mot_gauche();
            }
            (VK_RIGHT, false, false) => {
                if s.curseur_a_la_fin() {
                    self.accepter_suggestion(hist, dossier);
                } else {
                    s.droite();
                }
            }
            (VK_RIGHT, true, false) => {
                s.mot_droite();
            }
            (VK_HOME, false, false) | (VK_A, true, false) => {
                s.debut();
            }
            (VK_END, false, false) | (VK_E, true, false) => {
                if s.curseur_a_la_fin() {
                    self.accepter_suggestion(hist, dossier);
                } else {
                    s.fin();
                }
            }
            (VK_U, true, false) => {
                s.supprimer_jusqu_au_debut();
            }
            // Rien dans l'historique de SpaceFiles : la flèche est pour le shell (PSReadLine a tout l'historique de l'auteur)
            (VK_UP, false, false) => {
                if !self.rappeler_plus_ancien(hist) && self.rappel.is_none() {
                    return sortie_libre;
                }
            }
            (VK_DOWN, false, false) => self.rappeler_plus_recent(hist),
            // Échap vide la ligne ; vide déjà, rien ne part (le shell n'a rien reçu, il reste « à l'invite »)
            (VK_ESCAPE, false, false) => {
                s.prendre();
            }
            // Ctrl+C : une ligne commencée s'abandonne ; sinon c'est l'interruption du shell (WM_CHAR 0x03)
            (VK_C, true, false) => {
                if s.vide() {
                    return Effet::Passer;
                }
                s.prendre();
            }
            _ => return sortie_libre,
        }
        // Effacer des lettres change aussi ce que la liste automatique propose
        if matches!((vk, m.ctrl), (VK_BACK, _) | (VK_DELETE, _) | (VK_W, true) | (VK_U, true)) {
            self.rafraichir(hist, dossier);
        }
        Effet::Pris
    }

    /// La liste automatique : après chaque frappe, jusqu'à `AUTO_HISTORIQUE` commandes de l'historique qui commencent par la
    /// ligne, puis les complétions de Tab du dernier mot (commandes, sous-commandes, options, fichiers). Rien avant
    /// `AUTO_MIN` caractères, curseur au milieu, ligne de plusieurs lignes ou rappel en cours. Aucune complétion de chemin
    /// depuis ou vers un partage réseau (`\\`) : lire un dossier distant à chaque lettre figerait la frappe.
    fn rafraichir(&mut self, hist: &Historique, dossier: &str) {
        self.completion = None;
        if self.rappel.is_some() || !self.saisie.curseur_a_la_fin() {
            return;
        }
        let origine = self.saisie.texte();
        if origine.contains('\n') || origine.trim_start().chars().count() < AUTO_MIN {
            return;
        }
        let mut candidats: Vec<Candidat> = hist
            .proposer(&origine, dossier, AUTO_HISTORIQUE)
            .into_iter()
            .map(|l| Candidat { brut: l.to_string(), nom: l.to_string(), genre: Genre::Historique, description: "historique".into() })
            .collect();
        let reseau = dossier.starts_with("\\\\") || origine.contains("\\\\");
        let mut proposition = Proposition {
            debut: origine.chars().count(),
            prefixe: origine.clone(),
            guillemet: false,
            chemins: false,
            candidats: Vec::new(),
        };
        if !reseau {
            let p = completer_complet(&origine, dossier, DELAI_AUTO);
            // Un jeton vide (« git ») : tout proposer à chaque espace noierait la liste, Tab reste là pour ça
            if !p.prefixe.is_empty() {
                let deja: Vec<String> = candidats.iter().map(|c| c.brut.clone()).collect();
                let retenus: Vec<Candidat> = p
                    .candidats
                    .iter()
                    .filter(|c| {
                        let ligne = remplacer_jeton(&origine, p.debut, &p.texte_de(c));
                        ligne != origine && !deja.contains(&ligne)
                    })
                    .cloned()
                    .collect();
                proposition = Proposition { candidats: Vec::new(), ..p };
                candidats.extend(retenus);
            }
        }
        candidats.truncate(AUTO_MAX);
        if candidats.is_empty() {
            return;
        }
        proposition.candidats = candidats;
        self.completion = Some(Menu { origine, proposition, rang: None, auto: true });
    }

    /// Un caractère reçu par WM_CHAR : imprimable = inséré ; contrôle = pour le shell (Ctrl+lettre sans geste ici)
    pub fn caractere(&mut self, c: char) -> Effet {
        if c.is_control() {
            // Ctrl+C sur une ligne vide ne change rien à l'état du shell : il reçoit l'interruption et la ligne reste prête
            return if c == '\u{3}' && self.saisie.vide() { Effet::Passer } else { Effet::Deleguer };
        }
        self.oublier_rappel();
        self.completion = None;
        self.aide = None;
        // Ligne pleine : jamais de caractère perdu en silence, la ligne passe au shell qui reçoit aussi ce caractère
        if self.saisie.inserer_caractere(c) { Effet::Pris } else { Effet::Deleguer }
    }

    /// Un collage : inséré tel quel s'il tient dans la ligne, sinon la ligne se délègue (jamais de troncature silencieuse)
    pub fn coller(&mut self, texte: &str) -> Effet {
        if self.saisie.longueur() + texte.chars().count() > LONGUEUR_MAX {
            return Effet::Deleguer;
        }
        self.oublier_rappel();
        self.completion = None;
        self.aide = None;
        self.saisie.inserer(texte);
        Effet::Pris
    }

    /// Prend ce qui reste dans la ligne (délégation au shell ou fermeture)
    fn vider(&mut self) -> String {
        self.oublier_rappel();
        self.completion = None;
        self.aide = None;
        self.saisie.prendre()
    }

    /// T8 : F1. Rien d'ouvert : l'explication de la table maison pour la commande ou le mot sous le curseur. Explication
    /// ouverte : l'aide réelle du programme est demandée (rendue pour que l'appelant la lise dans un fil, puis `aide_recue`).
    /// Aide réelle ouverte : F1 ferme.
    pub fn f1(&mut self, erreur: Option<erreurs::Genre>) -> Option<DemandeAide> {
        match self.aide.take() {
            Some(mut a) if !a.reelle && !a.attente && a.demande.is_some() => {
                let demande = a.demande.take();
                a.attente = true;
                a.lignes = vec!["Lecture de l'aide du programme…".to_string()];
                a.defil = 0;
                self.aide = Some(a);
                demande
            }
            // En attente : F1 ne relance rien, la bulle reste
            Some(a) if a.attente => {
                self.aide = Some(a);
                None
            }
            // Aide réelle montrée, ou rien de plus à lire : F1 referme
            Some(_) => None,
            None => {
                let texte = self.saisie.texte();
                // T15 : sur une ligne vide, F1 explique l'erreur de la dernière commande si on la reconnaît
                if texte.trim().is_empty() {
                    if let Some(genre) = erreur {
                        self.completion = None;
                        self.oublier_rappel();
                        let lignes = explication::enrouler(&erreurs::expliquer(genre), explication::LARGEUR);
                        self.aide = Some(Aide { lignes, defil: 0, demande: None, reelle: false, attente: false });
                        return None;
                    }
                }
                let cmd = matches!(decider(&texte).shell, Shell::Cmd);
                let e = explication::expliquer(&texte, self.saisie.curseur(), cmd);
                self.completion = None;
                self.oublier_rappel();
                self.aide = Some(Aide { lignes: e.lignes, defil: 0, demande: e.aide, reelle: false, attente: false });
                None
            }
        }
    }

    /// T17 : ouvre la bulle avec l'aperçu d'une suppression (texte déjà rédigé ; défile comme l'aide)
    fn ouvrir_bulle(&mut self, lignes: Vec<String>) {
        self.completion = None;
        self.oublier_rappel();
        let lignes = explication::enrouler(&lignes, explication::LARGEUR);
        self.aide = Some(Aide { lignes, defil: 0, demande: None, reelle: true, attente: false });
    }

    /// T8 : le résultat de l'aide réelle (ignoré si la bulle a été fermée entre-temps)
    pub fn aide_recue(&mut self, resultat: Result<Vec<String>, String>) {
        let Some(a) = self.aide.as_mut().filter(|a| a.attente) else { return };
        a.attente = false;
        a.reelle = true;
        a.defil = 0;
        a.lignes = match resultat {
            Ok(l) => l,
            Err(e) => vec![format!("Aide réelle indisponible : {e}")],
        };
    }

    fn defiler_aide(&mut self, vk: u32) {
        let Some(a) = self.aide.as_mut() else { return };
        let max = a.lignes.len().saturating_sub(AIDE_RANGEES);
        a.defil = match vk {
            VK_UP => a.defil.saturating_sub(1),
            VK_DOWN => (a.defil + 1).min(max),
            VK_PRIOR => a.defil.saturating_sub(AIDE_RANGEES - 1),
            _ => (a.defil + AIDE_RANGEES - 1).min(max),
        };
    }

    /// Le texte de la bulle d'explication (lu par les tests)
    #[cfg(test)]
    pub fn aide_lignes(&self) -> Option<String> {
        self.aide.as_ref().map(|a| a.lignes.join("\n"))
    }

    /// La bulle d'explication est ouverte (lu par les tests)
    #[cfg(test)]
    pub fn aide_ouverte(&self) -> bool {
        self.aide.is_some()
    }

    /// T7 : Tab. Menu ouvert : candidat suivant (précédent avec Maj). Sinon on complète le dernier mot de la ligne : un seul
    /// candidat s'insère, plusieurs ajoutent leur début commun et ouvrent le menu. Refusé (sans effet) sur une ligne vide,
    /// curseur au milieu du texte ou ligne de plusieurs lignes : le jeton à compléter y serait ambigu.
    fn tabulation(&mut self, inverse: bool, dossier: &str) {
        if self.completion.is_some() {
            self.cycler(if inverse { -1 } else { 1 });
            return;
        }
        if self.saisie.vide() || !self.saisie.curseur_a_la_fin() {
            return;
        }
        let origine = self.saisie.texte();
        if origine.contains('\n') {
            return;
        }
        let proposition = completer_complet(&origine, dossier, DELAI_TAB);
        match proposition.candidats.len() {
            0 => {}
            1 => {
                let texte = proposition.texte_de(&proposition.candidats[0]);
                self.saisie.remplacer(&remplacer_jeton(&origine, proposition.debut, &texte));
            }
            _ => {
                let commun = proposition.prefixe_commun();
                let ouvrir_sur = commun.is_some();
                if let Some(c) = commun {
                    self.saisie.remplacer(&remplacer_jeton(&origine, proposition.debut, &c));
                }
                self.completion = Some(Menu { origine, proposition, rang: None, auto: false });
                if !ouvrir_sur {
                    self.cycler(if inverse { -1 } else { 1 });
                }
            }
        }
    }

    /// Passe au candidat suivant (`sens` = 1) ou précédent (-1) et l'écrit dans la ligne à la place du jeton
    fn cycler(&mut self, sens: isize) {
        let Some(menu) = self.completion.as_mut() else { return };
        let n = menu.proposition.candidats.len() as isize;
        if n == 0 {
            return;
        }
        let rang = match menu.rang {
            None if sens < 0 => n - 1,
            None => 0,
            Some(r) => (r as isize + sens).rem_euclid(n),
        } as usize;
        menu.rang = Some(rang);
        let ligne = menu.ligne_du(rang);
        self.saisie.remplacer(&ligne);
    }

    /// Le menu de complétion à dessiner, `None` s'il est fermé
    pub fn vue_menu(&self) -> Option<VueMenu> {
        if let Some(a) = &self.aide {
            let debut = a.defil.min(a.lignes.len().saturating_sub(AIDE_RANGEES));
            let lignes: Vec<LigneMenu> = a
                .lignes
                .iter()
                .skip(debut)
                .take(AIDE_RANGEES)
                .map(|t| LigneMenu { nom: t.clone(), description: "".into(), genre: Genre::Fichier })
                .collect();
            let fin = debut + lignes.len();
            let pied = if a.lignes.len() > AIDE_RANGEES {
                format!("↑↓ PgPréc PgSuiv · {}-{} sur {} · Échap : fermer", debut + 1, fin, a.lignes.len())
            } else if a.reelle {
                "F1 ou Échap : fermer".to_string()
            } else {
                String::new()
            };
            return Some(VueMenu { lignes, selection: None, total: a.lignes.len(), debut, texte: true, pied });
        }
        let menu = self.completion.as_ref()?;
        let total = menu.proposition.candidats.len();
        let debut = match menu.rang {
            Some(r) if r >= MENU_RANGEES => r + 1 - MENU_RANGEES,
            _ => 0,
        };
        let lignes: Vec<LigneMenu> = menu
            .proposition
            .candidats
            .iter()
            .skip(debut)
            .take(MENU_RANGEES)
            .map(|c| LigneMenu { nom: c.nom.clone(), description: c.description.clone(), genre: c.genre })
            .collect();
        let selection = menu.rang.map(|r| r - debut);
        Some(VueMenu { lignes, selection, total, debut, texte: false, pied: String::new() })
    }
}

/// La ligne `origine` dont le jeton qui commence au caractère `debut` est remplacé par `texte`
fn remplacer_jeton(origine: &str, debut: usize, texte: &str) -> String {
    let mut ligne: String = origine.chars().take(debut).collect();
    ligne.push_str(texte);
    ligne
}

/// Une rangée du menu de complétion
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LigneMenu {
    pub nom: String,
    pub description: std::borrow::Cow<'static, str>,
    pub genre: Genre,
}

/// Le menu de complétion tel que le dessin le pose : au plus `MENU_RANGEES` rangées, la sélection les suit
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VueMenu {
    pub lignes: Vec<LigneMenu>,
    /// Rang de la rangée choisie parmi `lignes` ; `None` tant que seul le début commun a été inséré
    pub selection: Option<usize>,
    /// Nombre de candidats en tout (le menu en montre une fenêtre)
    pub total: usize,
    /// Rang du premier candidat montré
    pub debut: usize,
    /// T8 : la bulle d'explication (F1) : `lignes` sont des lignes de texte (`nom` seul), sans sélection
    pub texte: bool,
    /// T8 : la ligne grise du bas de la bulle (défilement, fermeture) ; vide s'il n'y en a pas
    pub pied: String,
}

/// Ce que le dessin pose pour la ligne : tout est déjà découpé à la largeur de la rangée
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VueLigne {
    /// Colonne de la première case de la ligne (juste après l'invite)
    pub col: usize,
    /// Les caractères visibles, une case chacun (les fins de ligne collées sont des « ↵ »)
    pub visibles: Vec<char>,
    /// Rang du curseur parmi les cases de la ligne (au plus `visibles.len()`)
    pub curseur: usize,
    /// Suggestion grise, posée juste après `visibles` (déjà tronquée à la place qui reste)
    pub suggestion: Vec<char>,
    /// T6 : la syntaxe que la ligne tapée aura à Entrée (badge CMD / PS à droite de la rangée)
    pub shell: Shell,
    /// T7 : le menu de complétion ouvert par Tab, posé sous la rangée (ou au-dessus faute de place)
    pub menu: Option<VueMenu>,
}

impl VueLigne {
    /// Le mot du badge
    pub fn badge(&self) -> &'static str {
        match self.shell {
            Shell::Cmd => "CMD",
            Shell::PowerShell => "PS",
        }
    }

    /// D-T3 : le mot affiché à droite de la rangée : le badge, précédé de ADMIN quand le terminal tourne élevé
    pub fn badge_affiche(&self) -> String {
        if crate::terminal::completion::est_admin() {
            format!("ADMIN {}", self.badge())
        } else {
            self.badge().to_string()
        }
    }

    /// Le caractère sous le curseur : celui de la ligne, ou la première lettre de la suggestion
    pub fn sous_curseur(&self) -> Option<char> {
        match self.visibles.get(self.curseur) {
            Some(&c) => Some(c),
            None if self.curseur >= self.visibles.len() => self.suggestion.first().copied(),
            None => None,
        }
    }
}

/// La vue de la ligne pour une rangée de `colonnes` cases dont l'invite occupe `col_invite` ; `None` pour une ligne vide
/// (le curseur du shell suffit alors) ou sans place. La fenêtre garde le curseur visible quand la ligne dépasse la rangée.
pub fn composer_vue(saisie: &Saisie, suggestion: Option<&str>, col_invite: usize, colonnes: usize) -> Option<VueLigne> {
    if saisie.vide() {
        return None;
    }
    let largeur = colonnes.saturating_sub(col_invite);
    if largeur == 0 {
        return None;
    }
    let (debut, curseur) = saisie.fenetre(largeur);
    let visibles: Vec<char> = saisie.texte_affiche().into_iter().skip(debut).take(largeur).collect();
    let place = largeur.saturating_sub(visibles.len());
    let suggestion: Vec<char> = match suggestion {
        Some(s) if saisie.curseur_a_la_fin() => s.chars().filter(|c| !c.is_control()).take(place).collect(),
        _ => Vec::new(),
    };
    // `vue_ligne` y met la syntaxe reconnue ; ici le défaut, pour que les tests de découpe ne dépendent pas de la décision
    Some(VueLigne { col: col_invite, visibles, curseur, suggestion, shell: Shell::PowerShell, menu: None })
}

impl Panneau {
    /// La ligne de SpaceFiles est celle qui reçoit la frappe : le shell attend une commande et aucun programme n'a l'écran
    pub fn saisie_prete(&self) -> bool {
        self.actif() && self.invite_prete && !self.vt.ecran_alterne()
    }

    /// Un programme occupe la session : une commande tourne ou un programme plein écran a pris l'écran (T11 : fermer le
    /// terminal le tuerait, donc on prévient d'abord)
    pub fn occupe(&self) -> bool {
        self.actif() && !self.saisie_prete()
    }

    /// Envoie au shell ce qui reste dans la ligne, qui lui appartient ensuite jusqu'à la prochaine invite
    fn deleguer_au_shell(&mut self) {
        let reste = self.ligne.vider();
        if !reste.is_empty() {
            let octets = self.octets_de_collage(&reste);
            self.envoyer(&octets);
        }
        self.invite_prete = false;
    }

    /// Une touche enfoncée alors que le terminal a le clavier. `None` : le chemin habituel continue (la ligne a été envoyée
    /// au shell si besoin). `Some(None)` : réglée par la ligne. `Some(Some(ligne))` : Entrée, la ligne est partie au shell ;
    /// l'appelant l'enregistre dans l'historique.
    pub fn touche_ligne(&mut self, vk: u32, m: Mods, hist: &Historique) -> Option<Option<String>> {
        if !self.saisie_prete() {
            return None;
        }
        // T8 : F1 explique la commande tapée (avec Ctrl, Maj ou Alt, la touche reste au shell)
        if vk == VK_F1 && !m.ctrl && !m.maj && !m.alt {
            let erreur = self.sortie_derniere_erreur().and_then(|s| erreurs::reconnaitre(&s));
            if let Some(demande) = self.ligne.f1(erreur) {
                self.lancer_aide(demande);
            }
            return Some(None);
        }
        let deleguable = touche_vers_octets(vk, m, &self.vt.modes()).is_some();
        let dossier = self.dossier_connu.clone();
        let effet = self.ligne.touche(vk, m, hist, &dossier, deleguable);
        self.appliquer(effet)
    }

    /// T8 : lit l'aide réelle dans un fil (jamais sur le fil d'interface) ; le résultat est repris par `pomper`
    fn lancer_aide(&mut self, demande: DemandeAide) {
        let boite: super::BoiteAide = Arc::new(Mutex::new(None));
        // Une nouvelle demande remplace l'ancienne : un résultat en retard n'est plus lu
        self.aide_attendue = Some(boite.clone());
        // Les tests n'ouvrent aucun processus d'aide (explication/tests.rs a son propre essai)
        if cfg!(test) {
            return;
        }
        let notifier = self.notifier.clone();
        let _ = std::thread::Builder::new().name("terminal-aide-lecture".into()).spawn(move || {
            let r = explication::lancer_aide(&demande);
            if let Ok(mut g) = boite.lock() {
                *g = Some(r);
            }
            notifier();
        });
    }

    /// T8 : reprend l'aide réelle arrivée ; `true` si la bulle a changé
    pub(super) fn recevoir_aide(&mut self) -> bool {
        let Some(boite) = &self.aide_attendue else { return false };
        let r = boite.lock().ok().and_then(|mut g| g.take());
        match r {
            Some(r) => {
                self.aide_attendue = None;
                self.ligne.aide_recue(r);
                true
            }
            None => false,
        }
    }

    /// Aides des tests : un panneau sans session n'a jamais « la saisie prête », ces trois accès passent la garde et gardent
    /// le reste du chemin réel (`EtatLigne::touche` / `caractere`, puis `appliquer`).
    #[cfg(test)]
    pub fn essai_touche(&mut self, vk: u32) -> Option<Option<String>> {
        let effet = self.ligne.touche(vk, Mods::default(), &Historique::default(), &self.dossier_connu.clone(), false);
        self.appliquer(effet)
    }

    #[cfg(test)]
    pub fn essai_caractere(&mut self, c: char) -> Option<Option<String>> {
        let effet = self.ligne.caractere(c);
        self.appliquer(effet)
    }

    #[cfg(test)]
    pub fn essai_poser(&mut self, texte: &str) {
        self.ligne.saisie.remplacer(texte);
    }

    /// Le texte de la bulle d'explication (lu par les tests)
    #[cfg(test)]
    pub fn aide_lignes(&self) -> Option<String> {
        self.ligne.aide_lignes()
    }

    /// La bulle d'explication est ouverte (lu par les tests)
    #[cfg(test)]
    pub fn aide_ouverte(&self) -> bool {
        self.ligne.aide_ouverte()
    }

    /// Un caractère (WM_CHAR) : rend les octets que l'appelant doit envoyer au shell avec `envoyer`. Vide si la ligne l'a pris
    /// (ou si une paire de substituts attend sa seconde moitié). Si la ligne devait partir au shell d'abord, elle est déjà
    /// partie : l'ordre des octets reste celui de la frappe.
    pub fn caractere_ligne(&mut self, unite: u16, hist: &Historique) -> Vec<u8> {
        let octets = self.octets_de_unite(unite);
        if octets.is_empty() || !self.saisie_prete() {
            return octets;
        }
        let Some(c) = String::from_utf8_lossy(&octets).chars().next() else { return octets };
        match self.ligne.caractere(c) {
            Effet::Pris => {
                self.decalage = 0;
                let dossier = self.dossier_connu.clone();
                self.ligne.rafraichir(hist, &dossier);
                Vec::new()
            }
            effet => {
                if self.appliquer(effet).is_some() {
                    return Vec::new();
                }
                octets
            }
        }
    }

    /// Un collage : `true` s'il est pris par la ligne ; sinon l'appelant le colle au shell (la ligne lui a été envoyée avant)
    pub fn coller_ligne(&mut self, texte: &str, hist: &Historique) -> bool {
        if !self.saisie_prete() {
            return false;
        }
        let effet = self.ligne.coller(texte);
        let pris = effet == Effet::Pris;
        let pris_ou_avale = self.appliquer(effet).is_some();
        if pris {
            let dossier = self.dossier_connu.clone();
            self.ligne.rafraichir(hist, &dossier);
        }
        pris_ou_avale
    }

    /// T9 : le texte de la ligne de SpaceFiles (vide si le shell ou un programme a la main)
    pub fn texte_ligne(&self) -> String {
        if self.saisie_prete() { self.ligne.saisie().texte() } else { String::new() }
    }

    /// T9 : remplace toute la ligne (commande épinglée rappelée) ; le curseur va à la fin. `false` : la ligne n'a pas la main.
    pub fn remplacer_ligne(&mut self, texte: &str, hist: &Historique) -> bool {
        if !self.saisie_prete() {
            return false;
        }
        self.ligne.saisie.remplacer(texte);
        self.ligne.rappel = None;
        self.ligne.completion = None;
        self.decalage = 0;
        let dossier = self.dossier_connu.clone();
        self.ligne.rafraichir(hist, &dossier);
        true
    }

    /// T13 : pose `texte` sur la ligne de saisie sans l'envoyer (D-T9 : l'auteur valide par Entrée). Shell pas encore prêt
    /// (terminal tout juste ouvert, commande en cours) : la ligne attend la prochaine invite (`poser_en_attente`). `true` :
    /// posée tout de suite.
    pub fn poser_quand_prete(&mut self, texte: &str, hist: &Historique) -> bool {
        if self.remplacer_ligne(texte, hist) {
            self.a_poser = None;
            return true;
        }
        self.a_poser = Some(texte.to_string());
        false
    }

    /// T13 : pose la commande en attente si l'invite est là ; `true` si la ligne a changé (à redessiner)
    pub fn poser_en_attente(&mut self, hist: &Historique) -> bool {
        if self.a_poser.is_none() || !self.saisie_prete() {
            return false;
        }
        let texte = self.a_poser.take().unwrap_or_default();
        self.remplacer_ligne(&texte, hist)
    }

    /// T13 : une commande attend l'invite pour être posée
    #[cfg(test)]
    pub fn a_poser(&self) -> Option<&str> {
        self.a_poser.as_deref()
    }

    /// T9 : insère des chemins (sélection de l'explorateur, fichiers déposés) au curseur de la ligne, cités pour PowerShell et
    /// suivis d'une espace. Un programme qui a la main (ligne non prête) les reçoit comme un collage. `false` : rien inséré
    /// (aucun chemin, ou terminal inactif).
    pub fn inserer_chemins(&mut self, chemins: &[String], hist: &Historique) -> bool {
        if chemins.is_empty() || !self.actif() {
            return false;
        }
        if !self.saisie_prete() {
            let octets = self.octets_de_collage(&crate::terminal::liens::joindre(chemins, ""));
            self.envoyer(&octets);
            return true;
        }
        // L'espace de séparation dépend de ce qui précède le curseur, pas de toute la ligne
        let saisie = self.ligne.saisie();
        let avant: String = saisie.texte().chars().take(saisie.curseur()).collect();
        let texte = crate::terminal::liens::joindre(chemins, &avant);
        self.coller_ligne(&texte, hist)
    }

    /// La ligne tenue compte plusieurs lignes (collage) et le shell n'a pas demandé le collage encadré : la lui envoyer
    /// exécuterait les premières lignes sans Entrée de l'auteur
    fn multiligne_sans_encadrement(&self) -> bool {
        !self.vt.modes().collage_encadre && self.ligne.saisie().texte().contains('\n')
    }

    fn appliquer(&mut self, effet: Effet) -> Option<Option<String>> {
        match effet {
            Effet::Passer => None,
            // Une ligne multiligne sans collage encadré ne se délègue pas : la touche est avalée (Entrée, Échap et Ctrl+C restent)
            Effet::Deleguer if self.multiligne_sans_encadrement() => {
                self.decalage = 0;
                Some(None)
            }
            Effet::Deleguer => {
                self.deleguer_au_shell();
                None
            }
            Effet::Pris => {
                // Taper fait toujours revoir ce qu'on tape ; tout geste autre qu'Entrée retire l'attente de confirmation (T17)
                self.confirmation = None;
                self.decalage = 0;
                Some(None)
            }
            Effet::Soumettre(ligne) => {
                // T17 : une suppression à risque n'part pas au premier Entrée : la bulle liste ce qu'elle emporterait, la ligne
                // reste en place, un second Entrée (même ligne) l'envoie, tout autre geste l'annule
                if !self.vt.ecran_alterne() && self.confirmation.as_deref() != Some(ligne.as_str()) {
                    let texte = match apercu::analyser(&ligne, &self.dossier_connu) {
                        Apercu::Aucun => None,
                        Apercu::Liste(l) => Some(l),
                        Apercu::Impossible(raison) => Some(apercu::texte_impossible(&raison)),
                    };
                    if let Some(texte) = texte {
                        self.ligne.saisie.remplacer(&ligne);
                        self.ligne.ouvrir_bulle(texte);
                        self.confirmation = Some(ligne);
                        self.decalage = 0;
                        return Some(None);
                    }
                }
                self.confirmation = None;
                // T6 : ce qui part au shell peut différer de ce qui est tapé (cmd, `cmd:`, `ps:`) ; l'historique garde la frappe
                let envoi = decider(&ligne).envoi;
                let mut octets = if envoi.is_empty() { Vec::new() } else { self.octets_de_collage(&envoi) };
                octets.push(b'\r');
                // T12 : le bloc garde la frappe (l'Entrée vue ensuite par `envoyer` ne la remplace pas)
                if !self.vt.ecran_alterne() {
                    self.blocs.commande_envoyee(Some(&ligne), std::time::Instant::now());
                }
                self.envoyer(&octets);
                Some(Some(ligne))
            }
        }
    }

    /// La ligne à dessiner (texte, curseur, suggestion), ou `None` si le curseur du shell suffit
    pub fn vue_ligne(&self, hist: &Historique) -> Option<VueLigne> {
        if !self.saisie_prete() || self.rangee_du_curseur().is_none() {
            return None;
        }
        let suggestion = self.ligne.suggestion(hist, &self.dossier_connu);
        let menu = self.ligne.vue_menu();
        let mut vue = match composer_vue(self.ligne.saisie(), suggestion.as_deref(), self.vt.curseur().0, self.vt.colonnes()) {
            Some(v) => v,
            // Ligne vide mais bulle ouverte (T15 : F1 sur une ligne vide explique l'erreur) : sans cette vue la bulle n'était
            // jamais dessinée (constaté à l'écran le 22/11 ; les tests ne regardaient que le texte de la bulle)
            None if menu.is_some() => {
                VueLigne { col: self.vt.curseur().0, visibles: Vec::new(), curseur: 0, suggestion: Vec::new(), shell: Shell::PowerShell, menu: None }
            }
            None => return None,
        };
        vue.shell = decider(&self.ligne.saisie().texte()).shell;
        vue.menu = menu;
        Some(vue)
    }
}

#[cfg(test)]
mod tests;
