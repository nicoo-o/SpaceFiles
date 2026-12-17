// Menus au style Nothing, dessinés dans la fenêtre : boutons de la barre d'actions et clic droit.
// Police Doto, point rouge pour l'état en cours, séparateurs en pointillés, sous-menus.
// Le menu complet de Windows reste à un clic (« PLUS D'OPTIONS », ou Maj+clic droit).

use windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F;

use crate::app::Cible;
use crate::palette::Commande;
use crate::rendu::{dedans, rect};

/// Contenu d'un menu, avant mise en forme
pub enum Choix {
    /// Commande, cochée (état en cours)
    Commande(Commande, bool),
    Separation,
    Sous(&'static str, Vec<Choix>),
    /// Le menu clic droit complet de Windows
    PlusOptions,
    /// Action hors palette : verbe Windows, application de OUVRIR AVEC
    Autre(String, Autre),
    /// Rangée d'icônes en haut du menu (couper, copier, renommer…) : bouton de la barre et commande lancée
    Icones(Vec<(crate::barre::Outil, Commande)>),
}

/// Actions propres aux menus (pas de commande de palette)
#[derive(Clone, Copy)]
pub enum Autre {
    /// Verbe du Shell sur les éléments choisis (« runas », « setdesktopwallpaper », « print »…)
    Verbe(&'static str),
    /// k-ième application proposée pour ouvrir le fichier
    Application(usize),
    /// Boîte « Ouvrir avec » de Windows
    ChoisirApplication,
    /// Ouvre le dossier choisi dans l'autre panneau
    AutrePanneau,
    /// Copie (false) ou déplace (true) la sélection dans le dossier de l'autre panneau
    VersAutre(bool),
    /// Barre d'état : tout désélectionner, copier les noms des éléments choisis
    Deselectionner,
    CopierNoms,
    /// Met les éléments choisis dans le k-ième groupe, ou les en retire s'ils y sont tous
    BasculerGroupe(usize),
    /// Demande un nom (palette) et met les éléments choisis dans ce nouveau groupe
    NouveauGroupe,
    /// Retire les éléments choisis du groupe ouvert
    RetirerDuGroupe,
    /// Groupe k du volet : ouvrir, ouvrir dans un onglet, renommer, couleur, supprimer
    OuvrirGroupe(usize),
    OngletGroupe(usize),
    RenommerGroupe(usize),
    CouleurGroupe(usize, char),
    SupprimerGroupe(usize),
    /// Après un glisser avec le bouton droit : 0 copier, 1 déplacer, 2 raccourcis, 3 annuler
    DeposerIci(u8),
    /// En-tête de la liste : montrer ou cacher une colonne (bit COL_*), date montrée (0, 1, 2)
    BasculerColonne(u32),
    /// Regrouper l'affichage : rang dans Regroupement::TOUS
    Regrouper(u8),
    /// Sessions d'onglets : ouvrir, supprimer (rang dans les réglages)
    OuvrirSession(usize),
    /// Téléchargements : ouvrir le dossier de la copie trouvée ailleurs
    AllerCopie,
    /// SFTP : télécharger les éléments choisis
    TelechargerSftp,
    SupprimerSession(usize),
    RenommerSession(usize),
    DateMontree(u32),
    /// T13 : poser `& {fichier} ` (le programme choisi, cité) sur la ligne du terminal, sans le lancer
    ExecuterTerminal,
    /// « CONVERTIR » sans ffmpeg installé : ouvre la carte de consentement du téléchargement
    FfmpegRequis,
}

pub enum Genre {
    Commande(Commande),
    Separation,
    Sous(Vec<Ligne>),
    PlusOptions,
    Autre(Autre),
    /// Bouton, commande, possible ?
    Icones(Vec<(crate::barre::Outil, Commande, bool)>),
}

pub struct Ligne {
    pub libelle: String,
    pub raccourci: String,
    pub coche: bool,
    pub actif: bool,
    pub genre: Genre,
}

impl Ligne {
    pub fn choisissable(&self) -> bool {
        self.actif && !matches!(self.genre, Genre::Separation | Genre::Icones(_))
    }

