// Page AUTOMATIQUE (S3, S4) : état de la page, touches, textes et fils de fond. Une ligne par règle (nom, activée ou non, seuil,
// APERÇU), puis une ligne par déclencheur (seuil de remplissage, planning, inactivité, caches seuls) ; l'aperçu liste chemin,
// taille et raison ; « TOUT METTRE À LA CORBEILLE » applique après confirmation. « TOUT NETTOYER » (touche T) prépare l'aperçu de
// toutes les règles activées, demande une seule confirmation, applique règle par règle et montre le bilan ; J ouvre le journal.
// Les déclencheurs (`declencheurs.rs`) ne font que préparer un aperçu : ni application sans le clic de l'utilisateur (hors
// « caches seuls », désactivé par défaut), et rien ne tourne quand la page n'est pas affichée sauf leur minuterie lente. La logique
// des règles est dans `regles.rs` ; le dessin dans `rendu/automatique.rs`.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::SystemTime;

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE};
use windows::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};

use super::declencheurs::{self, BilanTout, Config, LigneJournal, Pret};
use super::listes::VueListe;
use super::regles::{self, pluriel, Apercu, BilanRegle, Candidat, Contexte, Params, Regle};
use super::{nettoyage, programmes, Action, Touche};
use crate::reglages::Reglages;
use crate::telechargements::Reference;

/// Message posté à la fenêtre quand un aperçu est prêt ; le résultat se prend avec `prendre_apercu`
pub const WM_APERCU_REGLE: u32 = WM_APP + 70;
/// Message posté quand l'application d'une règle de fichiers est finie ; le bilan se prend avec `prendre_bilan`
pub const WM_REGLE_FINIE: u32 = WM_APP + 71;

/// Numéro de bouton (cible `NettoyageBouton`) du bouton APERÇU de la première règle ; la règle `k` a le numéro `+ k`
pub const BOUTON_APERCU: usize = 10;

/// Seuils proposés (jours) : ← → les parcourent
pub const SEUILS: [u64; 8] = [7, 14, 30, 60, 90, 180, 365, 730];

/// Où en est la page
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Etape {
    /// Les quatre règles
    Regles,
    /// Aperçu d'une règle (calcul en cours, puis liste)
    Apercu,
    /// Carte de confirmation avant la Corbeille
    Confirmation,
    /// Application en cours dans un fil de fond
    Travail,
    /// « Tout nettoyer » : l'aperçu de toutes les règles activées (calcul en cours, puis écran de confirmation unique)
    Tout,
    /// Bilan de « Tout nettoyer » : espace libre avant et après, résultat de chaque règle
    Bilan,
    /// Les 20 derniers nettoyages
    Journal,
}

/// Lignes de la liste principale : les quatre règles, puis les quatre déclencheurs
pub const NB_LIGNES: usize = 8;
/// Rang des lignes de déclencheurs
pub const LIGNE_SEUIL: usize = 4;
pub const LIGNE_PLANNING: usize = 5;
pub const LIGNE_INACTIVITE: usize = 6;
pub const LIGNE_CACHES: usize = 7;

#[derive(Clone, Debug)]
pub struct Auto {
    /// Réglages de chaque règle, dans l'ordre de `Regle::TOUTES`
    pub params: [Params; 4],
    /// Les réglages ont été lus (une fois par affichage)
    pub lu: bool,
    pub etape: Etape,
    /// Règle dont on montre l'aperçu
    pub regle: Regle,
    /// Ligne choisie parmi les règles ; son `message` est dit sous le titre
    pub vue: VueListe,
    /// Ligne choisie dans l'aperçu
    pub liste: VueListe,
    pub apercu: Option<Apercu>,
    /// Un aperçu se calcule
    pub calcul: bool,
    /// Numéro de l'aperçu attendu : un résultat d'un autre numéro est jeté
    pub generation: u64,
    /// Gauche sur une ligne sans seuil : la fenêtre repasse au rail
    pub rail: bool,
    /// Réglages des déclencheurs (S4)
    pub decl: Config,
    /// L'aperçu de « Tout nettoyer » (étape `Tout`)
    pub tout: Option<Pret>,
    /// Bilan de « Tout nettoyer » (étape `Bilan`)
    pub bilan_tout: Option<BilanTout>,
    /// Les dernières entrées du journal (étape `Journal`)
    pub journal: Vec<LigneJournal>,
}

/// Numéro du dernier aperçu lancé : un fil de fond s'arrête dès que ce numéro n'est plus le sien
static GENERATION: AtomicU64 = AtomicU64::new(0);

fn nouvelle_generation() -> u64 {
    GENERATION.fetch_add(1, Ordering::AcqRel) + 1
}

/// Numéro de la dernière demande d'aperçu : un fil dont le numéro n'est plus celui-là s'arrête
pub fn generation_courante() -> u64 {
    GENERATION.load(Ordering::Acquire)
}

/// Coupe tout aperçu en cours (page quittée, fenêtre fermée) : le fil s'arrête au prochain contrôle et son résultat est jeté
pub fn abandonner_calculs() {
    GENERATION.fetch_add(1, Ordering::AcqRel);
}

pub fn rang(r: Regle) -> usize {
    Regle::TOUTES.iter().position(|x| *x == r).unwrap_or(0)
}

/// Seuil voisin dans `SEUILS` : le plus proche au-dessus (`haut`) ou au-dessous, borné aux extrémités
pub fn seuil_voisin(jours: u64, haut: bool) -> u64 {
    if haut {
        SEUILS.iter().copied().find(|&s| s > jours).unwrap_or(SEUILS[SEUILS.len() - 1])
    } else {
        SEUILS.iter().rev().copied().find(|&s| s < jours).unwrap_or(SEUILS[0])
    }
}

impl Default for Auto {
    fn default() -> Self {
        Self::depuis(&Reglages::default())
    }
}

impl Auto {
    pub fn depuis(r: &Reglages) -> Self {
        let mut a = Self {
            params: [
                Params { active: r.regle_installateurs, jours: u64::from(r.regle_installateurs_jours), dossier: None },
                Params { active: r.regle_anciens, jours: u64::from(r.regle_anciens_jours), dossier: None },
                Params { active: r.regle_doublons, jours: 0, dossier: (!r.regle_doublons_dossier.trim().is_empty()).then(|| r.regle_doublons_dossier.trim().into()) },
                Params { active: r.regle_caches, jours: 0, dossier: None },
            ],
            lu: false,
            etape: Etape::Regles,
            regle: Regle::Installateurs,
            vue: VueListe::default(),
            liste: VueListe::default(),
            apercu: None,
            calcul: false,
            generation: 0,
            rail: false,
            decl: Config::depuis(r),
            tout: None,
            bilan_tout: None,
            journal: Vec::new(),
        };
        // Mode essai seulement (SPACEFILES_SANS_REGISTRE=1) : dossier de doublons imposé, jamais un vrai dossier
        if a.params[2].dossier.is_none() && crate::defaut::sans_registre() {
            a.params[2].dossier = std::env::var_os("SPACEFILES_ESSAI_DOUBLONS").map(Into::into);
        }
        a
    }

    /// Relit les réglages enregistrés (à l'arrivée sur la page) sans toucher à l'aperçu
    pub fn charger(&mut self, r: &Reglages) {
        let neuf = Self::depuis(r);
        self.params = neuf.params;
        self.decl = neuf.decl;
        self.lu = true;
    }

    /// Écrit les réglages de la page dans `r` (activation, seuils, dossier) : les clés `regle_*`
    pub fn ecrire_dans(&self, r: &mut Reglages) {
        r.regle_installateurs = self.params[0].active;
        r.regle_installateurs_jours = self.params[0].jours.clamp(1, 3650) as u32;
        r.regle_anciens = self.params[1].active;
        r.regle_anciens_jours = self.params[1].jours.clamp(1, 3650) as u32;
        r.regle_doublons = self.params[2].active;
        r.regle_doublons_dossier = self.params[2].dossier.as_ref().map(|d| d.display().to_string()).unwrap_or_default();
        r.regle_caches = self.params[3].active;
        self.decl.ecrire_dans(r);
    }

    pub fn params_de(&self, r: Regle) -> &Params {
        &self.params[rang(r)]
    }

