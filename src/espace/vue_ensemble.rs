// Page « Vue d'ensemble » (S1 de docs/PLAN-SANTE-PC.md) : cinq tuiles à gauche (CPU, mémoire, disque, réseau, espace libre),
// le détail de la tuile choisie à droite. Ce fichier : l'ÉTAT (tuile choisie, lecteur choisi, échantillonneur) et les
// textes ; le dessin est dans `rendu/sante.rs`, la minuterie de 1 s dans `minuteries/` (`regler_sante`).
//
// Isolation (plan § 4 ter) : l'échantillonneur n'existe que page affichée. `demarrer()` le crée, `arreter()` le libère
// (anneaux vidés, requête PDH fermée) ; la fenêtre appelle `arreter()` dès que la page n'est plus affichée, que la
// fenêtre est réduite, masquée ou la session verrouillée. Aucun fil. Un relevé manquant est un trou, jamais un zéro.
//
// Clavier : Haut / Bas changent de tuile, Gauche / Droite changent de lecteur (tuiles DISQUE et ESPACE LIBRE),
// Tab bascule entre le rail et la page (rôle commun à toutes les pages ESPACE), Échap quitte.
//
// S2 : sur la tuile ESPACE LIBRE, l'historique relevé par le résident (`historique.rs`, `releve.rs`) : P change la
// période, Droite au-delà du dernier lecteur atteint les volumes absents, Entrée mène à NETTOYAGE si la place a baissé.
// Il est lu à `demarrer()`, jamais pendant le dessin, et jeté par `arreter()`.

use super::historique::{self, Baisse, Releve, Volume, PERIODES};
use super::releve;
use super::Touche;
use crate::sante::{courbe, Echantillonneur};
use crate::systeme;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tuile {
    Cpu,
    Memoire,
    Disque,
    Reseau,
    Espace,
}

/// Les tuiles, de haut en bas.
pub const TUILES: [Tuile; 5] = [Tuile::Cpu, Tuile::Memoire, Tuile::Disque, Tuile::Reseau, Tuile::Espace];

impl Tuile {
    /// Libellé affiché (capitales accentuées, règle du 28/11).
    pub fn libelle(self) -> &'static str {
        match self {
            Tuile::Cpu => "CPU",
            Tuile::Memoire => "MÉMOIRE",
            Tuile::Disque => "DISQUE",
            Tuile::Reseau => "RÉSEAU",
            Tuile::Espace => "ESPACE LIBRE",
        }
    }

    /// Cette tuile suit un seul lecteur (le sélecteur Gauche / Droite agit).
    pub fn a_lecteur(self) -> bool {
        matches!(self, Tuile::Disque | Tuile::Espace)
    }
}

/// Ce que la page demande à l'état de la page ESPACE après une touche.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Suite {
    Rien,
    /// Retour au rail (Gauche sur une tuile sans lecteur)
    Rail,
    Quitter,
    /// Entrée sur ESPACE LIBRE après une baisse : montre la page NETTOYAGE, sans rien y lancer
    Nettoyage,
}

pub struct VueEnsemble {
    /// Rang de la tuile choisie dans `TUILES`
    pub tuile: usize,
    /// Lecteur dont on suit le débit et l'espace (`None` tant que la liste n'est pas connue)
    pub lecteur: Option<char>,
    /// L'échantillonneur : `Some` seulement page affichée (voir l'en-tête)
    pub sante: Option<Box<Echantillonneur>>,
    /// Une ligne de texte par tuile, pour le lecteur d'écran : relue toutes les 10 s (un événement par seconde le noierait)
    pub lecture: Vec<String>,
    secondes: u32,
    /// L'historique de l'espace libre : `Some` seulement page affichée
    pub histo: Option<Box<releve::Page>>,
    /// Rang de la période de la courbe dans `PERIODES` (30 jours au départ)
    pub periode: usize,
    /// Rang du volume absent montré par la tuile ESPACE LIBRE ; `None` : le lecteur du sélecteur
    pub absent: Option<usize>,
}

/// Ce que la tuile ESPACE LIBRE montre de l'historique, pour le dessin et le lecteur d'écran
pub struct Courbe<'a> {
    pub releves: &'a [Releve],
    /// Bord droit de la courbe : maintenant, ou le dernier relevé d'un volume absent
    pub fin: u32,
    pub jours: u32,
    pub absent: Option<&'a Volume>,
    /// Pourquoi il n'y a pas de courbe
    pub message: Option<&'static str>,
    pub baisse: Option<Baisse>,
    /// Lecteur et nombre de jours avant qu'il soit plein, au rythme actuel
    pub prevision: Option<(char, u32)>,
    pub nettoyages: &'a [u32],
    pub actif: bool,
}