    fn hauteur(&self) -> f32 {
        match self.genre {
            Genre::Separation => HAUTEUR_SEPARATION,
            Genre::Icones(_) => HAUTEUR_ICONES,
            _ => HAUTEUR,
        }
    }
}

pub const MARGE: f32 = 6.0;
pub const HAUTEUR: f32 = 30.0;
pub const HAUTEUR_SEPARATION: f32 = 11.0;
/// Rangée d'icônes : les points, et le nom de l'icône survolée dessous
pub const HAUTEUR_ICONES: f32 = 54.0;

pub struct Niveau {
    pub lignes: Vec<Ligne>,
    pub x: f32,
    pub y: f32,
    pub largeur: f32,
    pub survol: Option<usize>,
    /// Sous-menu : ligne du parent qui l'a ouvert
    pub origine: usize,
    /// Icône survolée dans la rangée d'icônes
    pub icone: Option<usize>,
    /// Défilement (DIP) d'un niveau plus haut que la zone visible : les lignes montent d'autant (QUI3-b)
    pub decalage: f32,
    /// Hauteur la plus grande que le cadre peut prendre (zone visible moins les bords) ; `placer` la fixe
    pub haut_max: f32,
}

/// Zone où un menu a le droit de s'afficher, en DIP dans la fenêtre : (gauche, haut, droite, bas)
pub type Zone = (f32, f32, f32, f32);

/// Écart gardé entre un menu et le bord de la zone visible
const BORD: f32 = 4.0;

/// Pas du défilement à la molette : une ligne par cran
pub const PAS_MOLETTE: f32 = HAUTEUR;

/// Partie de la fenêtre qu'on voit vraiment (QUI3-e) : la fenêtre `client` (largeur, hauteur) coupée par la zone de travail de
/// l'écran, `travail` étant exprimée dans le repère de la fenêtre. Une fenêtre à moitié sortie d'un écran ne doit pas y ouvrir
/// un menu dans la partie qu'on ne voit pas. Une zone de travail vide (mesure ratée) laisse la fenêtre entière.
pub fn zone_visible(client: (f32, f32), travail: Zone) -> Zone {
    let (gauche, haut, droite, bas) = (travail.0.max(0.0), travail.1.max(0.0), travail.2.min(client.0), travail.3.min(client.1));
    if droite - gauche < 2.0 * BORD || bas - haut < 2.0 * BORD {
        (0.0, 0.0, client.0, client.1)
    } else {
        (gauche, haut, droite, bas)
    }
}

impl Niveau {
    /// Niveau sans ligne, à compléter (`..Niveau::vide()`)
    pub fn vide() -> Niveau {
        Niveau { lignes: Vec::new(), x: 0.0, y: 0.0, largeur: 0.0, survol: None, origine: 0, icone: None, decalage: 0.0, haut_max: f32::INFINITY }
    }

    /// Hauteur de toutes les lignes, défilement ou non
    pub fn hauteur(&self) -> f32 {
        2.0 * MARGE + self.lignes.iter().map(Ligne::hauteur).sum::<f32>()
    }

    /// Hauteur du cadre : celle des lignes, bornée à la zone visible
    pub fn hauteur_visible(&self) -> f32 {
        self.hauteur().min(self.haut_max)
    }

    pub fn cadre(&self) -> D2D_RECT_F {
        rect(self.x, self.y, self.largeur, self.hauteur_visible())
    }

    fn decalage_max(&self) -> f32 {
        (self.hauteur() - self.hauteur_visible()).max(0.0)
    }

    /// Fait défiler le niveau de `delta` DIP ; vrai si quelque chose a bougé
    pub fn defiler(&mut self, delta: f32) -> bool {
        let avant = self.decalage;
        self.decalage = (avant + delta).clamp(0.0, self.decalage_max());
        self.decalage != avant
    }