    /// La page est quittée : l'aperçu en cours est coupé et la liste oubliée (rien ne tourne page non affichée). Une
    /// application déjà partie continue (son bilan arrive quand même, comme pour NETTOYAGE).
    pub fn abandonner(&mut self) {
        if self.calcul {
            abandonner_calculs();
        }
        self.calcul = false;
        self.generation = 0;
        if self.etape != Etape::Travail {
            self.etape = Etape::Regles;
            self.apercu = None;
            self.tout = None;
        }
    }

    /// Nombre de lignes de la liste montrée
    pub fn nb_lignes(&self) -> usize {
        match self.etape {
            Etape::Regles => NB_LIGNES,
            Etape::Journal => self.journal.len(),
            Etape::Tout | Etape::Bilan | Etape::Travail => 0,
            _ => match &self.apercu {
                Some(a) if self.regle == Regle::Caches => a.caches.len(),
                Some(a) => a.candidats.len(),
                None => 0,
            },
        }
    }

    /// Quelque chose à appliquer : des fichiers cochés, ou des caches proposés
    pub fn a_appliquer(&self) -> bool {
        match &self.apercu {
            Some(a) if self.regle == Regle::Caches => !a.caches.is_empty(),
            Some(a) => a.coches().0 > 0,
            None => false,
        }
    }

    /// Fichiers cochés de l'aperçu (jamais l'exemplaire gardé d'un lot), tels qu'ils étaient à l'aperçu
    pub fn candidats_coches(&self) -> Vec<Candidat> {
        self.apercu.as_ref().map(|a| a.candidats.iter().filter(|c| c.coche && !c.garde).cloned().collect()).unwrap_or_default()
    }

    /// Ce que l'application reçoit : les réglages de la règle et TOUS les candidats de l'aperçu, exemplaire gardé compris.
    /// `regles::appliquer` filtre déjà sur `coche`, refuse `garde`, et a besoin de l'exemplaire non coché d'un lot pour
    /// vérifier qu'un témoin identique reste : lui envoyer seulement les cochés ferait tout refuser aux doublons.
    pub fn demande_application(&self, r: Regle) -> (Params, Vec<Candidat>) {
        (self.params_de(r).clone(), self.apercu.as_ref().map(|a| a.candidats.clone()).unwrap_or_default())
    }

    /// Molette sur la liste montrée
    pub fn molette(&mut self, delta: f32, debut: usize, visibles: usize) {
        let n = self.nb_lignes();
        let v = if self.etape == Etape::Regles { &mut self.vue } else { &mut self.liste };
        v.molette(delta, debut, visibles, n);
    }

    fn demander_apercu(&mut self, r: Regle) -> Action {
        let p = self.params_de(r);
        if !p.active {
            self.vue.message = Some("Règle désactivée · ESPACE l'active, puis ENTRÉE lance l'aperçu".into());
            return Action::Rien;
        }
        if r == Regle::Doublons && p.dossier.is_none() {
            self.vue.message = Some("Choisissez d'abord le dossier à analyser (touche D)".into());
            return Action::Rien;
        }
        self.regle = r;
        self.etape = Etape::Apercu;
        self.apercu = None;
        self.liste = VueListe::default();
        self.calcul = true;
        self.generation = nouvelle_generation();
        Action::ApercuRegle(r)
    }

    /// Reçoit l'aperçu calculé (numéro `g`) ; jeté s'il n'est plus attendu. Une erreur ramène aux règles et se dit.
    pub fn poser_apercu(&mut self, g: u64, r: Result<Apercu, String>) {
        if g != self.generation || !self.calcul || self.etape != Etape::Apercu {
            return;
        }
        self.calcul = false;
        match r {
            Ok(a) => self.apercu = Some(a),
            Err(m) => {
                self.etape = Etape::Regles;
                self.vue.message = Some(m);
            }
        }
    }

    /// L'application est finie (ou n'a pas pu partir) : retour aux règles, résultat dit sous le titre
    pub fn finir_application(&mut self, message: String) {
        self.etape = Etape::Regles;
        self.apercu = None;
        self.calcul = false;
        self.liste = VueListe::default();
        self.vue.message = Some(message);
    }

    /// Échap : recule d'un cran (confirmation puis aperçu) ; vrai si la touche est consommée
    pub fn echap(&mut self) -> bool {
        match self.etape {
            Etape::Confirmation => {
                self.etape = Etape::Apercu;
                true
            }
            Etape::Apercu | Etape::Tout | Etape::Bilan | Etape::Journal => {
                self.abandonner();
                self.bilan_tout = None;
                true
            }
            Etape::Regles | Etape::Travail => false,
        }
    }

    pub fn touche(&mut self, t: Touche) -> Action {
        self.vue.message = None;
        match self.etape {
            Etape::Travail => {
                if t == Touche::Retour {
                    return Action::Quitter;
                }
                self.vue.message = Some("Mise à la Corbeille en cours… l'avancement n'est pas affiché, le bilan arrive à la fin".into());
                Action::Rien
            }
            Etape::Regles => self.touche_regles(t),
            Etape::Apercu => self.touche_apercu(t),
            Etape::Tout => self.touche_tout(t),
            Etape::Bilan => {
                if matches!(t, Touche::Retour | Touche::Entree) {
                    self.abandonner();
                    self.bilan_tout = None;
                }
                Action::Rien
            }
            Etape::Journal => {
                if t == Touche::Retour {
                    self.abandonner();
                } else {
                    let n = self.journal.len();
                    self.liste.deplacer(t, n);
                }
                Action::Rien
            }
            Etape::Confirmation => match t {
                Touche::Retour => {
                    self.etape = Etape::Apercu;
                    Action::Rien
                }
                Touche::Entree => self.confirmer(),
                _ => Action::Rien,
            },
        }
    }

    fn regle_choisie(&self) -> Regle {
        Regle::TOUTES[self.vue.focus.min(Regle::TOUTES.len() - 1)]
    }

    fn touche_regles(&mut self, t: Touche) -> Action {
        if self.vue.deplacer(t, NB_LIGNES) {
            return Action::Rien;
        }
        match t {
            // T : « Tout nettoyer » ; J : le journal
            Touche::Trier(programmes::Tri::Taille) => return self.demander_tout(),
            Touche::Journal => {
                self.etape = Etape::Journal;
                self.liste = VueListe::default();
                return Action::LireJournal;
            }
            _ => {}
        }
        if self.vue.focus >= LIGNE_SEUIL {
            return self.touche_declencheur(t);
        }
        let r = self.regle_choisie();
        let k = rang(r);
        match t {
            Touche::Cocher => {
                self.params[k].active = !self.params[k].active;
                Action::SauverRegles
            }
            Touche::Droite | Touche::Gauche if r.a_un_seuil() => {
                self.params[k].jours = seuil_voisin(self.params[k].jours, t == Touche::Droite);
                Action::SauverRegles
            }
            Touche::Gauche => {
                self.rail = true;
                Action::Rien
            }
            Touche::Trier(programmes::Tri::Date) if r == Regle::Doublons => Action::ChoisirDossierDoublons,
            Touche::Entree => self.demander_apercu(r),
            Touche::Retour => Action::Quitter,
            _ => Action::Rien,
        }
    }

    /// Touches d'une ligne de déclencheur : ESPACE active (ou passe au planning suivant), ← → règlent le remplissage ou le
    /// planning ; ENTRÉE ne lance rien ici (les déclencheurs ne se testent pas à la main : T fait la même chose)
    fn touche_declencheur(&mut self, t: Touche) -> Action {
        let ligne = self.vue.focus;
        let d = &mut self.decl;
        match (ligne, t) {
            (LIGNE_SEUIL, Touche::Cocher) => d.seuil = !d.seuil,
            (LIGNE_SEUIL, Touche::Droite | Touche::Gauche) => d.seuil_pct = declencheurs::seuil_pct_voisin(d.seuil_pct, t == Touche::Droite),
            (LIGNE_PLANNING, Touche::Cocher) => d.planning = (d.planning + 1) % 4,
            (LIGNE_PLANNING, Touche::Droite) => d.planning = (d.planning + 1).min(3),
            (LIGNE_PLANNING, Touche::Gauche) if d.planning > 0 => d.planning -= 1,
            (LIGNE_INACTIVITE, Touche::Cocher) => d.inactivite = !d.inactivite,
            (LIGNE_CACHES, Touche::Cocher) => d.caches_auto = !d.caches_auto,
            (_, Touche::Gauche) => {
                self.rail = true;
                return Action::Rien;
            }
            (_, Touche::Retour) => return Action::Quitter,
            _ => return Action::Rien,
        }
        Action::SauverRegles
    }