pub const NON_LU: &str = "HISTORIQUE NON LU : ROUVREZ LA PAGE";
pub const NON_FIXE: &str = "PAS D'HISTORIQUE : SEULS LES DISQUES FIXES SONT RELEVÉS";
pub const VIDE: &str = "AUCUN RELEVÉ : LE RÉSIDENT RELÈVE UNE FOIS PAR HEURE";
pub const COUPE: &str = "RELEVÉ DÉSACTIVÉ : RÉGLAGES, HISTORIQUE DE L'ESPACE LIBRE";

/// « C: PLEINE DANS ENVIRON 23 JOURS À CE RYTHME »
pub fn texte_prevision((lettre, n): (char, u32)) -> String {
    let jours = if n > 1 { "JOURS" } else { "JOUR" };
    format!("{lettre}: PLEINE DANS ENVIRON {n} {jours} À CE RYTHME")
}

/// Période de rafraîchissement du texte lu par le lecteur d'écran (secondes)
const PERIODE_LECTURE: u32 = 10;

impl Default for VueEnsemble {
    fn default() -> Self {
        Self::nouvelle()
    }
}

impl VueEnsemble {
    pub fn nouvelle() -> Self {
        VueEnsemble { tuile: 0, lecteur: None, sante: None, lecture: Vec::new(), secondes: 0, histo: None, periode: 1, absent: None }
    }

    pub fn tuile_courante(&self) -> Tuile {
        TUILES[self.tuile.min(TUILES.len() - 1)]
    }

    /// L'échantillonneur tourne-t-il ? (faux dès que la page n'est plus affichée)
    pub fn actif(&self) -> bool {
        self.sante.is_some()
    }

    /// Crée l'échantillonneur, choisit le lecteur (celui du système au départ) et prend un premier relevé : le suivant, une
    /// seconde plus tard, a donc déjà de quoi calculer ses débits. Sans effet s'il tourne déjà.
    pub fn demarrer(&mut self) {
        if self.sante.is_some() {
            return;
        }
        // Sans requête PDH : `choisir_lecteur` ouvre la seule requête utile ; la liste des lecteurs n'est lue qu'une fois
        let mut s = Box::new(Echantillonneur::sans_requete());
        s.actualiser_lecteurs();
        s.synthese_faite();
        let liste: Vec<char> = s.lecteurs.iter().map(|l| l.lettre).collect();
        // Un lecteur déjà choisi (page rouverte dans la même session de page) est gardé s'il existe toujours
        let systeme = std::env::var("SystemDrive").ok().and_then(|d| d.chars().next());
        let choisi = self.lecteur.filter(|l| liste.contains(l)).or_else(|| lecteur_initial(&liste, systeme));
        self.lecteur = choisi;
        s.choisir_lecteur(choisi);
        s.echantillonner();
        self.sante = Some(s);
        self.secondes = 0;
        self.histo = Some(Box::new(releve::charger()));
        self.absent = None;
        self.rafraichir_lecture();
    }

    /// Libère tout : l'échantillonneur est vidé puis jeté (requête PDH fermée), le texte lu est oublié. Idempotent.
    pub fn arreter(&mut self) {
        if let Some(mut s) = self.sante.take() {
            s.liberer();
        }
        self.lecture = Vec::new();
        self.secondes = 0;
        self.histo = None;
        self.absent = None;
    }

    /// Un relevé (appelé par la minuterie d'une seconde).
    pub fn tick(&mut self) {
        let Some(s) = self.sante.as_mut() else { return };
        s.echantillonner();
        self.secondes = self.secondes.wrapping_add(1);
        if self.secondes % PERIODE_LECTURE == 0 {
            self.rafraichir_lecture();
        }
    }

    fn rafraichir_lecture(&mut self) {
        self.lecture = match self.sante.as_deref() {
            Some(s) => TUILES.iter().map(|&t| ligne_texte(t, s)).collect(),
            None => Vec::new(),
        };
        let texte = texte_historique(&self.courbe(releve::maintenant()));
        let absent = self.absent.is_some();
        if let Some(l) = self.lecture.get_mut(TUILES.len() - 1) {
            // Un volume absent remplace la ligne : l'espace du lecteur branché n'est plus ce qui est montré
            *l = if absent { texte } else { format!("{l}. {texte}") };
        }
    }

    /// Les volumes de l'historique qui ne sont plus branchés
    fn nb_absents(&self) -> usize {
        self.histo.as_deref().map_or(0, |p| p.absents().count())
    }