    /// Fait défiler juste ce qu'il faut pour que la ligne k soit entièrement dans le cadre (le clavier ne doit pas choisir une
    /// ligne qu'on ne voit pas)
    fn montrer(&mut self, k: usize) {
        let haut: f32 = self.lignes[..k].iter().map(Ligne::hauteur).sum();
        let bas = haut + self.lignes[k].hauteur();
        let visible = self.hauteur_visible() - 2.0 * MARGE;
        if haut < self.decalage {
            self.decalage = haut;
        } else if bas > self.decalage + visible {
            self.decalage = bas - visible;
        }
        self.decalage = self.decalage.clamp(0.0, self.decalage_max());
    }

    /// Poignée de défilement (haut, bas) en DIP, ou `None` si tout tient
    pub fn poignee(&self) -> Option<(f32, f32)> {
        let max = self.decalage_max();
        if max <= 0.0 {
            return None;
        }
        let piste = self.hauteur_visible() - 2.0 * MARGE;
        let total = self.hauteur() - 2.0 * MARGE;
        let longueur = (piste * piste / total).max(12.0).min(piste);
        let haut = self.y + MARGE + (piste - longueur) * (self.decalage / max);
        Some((haut, haut + longueur))
    }

    fn premiere(&self) -> Option<usize> {
        self.lignes.iter().position(Ligne::choisissable)
    }

    fn derniere(&self) -> Option<usize> {
        self.lignes.iter().rposition(Ligne::choisissable)
    }

    /// Prochaine ligne choisissable dont le libellé commence par `lettre` (majuscule), après la ligne survolée, en boucle
    fn par_initiale(&self, lettre: char) -> Option<usize> {
        let n = self.lignes.len();
        let depart = self.survol.map_or(0, |s| s + 1);
        (0..n).map(|d| (depart + d) % n).find(|&k| self.lignes[k].choisissable() && self.lignes[k].libelle.chars().next().is_some_and(|c| c.to_ascii_uppercase() == lettre))
    }

    /// Zone de la ligne k
    pub fn zone(&self, k: usize) -> D2D_RECT_F {
        let mut y = self.y + MARGE - self.decalage;
        for l in &self.lignes[..k] {
            y += l.hauteur();
        }
        rect(self.x + MARGE, y, self.largeur - 2.0 * MARGE, self.lignes[k].hauteur())
    }

    /// Case de la j-ième icône d'une rangée d'icônes (ligne k)
    pub fn case_icone(&self, k: usize, j: usize) -> D2D_RECT_F {
        let z = self.zone(k);
        let n = match &self.lignes[k].genre {
            Genre::Icones(v) => v.len().max(1),
            _ => 1,
        };
        let w = (z.right - z.left) / n as f32;
        rect(z.left + j as f32 * w + 2.0, z.top + 2.0, w - 4.0, z.bottom - z.top - 4.0)
    }

    /// Icône sous ce x dans la rangée d'icônes k
    fn icone_sous(&self, k: usize, x: f32, y: f32) -> Option<usize> {
        let Genre::Icones(v) = &self.lignes[k].genre else { return None };
        (0..v.len()).find(|&j| dedans(&self.case_icone(k, j), x, y))
    }