    /// T : prépare l'aperçu de toutes les règles activées. Un aperçu déjà préparé par un déclencheur et encore frais est repris
    /// tel quel, sans nouveau calcul.
    fn demander_tout(&mut self) -> Action {
        if !self.params.iter().any(|p| p.active) {
            self.vue.message = Some("Aucune règle activée · ESPACE en active une, puis T nettoie tout".into());
            return Action::Rien;
        }
        self.etape = Etape::Tout;
        self.apercu = None;
        self.tout = None;
        if let Some(p) = declencheurs::pret_courant() {
            // INSTALLATEURS n'est jamais nettoyée sans cochage explicite : elle ne figure pas dans cet écran
            self.calcul = false;
            self.poser_tout_filtre(p.pour_tout());
            return Action::Rien;
        }
        self.calcul = true;
        self.generation = nouvelle_generation();
        Action::PreparerTout
    }

    /// Reçoit l'aperçu de « Tout nettoyer » (numéro `g`) ; jeté s'il n'est plus attendu. Rien à nettoyer ou une erreur ramène
    /// aux règles et se dit.
    pub fn poser_tout(&mut self, g: u64, r: Result<Pret, String>) {
        if g != self.generation || !self.calcul || self.etape != Etape::Tout {
            return;
        }
        self.calcul = false;
        match r {
            Ok(p) => self.poser_tout_filtre(p.pour_tout()),
            Err(m) => {
                self.etape = Etape::Regles;
                self.vue.message = Some(m);
            }
        }
    }

    fn poser_tout_filtre(&mut self, p: Pret) {
        if p.est_vide() {
            self.etape = Etape::Regles;
            self.vue.message = Some(if p.notes.is_empty() { "Rien à nettoyer pour l'instant".into() } else { format!("Rien à nettoyer · {}", p.notes.join(" · ")) });
        } else {
            self.tout = Some(p);
        }
    }

    /// « Tout nettoyer » est fini : le bilan s'affiche
    pub fn finir_tout(&mut self, b: BilanTout) {
        self.etape = Etape::Bilan;
        self.bilan_tout = Some(b);
        self.tout = None;
        self.calcul = false;
        self.vue.message = None;
    }

    /// Les entrées du journal lues par la fenêtre
    pub fn poser_journal(&mut self, v: Vec<LigneJournal>) {
        self.journal = v;
    }

    /// Écran de confirmation de « Tout nettoyer » : ENTRÉE applique, Retour recule
    fn touche_tout(&mut self, t: Touche) -> Action {
        if self.calcul {
            if t == Touche::Retour {
                self.abandonner();
            }
            return Action::Rien;
        }
        match t {
            Touche::Retour => {
                self.abandonner();
                Action::Rien
            }
            // Un aperçu vieux de plus de 30 minutes ne s'applique jamais : les fichiers ont pu changer, on le recalcule
            Touche::Entree if self.tout.as_ref().is_some_and(|p| !p.est_vide() && p.perime(declencheurs::maintenant_s())) => {
                self.tout = None;
                self.calcul = true;
                self.generation = nouvelle_generation();
                self.vue.message = Some("Aperçu trop ancien · recalcul avant de nettoyer".into());
                Action::PreparerTout
            }
            Touche::Entree if self.tout.as_ref().is_some_and(|p| !p.est_vide()) => {
                self.etape = Etape::Travail;
                self.vue.message = Some("Nettoyage en cours…".into());
                Action::AppliquerTout
            }
            _ => Action::Rien,
        }
    }

    fn touche_apercu(&mut self, t: Touche) -> Action {
        if t == Touche::Retour {
            self.abandonner();
            return Action::Rien;
        }
        if self.calcul {
            return Action::Rien;
        }
        let n = self.nb_lignes();
        if self.liste.deplacer(t, n) {
            return Action::Rien;
        }
        let caches = self.regle == Regle::Caches;
        match t {
            Touche::Cocher if !caches => {
                if let Some(c) = self.apercu.as_mut().and_then(|a| a.candidats.get_mut(self.liste.focus)) {
                    if c.garde {
                        self.vue.message = Some("Exemplaire à garder : il n'est jamais mis à la Corbeille".into());
                    } else {
                        c.coche = !c.coche;
                    }
                }
                Action::Rien
            }
            // V : tout cocher, ou tout décocher quand tout est déjà coché (jamais l'exemplaire gardé)
            Touche::Basculer if !caches => {
                if let Some(a) = self.apercu.as_mut() {
                    let tout = a.candidats.iter().filter(|c| !c.garde).all(|c| c.coche);
                    for c in a.candidats.iter_mut().filter(|c| !c.garde) {
                        c.coche = !tout;
                    }
                }
                Action::Rien
            }
            Touche::Entree => {
                if self.a_appliquer() {
                    self.etape = Etape::Confirmation;
                } else {
                    self.vue.message = Some(if n == 0 { "Rien à proposer pour cette règle".into() } else { "Rien n'est coché · ESPACE coche un fichier".into() });
                }
                Action::Rien
            }
            Touche::Actualiser => self.demander_apercu(self.regle),
            _ => Action::Rien,
        }
    }

    /// Entrée sur la confirmation : l'application part. Les caches suivent le chemin de NETTOYAGE (`supprimer`), les
    /// fichiers celui des règles (Corbeille).
    fn confirmer(&mut self) -> Action {
        if !self.a_appliquer() {
            self.etape = Etape::Apercu;
            return Action::Rien;
        }
        self.etape = Etape::Travail;
        self.vue.message = Some("Mise à la Corbeille en cours…".into());
        if self.regle == Regle::Caches {
            return Action::Effacer(self.apercu.as_ref().map(|a| a.caches.clone()).unwrap_or_default());
        }
        Action::AppliquerRegle(self.regle)
    }

    /// Clic sur la ligne `k` (`case` : sur sa case à cocher). Rend l'action à exécuter.
    pub fn cliquer(&mut self, k: usize, case: bool, debut: usize) -> Action {
        if matches!(self.etape, Etape::Travail | Etape::Confirmation | Etape::Tout | Etape::Bilan) || self.calcul {
            return Action::Rien;
        }
        let n = self.nb_lignes();
        let v = if self.etape == Etape::Regles { &mut self.vue } else { &mut self.liste };
        v.cliquer(k, debut, n);
        if case && k < n { self.touche(Touche::Cocher) } else { Action::Rien }
    }

    /// Bouton du bas (`NET_SUPPRIMER` = geste principal, `NET_CONFIRMER`, `NET_ANNULER`) : la même chose que la touche
    pub fn bouton(&mut self, k: usize) -> Action {
        match (self.etape, k) {
            (Etape::Regles, k) if k >= BOUTON_APERCU => {
                self.vue.focus = (k - BOUTON_APERCU).min(Regle::TOUTES.len() - 1);
                self.touche(Touche::Entree)
            }
            (Etape::Regles, super::NET_SUPPRIMER) => self.touche(Touche::Trier(programmes::Tri::Taille)),
            (Etape::Tout, super::NET_CONFIRMER) if !self.calcul => self.touche(Touche::Entree),
            (Etape::Tout, super::NET_ANNULER) => self.touche(Touche::Retour),
            (Etape::Apercu, super::NET_SUPPRIMER) => self.touche(Touche::Entree),
            (Etape::Confirmation, super::NET_CONFIRMER) => self.touche(Touche::Entree),
            (Etape::Confirmation, super::NET_ANNULER) => self.touche(Touche::Retour),
            _ => Action::Rien,
        }
    }

    // ───────────────────────── Textes ─────────────────────────

    /// Libellés de la ligne de règle `k` : (nom, détail, état)
    pub fn ligne_regle(&self, k: usize) -> (String, String, String) {
        if k >= LIGNE_SEUIL {
            return self.ligne_declencheur(k);
        }
        let r = Regle::TOUTES[k];
        let p = &self.params[k];
        let detail = match r {
            Regle::Installateurs => format!("Proposition seulement, rien n'est coché · installateurs plus vieux que {}", pluriel(p.jours, "jour", "jours")),
            Regle::Anciens => format!("Fichiers de Téléchargements plus vieux que {} · date de modification, jamais d'accès", pluriel(p.jours, "jour", "jours")),
            Regle::Doublons => match &p.dossier {
                Some(d) => format!("Dossier analysé : {} · D change de dossier", d.display()),
                None => "Aucun dossier choisi · D pour en choisir un (jamais un disque entier)".into(),
            },
            Regle::Caches => "Les caches sûrs de NETTOYAGE, sans la Corbeille Windows".into(),
        };
        let etat = if !p.active {
            "DÉSACTIVÉE".to_string()
        } else if r.a_un_seuil() {
            format!("ACTIVÉE · {} J", p.jours)
        } else {
            "ACTIVÉE".to_string()
        };
        (r.libelle().to_string(), detail, etat)
    }