    /// Ce que montre l'historique à l'instant `maintenant` (rien n'est lu sur le disque ici)
    pub fn courbe(&self, maintenant: u32) -> Courbe<'_> {
        let jours = PERIODES[self.periode % PERIODES.len()];
        let mut c = Courbe { releves: &[], fin: maintenant, jours, absent: None, message: None, baisse: None, prevision: None, nettoyages: &[], actif: true };
        let Some(p) = self.histo.as_deref() else {
            c.message = Some(NON_LU);
            return c;
        };
        c.nettoyages = &p.nettoyages;
        c.actif = p.actif;
        if let Some(v) = self.absent.and_then(|k| p.absents().nth(k)) {
            // La période finit à son dernier relevé : sinon un volume parti depuis longtemps n'aurait plus de courbe
            let passes = &v.releves[..v.releves.partition_point(|x| x.t <= maintenant)];
            (c.releves, c.absent) = (passes, Some(v));
            c.fin = passes.last().map_or(maintenant, |x| x.t);
            c.message = passes.is_empty().then_some(VIDE);
            return c;
        }
        let Some(l) = self.lecteur else {
            c.message = Some(VIDE);
            return c;
        };
        c.releves = p.volume_de(l).map_or(&[], |v| &v.releves[..]);
        c.message = if p.probleme.is_some() {
            p.probleme
        } else if !p.presents.iter().any(|x| x.0 == l) {
            Some(NON_FIXE)
        } else if !c.releves.iter().any(|x| x.t <= maintenant) {
            Some(if p.actif { VIDE } else { COUPE })
        } else {
            None
        };
        if c.message.is_none() {
            c.baisse = historique::baisse(c.releves, maintenant);
            c.prevision = historique::prevision(c.releves, maintenant).map(|n| (l, n));
        }
        c
    }

    /// Touche P : 7, 30, 90 jours
    pub fn changer_periode(&mut self) {
        self.periode = (self.periode + 1) % PERIODES.len();
        self.rafraichir_lecture();
    }

    /// Gauche / Droite sur ESPACE LIBRE : les lecteurs branchés, puis les volumes absents de l'historique
    fn deplacer_volume(&mut self, delta: i32) {
        match self.absent {
            None if delta > 0 && self.nb_absents() > 0 && self.liste_lecteurs().last().copied() == self.lecteur => self.absent = Some(0),
            None => return self.deplacer_lecteur(delta),
            Some(0) if delta < 0 => self.absent = None,
            Some(k) => self.absent = Some((k as i64 + delta as i64).clamp(0, self.nb_absents().saturating_sub(1) as i64) as usize),
        }
        self.rafraichir_lecture();
    }

    /// Choisit la tuile `k` (borné aux tuiles qui existent).
    pub fn choisir_tuile(&mut self, k: usize) {
        self.aller_a(k.min(TUILES.len() - 1));
    }

    fn aller_a(&mut self, k: usize) {
        if k != self.tuile {
            self.tuile = k;
            // Le volume absent n'appartient qu'à la tuile ESPACE LIBRE
            if self.absent.take().is_some() {
                self.rafraichir_lecture();
            }
        }
    }

    /// Tuile suivante (`delta` = 1) ou précédente (-1) ; aux bornes elle ne bouge pas (pas de bouclage).
    pub fn deplacer_tuile(&mut self, delta: i32) {
        self.aller_a((self.tuile as i32 + delta).clamp(0, TUILES.len() as i32 - 1) as usize);
    }

    /// Lecteurs connus, dans l'ordre alphabétique (vide tant que la page n'a pas démarré).
    pub fn liste_lecteurs(&self) -> Vec<char> {
        self.sante.as_deref().map_or_else(Vec::new, |s| s.lecteurs.iter().map(|l| l.lettre).collect())
    }

    /// Lecteur suivant (`delta` = 1) ou précédent (-1) ; l'échantillonneur change de requête PDH et prend de suite un
    /// relevé de l'espace. Aux bornes de la liste, rien ne change.
    pub fn deplacer_lecteur(&mut self, delta: i32) {
        let liste = self.liste_lecteurs();
        let nouveau = lecteur_voisin(&liste, self.lecteur, delta);
        if nouveau == self.lecteur {
            return;
        }
        self.lecteur = nouveau;
        if let Some(s) = self.sante.as_mut() {
            s.choisir_lecteur(nouveau);
            s.relever_espace();
        }
        self.rafraichir_lecture();
    }

    /// Une touche de la page (zone « page », pas le rail).
    pub fn touche(&mut self, t: Touche) -> Suite {
        match t {
            Touche::Haut => self.deplacer_tuile(-1),
            Touche::Bas => self.deplacer_tuile(1),
            Touche::Debut => self.choisir_tuile(0),
            Touche::Fin => self.choisir_tuile(TUILES.len() - 1),
            Touche::Gauche if self.tuile_courante() == Tuile::Espace => self.deplacer_volume(-1),
            Touche::Droite if self.tuile_courante() == Tuile::Espace => self.deplacer_volume(1),
            Touche::Gauche if self.tuile_courante().a_lecteur() => self.deplacer_lecteur(-1),
            Touche::Droite if self.tuile_courante().a_lecteur() => self.deplacer_lecteur(1),
            Touche::Periode if self.tuile_courante() == Tuile::Espace => self.changer_periode(),
            Touche::Entree if self.tuile_courante() == Tuile::Espace && self.courbe(releve::maintenant()).baisse.is_some() => return Suite::Nettoyage,
            Touche::Gauche => return Suite::Rail,
            Touche::Retour => return Suite::Quitter,
            _ => {}
        }
        Suite::Rien
    }
}