    /// Ligne choisissable suivante (pas = ±1), en boucle
    fn suivante(&self, pas: isize) -> Option<usize> {
        let n = self.lignes.len() as isize;
        let mut k = self.survol.map_or(if pas > 0 { -1 } else { n }, |s| s as isize);
        for _ in 0..n {
            k = (k + pas).rem_euclid(n);
            if self.lignes[k as usize].choisissable() {
                return Some(k as usize);
            }
        }
        None
    }
}

/// Menu ouvert : niveau 0 et sous-menus ouverts
pub struct Menu {
    pub niveaux: Vec<Niveau>,
    /// Bouton de la barre qui l'a ouvert (reste allumé)
    pub outil: Option<crate::barre::Outil>,
    /// Clic droit : zone visée et point à l'écran, pour « PLUS D'OPTIONS »
    pub cible: Option<(Cible, i32, i32)>,
    /// Place disponible (partie visible de la fenêtre, en DIP) : les menus restent dedans
    pub limite: Zone,
    /// Largeur moyenne d'une lettre mesurée dans la police chargée (0 : non mesurée), pour la largeur des sous-menus
    pub lettre: f32,
}

/// Ce que demande un clic ou une touche
pub enum Action {
    Rien,
    Fermer,
    Commande(Commande),
    PlusOptions,
    Autre(Autre),
}

impl Menu {
    pub fn nouveau(lignes: Vec<Ligne>, x: f32, y: f32, largeur: f32, limite: Zone, lettre: f32) -> Menu {
        let mut n = Niveau { lignes, x, y, largeur, ..Niveau::vide() };
        placer(&mut n, limite, None);
        Menu { niveaux: vec![n], outil: None, cible: None, limite, lettre }
    }

    /// Molette : fait défiler le niveau le plus profond ; vrai si quelque chose a bougé
    pub fn defiler(&mut self, delta: f32) -> bool {
        self.niveaux.last_mut().is_some_and(|n| n.defiler(delta))
    }

    /// (niveau, ligne) sous ce point
    pub fn sous(&self, x: f32, y: f32) -> Option<(usize, usize)> {
        for (i, n) in self.niveaux.iter().enumerate().rev() {
            if dedans(&n.cadre(), x, y) {
                return (0..n.lignes.len()).find(|&k| dedans(&n.zone(k), x, y)).map(|k| (i, k));
            }
        }
        None
    }

    pub fn dans(&self, x: f32, y: f32) -> bool {
        self.niveaux.iter().any(|n| dedans(&n.cadre(), x, y))
    }

    /// Survol : la ligne s'allume, un sous-menu s'ouvre
    pub fn survoler(&mut self, x: f32, y: f32) -> bool {
        let Some((i, k)) = self.sous(x, y) else { return false };
        // Rangée d'icônes : seule l'icône sous la souris s'allume
        if matches!(self.niveaux[i].lignes[k].genre, Genre::Icones(_)) {
            let j = self.niveaux[i].icone_sous(k, x, y);
            let n = &mut self.niveaux[i];
            let change = n.icone != j || n.survol.is_some();
            n.icone = j;
            n.survol = None;
            self.reduire(i + 1);
            return change;
        }
        let ancienne_icone = self.niveaux[i].icone.take();
        let avant = self.niveaux[i].survol;
        let choisissable = self.niveaux[i].lignes[k].choisissable();
        self.niveaux[i].survol = choisissable.then_some(k);
        if choisissable && matches!(self.niveaux[i].lignes[k].genre, Genre::Sous(_)) {
            if self.niveaux.len() <= i + 1 || avant != Some(k) {
                self.ouvrir_sous(i, k);
            }
        } else if choisissable {
            self.reduire(i + 1);
        }
        avant != self.niveaux[i].survol || ancienne_icone.is_some()
    }

    fn ouvrir_sous(&mut self, i: usize, k: usize) {
        self.reduire(i + 1);
        let parent = &mut self.niveaux[i];
        let zone = parent.zone(k);
        let largeur_parent = parent.cadre();
        let Genre::Sous(lignes) = &mut parent.lignes[k].genre else { return };
        let lignes = std::mem::take(lignes);
        let largeur = largeur_sous(&lignes, self.lettre);
        let mut n = Niveau { lignes, x: largeur_parent.right - 4.0, y: zone.top - MARGE, largeur, origine: k, ..Niveau::vide() };
        placer(&mut n, self.limite, Some(largeur_parent));
        self.niveaux.push(n);
    }

    /// Ferme le dernier sous-menu (ses lignes reviennent dans la ligne qui l'a ouvert)
    fn fermer_sous(&mut self) {
        if self.niveaux.len() < 2 {
            return;
        }
        let Some(n) = self.niveaux.pop() else { return };
        let Some(parent) = self.niveaux.last_mut() else { return };
        if let Some(Genre::Sous(v)) = parent.lignes.get_mut(n.origine).map(|l| &mut l.genre) {
            *v = n.lignes;
        }
    }