    /// La ligne `k` de la liste principale est-elle activée (case remplie) ?
    pub fn ligne_active(&self, k: usize) -> bool {
        let d = &self.decl;
        match k {
            LIGNE_SEUIL => d.seuil,
            LIGNE_PLANNING => d.planning != 0,
            LIGNE_INACTIVITE => d.inactivite,
            LIGNE_CACHES => d.caches_auto && self.params[3].active,
            _ => self.params.get(k).is_some_and(|p| p.active),
        }
    }

    /// Libellés d'une ligne de déclencheur : (nom, détail, état). Ils ne préparent qu'un aperçu, jamais une suppression, sauf
    /// « caches seuls ».
    fn ligne_declencheur(&self, k: usize) -> (String, String, String) {
        let d = &self.decl;
        let actif = |b: bool| if b { "ACTIVÉ" } else { "DÉSACTIVÉ" };
        match k {
            LIGNE_SEUIL => (
                "SEUIL DE REMPLISSAGE".into(),
                "Le lecteur système dépasse ce remplissage : un aperçu est préparé et signalé, rien ne part sans votre clic · ← → règlent".into(),
                if d.seuil { format!("ACTIVÉ · {} %", d.seuil_pct) } else { "DÉSACTIVÉ".into() },
            ),
            LIGNE_PLANNING => {
                let derniere = if d.derniere == 0 { "jamais exécuté".to_string() } else { format!("dernier aperçu le {}", date_courte(d.derniere)) };
                ("PLANNING".into(), format!("Un aperçu à l'échéance, jamais de rattrapage en rafale · {derniere} · ← → choisissent"), d.planning_libelle().into())
            }
            LIGNE_INACTIVITE => (
                "INACTIVITÉ".into(),
                "Après 10 minutes sans clavier ni souris : aperçu seulement, jamais en plein écran ni pendant une opération de fichiers".into(),
                actif(d.inactivite).into(),
            ),
            _ => (
                "CACHES SEULS".into(),
                if d.caches_auto && !self.params[3].active {
                    "Sans effet tant que la règle CACHES SÛRS est désactivée · activez-la d'abord (ligne 4 de la liste)".into()
                } else {
                    "Les caches de la liste blanche effacés directement partent sans clic (seuil et planning), jamais la Corbeille Windows".into()
                },
                actif(d.caches_auto).into(),
            ),
        }
    }

    /// Libellés de la ligne `k` de l'aperçu : (titre, détail, valeur, cochée, gardée)
    pub fn ligne_apercu(&self, k: usize) -> Option<(String, String, String, bool, bool)> {
        let a = self.apercu.as_ref()?;
        if self.regle == Regle::Caches {
            let c = a.caches.get(k)?;
            let detail = format!("{} · {}", nettoyage::detail_comptes(c.elements, c.fichiers), c.mode.description());
            return Some((c.libelle.to_string(), detail, crate::systeme::taille(c.octets), true, false));
        }
        let c = a.candidats.get(k)?;
        let lot = c.lot.map(|l| format!("LOT {} · ", l + 1)).unwrap_or_default();
        let valeur = if c.garde { "GARDÉ".to_string() } else { crate::systeme::taille(c.octets) };
        Some((c.chemin.display().to_string(), format!("{lot}{}", c.raison), valeur, c.coche, c.garde))
    }

    /// Total de l'aperçu, dit sous la liste
    pub fn total_apercu(&self) -> String {
        let Some(a) = &self.apercu else { return String::new() };
        if self.regle == Regle::Caches {
            return if a.caches.is_empty() { "Aucun cache à nettoyer".into() } else { format!("Total : {}", nettoyage::resume_totaux(&a.caches, &crate::systeme::taille)) };
        }
        let propose = a.candidats.iter().filter(|c| !c.garde).count() as u64;
        let (n, o) = a.coches();
        format!("{} · {} · {}", pluriel(propose, "fichier proposé", "fichiers proposés"), pluriel(n, "fichier coché", "fichiers cochés"), crate::systeme::taille(o))
    }

    /// Question de la confirmation : le nombre de fichiers et la taille, nommés
    pub fn question(&self) -> String {
        let Some(a) = &self.apercu else { return String::new() };
        if self.regle == Regle::Caches {
            let (n, o) = a.total_caches();
            return format!("Effacer {} ({}) selon le mode de chaque cache ?", pluriel(n, "élément", "éléments"), crate::systeme::taille(o));
        }
        let (n, o) = a.coches();
        format!("Mettre {} ({}) à la Corbeille ?", pluriel(n, "fichier", "fichiers"), crate::systeme::taille(o))
    }

    /// Sous-titre de la page : message du dernier geste, sinon l'aide de l'étape
    pub fn sous_titre(&self) -> String {
        if let Some(m) = &self.vue.message {
            return m.clone();
        }
        match self.etape {
            Etape::Regles => "ESPACE active · ← → seuil · ENTRÉE lance l'aperçu · rien ne part sans confirmation".into(),
            Etape::Apercu if self.calcul => format!("{} · calcul de l'aperçu en cours…", self.regle.libelle()),
            Etape::Apercu => format!("{} · {}", self.regle.libelle(), self.total_apercu()),
            Etape::Confirmation => "Confirmer".into(),
            Etape::Travail => "Mise à la Corbeille en cours…".into(),
            Etape::Tout if self.calcul => "TOUT NETTOYER · calcul de l'aperçu de toutes les règles activées…".into(),
            Etape::Tout => self.question_tout(),
            Etape::Bilan => "TOUT NETTOYER · terminé".into(),
            Etape::Journal => format!("Journal des nettoyages · {}", pluriel(self.journal.len() as u64, "entrée", "entrées")),
        }
    }

    /// Question de l'écran unique de confirmation de « Tout nettoyer »
    pub fn question_tout(&self) -> String {
        let Some(p) = &self.tout else { return String::new() };
        let (n, o) = p.totaux();
        format!("Nettoyer {} ({}) avec toutes les règles activées ?", pluriel(n, "élément", "éléments"), crate::systeme::taille(o))
    }

    /// Libellés de la ligne `k` du journal : (titre, détail, valeur)
    pub fn ligne_journal(&self, k: usize) -> Option<(String, String, String)> {
        let l = self.journal.get(k)?;
        Some((format!("{} · {}", l.regle.libelle(), l.declencheur.libelle()), l.detail.clone(), crate::journal_historique::heure_affichee(&l.quand, &crate::journal_historique::maintenant())))
    }

    /// Ce qu'un lecteur d'écran lit : la ligne choisie, via la zone de statut (comme la Vue d'ensemble)
    pub fn lecture(&self) -> String {
        match self.etape {
            Etape::Regles => {
                let k = self.vue.focus.min(NB_LIGNES - 1);
                let (nom, detail, etat) = self.ligne_regle(k);
                format!("Ligne {} sur {} : {nom}, {etat}. {detail}", k + 1, NB_LIGNES)
            }
            Etape::Apercu if self.calcul => "Calcul de l'aperçu en cours".into(),
            Etape::Apercu => match self.ligne_apercu(self.liste.focus) {
                Some((titre, detail, valeur, coche, _)) => {
                    format!("Élément {} sur {} : {titre}, {valeur}, {}. {detail}. {}", self.liste.focus + 1, self.nb_lignes(), if coche { "coché" } else { "non coché" }, self.total_apercu())
                }
                None => format!("Aucun élément proposé par {}", self.regle.libelle()),
            },
            Etape::Confirmation => self.question(),
            Etape::Travail => "Mise à la Corbeille en cours".into(),
            Etape::Tout if self.calcul => "Calcul de l'aperçu de toutes les règles en cours".into(),
            Etape::Tout => self.question_tout(),
            Etape::Bilan => self.bilan_tout.as_ref().map(|b| format!("Nettoyage terminé. {}", b.entete())).unwrap_or_default(),
            Etape::Journal => match self.ligne_journal(self.liste.focus) {
                Some((titre, detail, quand)) => format!("Entrée {} sur {} : {titre}, {quand}. {detail}", self.liste.focus + 1, self.journal.len()),
                None => "Journal vide".into(),
            },
        }
    }
}