/// Lecteur de départ : celui du système s'il est dans la liste, sinon le premier ; `None` si la liste est vide.
pub fn lecteur_initial(liste: &[char], systeme: Option<char>) -> Option<char> {
    let systeme = systeme.map(|c| c.to_ascii_uppercase());
    systeme.filter(|s| liste.contains(s)).or_else(|| liste.first().copied())
}

/// Lecteur voisin de `courant` dans `liste` : `delta` rangs plus loin, borné aux extrémités. Un lecteur absent de la liste
/// (clé retirée) donne le premier.
pub fn lecteur_voisin(liste: &[char], courant: Option<char>, delta: i32) -> Option<char> {
    if liste.is_empty() {
        return None;
    }
    let Some(pos) = courant.and_then(|c| liste.iter().position(|&l| l == c)) else { return liste.first().copied() };
    let k = (pos as i32 + delta).clamp(0, liste.len() as i32 - 1) as usize;
    Some(liste[k])
}

// ---------------------------------------------------------------------------------------------------------------------
// Textes et valeurs : fonctions pures de l'échantillonneur, donc testables sans fenêtre.

/// « 23 % » ou « — » (relevé manquant, jamais un zéro inventé).
pub fn pourcent(v: Option<f32>) -> String {
    v.map_or("—".to_string(), |v| format!("{v:.0} %"))
}

/// « 1,2 MO/S » ou « — ».
pub fn debit(v: Option<f32>) -> String {
    v.map_or("—".to_string(), |v| format!("{}/S", systeme::taille(v.max(0.0) as u64)))
}

fn octets(v: u64) -> String {
    systeme::taille(v)
}

/// Utilisation totale du CPU au dernier relevé : utilisateur + noyau (en %, bornée à 100). `None` si l'un des deux manque.
pub fn cpu_total(s: &Echantillonneur) -> Option<f32> {
    Some((s.cpu_utilisateur.dernier()? + s.cpu_noyau.dernier()?).min(100.0))
}

/// Pourcentage qui décide de l'accent d'une tuile : seuls le temps actif du disque et la mémoire utilisée en ont un.
pub fn valeur_d_alerte(t: Tuile, s: &Echantillonneur) -> Option<f32> {
    match t {
        Tuile::Memoire => s.memoire_utilisee.dernier(),
        Tuile::Disque => s.disque_actif.dernier(),
        _ => None,
    }
}

/// La tuile est-elle au-dessus du seuil d'accent (90 %) ?
pub fn en_alerte(t: Tuile, s: &Echantillonneur) -> bool {
    courbe::depasse_seuil(valeur_d_alerte(t, s))
}

/// Nom du lecteur suivi : « C: » ou « tous les disques ».
fn nom_lecteur(s: &Echantillonneur) -> String {
    s.lecteur.map_or("tous les disques".to_string(), |l| format!("{l}:"))
}

/// Grande valeur de la tuile.
pub fn valeur_grande(t: Tuile, s: &Echantillonneur) -> String {
    match t {
        Tuile::Cpu => pourcent(cpu_total(s)),
        Tuile::Memoire => pourcent(s.memoire_utilisee.dernier()),
        Tuile::Disque => pourcent(s.disque_actif.dernier()),
        Tuile::Reseau => debit(s.reseau_recu.dernier()),
        Tuile::Espace => s.espace_courant.map_or("—".to_string(), |(libre, _)| octets(libre)),
    }
}

/// Courte ligne sous la grande valeur de la tuile (en capitales, ce que la tuile peut porter sans déborder).
pub fn sous_ligne(t: Tuile, s: &Echantillonneur) -> String {
    match t {
        Tuile::Cpu => match (s.cpu_utilisateur.dernier(), s.cpu_noyau.dernier()) {
            (Some(u), Some(k)) => format!("UTILISATEUR {u:.0} · SYSTÈME {k:.0}"),
            _ => "MESURE EN COURS".to_string(),
        },
        Tuile::Memoire => match s.memoire_courante {
            Some(m) => format!("{} SUR {}", octets(m.utilisee), octets(m.total)),
            None => "INDISPONIBLE".to_string(),
        },
        Tuile::Disque => format!("{} · ACTIF", s.lecteur.map_or("TOUS".to_string(), |l| format!("{l}:"))),
        Tuile::Reseau => format!("ÉMIS {}", debit(s.reseau_emis.dernier())),
        Tuile::Espace => match s.espace_courant {
            Some((_, total)) => format!("SUR {} · {}", octets(total), s.lecteur.map_or(String::new(), |l| format!("{l}:"))),
            None => "INDISPONIBLE".to_string(),
        },
    }
}