    /// Ne garde que les `garder` premiers niveaux
    fn reduire(&mut self, garder: usize) {
        while self.niveaux.len() > garder.max(1) {
            self.fermer_sous();
        }
    }

    pub fn cliquer(&mut self, x: f32, y: f32) -> Action {
        match self.sous(x, y) {
            Some((i, k)) if matches!(self.niveaux[i].lignes[k].genre, Genre::Icones(_)) => {
                let j = self.niveaux[i].icone_sous(k, x, y);
                match (&self.niveaux[i].lignes[k].genre, j) {
                    (Genre::Icones(v), Some(j)) if v[j].2 => Action::Commande(v[j].1),
                    _ => Action::Rien,
                }
            }
            Some((i, k)) => self.activer(i, k),
            None if self.dans(x, y) => Action::Rien,
            None => Action::Fermer,
        }
    }

    /// Active la ligne `k` du niveau `i` (clic, Entrée, ou `Invoke` d'un lecteur d'écran)
    pub fn activer(&mut self, i: usize, k: usize) -> Action {
        let l = &self.niveaux[i].lignes[k];
        if !l.choisissable() {
            return Action::Rien;
        }
        match &l.genre {
            Genre::Commande(c) => Action::Commande(*c),
            Genre::PlusOptions => Action::PlusOptions,
            Genre::Autre(a) => Action::Autre(*a),
            Genre::Sous(_) => {
                self.niveaux[i].survol = Some(k);
                if self.niveaux.len() <= i + 1 {
                    self.ouvrir_sous(i, k);
                }
                if let Some(s) = self.niveaux.get_mut(i + 1) {
                    s.survol = s.suivante(1);
                }
                Action::Rien
            }
            Genre::Separation | Genre::Icones(_) => Action::Rien,
        }
    }