/// « 2026-12-01 » depuis des secondes Unix (jours civils du calendrier grégorien, sans fuseau : la date sert d'indication)
pub fn date_courte(secondes: u64) -> String {
    let jours = (secondes / 86_400) as i64;
    // Algorithme de Howard Hinnant (jours depuis 1970 vers année, mois, jour)
    let z = jours + 719_468;
    let ere = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let jour = doy - (153 * mp + 2) / 5 + 1;
    let mois = if mp < 10 { mp + 3 } else { mp - 9 };
    let annee = yoe + ere * 400 + i64::from(mois <= 2);
    format!("{annee:04}-{mois:02}-{jour:02}")
}

// ───────────────────────── Fils de fond ─────────────────────────

static APERCU: CaseApercu = Mutex::new(None);
static BILAN: Mutex<Option<BilanRegle>> = Mutex::new(None);
static APPLICATION_EN_COURS: AtomicBool = AtomicBool::new(false);

/// Programmes à rapprocher des installateurs : lus dans PROGRAMMES (registre). En mode essai, `SPACEFILES_ESSAI_PROGRAMMES`
/// (noms séparés par « ; ») les remplace : une capture ne dépend pas des programmes réels du PC.
pub(super) fn lire_references(r: Regle) -> Vec<Reference> {
    if r != Regle::Installateurs {
        return Vec::new();
    }
    if crate::defaut::sans_registre() {
        if let Ok(v) = std::env::var("SPACEFILES_ESSAI_PROGRAMMES") {
            return v.split(';').map(str::trim).filter(|s| !s.is_empty()).map(|n| Reference::nouvelle(n, "")).collect();
        }
    }
    programmes::lister(programmes::Tri::Nom).iter().map(|p| Reference::nouvelle(&p.nom, &p.version)).collect()
}

/// Lance le calcul d'un aperçu dans un fil à basse priorité (jamais sur le fil d'interface). `generation` identifie la
/// demande : le fil s'arrête dès qu'une autre l'a remplacée ou que la page est quittée.
pub fn lancer_apercu(hwnd: HWND, regle: Regle, params: Params, generation: u64) -> bool {
    let h = hwnd.0 as isize;
    std::thread::Builder::new()
        .name("regles-apercu".into())
        .spawn(move || {
            // SAFETY: `SetThreadPriority` agit sur le pseudo-handle du fil courant, toujours valide ; PostMessageW est sûr
            // depuis n'importe quel fil et échoue sans effet si la fenêtre n'existe plus.
            unsafe {
                let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL);
            }
            let arret = move || GENERATION.load(Ordering::Acquire) != generation;
            let refs = lire_references(regle);
            let r = regles::apercu(regle, &Contexte::systeme(), &params, &refs, SystemTime::now(), &arret);
            deposer_apercu(&APERCU, generation, r);
            // SAFETY: voir plus haut
            unsafe {
                let _ = PostMessageW(HWND(h as *mut _), WM_APERCU_REGLE, WPARAM(0), LPARAM(0));
            }
        })
        .is_ok()
}

type CaseApercu = Mutex<Option<(u64, Result<Apercu, String>)>>;

/// Dépose le résultat du fil de numéro `generation` dans la case, sauf si elle porte déjà celui d'un fil plus récent : un
/// vieux fil qui finit en retard n'écrase pas l'aperçu de la demande suivante.
fn deposer_apercu(case: &CaseApercu, generation: u64, r: Result<Apercu, String>) {
    let mut c = case.lock().unwrap_or_else(|e| e.into_inner());
    if !matches!(&*c, Some((g, _)) if *g > generation) {
        *c = Some((generation, r));
    }
}

/// Reprend l'aperçu livré par le fil (fil d'interface, à la réception de `WM_APERCU_REGLE`)
pub fn prendre_apercu() -> Option<(u64, Result<Apercu, String>)> {
    APERCU.lock().unwrap_or_else(|e| e.into_inner()).take()
}

/// Applique une règle de fichiers dans un fil à basse priorité (COM en STA : `IFileOperation`) ; la fenêtre reçoit
/// `WM_REGLE_FINIE`. Faux si un fil tourne déjà ou n'a pas pu démarrer. Le bilan est écrit au journal par le fil lui-même.
pub fn lancer_application(hwnd: HWND, regle: Regle, params: Params, candidats: Vec<Candidat>) -> bool {
    if APPLICATION_EN_COURS.swap(true, Ordering::AcqRel) {
        return false;
    }
    let h = hwnd.0 as isize;
    let demarre = std::thread::Builder::new()
        .name("regles-application".into())
        .spawn(move || {
            let fenetre = HWND(h as *mut _);
            // SAFETY: le pseudo-handle du fil courant est toujours valide
            unsafe {
                let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL);
            }
            // SAFETY: appelé une fois sur ce fil, avant tout usage de COM ; `CoUninitialize` ci-dessous n'est appelé que si
            // l'initialisation a réussi (appels appariés sur le même fil)
            let com = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE).is_ok() };
            let refs = lire_references(regle);
            let b = executer(com, &Contexte::systeme(), regle, &params, &refs, &candidats, &|p| {
                // SAFETY: `vers_corbeille` exige un fil où COM est initialisé (garanti : `executer` ne l'appelle que si
                // `com` est vrai) ; `fenetre` est valide ou périmée sans conséquence (le paramètre est ignoré)
                unsafe { nettoyage::vers_corbeille(fenetre, p) }
            });
            regles::journaliser(&b);
            *BILAN.lock().unwrap_or_else(|e| e.into_inner()) = Some(b);
            if com {
                // SAFETY: apparié au `CoInitializeEx` réussi plus haut ; aucun objet COM ne survit à `executer`
                unsafe { CoUninitialize() };
            }
            // SAFETY: PostMessageW est sûr depuis n'importe quel fil et échoue sans effet si la fenêtre n'existe plus
            unsafe {
                let _ = PostMessageW(fenetre, WM_REGLE_FINIE, WPARAM(0), LPARAM(0));
            }
        })
        .is_ok();
    if !demarre {
        APPLICATION_EN_COURS.store(false, Ordering::Release);
    }
    demarre
}

/// Applique la règle seulement si COM est prêt : sans lui, `IFileOperation` ne peut pas partir et rien ne doit être effacé
/// d'une autre façon. Le bilan dit alors pourquoi tout est refusé.
fn executer(com: bool, ctx: &Contexte, regle: Regle, params: &Params, refs: &[Reference], candidats: &[Candidat], corbeille: &dyn Fn(&std::path::Path) -> bool) -> BilanRegle {
    if !com {
        return BilanRegle::refuse_tout(regle, candidats, "Windows n'a pas pu préparer la Corbeille · fermez puis rouvrez SpaceFiles et réessayez");
    }
    regles::appliquer(regle, ctx, params, refs, candidats, SystemTime::now(), corbeille)
}

/// Réserve l'unique exécution à la fois (application des règles, « Tout nettoyer », caches sans clic) : faux si une autre tourne
pub(super) fn reserver_application() -> bool {
    !APPLICATION_EN_COURS.swap(true, Ordering::AcqRel)
}

/// Rend l'exécution réservée par `reserver_application`
pub(super) fn liberer_application() {
    APPLICATION_EN_COURS.store(false, Ordering::Release);
}

/// Vrai tant que le fil d'application des règles tourne : la fenêtre refuse alors de se fermer (comme NETTOYAGE)
pub fn application_en_cours() -> bool {
    APPLICATION_EN_COURS.load(Ordering::Acquire)
}