/// Ligne lue par le lecteur d'écran, équivalent texte de la courbe (plan A2) : tout ce que montre la tuile, en clair.
pub fn ligne_texte(t: Tuile, s: &Echantillonneur) -> String {
    match t {
        Tuile::Cpu => match (cpu_total(s), s.cpu_utilisateur.dernier(), s.cpu_noyau.dernier()) {
            (Some(total), Some(u), Some(k)) => format!("CPU {total:.0} %, utilisateur {u:.0}, système {k:.0}"),
            _ => "CPU, mesure en cours".to_string(),
        },
        Tuile::Memoire => match s.memoire_courante {
            Some(m) => format!(
                "Mémoire {} %, utilisée {} sur {}, cache {}, libre {}",
                format!("{:.0}", m.pourcent_utilisee()),
                octets(m.utilisee),
                octets(m.total),
                octets(m.cache),
                octets(m.libre)
            ),
            None => "Mémoire, indisponible".to_string(),
        },
        Tuile::Disque => {
            let global = if s.debit_global { " (tous les disques : ce lecteur n'est pas mesurable)" } else { "" };
            format!(
                "Disque {}, actif {}, lecture {}, écriture {}{global}",
                nom_lecteur(s),
                pourcent(s.disque_actif.dernier()),
                debit(s.disque_lecture.dernier()),
                debit(s.disque_ecriture.dernier())
            )
        }
        Tuile::Reseau => format!("Réseau, reçu {}, émis {}", debit(s.reseau_recu.dernier()), debit(s.reseau_emis.dernier())),
        Tuile::Espace => match s.espace_courant {
            Some((libre, total)) => format!("Espace libre {}, {} sur {}", nom_lecteur(s), octets(libre), octets(total)),
            None => format!("Espace libre {}, indisponible", nom_lecteur(s)),
        },
    }
}