    /// Clavier : ↑↓ ou Tab choisir, Début / Fin aux extrémités, une lettre saute à la ligne suivante qui commence par elle,
    /// → ou Entrée ouvrir, ← ou Échap revenir
    pub fn touche(&mut self, vk: u16) -> Action {
        const TAB: u16 = 0x09;
        const FIN: u16 = 0x23;
        const DEBUT: u16 = 0x24;
        const ECHAP: u16 = 0x1B;
        const ENTREE: u16 = 0x0D;
        const ESPACE: u16 = 0x20;
        const GAUCHE: u16 = 0x25;
        const HAUT: u16 = 0x26;
        const DROITE: u16 = 0x27;
        const BAS: u16 = 0x28;
        let i = self.niveaux.len() - 1;
        match vk {
            HAUT | BAS | TAB => {
                let n = &mut self.niveaux[i];
                n.survol = n.suivante(if vk == HAUT { -1 } else { 1 });
                if let Some(k) = n.survol {
                    n.montrer(k);
                }
                Action::Rien
            }
            DEBUT | FIN | 0x41..=0x5A => {
                let n = &mut self.niveaux[i];
                let cible = match vk {
                    DEBUT => n.premiere(),
                    FIN => n.derniere(),
                    lettre => n.par_initiale(lettre as u8 as char),
                };
                // Aucune ligne ne convient : le choix reste où il est
                if let Some(k) = cible {
                    n.survol = Some(k);
                    n.icone = None;
                    n.montrer(k);
                }
                Action::Rien
            }
            ENTREE | ESPACE | DROITE => match self.niveaux[i].survol {
                Some(k) if vk != DROITE || matches!(self.niveaux[i].lignes[k].genre, Genre::Sous(_)) => self.activer(i, k),
                _ => Action::Rien,
            },
            GAUCHE if i > 0 => {
                self.fermer_sous();
                Action::Rien
            }
            ECHAP if i > 0 => {
                self.fermer_sous();
                Action::Rien
            }
            ECHAP => Action::Fermer,
            _ => Action::Rien,
        }
    }
}

/// Largeur d'un sous-menu. `lettre` est la largeur moyenne d'une lettre MESURÉE dans la police chargée (`Rendu::largeur_lettre_menu`,
/// avec sa marge) : Doto absent ou échelle de texte élevée, le libellé n'est plus rogné (QUI3-c). Sans mesure (`lettre` ≤ 1) : 9 DIP
/// par lettre à l'échelle courante, le chiffre mesuré de Doto (8,4 DIP à 14 DIP, plus une marge). Le raccourci est dessiné en touches :
/// sa largeur vient de `rendu::largeur_touches`, plus un écart avec le libellé.
pub fn largeur_sous(lignes: &[Ligne], lettre: f32) -> f32 {
    let lettre = if lettre > 1.0 { lettre } else { 9.0 * crate::reglages::echelle_texte() };
    let largeur = lignes
        .iter()
        .map(|l| l.libelle.chars().count() as f32 * lettre + if l.raccourci.is_empty() { 0.0 } else { crate::rendu::largeur_touches(&l.raccourci) + 16.0 })
        .fold(100.0, f32::max);
    (largeur + 74.0).clamp(180.0, 560.0)
}

/// Garde le menu dans la zone visible ; un sous-menu qui déborde à droite passe à gauche de son parent. Un niveau plus haut que la
/// zone est ramené à sa hauteur et défile (QUI3-b) : avant, il partait de y = 4 et son bas restait hors de la fenêtre.
fn placer(n: &mut Niveau, (gauche, haut, droite, bas): Zone, parent: Option<D2D_RECT_F>) {
    if n.x + n.largeur > droite - BORD {
        n.x = match parent {
            Some(p) => p.left - n.largeur + BORD,
            None => droite - BORD - n.largeur,
        };
    }
    n.x = n.x.max(gauche + BORD);
    // Au moins une ligne et ses marges, même dans une fenêtre minuscule
    n.haut_max = (bas - haut - 2.0 * BORD).max(HAUTEUR + 2.0 * MARGE);
    n.decalage = n.decalage.clamp(0.0, n.decalage_max());
    let hauteur = n.hauteur_visible();
    if n.y + hauteur > bas - BORD {
        n.y = bas - BORD - hauteur;
    }
    n.y = n.y.max(haut + BORD);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ligne(libelle: &str, actif: bool) -> Ligne {
        Ligne { libelle: libelle.to_string(), raccourci: String::new(), coche: false, actif, genre: Genre::Commande(Commande::ToutChoisir) }
    }

    fn menu_de(libelles: &[(&str, bool)], zone: Zone) -> Menu {
        Menu::nouveau(libelles.iter().map(|(l, a)| ligne(l, *a)).collect(), 20.0, 50.0, 240.0, zone, 0.0)
    }

    #[test]
    fn un_menu_trop_haut_est_borne_a_la_zone_et_defile() {
        let noms: Vec<String> = (0..20).map(|k| format!("LIGNE {k}")).collect();
        let lignes: Vec<(&str, bool)> = noms.iter().map(|n| (n.as_str(), true)).collect();
        let mut m = menu_de(&lignes, (0.0, 0.0, 400.0, 200.0));
        let cadre = m.niveaux[0].cadre();
        assert!(cadre.top >= 4.0 && cadre.bottom <= 196.0 + 0.01, "le cadre sort de la zone : {} à {}", cadre.top, cadre.bottom);
        assert!(m.niveaux[0].poignee().is_some(), "plus haut que la zone : une poignée de défilement");
        // La dernière ligne n'est atteignable que par le défilement : Fin la montre en entier dans le cadre
        m.touche(0x23);
        let n = &m.niveaux[0];
        assert_eq!(n.survol, Some(19));
        let z = n.zone(19);
        assert!(z.bottom <= n.cadre().bottom + 0.01 && z.top >= n.cadre().top, "la ligne choisie doit être dans le cadre");
        // Début revient en haut
        m.touche(0x24);
        assert_eq!(m.niveaux[0].survol, Some(0));
        assert_eq!(m.niveaux[0].decalage, 0.0);
        // La molette défile aussi, sans dépasser les bornes
        assert!(m.defiler(30.0));
        assert!(!m.defiler(-1000.0) || m.niveaux[0].decalage == 0.0);
        assert!(m.defiler(100_000.0) && !m.defiler(1.0), "borné en bas");
    }

    #[test]
    fn un_menu_qui_tient_ne_defile_pas() {
        let m = menu_de(&[("A", true), ("B", true)], (0.0, 0.0, 400.0, 400.0));
        assert!(m.niveaux[0].poignee().is_none());
        assert_eq!(m.niveaux[0].hauteur_visible(), m.niveaux[0].hauteur());
    }

    #[test]
    fn lettre_d_acces_et_extremites_sautent_les_lignes_inactives() {
        let mut m = menu_de(&[("COPIER", true), ("COLLER", false), ("COUPER", true), ("RENOMMER", true)], (0.0, 0.0, 400.0, 400.0));
        m.touche(0x43); // C : première ligne en C
        assert_eq!(m.niveaux[0].survol, Some(0));
        m.touche(0x43); // la suivante, en sautant COLLER (inactive)
        assert_eq!(m.niveaux[0].survol, Some(2));
        m.touche(0x43); // en boucle
        assert_eq!(m.niveaux[0].survol, Some(0));
        m.touche(0x5A); // Z : aucune ligne, le choix reste
        assert_eq!(m.niveaux[0].survol, Some(0));
        m.touche(0x23);
        assert_eq!(m.niveaux[0].survol, Some(3));
        m.touche(0x24);
        assert_eq!(m.niveaux[0].survol, Some(0));
        // Tab avance comme ↓
        m.touche(0x09);
        assert_eq!(m.niveaux[0].survol, Some(2));
    }

    #[test]
    fn zone_visible_coupe_la_fenetre_par_l_ecran() {
        // Fenêtre 800 x 600 dont le tiers gauche est hors écran : la zone de travail commence à x = 270
        assert_eq!(zone_visible((800.0, 600.0), (270.0, 0.0, 5000.0, 560.0)), (270.0, 0.0, 800.0, 560.0));
        // Zone de travail qui contient toute la fenêtre : rien ne change
        assert_eq!(zone_visible((800.0, 600.0), (-100.0, -50.0, 900.0, 700.0)), (0.0, 0.0, 800.0, 600.0));
        // Mesure absurde (vide) : la fenêtre entière
        assert_eq!(zone_visible((800.0, 600.0), (0.0, 0.0, 0.0, 0.0)), (0.0, 0.0, 800.0, 600.0));
        // Un menu ne s'ouvre pas dans la part sortie de l'écran
        let m = menu_de(&[("A", true)], zone_visible((800.0, 600.0), (270.0, 0.0, 5000.0, 560.0)));
        assert!(m.niveaux[0].cadre().left >= 274.0);
    }

    #[test]
    fn largeur_sous_suit_la_lettre_mesuree() {
        let l = [ligne("UN LIBELLÉ ASSEZ LONG POUR LE TEST", true)];
        assert!(largeur_sous(&l, 14.0) > largeur_sous(&l, 9.0) + 100.0, "une police plus large donne un menu plus large");
        // Sans mesure : le repli de 9 DIP par lettre
        assert_eq!(largeur_sous(&l, 0.0), largeur_sous(&l, 9.0 * crate::reglages::echelle_texte()));
    }

    /// Audit S7-09 : Échap ferme le menu (un sous-menu ouvert se referme d'abord, le menu ensuite)
    #[test]
    fn echap_ferme_le_menu() {
        let mut m = menu_de(&[("UN", true), ("DEUX", true)], (0.0, 0.0, 400.0, 400.0));
        assert!(matches!(m.touche(0x1B), Action::Fermer));
    }
}