/// Reprend le bilan livré par `lancer_application` et baisse le drapeau « en cours »
pub fn prendre_bilan() -> Option<BilanRegle> {
    let b = BILAN.lock().unwrap_or_else(|e| e.into_inner()).take();
    APPLICATION_EN_COURS.store(false, Ordering::Release);
    nettoyage::rearmer_fermeture();
    b
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn candidat(nom: &str, coche: bool, garde: bool) -> Candidat {
        Candidat { chemin: PathBuf::from(nom), octets: 1000, modifie: SystemTime::UNIX_EPOCH, raison: "raison".into(), lot: None, garde, coche }
    }

    fn avec_apercu(regle: Regle, candidats: Vec<Candidat>) -> Auto {
        let mut a = Auto::default();
        a.regle = regle;
        a.etape = Etape::Apercu;
        a.apercu = Some(Apercu { candidats, ..Default::default() });
        a
    }

    #[test]
    fn defauts_du_brief() {
        let a = Auto::default();
        assert!(a.params[0].active && a.params[0].jours == 14, "installateurs : activée, 14 jours");
        assert!(!a.params[1].active && a.params[1].jours == 60, "anciens : désactivée, 60 jours");
        assert!(a.params[2].active && a.params[2].dossier.is_none());
        assert_eq!(a.etape, Etape::Regles);
    }

    #[test]
    fn seuils_voisins_bornes() {
        assert_eq!(seuil_voisin(14, true), 30);
        assert_eq!(seuil_voisin(14, false), 7);
        assert_eq!(seuil_voisin(7, false), 7);
        assert_eq!(seuil_voisin(730, true), 730);
        assert_eq!(seuil_voisin(20, true), 30, "valeur hors palier (réglage écrit à la main)");
        assert_eq!(seuil_voisin(20, false), 14);
    }

    #[test]
    fn espace_active_et_demande_la_sauvegarde() {
        let mut a = Auto::default();
        a.vue.focus = 1;
        assert!(!a.params[1].active);
        assert_eq!(a.touche(Touche::Cocher), Action::SauverRegles);
        assert!(a.params[1].active);
        assert_eq!(a.touche(Touche::Droite), Action::SauverRegles);
        assert_eq!(a.params[1].jours, 90);
        assert_eq!(a.touche(Touche::Gauche), Action::SauverRegles);
        assert_eq!(a.params[1].jours, 60);
    }

    #[test]
    fn gauche_sans_seuil_rend_la_main_au_rail() {
        let mut a = Auto::default();
        a.vue.focus = 3;
        assert_eq!(a.touche(Touche::Gauche), Action::Rien);
        assert!(a.rail);
    }

    #[test]
    fn regle_desactivee_pas_d_apercu() {
        let mut a = Auto::default();
        a.vue.focus = 1;
        assert_eq!(a.touche(Touche::Entree), Action::Rien);
        assert_eq!(a.etape, Etape::Regles);
        assert!(a.vue.message.as_deref().unwrap().contains("désactivée"));
        assert!(!a.calcul);
    }

    #[test]
    fn doublons_sans_dossier_demande_d_en_choisir_un() {
        let mut a = Auto::default();
        a.vue.focus = 2;
        assert_eq!(a.touche(Touche::Entree), Action::Rien);
        assert!(a.vue.message.as_deref().unwrap().contains("dossier"));
        assert_eq!(a.touche(Touche::Trier(programmes::Tri::Date)), Action::ChoisirDossierDoublons);
    }

    #[test]
    fn entree_lance_l_apercu_puis_un_resultat_perime_est_jete() {
        let mut a = Auto::default();
        assert_eq!(a.touche(Touche::Entree), Action::ApercuRegle(Regle::Installateurs));
        assert!(a.calcul && a.etape == Etape::Apercu);
        let g = a.generation;
        a.poser_apercu(g + 1, Ok(Apercu::default()));
        assert!(a.calcul, "un autre numéro est jeté");
        a.poser_apercu(g, Ok(Apercu::default()));
        assert!(!a.calcul && a.apercu.is_some());
    }

    #[test]
    fn quitter_la_page_coupe_le_calcul() {
        let mut a = Auto::default();
        a.touche(Touche::Entree);
        let g = a.generation;
        a.abandonner();
        assert!(!a.calcul && a.etape == Etape::Regles);
        a.poser_apercu(g, Ok(Apercu::default()));
        assert!(a.apercu.is_none(), "le résultat d'un aperçu abandonné est jeté");
        assert_ne!(GENERATION.load(Ordering::Acquire), g, "le fil de fond voit l'arrêt");
    }

    #[test]
    fn erreur_d_apercu_ramene_aux_regles_et_se_dit() {
        let mut a = Auto::default();
        a.touche(Touche::Entree);
        let g = a.generation;
        a.poser_apercu(g, Err("Téléchargements est redirigé hors du profil · règle désactivée".into()));
        assert_eq!(a.etape, Etape::Regles);
        assert!(a.sous_titre().contains("redirigé"));
    }

    #[test]
    fn rien_de_coche_pas_de_confirmation() {
        let mut a = avec_apercu(Regle::Installateurs, vec![candidat("a.exe", false, false)]);
        a.touche(Touche::Entree);
        assert_eq!(a.etape, Etape::Apercu);
        assert!(a.vue.message.is_some());
        a.touche(Touche::Cocher);
        a.touche(Touche::Entree);
        assert_eq!(a.etape, Etape::Confirmation);
        assert!(a.question().contains("1 fichier"), "{}", a.question());
    }

    #[test]
    fn l_exemplaire_garde_ne_se_coche_pas() {
        let mut a = avec_apercu(Regle::Doublons, vec![candidat("a", false, true), candidat("b", true, false)]);
        a.touche(Touche::Cocher);
        assert!(!a.apercu.as_ref().unwrap().candidats[0].coche);
        a.touche(Touche::Basculer);
        let c = &a.apercu.as_ref().unwrap().candidats;
        assert!(!c[0].coche, "V ne touche pas l'exemplaire gardé");
        assert!(!c[1].coche, "tout était coché : V décoche");
        a.touche(Touche::Basculer);
        assert!(a.apercu.as_ref().unwrap().candidats[1].coche);
    }

    #[test]
    fn confirmation_puis_application_des_fichiers() {
        let mut a = avec_apercu(Regle::Anciens, vec![candidat("a.zip", true, false)]);
        a.touche(Touche::Entree);
        assert_eq!(a.etape, Etape::Confirmation);
        assert_eq!(a.touche(Touche::Retour), Action::Rien);
        assert_eq!(a.etape, Etape::Apercu, "Retour annule la confirmation");
        a.touche(Touche::Entree);
        assert_eq!(a.touche(Touche::Entree), Action::AppliquerRegle(Regle::Anciens));
        assert_eq!(a.etape, Etape::Travail);
        assert_eq!(a.touche(Touche::Entree), Action::Rien, "une seconde application ne part pas");
        a.finir_application("terminé".into());
        assert_eq!(a.etape, Etape::Regles);
        assert_eq!(a.sous_titre(), "terminé");
    }

    #[test]
    fn echap_recule_d_un_cran() {
        let mut a = avec_apercu(Regle::Anciens, vec![candidat("a.zip", true, false)]);
        a.etape = Etape::Confirmation;
        assert!(a.echap() && a.etape == Etape::Apercu);
        assert!(a.echap() && a.etape == Etape::Regles);
        assert!(!a.echap(), "sur les règles, Échap quitte la page");
    }

    #[test]
    fn lecture_accessible_de_chaque_regle() {
        let mut a = Auto::default();
        for k in 0..4 {
            a.vue.focus = k;
            let l = a.lecture();
            assert!(l.contains(&format!("Ligne {} sur 8", k + 1)) && l.contains(Regle::TOUTES[k].libelle()), "{l}");
        }
    }

    #[test]
    fn la_page_est_la_huitieme_entre_nettoyage_et_programmes() {
        use super::super::{PAGES, PAGE_AUTOMATIQUE, PAGE_NETTOYAGE, PAGE_OUTILS, PAGE_PROGRAMMES, TITRES};
        assert_eq!(PAGES.len(), 8);
        assert_eq!(TITRES.len(), 8);
        assert_eq!((PAGES[PAGE_AUTOMATIQUE], PAGES[PAGE_PROGRAMMES]), ("Automatique", "Programmes"));
        assert_eq!(PAGE_AUTOMATIQUE, PAGE_NETTOYAGE + 1);
        assert_eq!(PAGE_OUTILS, PAGES.len() - 1);
    }

    #[test]
    fn gauche_sur_une_regle_sans_seuil_ramene_au_rail_et_echap_quitte_la_page() {
        use super::super::{Etat, Zone, PAGE_AUTOMATIQUE};
        let mut e = Etat::nouveau();
        e.page = PAGE_AUTOMATIQUE;
        e.zone = Zone::Liste;
        e.auto.vue.focus = 3;
        assert_eq!(e.touche(Touche::Gauche, 28.0, 400.0), Action::Rien);
        assert_eq!(e.zone, Zone::Rail);
        e.zone = Zone::Liste;
        assert!(!e.echap_auto(), "sur la liste des règles, Échap n'est pas consommé : la fenêtre quitte la page");
        e.auto.etape = Etape::Confirmation;
        assert!(e.echap_auto());
    }

    #[test]
    fn v_coche_tout_depuis_l_etat_de_la_page() {
        use super::super::{Etat, Zone, PAGE_AUTOMATIQUE};
        let mut e = Etat::nouveau();
        e.page = PAGE_AUTOMATIQUE;
        e.zone = Zone::Liste;
        e.auto = avec_apercu(Regle::Anciens, vec![candidat("a", false, false), candidat("b", false, false)]);
        e.touche(Touche::Basculer, 28.0, 400.0);
        assert!(e.auto.apercu.as_ref().unwrap().candidats.iter().all(|c| c.coche));
    }

    #[test]
    fn le_bouton_apercu_d_une_ligne_choisit_la_regle_puis_lance_l_apercu() {
        let mut a = Auto::default();
        assert_eq!(a.bouton(BOUTON_APERCU), Action::ApercuRegle(Regle::Installateurs));
        let mut b = Auto::default();
        b.params[1].active = true;
        assert_eq!(b.bouton(BOUTON_APERCU + 1), Action::ApercuRegle(Regle::Anciens));
        let mut c = Auto::default();
        assert_eq!(c.bouton(BOUTON_APERCU + 1), Action::Rien, "règle désactivée : aucun aperçu");
    }

    #[test]
    fn les_caches_partent_par_le_chemin_existant() {
        let mut a = Auto::default();
        a.regle = Regle::Caches;
        a.etape = Etape::Confirmation;
        a.apercu = Some(Apercu { caches: vec![nettoyage::Categorie { id: "x", libelle: "Essai", risque: "", mode: nettoyage::Mode::Corbeille, octets: 5, fichiers: 1, elements: 1, illisibles: 0, anormal: false, chemins: Vec::new() }], ..Default::default() });
        assert!(matches!(a.touche(Touche::Entree), Action::Effacer(v) if v.len() == 1));
        assert_eq!(a.etape, Etape::Travail);
    }

    /// Faux profil jetable : aucune vraie donnée touchée
    fn faux_profil(nom: &str) -> (PathBuf, Contexte) {
        let base = std::env::temp_dir().join(format!("sf-auto-{}-{nom}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let profil = base.join("Users").join("test");
        std::fs::create_dir_all(profil.join("Downloads")).unwrap();
        let ctx = Contexte { racines: nettoyage::Racines { profil: Some(profil.clone()), local: None, temp: None }, telechargements: Some(profil.join("Downloads")), ..Contexte::default() };
        (base, ctx)
    }

    /// Le geste complet des doublons : aperçu réel, V puis ENTRÉE, confirmation, puis la liste réellement envoyée à `appliquer`.
    /// Avant la correction, l'exemplaire gardé (non coché) n'arrivait pas : tout était refusé.
    #[test]
    fn doublons_de_bout_en_bout_par_confirmer_la_liste_envoyee_contient_l_exemplaire_garde() {
        let (base, ctx) = faux_profil("doublons-bout-en-bout");
        let racine = base.join("Documents");
        let (range, vrac) = (racine.join("Photos").join("2020"), racine.join("Vrac"));
        std::fs::create_dir_all(&range).unwrap();
        std::fs::create_dir_all(&vrac).unwrap();
        std::fs::write(range.join("a.txt"), "contenu identique").unwrap();
        std::fs::write(vrac.join("copie.txt"), "contenu identique").unwrap();
        let p = Params { active: true, jours: 0, dossier: Some(racine.clone()) };
        let apercu = regles::apercu(Regle::Doublons, &ctx, &p, &[], SystemTime::now(), &|| false).unwrap();
        assert_eq!(apercu.candidats.len(), 2);

        let mut a = Auto::default();
        a.params[rang(Regle::Doublons)] = p.clone();
        a.regle = Regle::Doublons;
        a.etape = Etape::Apercu;
        a.apercu = Some(apercu);
        assert_eq!(a.touche(Touche::Entree), Action::Rien);
        assert_eq!(a.etape, Etape::Confirmation);
        assert_eq!(a.confirmer(), Action::AppliquerRegle(Regle::Doublons), "ENTRÉE sur la confirmation");

        // La liste exacte que la fenêtre passe à `lancer_application`
        let (params, envoyes) = a.demande_application(Regle::Doublons);
        assert_eq!(envoyes.len(), 2, "tous les candidats, gardé compris");
        assert!(envoyes.iter().any(|c| c.garde && !c.coche), "l'exemplaire gardé arrive à l'application");
        assert!(a.candidats_coches().len() == 1, "l'ancienne liste (cochés seuls) n'avait pas le gardé");
        let b = regles::appliquer(Regle::Doublons, &ctx, &params, &[], &envoyes, SystemTime::now(), &|c| std::fs::remove_file(c).is_ok());
        assert_eq!((b.supprimes, b.refuses, b.hors_regle), (1, 0, 0), "{}", b.message());
        assert!(range.join("a.txt").exists() && !vrac.join("copie.txt").exists(), "la copie part, l'exemplaire rangé reste");
        // Avec la seule liste des cochés (le défaut corrigé), rien ne partirait : le témoin manque
        let seuls: Vec<Candidat> = a.candidats_coches();
        std::fs::write(vrac.join("copie.txt"), "contenu identique").unwrap();
        let mut seuls = seuls;
        for c in &mut seuls {
            c.modifie = std::fs::symlink_metadata(&c.chemin).map(|m| regles::date_effective(&m)).unwrap();
        }
        let b = regles::appliquer(Regle::Doublons, &ctx, &params, &[], &seuls, SystemTime::now(), &|c| std::fs::remove_file(c).is_ok());
        assert_eq!(b.supprimes, 0, "sans le témoin non coché, la règle refuse tout");
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn un_vieux_fil_n_ecrase_pas_l_apercu_plus_recent() {
        let case: CaseApercu = Mutex::new(None);
        let ok = || Ok(Apercu::default());
        deposer_apercu(&case, 5, ok());
        deposer_apercu(&case, 3, Err("vieux fil".into()));
        assert!(matches!(&*case.lock().unwrap(), Some((5, Ok(_)))), "la génération 3 ne remplace pas la 5");
        deposer_apercu(&case, 5, Err("même numéro".into()));
        assert!(matches!(&*case.lock().unwrap(), Some((5, Err(_)))), "à numéro égal, le dernier dépôt gagne");
        deposer_apercu(&case, 7, ok());
        assert!(matches!(&*case.lock().unwrap(), Some((7, Ok(_)))));
    }

    #[test]
    fn sans_com_rien_n_est_envoye_a_la_corbeille_et_le_bilan_dit_pourquoi() {
        let (base, ctx) = faux_profil("sans-com");
        let p = ctx.telechargements.clone().unwrap().join("vieux.iso");
        std::fs::write(&p, "x").unwrap();
        let m = std::fs::symlink_metadata(&p).unwrap();
        let c = Candidat { chemin: p.clone(), octets: m.len(), modifie: regles::date_effective(&m), raison: String::new(), lot: None, garde: false, coche: true };
        let appels = std::cell::Cell::new(0);
        let params = Params { active: true, jours: 1, dossier: None };
        let b = executer(false, &ctx, Regle::Anciens, &params, &[], &[c.clone()], &|_| {
            appels.set(appels.get() + 1);
            true
        });
        assert_eq!(appels.get(), 0, "vers_corbeille n'est jamais appelé sans COM");
        assert_eq!((b.supprimes, b.refuses), (0, 1));
        assert!(b.message().contains("Corbeille") && b.message().starts_with("Rien supprimé"), "{}", b.message());
        assert!(p.exists());
        let _ = std::fs::remove_dir_all(&base);
    }

    /// La fermeture de la fenêtre est refusée tant que le fil d'application tourne (`WM_CLOSE`, comme NETTOYAGE)
    #[test]
    fn le_drapeau_application_en_cours_suit_le_fil() {
        assert!(!application_en_cours());
        APPLICATION_EN_COURS.store(true, Ordering::Release);
        assert!(application_en_cours());
        let _ = prendre_bilan();
        assert!(!application_en_cours(), "prendre_bilan baisse le drapeau");
    }

    #[test]
    fn totaux_de_l_apercu_sans_forme_entre_parentheses() {
        let a = avec_apercu(Regle::Anciens, vec![candidat("a.zip", true, false)]);
        let t = a.total_apercu();
        assert!(!t.contains("(s)") && t.starts_with("1 fichier proposé · 1 fichier coché"), "{t}");
        let a = avec_apercu(Regle::Anciens, vec![candidat("a.zip", true, false), candidat("b.zip", true, false), candidat("c.zip", false, false)]);
        let t = a.total_apercu();
        assert!(t.starts_with("3 fichiers proposés · 2 fichiers cochés"), "{t}");
        assert!(a.question().starts_with("Mettre 2 fichiers (") && !a.question().contains("(s)"));
    }

    #[test]
    fn reglages_aller_retour() {
        let mut a = Auto::default();
        a.params[1].active = true;
        a.params[1].jours = 90;
        a.params[2].dossier = Some(PathBuf::from(r"C:\Users\test\Documents"));
        let mut r = Reglages::default();
        a.ecrire_dans(&mut r);
        let b = Auto::depuis(&r);
        assert_eq!(b.params, a.params);
    }

    // ── S4 : déclencheurs, « Tout nettoyer », journal ──

    fn pret_de_test(declencheur: regles::Declencheur) -> Pret {
        let partie = declencheurs::Partie { regle: Regle::Anciens, params: Params { active: true, jours: 60, dossier: None }, apercu: Apercu { candidats: vec![candidat("a.iso", false, false)], ..Default::default() } };
        Pret { declencheur, parties: vec![partie], notes: Vec::new(), quand: declencheurs::maintenant_s() }
    }

    #[test]
    fn les_lignes_de_declencheurs_se_reglent_au_clavier_et_se_sauvent() {
        let mut a = Auto::default();
        assert_eq!(a.nb_lignes(), 8);
        a.vue.focus = LIGNE_SEUIL;
        assert!(!a.decl.seuil, "désactivé par défaut");
        assert_eq!(a.touche(Touche::Cocher), Action::SauverRegles);
        assert!(a.decl.seuil && a.ligne_active(LIGNE_SEUIL));
        let avant = a.decl.seuil_pct;
        assert_eq!(a.touche(Touche::Gauche), Action::SauverRegles);
        assert!(a.decl.seuil_pct < avant);
        a.vue.focus = LIGNE_PLANNING;
        for attendu in [1, 2, 3, 0] {
            a.touche(Touche::Cocher);
            assert_eq!(a.decl.planning, attendu);
        }
        a.vue.focus = LIGNE_INACTIVITE;
        a.touche(Touche::Cocher);
        a.vue.focus = LIGNE_CACHES;
        a.touche(Touche::Cocher);
        assert!(a.decl.inactivite && a.decl.caches_auto);
        let mut r = Reglages::default();
        a.ecrire_dans(&mut r);
        let b = Auto::depuis(&r);
        assert_eq!((b.decl.seuil, b.decl.inactivite, b.decl.caches_auto, b.decl.planning), (true, true, true, 0));
        // Entrée sur une ligne de déclencheur ne lance aucun aperçu de règle
        a.vue.focus = LIGNE_SEUIL;
        assert_eq!(a.touche(Touche::Entree), Action::Rien);
    }

    #[test]
    fn tout_nettoyer_demande_un_apercu_puis_une_seule_confirmation() {
        let mut a = Auto::default();
        a.params[1].active = false;
        assert_eq!(a.touche(Touche::Trier(programmes::Tri::Taille)), Action::PreparerTout);
        assert!(a.calcul && a.etape == Etape::Tout);
        let g = a.generation;
        a.poser_tout(g + 1, Ok(pret_de_test(regles::Declencheur::Manuel)));
        assert!(a.calcul, "un autre numéro est jeté");
        a.poser_tout(g, Ok(pret_de_test(regles::Declencheur::Manuel)));
        assert!(!a.calcul && a.tout.is_some());
        assert!(a.question_tout().contains("1 élément"), "{}", a.question_tout());
        assert_eq!(a.touche(Touche::Retour), Action::Rien);
        assert!(a.etape == Etape::Regles && a.tout.is_none(), "annuler ne fait rien partir");
        // Confirmer
        a.touche(Touche::Trier(programmes::Tri::Taille));
        let g = a.generation;
        a.poser_tout(g, Ok(pret_de_test(regles::Declencheur::Manuel)));
        assert_eq!(a.touche(Touche::Entree), Action::AppliquerTout);
        assert_eq!(a.etape, Etape::Travail);
        a.finir_tout(BilanTout { declencheur: regles::Declencheur::Manuel, libre_avant: Some(10), libre_apres: Some(20), regles: Vec::new() });
        assert!(a.etape == Etape::Bilan && a.bilan_tout.is_some() && a.tout.is_none());
        assert!(a.touche(Touche::Entree) == Action::Rien && a.etape == Etape::Regles);
    }

    #[test]
    fn un_apercu_perime_n_est_jamais_applique_il_est_recalcule_a_l_entree() {
        let mut a = Auto::default();
        a.touche(Touche::Trier(programmes::Tri::Taille));
        let g = a.generation;
        let mut vieux = pret_de_test(regles::Declencheur::Manuel);
        vieux.quand = declencheurs::maintenant_s() - declencheurs::VALIDITE_PRET_S - 5;
        a.poser_tout(g, Ok(vieux));
        assert!(a.tout.is_some());
        assert_eq!(a.touche(Touche::Entree), Action::PreparerTout, "relancé au lieu d'appliquer");
        assert!(a.calcul && a.tout.is_none() && a.etape == Etape::Tout && a.generation != g);
        assert!(a.vue.message.as_deref().unwrap().contains("trop ancien"));
    }

    #[test]
    fn la_ligne_caches_seuls_se_dit_sans_effet_si_la_regle_est_desactivee() {
        let mut a = Auto::default();
        a.decl.caches_auto = true;
        a.params[3].active = true;
        assert!(a.ligne_active(LIGNE_CACHES) && !a.ligne_regle(LIGNE_CACHES).1.contains("Sans effet"));
        a.params[3].active = false;
        assert!(!a.ligne_active(LIGNE_CACHES), "inactive tant que CACHES SÛRS est désactivée");
        assert!(a.ligne_regle(LIGNE_CACHES).1.contains("Sans effet"), "{:?}", a.ligne_regle(LIGNE_CACHES));
    }

    #[test]
    fn tout_nettoyer_sans_regle_activee_ou_sans_resultat_ramene_aux_regles() {
        let mut a = Auto::default();
        for p in &mut a.params {
            p.active = false;
        }
        assert_eq!(a.touche(Touche::Trier(programmes::Tri::Taille)), Action::Rien);
        assert!(a.etape == Etape::Regles && a.vue.message.as_deref().unwrap().contains("Aucune règle activée"));
        a.params[0].active = true;
        a.touche(Touche::Trier(programmes::Tri::Taille));
        let g = a.generation;
        a.poser_tout(g, Ok(Pret { parties: Vec::new(), ..pret_de_test(regles::Declencheur::Manuel) }));
        assert!(a.etape == Etape::Regles && a.vue.message.as_deref().unwrap().contains("Rien à nettoyer"));
        a.touche(Touche::Trier(programmes::Tri::Taille));
        let g = a.generation;
        a.poser_tout(g, Err("Téléchargements est introuvable".into()));
        assert!(a.etape == Etape::Regles && a.sous_titre().contains("introuvable"));
        // Quitter la page pendant le calcul le coupe
        a.touche(Touche::Trier(programmes::Tri::Taille));
        a.abandonner();
        assert!(!a.calcul && a.etape == Etape::Regles);
    }

    #[test]
    fn le_journal_s_ouvre_avec_j_se_parcourt_et_se_ferme() {
        let mut a = Auto::default();
        assert_eq!(a.touche(Touche::Journal), Action::LireJournal);
        assert_eq!(a.etape, Etape::Journal);
        let l = |regle, declencheur, detail: &str| LigneJournal { quand: "2026-12-01 10:00:00".into(), regle, declencheur, detail: detail.into() };
        a.poser_journal(vec![l(Regle::Anciens, regles::Declencheur::Seuil, "3 fichiers · 1 Mo"), l(Regle::Caches, regles::Declencheur::Manuel, "2 éléments")]);
        assert_eq!(a.nb_lignes(), 2);
        let (titre, detail, _) = a.ligne_journal(0).unwrap();
        assert!(titre.starts_with("TÉLÉCHARGEMENTS ANCIENS · ") && detail == "3 fichiers · 1 Mo", "{titre}");
        assert!(a.ligne_journal(2).is_none());
        a.touche(Touche::Bas);
        assert_eq!(a.liste.focus, 1);
        a.touche(Touche::Retour);
        assert_eq!(a.etape, Etape::Regles);
    }
}