/// L'historique en une phrase, pour le lecteur d'écran (équivalent texte de la courbe)
pub fn texte_historique(c: &Courbe) -> String {
    let mut t = match c.absent {
        Some(v) => format!(
            "Espace libre {}: ABSENT, {} libres sur {} au dernier relevé. ",
            v.lettre,
            c.releves.last().map_or("—".to_string(), |x| octets((x.libre as u64) << 20)),
            octets((v.total as u64) << 20)
        ),
        None => String::new(),
    };
    if let Some(m) = c.message {
        return t + &m.to_lowercase();
    }
    let f = historique::fenetre(c.releves, c.fin, c.jours);
    match (f.iter().map(|x| x.libre).min(), f.iter().map(|x| x.libre).max()) {
        (Some(bas), Some(haut)) => {
            t += &format!(
                "historique sur {} jours : de {} à {} libres, {} % sans relevé",
                c.jours,
                octets((bas as u64) << 20),
                octets((haut as u64) << 20),
                historique::sans_releve(c.releves, c.fin, c.jours)
            )
        }
        _ => t += &format!("aucun relevé sur ces {} jours", c.jours),
    }
    if let Some(b) = &c.baisse {
        t += &format!(", {}, Entrée : nettoyage", historique::texte_baisse(b).to_lowercase());
    }
    if let Some(p) = c.prevision {
        t += &format!(", {}", texte_prevision(p).to_lowercase());
    }
    if !c.actif {
        t += ", relevé désactivé";
    }
    t
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tuiles_cinq_libelles_en_capitales_accentuees() {
        let l: Vec<_> = TUILES.iter().map(|t| t.libelle()).collect();
        assert_eq!(l, vec!["CPU", "MÉMOIRE", "DISQUE", "RÉSEAU", "ESPACE LIBRE"]);
        assert!(Tuile::Disque.a_lecteur() && Tuile::Espace.a_lecteur());
        assert!(!Tuile::Cpu.a_lecteur() && !Tuile::Memoire.a_lecteur() && !Tuile::Reseau.a_lecteur());
    }

    #[test]
    fn navigation_tuile_suivante_precedente_et_bornes() {
        let mut v = VueEnsemble::nouvelle();
        assert_eq!(v.tuile_courante(), Tuile::Cpu);
        v.deplacer_tuile(-1);
        assert_eq!(v.tuile, 0, "borne haute : on ne boucle pas");
        for attendu in [1, 2, 3, 4, 4, 4] {
            v.deplacer_tuile(1);
            assert_eq!(v.tuile, attendu);
        }
        assert_eq!(v.tuile_courante(), Tuile::Espace);
        v.deplacer_tuile(-1);
        assert_eq!(v.tuile_courante(), Tuile::Reseau);
        v.choisir_tuile(99);
        assert_eq!(v.tuile, 4, "un rang hors limites est borné");
        v.choisir_tuile(0);
        assert_eq!(v.tuile, 0);
    }

    #[test]
    fn touches_haut_bas_debut_fin_echap() {
        let mut v = VueEnsemble::nouvelle();
        assert_eq!(v.touche(Touche::Bas), Suite::Rien);
        assert_eq!(v.touche(Touche::Bas), Suite::Rien);
        assert_eq!(v.tuile_courante(), Tuile::Disque);
        v.touche(Touche::Fin);
        assert_eq!(v.tuile_courante(), Tuile::Espace);
        v.touche(Touche::Debut);
        assert_eq!(v.tuile_courante(), Tuile::Cpu);
        v.touche(Touche::Haut);
        assert_eq!(v.tuile, 0);
        assert_eq!(v.touche(Touche::Retour), Suite::Quitter);
        // Gauche sur une tuile sans lecteur : retour au rail ; Droite ne fait rien
        assert_eq!(v.touche(Touche::Gauche), Suite::Rail);
        assert_eq!(v.touche(Touche::Droite), Suite::Rien);
    }

    #[test]
    fn lecteur_initial_prefere_le_systeme_sinon_le_premier() {
        let liste = ['C', 'D', 'E'];
        assert_eq!(lecteur_initial(&liste, Some('D')), Some('D'));
        assert_eq!(lecteur_initial(&liste, Some('d')), Some('D'));
        assert_eq!(lecteur_initial(&liste, Some('Z')), Some('C'));
        assert_eq!(lecteur_initial(&liste, None), Some('C'));
        assert_eq!(lecteur_initial(&[], Some('C')), None);
    }

    #[test]
    fn lecteur_voisin_borne_et_absent() {
        let liste = ['C', 'D', 'F'];
        assert_eq!(lecteur_voisin(&liste, Some('C'), 1), Some('D'));
        assert_eq!(lecteur_voisin(&liste, Some('D'), 1), Some('F'));
        assert_eq!(lecteur_voisin(&liste, Some('F'), 1), Some('F'), "dernier : on reste");
        assert_eq!(lecteur_voisin(&liste, Some('C'), -1), Some('C'), "premier : on reste");
        assert_eq!(lecteur_voisin(&liste, Some('F'), -1), Some('D'));
        assert_eq!(lecteur_voisin(&liste, Some('Q'), 1), Some('C'), "lecteur retiré : retour au premier");
        assert_eq!(lecteur_voisin(&liste, None, 1), Some('C'));
        assert_eq!(lecteur_voisin(&[], Some('C'), 1), None);
    }

    #[test]
    fn selecteur_de_lecteur_sur_la_page_demarree() {
        let mut v = VueEnsemble::nouvelle();
        v.demarrer();
        assert!(v.actif());
        let liste = v.liste_lecteurs();
        assert!(liste.contains(&'C'));
        assert!(v.lecteur.is_some_and(|l| liste.contains(&l)));
        // Sur une tuile à lecteur, Droite puis Gauche reviennent au lecteur de départ (ou restent aux bornes)
        v.choisir_tuile(2);
        let depart = v.lecteur;
        v.touche(Touche::Droite);
        v.touche(Touche::Gauche);
        let apres = v.lecteur;
        assert!(apres == depart || liste.len() == 1 || liste.last() == depart.as_ref(), "{depart:?} -> {apres:?}");
        // L'échantillonneur suit le choix
        assert_eq!(v.sante.as_ref().unwrap().lecteur, v.lecteur);
        v.arreter();
    }

    /// Page démarrée sur une série synthétique : un disque fixe (le dernier lecteur) et deux volumes absents
    fn avec_historique() -> VueEnsemble {
        use historique::{Historique, HEURE_S, JOUR_S};
        let mut v = VueEnsemble::nouvelle();
        v.demarrer();
        let l = *v.liste_lecteurs().last().expect("un lecteur au moins");
        v.lecteur = Some(l);
        let fin = releve::maintenant();
        let volume = |n: u8, lettre, recul: u32| Volume {
            guid: [n; 16],
            lettre,
            total: 500 * 1024,
            vu: fin - recul * JOUR_S,
            // 1 Gio perdu par jour pendant dix jours, 23 Gio restants
            releves: (0..=240).map(|i| Releve { t: fin - recul * JOUR_S - (240 - i) * HEURE_S, libre: 23 * 1024 + (240 - i) * 1024 / 24 }).collect(),
        };
        let historique = Historique { volumes: vec![volume(1, l, 0), volume(2, 'X', 100), volume(3, 'Y', 3)] };
        v.histo = Some(Box::new(releve::Page { historique, presents: vec![(l, [1; 16])], nettoyages: vec![fin - JOUR_S], probleme: None, actif: true }));
        v.choisir_tuile(TUILES.len() - 1);
        v.rafraichir_lecture();
        v
    }

    #[test]
    fn clavier_la_periode_tourne_sur_la_tuile_espace_seulement() {
        let mut v = avec_historique();
        assert_eq!(v.courbe(releve::maintenant()).jours, 30, "30 jours au départ");
        for attendu in [90, 7, 30] {
            assert_eq!(v.touche(Touche::Periode), Suite::Rien);
            assert_eq!(v.courbe(releve::maintenant()).jours, attendu);
            assert!(v.lecture[4].contains(&format!("historique sur {attendu} jours")), "{}", v.lecture[4]);
        }
        v.choisir_tuile(0);
        v.touche(Touche::Periode);
        assert_eq!(v.periode, 1);
        v.arreter();
    }

    #[test]
    fn clavier_volumes_absents_apres_le_dernier_lecteur() {
        let mut v = avec_historique();
        let l = v.lecteur;
        let t = releve::maintenant();
        assert!(v.courbe(t).absent.is_none());
        v.touche(Touche::Droite);
        assert_eq!(v.courbe(t).absent.map(|a| a.lettre), Some('X'));
        // Parti depuis cent jours : la courbe finit à son dernier relevé, elle reste consultable
        let c = v.courbe(t);
        assert!(c.fin < t - 99 * historique::JOUR_S && !historique::fenetre(c.releves, c.fin, 7).is_empty());
        assert!(c.baisse.is_none() && c.prevision.is_none(), "rien n'est annoncé pour un absent");
        assert!(v.lecture[4].starts_with("Espace libre X: ABSENT"), "{}", v.lecture[4]);
        assert_eq!(v.touche(Touche::Entree), Suite::Rien);
        v.touche(Touche::Droite);
        v.touche(Touche::Droite);
        assert_eq!(v.courbe(t).absent.map(|a| a.lettre), Some('Y'), "borne : on ne boucle pas");
        v.touche(Touche::Gauche);
        v.touche(Touche::Gauche);
        assert!(v.absent.is_none() && v.lecteur == l, "retour au dernier lecteur branché");
        // Changer de tuile oublie l'absent ; la tuile DISQUE ne l'atteint jamais
        v.touche(Touche::Droite);
        v.touche(Touche::Haut);
        assert_eq!(v.absent, None);
        v.choisir_tuile(2);
        v.touche(Touche::Droite);
        assert_eq!(v.absent, None);
        v.arreter();
        assert!(v.histo.is_none() && v.absent.is_none(), "rien gardé en quittant la page");
    }

    #[test]
    fn entree_mene_a_nettoyage_seulement_apres_une_baisse() {
        let mut v = avec_historique();
        let c = v.courbe(releve::maintenant());
        assert_eq!(c.baisse.map(|b| b.jours), Some(3));
        let p = c.prevision.expect("dix jours de baisse");
        assert!((22..=24).contains(&p.1));
        assert_eq!(v.touche(Touche::Entree), Suite::Nettoyage);
        for r in &mut v.histo.as_mut().unwrap().historique.volumes[0].releves {
            r.libre = 23 * 1024;
        }
        assert_eq!(v.touche(Touche::Entree), Suite::Rien, "place stable : Entrée ne mène nulle part");
        v.arreter();
    }

    #[test]
    fn historique_vide_coupe_ou_lecteur_non_fixe() {
        let mut v = avec_historique();
        let t = releve::maintenant();
        v.histo.as_mut().unwrap().historique.volumes.clear();
        assert_eq!(v.courbe(t).message, Some(VIDE));
        assert!(texte_historique(&v.courbe(t)).contains("le résident relève une fois par heure"));
        v.histo.as_mut().unwrap().actif = false;
        assert_eq!(v.courbe(t).message, Some(COUPE));
        v.histo.as_mut().unwrap().presents.clear();
        assert_eq!(v.courbe(t).message, Some(NON_FIXE));
        v.arreter();
        assert_eq!(v.courbe(t).message, Some(NON_LU));
    }

    #[test]
    fn texte_de_la_prevision() {
        assert_eq!(texte_prevision(('C', 23)), "C: PLEINE DANS ENVIRON 23 JOURS À CE RYTHME");
        assert_eq!(texte_prevision(('D', 1)), "D: PLEINE DANS ENVIRON 1 JOUR À CE RYTHME");
    }

    #[test]
    fn page_demarree_puis_arretee_ne_garde_rien() {
        let mut v = VueEnsemble::nouvelle();
        assert!(!v.actif());
        v.demarrer();
        v.tick();
        assert!(v.actif());
        assert_eq!(v.lecture.len(), TUILES.len(), "une ligne de texte par tuile");
        v.arreter();
        assert!(!v.actif() && v.lecture.is_empty());
        assert!(v.sante.is_none() && v.histo.is_none());
        v.arreter(); // idempotent
        v.tick(); // sans échantillonneur : sans effet, sans panique
        assert!(!v.actif());
    }

    #[test]
    fn textes_d_une_tuile_sans_mesure_ne_inventent_rien() {
        let s = Echantillonneur::nouveau();
        assert_eq!(ligne_texte(Tuile::Cpu, &s), "CPU, mesure en cours");
        assert_eq!(valeur_grande(Tuile::Cpu, &s), "—");
        assert_eq!(valeur_grande(Tuile::Memoire, &s), "—");
        assert_eq!(valeur_grande(Tuile::Reseau, &s), "—");
        assert_eq!(valeur_grande(Tuile::Espace, &s), "—");
        assert_eq!(ligne_texte(Tuile::Memoire, &s), "Mémoire, indisponible");
        assert!(ligne_texte(Tuile::Disque, &s).starts_with("Disque tous les disques, actif —"));
        assert!(!en_alerte(Tuile::Disque, &s) && !en_alerte(Tuile::Memoire, &s));
    }

    #[test]
    fn texte_cpu_utilisateur_et_systeme() {
        let mut s = Echantillonneur::nouveau();
        s.cpu_utilisateur.pousser(Some(15.0));
        s.cpu_noyau.pousser(Some(8.0));
        assert_eq!(ligne_texte(Tuile::Cpu, &s), "CPU 23 %, utilisateur 15, système 8");
        assert_eq!(valeur_grande(Tuile::Cpu, &s), "23 %");
        assert_eq!(sous_ligne(Tuile::Cpu, &s), "UTILISATEUR 15 · SYSTÈME 8");
        // Un des deux relevés manque : pas de demi-total
        s.cpu_noyau.pousser(None);
        assert_eq!(cpu_total(&s), None);
    }

    #[test]
    fn accent_seulement_au_dela_de_90_pour_disque_et_memoire() {
        let mut s = Echantillonneur::nouveau();
        s.disque_actif.pousser(Some(90.0));
        s.memoire_utilisee.pousser(Some(95.0));
        s.cpu_utilisateur.pousser(Some(99.0));
        s.cpu_noyau.pousser(Some(1.0));
        assert!(!en_alerte(Tuile::Disque, &s), "90 pile n'est pas au-delà");
        assert!(en_alerte(Tuile::Memoire, &s));
        assert!(!en_alerte(Tuile::Cpu, &s), "le CPU n'a jamais d'accent");
        assert!(!en_alerte(Tuile::Reseau, &s) && !en_alerte(Tuile::Espace, &s));
        s.disque_actif.pousser(Some(91.0));
        assert!(en_alerte(Tuile::Disque, &s));
    }

    #[test]
    fn debit_et_pourcent_formates() {
        assert_eq!(pourcent(Some(23.4)), "23 %");
        assert_eq!(pourcent(None), "—");
        assert_eq!(debit(Some(0.0)), "0 O/S");
        assert_eq!(debit(Some(1_572_864.0)), "1,5 MO/S");
        assert_eq!(debit(None), "—");
    }

    #[test]
    fn texte_disque_dit_quand_le_debit_est_global() {
        let mut s = Echantillonneur::nouveau();
        s.lecteur = Some('C');
        s.debit_global = true;
        assert!(ligne_texte(Tuile::Disque, &s).contains("tous les disques"));
        s.debit_global = false;
        assert!(!ligne_texte(Tuile::Disque, &s).contains("tous les disques"));
    }

    #[test]
    fn demarrer_une_seule_synthese_des_lecteurs() {
        let mut v = VueEnsemble::nouvelle();
        v.demarrer();
        let s = v.sante.as_deref().expect("échantillonneur créé");
        assert!(!s.lecteurs.is_empty(), "la liste des lecteurs est lue à l'entrée");
        assert!(s.lecteur.is_some() && s.espace_courant.is_some() || s.lecteur.is_none());
        // ticks à 1 après `demarrer` : le premier `tick` ne relit pas tous les lecteurs une seconde fois
        let ticks_avant = s.lecteurs.len();
        v.tick();
        assert_eq!(v.sante.as_deref().unwrap().lecteurs.len(), ticks_avant);
        v.arreter();
    }

    /// Durée de `demarrer()` : `cargo test --release mesure_demarrer -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn mesure_demarrer() {
        for essai in 0..5 {
            let mut v = VueEnsemble::nouvelle();
            let t = std::time::Instant::now();
            v.demarrer();
            println!("demarrer() essai {} : {:.2} ms", essai + 1, t.elapsed().as_secs_f64() * 1000.0);
            v.arreter();
        }
    }
}
