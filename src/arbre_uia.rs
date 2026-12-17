// Modèle de l'arbre d'accessibilité des couches interactives (palette Ctrl+K, menus, cartes de conversion et de conflit, renommage par lot,
// coup d'œil, volet d'aperçu, terminal, onglets, barre de chemin), en données pures :
// rôle, nom, valeur, état, enfants, action. Aucun COM ici : `accessibilite.rs` le lit pour répondre à UI Automation, et les tests
// de ce fichier prouvent la forme de l'arbre (rôles, noms non vides, pas de doublon ambigu, un seul focus, actions refusées sous une
// autre modale) sans lecteur d'écran.
//
// Étape 15 (QUI6-a). Les modales (palette, menu, carte, visite, lot, coup d'œil, conflit) posent `modale` ; le volet d'aperçu, le
// terminal et la barre d'actions ne sont là que sans modale. Couches non couvertes : voir `docs/ui/accessibilite-uia.md`.

use crate::apercu::Galerie;
use crate::carte_conversion::{Carte, Element};
use crate::conflit::{Choix, Conflits, Fiche};
use crate::lot::Lot;
use crate::visite::Visite;
use crate::barre::Outil;
use crate::menu::{Genre, Menu};
use crate::palette::Palette;

/// Rôle d'un nœud ; `accessibilite.rs` le traduit en type de contrôle UI Automation
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Role {
    /// Regroupement nommé (la palette, la barre de chemin)
    Groupe,
    Champ,
    Liste,
    ElementListe,
    Menu,
    ElementMenu,
    BarreOnglets,
    Onglet,
    Bouton,
    /// Texte en lecture seule ; son contenu long est dans `valeur`
    Texte,
}

/// Couche d'interface qui porte un nœud : sert à refuser une action quand ce n'est pas la couche au premier plan
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Couche {
    Palette,
    Menu,
    Onglets,
    Chemin,
    /// Carte de « CONVERTIR EN … »
    Carte,
    /// Visite guidée
    Visite,
    /// Barre d'actions, exposée tant qu'elle a le focus clavier (pas une modale)
    Barre,
    /// Carte des noms déjà pris
    Conflit,
    /// Renommage par lot
    Lot,
    /// Coup d'œil
    Galerie,
    /// Volet d'aperçu (pas une modale)
    Volet,
    /// Panneau du terminal (pas une modale)
    Terminal,
}

impl Couche {
    /// Couche qui tient la fenêtre tant qu'elle est ouverte : ses actions n'ont de sens que si elle est au premier plan
    fn modale(self) -> bool {
        matches!(self, Couche::Palette | Couche::Menu | Couche::Carte | Couche::Visite | Couche::Conflit | Couche::Lot | Couche::Galerie)
    }
}

/// Ce qu'un lecteur d'écran peut demander ; exécuté sur le fil d'interface après contrôle de l'identité du nœud
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ActionUia {
    /// Mettre la ligne en surbrillance sans l'exécuter
    PaletteChoisir(usize),
    /// Exécuter la ligne (Entrée)
    PaletteLancer(usize),
    /// Ligne `k` du niveau `i` du menu
    MenuActiver(usize, usize),
    OngletAller(usize),
    /// Actionner un élément de la carte de conversion (comme la barre d'espace)
    CarteActiver(Element),
    /// Bouton de la visite guidée : `true` pour « PASSER »
    VisiteActiver(bool),
    /// Bouton de la barre d'actions (comme un clic)
    OutilActiver(Outil),
    /// Réponse au conflit affiché (comme la lettre)
    ConflitChoisir(Choix),
    ConflitAnnuler,
    LotRegex,
    LotValider,
    LotAnnuler,
    /// Élément voisin : -1 ou 1
    GalerieElement(isize),
    /// Page voisine : -1 ou 1
    GaleriePage(isize),
    GalerieFermer,
    TerminalOnglet(usize),
    TerminalJournal,
}

impl ActionUia {
    pub fn couche(self) -> Couche {
        match self {
            ActionUia::PaletteChoisir(_) | ActionUia::PaletteLancer(_) => Couche::Palette,
            ActionUia::MenuActiver(..) => Couche::Menu,
            ActionUia::OngletAller(_) => Couche::Onglets,
            ActionUia::CarteActiver(_) => Couche::Carte,
            ActionUia::VisiteActiver(_) => Couche::Visite,
            ActionUia::OutilActiver(_) => Couche::Barre,
            ActionUia::ConflitChoisir(_) | ActionUia::ConflitAnnuler => Couche::Conflit,
            ActionUia::LotRegex | ActionUia::LotValider | ActionUia::LotAnnuler => Couche::Lot,
            ActionUia::GalerieElement(_) | ActionUia::GaleriePage(_) | ActionUia::GalerieFermer => Couche::Galerie,
            ActionUia::TerminalOnglet(_) | ActionUia::TerminalJournal => Couche::Terminal,
        }
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct Noeud {
    pub role: Role,
    pub couche: Couche,
    /// Nom lu, sans glyphe décoratif, rendu unique parmi ses frères
    pub nom: String,
    /// Texte saisi (champ) ou contenu (barre de chemin) ; vide ailleurs
    pub valeur: String,
    /// Aide : détail de la ligne et son groupe
    pub aide: String,
    pub selectionne: bool,
    pub actif: bool,
    /// Raccourci clavier (`AcceleratorKey`)
    pub touche: String,
    /// Texte brut d'origine : ce que la fenêtre revérifie avant d'agir (la ligne a pu changer entre la lecture et l'action)
    pub identite: String,
    /// Action d'`Invoke`
    pub invoquer: Option<ActionUia>,
    /// Action de `Select` (motif SelectionItem)
    pub choisir: Option<ActionUia>,
    pub parent: usize,
    pub enfants: Vec<usize>,
}

/// Pourquoi une action est refusée
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Refus {
    /// Le nœud n'existe plus ou n'a pas cette action
    Absent,
    /// Une autre modale est au premier plan
    Autre,
}

/// Arbre complet : le rang 0 est une racine virtuelle (la fenêtre), les couches sont ses enfants, après la liste, la barre d'état
/// et les pastilles
#[derive(Clone, PartialEq, Debug)]
pub struct Arbre {
    pub noeuds: Vec<Noeud>,
    /// Modale au premier plan (palette ou menu) ; les onglets et la barre de chemin n'agissent pas dessous
    pub modale: Option<Couche>,
    /// Nœud qui a le focus du clavier
    pub focus: Option<usize>,
    /// Ligne mise en surbrillance dans une liste dont le focus reste au champ : annoncée quand elle change
    pub annonce: Option<usize>,
    /// Texte à annoncer quand il change sans que le focus bouge (état du lot, chargement du coup d'œil, sortie du terminal)
    pub dit: Option<String>,
}

impl Default for Arbre {
    fn default() -> Self {
        let racine = Noeud {
            role: Role::Groupe,
            couche: Couche::Chemin,
            nom: String::new(),
            valeur: String::new(),
            aide: String::new(),
            selectionne: false,
            actif: true,
            touche: String::new(),
            identite: String::new(),
            invoquer: None,
            choisir: None,
            parent: 0,
            enfants: Vec::new(),
        };
        Arbre { noeuds: vec![racine], modale: None, focus: None, annonce: None, dit: None }
    }
}

/// Retire les glyphes décoratifs (flèches de sous-menu, coche en puce, icônes de la police) et les espaces en trop
pub fn nom_propre(s: &str) -> String {
    let decoratif = |c: char| matches!(c, '▸' | '▶' | '►' | '●' | '○' | '✓' | '✔' | '◆' | '◇' | '■' | '□') || ('\u{E000}'..='\u{F8FF}').contains(&c);
    s.chars().filter(|&c| !decoratif(c)).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Ce que la palette montre : copie en données, lue sans toucher au dessin
#[derive(Clone, Default, Debug)]
pub struct PaletteLue {
    pub saisie: String,
    pub etape: String,
    pub choix: usize,
    pub lignes: Vec<LignePaletteLue>,
}

#[derive(Clone, Default, Debug)]
pub struct LignePaletteLue {
    pub libelle: String,
    pub detail: String,
    pub raccourci: String,
    pub groupe: String,
    pub grise: bool,
}

pub fn palette_lue(p: &Palette) -> PaletteLue {
    PaletteLue {
        saisie: p.saisie.valeur(),
        etape: p.fil().into_iter().find(|e| e.2).map(|e| e.0).unwrap_or_default(),
        choix: p.choix,
        lignes: p
            .items
            .iter()
            .map(|i| LignePaletteLue { libelle: i.libelle.clone(), detail: i.detail.clone(), raccourci: i.raccourci.clone(), groupe: i.groupe.to_string(), grise: i.grise })
            .collect(),
    }
}

/// Ce que le volet d'aperçu montre
#[derive(Clone, Default, Debug)]
pub struct VoletLu {
    pub nom: String,
    /// Libellé, valeur
    pub infos: Vec<(String, String)>,
    pub texte: String,
}

/// Ce que le panneau du terminal montre
#[derive(Clone, Default, Debug)]
pub struct TerminalLu {
    pub onglets: Vec<String>,
    pub actif: usize,
    pub journal: bool,
    /// Lignes affichées, de haut en bas
    pub lignes: Vec<String>,
    /// Rangée du curseur dans `lignes` (None : on regarde l'historique)
    pub curseur: Option<usize>,
    /// Ligne en cours de frappe, tenue par SpaceFiles
    pub saisie: String,
    /// Le terminal a le clavier
    pub focus: bool,
    /// Erreur de démarrage ou fin du shell
    pub message: String,
    /// Lignes du journal des opérations (onglet JOURNAL)
    pub operations: Vec<String>,
}

/// Lignes lues au plus : sortie du terminal, journal, texte du volet, aperçu du lot (un écran, pas un fichier entier)
const MAX_SORTIE: usize = 30;
const MAX_TEXTE: usize = 2000;
const MAX_APERCU_LOT: usize = 20;

/// Les `MAX_SORTIE` dernières lignes non vides
fn fin_de_sortie(lignes: &[String]) -> String {
    let pleines: Vec<&str> = lignes.iter().map(|l| l.trim_end()).filter(|l| !l.is_empty()).collect();
    pleines[pleines.len().saturating_sub(MAX_SORTIE)..].join("\n")
}

/// Un côté d'un conflit, en une phrase
fn fiche_lue(f: &Fiche, autre: &Fiche) -> String {
    let conteneur = f.entree.est_conteneur();
    let mut s = if conteneur { "dossier".to_string() } else { crate::systeme::taille(f.entree.taille) };
    s.push_str(&format!(", {}", crate::systeme::date(f.entree.modif)));
    // 2 s d'écart toléré, comme à l'écran (les disques FAT arrondissent les dates)
    if f.entree.modif > autre.entree.modif + 20_000_000 {
        s.push_str(", plus récent");
    }
    if !conteneur && f.entree.taille > autre.entree.taille {
        s.push_str(", plus grand");
    }
    s
}

/// Identité d'un bouton de la visite : l'écran en fait partie
pub(crate) fn identite_visite(v: &Visite, passer: bool) -> String {
    format!("visite.{}.{}", v.ecran, if passer { "passer" } else { "suivant" })
}

/// Identité d'un élément d'une carte : stable quand la valeur ou la case change, différente d'une carte à l'autre (titre, fichiers,
/// sortie), pour qu'un `CONVERTIR` lu sur une carte ne parte jamais sur la suivante (celle qui supprime ffmpeg, par exemple)
pub fn identite_carte(c: &Carte, e: Element) -> String {
    use std::hash::{Hash, Hasher};
    let element = match e {
        Element::Reglage => "carte.reglage",
        Element::Corbeille => "carte.corbeille",
        Element::Convertir => "carte.convertir",
        Element::Annuler => "carte.annuler",
    };
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (&c.chemins, format!("{:?}", c.sortie)).hash(&mut h);
    format!("{element}|{}|{:x}", c.titre(), h.finish())
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum GenreLu {
    Normal,
    Sous,
    /// Séparation ou rangée d'icônes : pas de nœud
    Ignoree,
}

#[derive(Clone, Debug)]
pub struct LigneMenuLue {
    pub libelle: String,
    pub raccourci: String,
    pub coche: bool,
    pub actif: bool,
    pub genre: GenreLu,
}

#[derive(Clone, Debug)]
pub struct NiveauLu {
    /// Libellé de la ligne du niveau précédent qui l'a ouvert (vide au niveau 0)
    pub origine: String,
    /// Rang de cette ligne dans le niveau précédent
    pub rang_origine: usize,
    pub lignes: Vec<LigneMenuLue>,
    pub survol: Option<usize>,
}

pub fn menu_lu(m: &Menu) -> Vec<NiveauLu> {
    m.niveaux
        .iter()
        .enumerate()
        .map(|(i, n)| NiveauLu {
            origine: if i == 0 { String::new() } else { m.niveaux[i - 1].lignes.get(n.origine).map(|l| l.libelle.clone()).unwrap_or_default() },
            rang_origine: n.origine,
            lignes: n
                .lignes
                .iter()
                .map(|l| LigneMenuLue {
                    libelle: l.libelle.clone(),
                    raccourci: l.raccourci.clone(),
                    coche: l.coche,
                    actif: l.actif,
                    genre: match l.genre {
                        Genre::Separation | Genre::Icones(_) => GenreLu::Ignoree,
                        Genre::Sous(_) => GenreLu::Sous,
                        _ => GenreLu::Normal,
                    },
                })
                .collect(),
            survol: n.survol,
        })
        .collect()
}

impl Arbre {
    fn ajouter(&mut self, parent: usize, n: Noeud) -> usize {
        let k = self.noeuds.len();
        self.noeuds.push(Noeud { parent, ..n });
        self.noeuds[parent].enfants.push(k);
        k
    }

    fn base(role: Role, couche: Couche, nom: &str) -> Noeud {
        Noeud {
            role,
            couche,
            nom: nom.to_string(),
            valeur: String::new(),
            aide: String::new(),
            selectionne: false,
            actif: true,
            touche: String::new(),
            identite: nom.to_string(),
            invoquer: None,
            choisir: None,
            parent: 0,
            enfants: Vec::new(),
        }
    }

    /// Construit l'arbre de toutes les couches : onglets, barre de chemin, puis la modale (palette, sinon menu)
    pub fn construire(palette: Option<&PaletteLue>, menu: Option<&[NiveauLu]>, onglets: &[String], rang: usize, chemin: &str) -> Arbre {
        let mut a = Arbre::default();
        if !onglets.is_empty() {
            let barre = a.ajouter(0, Arbre::base(Role::BarreOnglets, Couche::Onglets, "Onglets"));
            let ids: Vec<usize> = onglets
                .iter()
                .enumerate()
                .map(|(k, t)| {
                    a.ajouter(
                        barre,
                        Noeud { nom: nom_propre(t), identite: t.clone(), selectionne: k == rang, choisir: Some(ActionUia::OngletAller(k)), ..Arbre::base(Role::Onglet, Couche::Onglets, "") },
                    )
                })
                .collect();
            a.rendre_uniques(&ids);
        }
        if !chemin.is_empty() {
            a.ajouter(0, Noeud { valeur: chemin.to_string(), ..Arbre::base(Role::Groupe, Couche::Chemin, "Barre de chemin") });
        }
        if let Some(p) = palette {
            a.palette(p);
        } else if let Some(m) = menu.filter(|m| !m.is_empty()) {
            a.menu(m);
        }
        a
    }

    fn palette(&mut self, p: &PaletteLue) {
        self.modale = Some(Couche::Palette);
        let racine = self.ajouter(0, Arbre::base(Role::Groupe, Couche::Palette, "Palette de commandes"));
        let champ = self.ajouter(racine, Noeud { valeur: p.saisie.clone(), ..Arbre::base(Role::Champ, Couche::Palette, "Saisie de la palette de commandes") });
        let titre = if p.etape.is_empty() { "Résultats".to_string() } else { format!("Résultats, étape {}", nom_propre(&p.etape)) };
        let liste = self.ajouter(racine, Arbre::base(Role::Liste, Couche::Palette, &titre));
        let ids: Vec<usize> = p
            .lignes
            .iter()
            .enumerate()
            .map(|(k, l)| {
                self.ajouter(
                    liste,
                    Noeud {
                        nom: nom_propre(&l.libelle),
                        aide: [l.detail.as_str(), l.groupe.as_str()].iter().filter(|s| !s.is_empty()).map(|s| nom_propre(s)).collect::<Vec<_>>().join(", "),
                        selectionne: k == p.choix,
                        actif: !l.grise,
                        touche: l.raccourci.clone(),
                        identite: format!("{}|{}", l.libelle, l.detail),
                        invoquer: (!l.grise).then_some(ActionUia::PaletteLancer(k)),
                        choisir: Some(ActionUia::PaletteChoisir(k)),
                        ..Arbre::base(Role::ElementListe, Couche::Palette, "")
                    },
                )
            })
            .collect();
        self.rendre_uniques(&ids);
        self.focus = Some(champ);
        self.annonce = ids.get(p.choix).copied();
    }

    fn menu(&mut self, niveaux: &[NiveauLu]) {
        self.modale = Some(Couche::Menu);
        // Nœud de chaque ligne de chaque niveau (rang de la ligne dans le niveau → nœud), pour accrocher un sous-menu à sa ligne
        let mut noeuds_lignes: Vec<Vec<Option<usize>>> = Vec::new();
        let mut menu0 = None;
        for (i, n) in niveaux.iter().enumerate() {
            let (parent, nom) = if i == 0 {
                (0, "Menu".to_string())
            } else {
                (noeuds_lignes[i - 1].get(n.rang_origine).copied().flatten().unwrap_or(0), nom_propre(&n.origine))
            };
            let menu = self.ajouter(parent, Arbre::base(Role::Menu, Couche::Menu, if nom.is_empty() { "Sous-menu" } else { &nom }));
            if i == 0 {
                menu0 = Some(menu);
            }
            let mut rangs = Vec::with_capacity(n.lignes.len());
            let mut ids = Vec::new();
            for (k, l) in n.lignes.iter().enumerate() {
                if l.genre == GenreLu::Ignoree {
                    rangs.push(None);
                    continue;
                }
                let id = self.ajouter(
                    menu,
                    Noeud {
                        nom: nom_propre(&l.libelle),
                        selectionne: l.coche || l.libelle.starts_with('●'),
                        actif: l.actif,
                        touche: l.raccourci.clone(),
                        identite: l.libelle.clone(),
                        invoquer: l.actif.then_some(ActionUia::MenuActiver(i, k)),
                        ..Arbre::base(Role::ElementMenu, Couche::Menu, "")
                    },
                );
                if n.survol == Some(k) {
                    self.focus = Some(id);
                }
                rangs.push(Some(id));
                ids.push(id);
            }
            self.rendre_uniques(&ids);
            noeuds_lignes.push(rangs);
        }
        // Menu ouvert sans ligne survolée (au clavier, avant la première flèche) : le focus reste dans le menu, sur sa première ligne
        // active (à défaut le menu), pour que `GetFocus` ne rende pas la ligne de la liste dessous
        if self.focus.is_none() {
            if let Some(m) = menu0 {
                self.focus = self.noeuds[m].enfants.iter().copied().find(|&e| self.noeuds[e].role == Role::ElementMenu && self.noeuds[e].actif).or(Some(m));
            }
        }
    }

    /// Carte de conversion, posée sur les onglets et la barre de chemin : un groupe nommé, un bouton par élément
    pub fn carte(&mut self, c: &Carte) {
        // Priorité du clavier : un menu ou la palette ouverts passent devant la carte
        self.modale.get_or_insert(Couche::Carte);
        // Consentement de ffmpeg : le lecteur d'écran lit les mêmes informations que l'écran avant les boutons
        let consentement = c.lignes_consentement();
        let aide = if consentement.is_empty() {
            format!("{}, destination : à côté de l'original", c.texte_fichiers())
        } else {
            format!("{}. {}", c.texte_fichiers(), consentement.join(". "))
        };
        let racine = self.ajouter(0, Noeud { aide, ..Arbre::base(Role::Groupe, Couche::Carte, &c.titre()) });
        for e in c.elements() {
            let nom = match e {
                Element::Reglage => format!("{} : {}", c.sortie.reglage().map_or("", |r| r.libelle), c.texte_valeur()),
                Element::Corbeille => format!("{}, {}", c.texte_corbeille(), if c.jeter { "cochée" } else { "décochée" }),
                Element::Convertir => c.libelle_action().to_string(),
                Element::Annuler => "ANNULER".to_string(),
            };
            // Les notes (métadonnées, pistes, vidéo gardée) accompagnent la case, comme à l'écran ; sans case, le bouton d'action
            let porteur = if c.elements().contains(&Element::Corbeille) { Element::Corbeille } else { Element::Convertir };
            let aide = if e == porteur { c.notes().join(". ").to_lowercase() } else { String::new() };
            let n = self.ajouter(
                racine,
                Noeud { identite: identite_carte(c, e), aide, invoquer: Some(ActionUia::CarteActiver(e)), ..Arbre::base(Role::Bouton, Couche::Carte, &nom) },
            );
            if c.focus == e && self.modale == Some(Couche::Carte) {
                self.focus = Some(n);
            }
        }
    }

    /// La cible du menu (fichier, dossier, outil) entre dans l'identité de chaque entrée : un `SUPPRIMER` lu pour un fichier ne part
    /// pas sur un autre menu de mêmes libellés
    pub fn cible_menu(&mut self, cible: &str) {
        for n in self.noeuds.iter_mut().filter(|n| n.couche == Couche::Menu && n.role == Role::ElementMenu) {
            n.identite = format!("{}|{cible}", n.identite);
        }
    }

    /// Barre d'actions pendant le focus clavier : un bouton par outil, nom et raccourci comme dans la bulle
    pub fn barre(&mut self, outils: &[(Outil, bool)], focus: Outil) {
        let racine = self.ajouter(0, Arbre::base(Role::Groupe, Couche::Barre, "Barre d'actions"));
        for &(o, actif) in outils {
            let nom = o.bulle().replace(" · ", ", ");
            let n = self.ajouter(
                racine,
                Noeud { identite: nom.clone(), actif, invoquer: actif.then_some(ActionUia::OutilActiver(o)), ..Arbre::base(Role::Bouton, Couche::Barre, &nom) },
            );
            if o == focus {
                self.focus = Some(n);
            }
        }
    }

    /// Bouton d'une couche : `identite` porte ce qui doit être resté le même pour que l'action parte
    fn bouton(&mut self, parent: usize, couche: Couche, nom: &str, touche: &str, identite: String, action: ActionUia) -> usize {
        self.ajouter(parent, Noeud { touche: touche.to_string(), identite, invoquer: Some(action), ..Arbre::base(Role::Bouton, couche, nom) })
    }

    fn texte(&mut self, parent: usize, couche: Couche, nom: &str, identite: &str) -> usize {
        self.ajouter(parent, Noeud { identite: identite.to_string(), ..Arbre::base(Role::Texte, couche, nom) })
    }

    /// Carte des noms déjà pris : la comparaison (qui prend le focus, et se relit à chaque conflit), les quatre réponses avec leur
    /// lettre, ANNULER. Au premier plan de tout le reste.
    pub fn conflit(&mut self, c: &Conflits) {
        let Some(x) = c.liste.get(c.rang) else { return };
        self.modale = Some(Couche::Conflit);
        let n = c.liste.len();
        let titre = if n > 1 { format!("{n} noms déjà pris") } else { "Nom déjà pris".to_string() };
        let libres = if c.libres.is_empty() { String::new() } else { format!(", {} autres sans conflit", c.libres.len()) };
        let aide = format!("{} vers {}{libres}", c.genre.libelle(), c.dest);
        let racine = self.ajouter(0, Noeud { aide, ..Arbre::base(Role::Groupe, Couche::Conflit, &titre) });
        let arrive = if c.genre == crate::operations::Genre::Deplacer { "Arrive par déplacement" } else { "Arrive par copie" };
        let (s, t) = (&x.source, &x.cible);
        let identiques = !s.entree.est_conteneur() && s.entree.taille == t.entree.taille && s.entree.modif.abs_diff(t.entree.modif) <= 20_000_000;
        let comparaison = format!(
            "Conflit {} sur {n} : {}. {arrive} : {}. Déjà là : {}.{}",
            c.rang + 1,
            s.entree.nom,
            fiche_lue(s, t),
            fiche_lue(t, s),
            if identiques { " Probablement identiques." } else { "" }
        );
        let ici = format!("conflit|{}|{}", s.chemin, c.rang);
        self.focus = Some(self.texte(racine, Couche::Conflit, &comparaison, &ici));
        let restants = c.liste.iter().filter(|y| y.choix.is_none()).count();
        for choix in Choix::TOUS {
            let l = choix.touche();
            let nom = format!("{}, {}", choix.libelle(), choix.detail().to_lowercase());
            let k = self.bouton(racine, Couche::Conflit, &nom, &l.to_string(), format!("{ici}|{l}"), ActionUia::ConflitChoisir(choix));
            self.noeuds[k].selectionne = x.choix == Some(choix);
            if restants > 1 {
                self.noeuds[k].aide = format!("Maj+{l} : pour les {restants} sans réponse");
            }
        }
        self.bouton(racine, Couche::Conflit, "ANNULER", "Échap", format!("{ici}|annuler"), ActionUia::ConflitAnnuler);
    }

    /// Renommage par lot : les trois champs (le focus suit celui du clavier), l'option, l'aperçu à partir du défilement, l'état
    /// (annoncé quand il change) et les deux boutons
    pub fn lot(&mut self, l: &Lot) {
        self.modale = Some(Couche::Lot);
        let racine = self.ajouter(0, Arbre::base(Role::Groupe, Couche::Lot, &format!("Renommer par lot, {} éléments", l.noms.len())));
        let valeurs: [String; 3] = std::array::from_fn(|k| l.champs[k].valeur());
        for (k, nom) in ["Motif", "Chercher", "Remplacer par"].into_iter().enumerate() {
            let n = self.ajouter(racine, Noeud { valeur: valeurs[k].clone(), ..Arbre::base(Role::Champ, Couche::Lot, nom) });
            if k == l.focus {
                self.focus = Some(n);
            }
        }
        let regex = format!("Expressions régulières : {}", if l.regex { "oui" } else { "non" });
        self.bouton(racine, Couche::Lot, &regex, "Ctrl+R", format!("lot.regex|{}|{}", l.dossier, l.regex), ActionUia::LotRegex);
        let resultat = l.apercu();
        let etat = match &resultat {
            Ok(nouveaux) => format!("{} à renommer", nouveaux.iter().zip(&l.noms).filter(|(a, b)| a != b).count()),
            Err(e) => e.clone(),
        };
        if let Ok(nouveaux) = &resultat {
            let liste = self.ajouter(racine, Arbre::base(Role::Liste, Couche::Lot, "Aperçu des nouveaux noms"));
            let ids: Vec<usize> = l
                .noms
                .iter()
                .zip(nouveaux)
                .skip(l.defilement)
                .take(MAX_APERCU_LOT)
                .map(|(a, b)| self.ajouter(liste, Arbre::base(Role::ElementListe, Couche::Lot, &nom_propre(&format!("{a} devient {b}")))))
                .collect();
            self.rendre_uniques(&ids);
        }
        self.texte(racine, Couche::Lot, &etat, "lot.etat");
        let ici = format!("lot|{}|{}|{}|{}|{}|{}", l.dossier, l.noms.len(), valeurs[0], valeurs[1], valeurs[2], l.regex);
        let valider = self.bouton(racine, Couche::Lot, "VALIDER", "Entrée", format!("{ici}|valider"), ActionUia::LotValider);
        if resultat.is_err() {
            self.noeuds[valider].actif = false;
            self.noeuds[valider].invoquer = None;
        }
        self.bouton(racine, Couche::Lot, "ANNULER", "Échap", format!("{ici}|annuler"), ActionUia::LotAnnuler);
        self.dit = Some(etat);
    }

    /// Coup d'œil : l'élément montré (focus), son état de chargement (annoncé) et les gestes du clavier en boutons.
    /// `position`, `total` : rang de l'élément dans le dossier.
    pub fn galerie(&mut self, g: &Galerie, position: usize, total: usize) {
        self.modale = Some(Couche::Galerie);
        let racine = self.ajouter(0, Arbre::base(Role::Groupe, Couche::Galerie, "Coup d'œil"));
        let nom = format!("{}, {}, élément {} sur {}", g.nom, g.detail.replace(" · ", ", "), position + 1, total.max(1));
        let mut etat = if g.web {
            "Page affichée".to_string()
        } else if g.systeme {
            "Aperçu de Windows, Tab lui donne le clavier".to_string()
        } else if g.image.is_some() {
            "Image affichée".to_string()
        } else if g.charge {
            "Aucun aperçu".to_string()
        } else {
            "Chargement".to_string()
        };
        if g.pages > 1 {
            etat.push_str(&format!(", page {} sur {}", g.page + 1, g.pages));
        }
        if !g.nature.is_empty() {
            etat.push_str(&format!(", {}", g.nature.to_lowercase()));
        }
        let ici = format!("galerie|{}", g.numero);
        let contenu = self.texte(racine, Couche::Galerie, &nom, &ici);
        self.noeuds[contenu].valeur = etat.clone();
        self.focus = Some(contenu);
        self.dit = Some(etat);
        self.bouton(racine, Couche::Galerie, "Élément précédent", "←", format!("{ici}|precedent"), ActionUia::GalerieElement(-1));
        self.bouton(racine, Couche::Galerie, "Élément suivant", "→", format!("{ici}|suivant"), ActionUia::GalerieElement(1));
        // Sur une page web les touches de page défilent : pas de boutons de page
        if g.pages > 1 && !g.web {
            self.bouton(racine, Couche::Galerie, "Page précédente", "Page ↑", format!("{ici}|page-"), ActionUia::GaleriePage(-1));
            self.bouton(racine, Couche::Galerie, "Page suivante", "Page ↓", format!("{ici}|page+"), ActionUia::GaleriePage(1));
        }
        self.bouton(racine, Couche::Galerie, "FERMER", "Échap", format!("{ici}|fermer"), ActionUia::GalerieFermer);
    }

    /// Volet d'aperçu : nom, informations et début du texte ; `Err` : le message montré à la place
    pub fn volet(&mut self, v: Result<&VoletLu, &str>) {
        let racine = self.ajouter(0, Arbre::base(Role::Groupe, Couche::Volet, "Volet d'aperçu"));
        let v = match v {
            Ok(v) => v,
            Err(message) => {
                // L'écran montre « … » ; lu à voix haute, il faut le dire en mots
                let message = if message == "…" { "Chargement de l'aperçu" } else { message };
                self.texte(racine, Couche::Volet, message, "volet.message");
                return;
            }
        };
        let mut ids = vec![self.texte(racine, Couche::Volet, &nom_propre(&v.nom), "volet.nom")];
        for (libelle, valeur) in &v.infos {
            ids.push(self.texte(racine, Couche::Volet, &nom_propre(&format!("{libelle} : {valeur}")), libelle));
        }
        if !v.texte.is_empty() {
            let k = self.texte(racine, Couche::Volet, "Texte de l'aperçu", "volet.texte");
            self.noeuds[k].valeur = v.texte.chars().take(MAX_TEXTE).collect();
            ids.push(k);
        }
        self.rendre_uniques(&ids);
    }

    /// Terminal : ses onglets, puis le journal, ou la sortie affichée et la ligne tapée (qui a le focus quand le terminal a le
    /// clavier). La dernière ligne de sortie au-dessus de l'invite est annoncée quand elle change.
    pub fn terminal(&mut self, t: &TerminalLu) {
        let racine = self.ajouter(0, Arbre::base(Role::Groupe, Couche::Terminal, "Terminal"));
        let barre = self.ajouter(racine, Arbre::base(Role::BarreOnglets, Couche::Terminal, "Onglets du terminal"));
        let mut ids = Vec::new();
        let titres = t.onglets.iter().enumerate().map(|(k, n)| (nom_propre(n), format!("terminal.onglet|{k}|{n}"), !t.journal && k == t.actif, ActionUia::TerminalOnglet(k)));
        let journal = ("JOURNAL".to_string(), "terminal.journal".to_string(), t.journal, ActionUia::TerminalJournal);
        for (nom, identite, choisi, action) in titres.chain(std::iter::once(journal)) {
            // L'onglet déjà affiché ne se rechoisit pas (le journal se refermerait)
            let n = Noeud { identite, selectionne: choisi, choisir: (!choisi).then_some(action), ..Arbre::base(Role::Onglet, Couche::Terminal, &nom) };
            ids.push(self.ajouter(barre, n));
        }
        self.rendre_uniques(&ids);
        if t.journal {
            let liste = self.ajouter(racine, Arbre::base(Role::Liste, Couche::Terminal, "Journal des opérations"));
            let ids: Vec<usize> = t.operations.iter().skip(t.operations.len().saturating_sub(MAX_SORTIE)).map(|o| self.ajouter(liste, Arbre::base(Role::ElementListe, Couche::Terminal, &nom_propre(o)))).collect();
            self.rendre_uniques(&ids);
            return;
        }
        if !t.message.is_empty() {
            self.texte(racine, Couche::Terminal, &t.message, "terminal.message");
        }
        let sortie = self.texte(racine, Couche::Terminal, "Sortie du terminal", "terminal.sortie");
        self.noeuds[sortie].valeur = fin_de_sortie(&t.lignes);
        let saisie = self.ajouter(racine, Noeud { valeur: t.saisie.clone(), identite: "terminal.saisie".into(), ..Arbre::base(Role::Champ, Couche::Terminal, "Ligne de commande") });
        if t.focus {
            self.focus = Some(saisie);
            // La rangée du curseur porte l'invite : ce qui se dit est ce que le shell a écrit au-dessus
            let au_dessus = &t.lignes[..t.curseur.unwrap_or(t.lignes.len()).min(t.lignes.len())];
            self.dit = if t.message.is_empty() {
                au_dessus.iter().rev().map(|l| l.trim_end()).find(|l| !l.is_empty()).map(str::to_string)
            } else {
                Some(t.message.clone())
            };
        }
    }

    /// Visite guidée : un groupe nommé par l'écran, deux boutons ; le texte de l'écran est aussi l'aide du bouton choisi, que
    /// le lecteur d'écran lit en prenant le focus (son identité change à chaque écran)
    pub fn visite(&mut self, v: &Visite) {
        // La visite passe devant la palette et la carte, pas devant un menu
        if self.modale != Some(Couche::Menu) {
            self.modale = Some(Couche::Visite);
        }
        let texte = v.lignes().join(" ");
        let titre = format!("Visite, écran {} sur {} : {}", v.ecran + 1, crate::visite::NB_ECRANS, v.titre());
        let racine = self.ajouter(0, Noeud { aide: texte.clone(), ..Arbre::base(Role::Groupe, Couche::Visite, &titre) });
        for (passer, nom) in [(false, v.libelle_suivant()), (true, "PASSER")] {
            let choisi = v.passer_choisi == passer;
            let aide = if choisi { format!("{titre}. {texte}") } else { String::new() };
            // L'écran est dans le nom : le focus n'est ré-annoncé que si le nom change
            let nom = format!("{nom}, écran {} sur {}", v.ecran + 1, crate::visite::NB_ECRANS);
            let n = self.ajouter(
                racine,
                Noeud { identite: identite_visite(v, passer), aide, invoquer: Some(ActionUia::VisiteActiver(passer)), ..Arbre::base(Role::Bouton, Couche::Visite, &nom) },
            );
            if choisi && self.modale == Some(Couche::Visite) {
                self.focus = Some(n);
            }
        }
    }

    /// Deux frères de même nom se distinguent par leur aide, sinon par leur rang (« nom, 2 sur 3 ») : un lecteur d'écran ne doit pas
    /// lire deux fois la même chose. Un seul passage par table : la comparaison deux à deux coûtait le cube du nombre de doublons à
    /// chaque dessin (relecture UIA, point 8 ; la palette montre jusqu'à 300 lignes).
    fn rendre_uniques(&mut self, ids: &[usize]) {
        use std::collections::HashMap;
        let mut par_nom: HashMap<&str, Vec<usize>> = HashMap::new();
        for &a in ids {
            par_nom.entry(self.noeuds[a].nom.as_str()).or_default().push(a);
        }
        // Tous les nouveaux noms se calculent avant d'en appliquer un : renommer le premier doublon cacherait le suivant
        let mut nouveaux = Vec::new();
        for (nom, doublons) in par_nom.iter().filter(|(nom, d)| d.len() > 1 && !nom.is_empty()) {
            let mut aides: std::collections::HashSet<&str> = std::collections::HashSet::new();
            let distinctes = doublons.iter().all(|&b| !self.noeuds[b].aide.is_empty() && aides.insert(self.noeuds[b].aide.as_str()));
            for (rang, &a) in doublons.iter().enumerate() {
                nouveaux.push((a, if distinctes { format!("{nom}, {}", self.noeuds[a].aide) } else { format!("{nom}, {} sur {}", rang + 1, doublons.len()) }));
            }
        }
        for (a, nom) in nouveaux {
            self.noeuds[a].nom = nom;
        }
    }

    /// L'action est-elle encore offerte, à l'identique, par cet arbre ? Revalidation des couches ajoutées à l'étape 15 : la fenêtre
    /// reconstruit l'arbre et n'agit que si le même bouton (ou onglet) est toujours là et actif.
    pub fn offre(&self, action: ActionUia, identite: &str) -> bool {
        self.noeuds.iter().enumerate().any(|(n, x)| {
            let choisir = x.choisir == Some(action);
            (choisir || x.invoquer == Some(action)) && x.identite == identite && self.action_permise(n, choisir).is_ok()
        })
    }

    /// Action à exécuter pour `Invoke` (`choisir` faux) ou `Select` (`choisir` vrai) sur le nœud `n`, avec l'identité à revérifier
    pub fn action_permise(&self, n: usize, choisir: bool) -> Result<(ActionUia, String), Refus> {
        let noeud = self.noeuds.get(n).filter(|_| n > 0).ok_or(Refus::Absent)?;
        let action = if choisir { noeud.choisir } else { noeud.invoquer }.ok_or(Refus::Absent)?;
        // Une modale ouverte tient la fenêtre : les onglets n'agissent pas dessous, une autre modale non plus
        match self.modale {
            Some(m) if m != action.couche() => Err(Refus::Autre),
            None if action.couche().modale() => Err(Refus::Autre),
            _ => Ok((action, noeud.identite.clone())),
        }
    }

    /// Identité du nœud `n` (rôle, couche, texte d'origine, nom lu) : change quand le rang `n` désigne un autre nœud après un
    /// nouveau dessin ; None pour la racine ou un rang absent
    pub fn empreinte(&self, n: usize) -> Option<u64> {
        use std::hash::{Hash, Hasher};
        let x = self.noeuds.get(n).filter(|_| n > 0)?;
        let mut h = std::collections::hash_map::DefaultHasher::new();
        (x.role as u8, x.couche as u8, &x.identite, &x.nom).hash(&mut h);
        Some(h.finish())
    }

    /// Clé de structure : change quand un nœud apparaît, disparaît ou change de nom (la saisie et la surbrillance n'y sont pas)
    pub fn cle_structure(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        for n in &self.noeuds {
            (n.role as u8, &n.nom, n.parent, n.actif).hash(&mut h);
        }
        h.finish()
    }

    /// Enfants de la racine virtuelle : les couches
    pub fn racines(&self) -> &[usize] {
        self.noeuds.first().map_or(&[], |r| r.enfants.as_slice())
    }
}

/// Ce qu'il faut signaler au lecteur d'écran entre deux dessins
#[derive(Default, PartialEq, Debug)]
pub struct Evenements {
    pub structure: bool,
    /// Racine de la seule couche dont la structure a changé (None : apparition, fermeture ou rangs décalés, à dire sur la fenêtre)
    pub structure_noeud: Option<usize>,
    /// `dit` vient du terminal : une sortie continue ne s'annonce qu'au calme ou par intervalle
    pub differe: bool,
    /// Le focus est passé à un autre nœud d'une couche
    pub focus: bool,
    /// Nœud de la ligne mise en surbrillance, à annoncer
    pub annonce: Option<usize>,
    /// La couche qui tenait le focus l'a rendu : la ligne de la liste le reprend
    pub focus_rendu: bool,
    /// Contenu changé du nœud qui garde le focus : (ancien, nouveau)
    pub valeur: Option<(String, String)>,
    /// Texte à annoncer (état du lot, chargement du coup d'œil, sortie du terminal)
    pub dit: Option<String>,
}

pub fn evenements(avant: &Arbre, apres: &Arbre) -> Evenements {
    let nom_de = |a: &Arbre, k: Option<usize>| k.and_then(|k| a.noeuds.get(k)).map(|n| (n.role as u8, n.nom.clone()));
    let meme_modale = avant.modale == apres.modale;
    let focus = apres.focus.is_some() && (nom_de(avant, avant.focus) != nom_de(apres, apres.focus) || !meme_modale);
    let contenu = |a: &Arbre| a.focus.and_then(|k| a.noeuds.get(k)).map(|n| n.valeur.clone());
    let structure = avant.cle_structure() != apres.cle_structure();
    Evenements {
        structure,
        structure_noeud: if structure { seule_couche_changee(avant, apres) } else { None },
        differe: apres.focus.and_then(|k| apres.noeuds.get(k)).is_some_and(|n| n.couche == Couche::Terminal),
        focus,
        annonce: apres.annonce.filter(|_| nom_de(avant, avant.annonce) != nom_de(apres, apres.annonce) && meme_modale),
        focus_rendu: (avant.modale.is_some() && apres.modale.is_none()) || (avant.focus.is_some() && apres.focus.is_none()),
        valeur: contenu(avant).zip(contenu(apres)).filter(|(a, b)| !focus && a != b),
        // Un focus qui change se lit déjà : l'annonce ne doit pas lui couper la parole
        dit: apres.dit.clone().filter(|_| !focus && meme_modale && avant.dit != apres.dit),
    }
}

/// La racine de couche à signaler quand elle seule a changé : mêmes couches aux mêmes rangs, toutes les autres intactes (un rang
/// décalé change l'identifiant d'exécution du nœud, donc compte comme un changement)
fn seule_couche_changee(avant: &Arbre, apres: &Arbre) -> Option<usize> {
    fn sous_arbre(a: &Arbre, k: usize, h: &mut std::collections::hash_map::DefaultHasher) {
        use std::hash::Hash;
        if let Some(n) = a.noeuds.get(k) {
            (k, n.role as u8, &n.nom, n.actif).hash(h);
            for &e in &n.enfants {
                sous_arbre(a, e, h);
            }
        }
    }
    let cle = |a: &Arbre, k: usize| {
        use std::hash::Hasher;
        let mut h = std::collections::hash_map::DefaultHasher::new();
        sous_arbre(a, k, &mut h);
        h.finish()
    };
    if avant.racines() != apres.racines() || apres.racines().iter().any(|&k| avant.empreinte(k) != apres.empreinte(k)) {
        return None;
    }
    let mut changees = apres.racines().iter().copied().filter(|&k| cle(avant, k) != cle(apres, k));
    changees.next().filter(|_| changees.next().is_none())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ligne(l: &str, d: &str) -> LignePaletteLue {
        LignePaletteLue { libelle: l.into(), detail: d.into(), groupe: "COMMANDES".into(), ..Default::default() }
    }

    fn palette_essai() -> PaletteLue {
        PaletteLue {
            saisie: "cop".into(),
            etape: "Commande".into(),
            choix: 1,
            lignes: vec![ligne("Copier", "Vers un dossier"), LignePaletteLue { raccourci: "Ctrl+C".into(), ..ligne("Copier le chemin", "") }, LignePaletteLue { grise: true, ..ligne("Coller", "Rien à coller") }],
        }
    }

    fn onglets() -> Vec<String> {
        vec!["DOCUMENTS".into(), "TÉLÉCHARGEMENTS".into()]
    }

    /// Règles communes à toute couche : racines nommées, noms non vides, un seul focus, parent cohérent
    fn verifier(a: &Arbre) {
        for (k, n) in a.noeuds.iter().enumerate().skip(1) {
            assert!(!n.nom.trim().is_empty(), "nœud {k} ({:?}) sans nom", n.role);
            assert!(a.noeuds[n.parent].enfants.contains(&k), "nœud {k} absent des enfants de son parent");
            assert!(!n.nom.chars().any(|c| matches!(c, '▸' | '●' | '✓') || ('\u{E000}'..='\u{F8FF}').contains(&c)), "glyphe décoratif dans « {} »", n.nom);
        }
        for (k, n) in a.noeuds.iter().enumerate() {
            let mut noms: Vec<&str> = n.enfants.iter().map(|&e| a.noeuds[e].nom.as_str()).filter(|s| !s.is_empty()).collect();
            // Frères de même rôle seulement : « Menu » peut côtoyer une ligne du même nom sans ambiguïté de rôle
            let avant = noms.len();
            noms.sort_unstable();
            noms.dedup();
            let memes_roles = n.enfants.windows(2).all(|w| a.noeuds[w[0]].role == a.noeuds[w[1]].role);
            if memes_roles {
                assert_eq!(noms.len(), avant, "nom en doublon parmi les enfants du nœud {k}");
            }
        }
        assert!(a.focus.map_or(true, |f| f > 0 && f < a.noeuds.len()), "focus hors de l'arbre");
    }

    #[test]
    fn palette_expose_champ_liste_et_lignes() {
        let a = Arbre::construire(Some(&palette_essai()), None, &onglets(), 0, "CE PC › DOCUMENTS");
        verifier(&a);
        assert_eq!(a.modale, Some(Couche::Palette));
        let champ = a.focus.expect("le champ a le focus");
        assert_eq!(a.noeuds[champ].role, Role::Champ);
        assert_eq!(a.noeuds[champ].valeur, "cop", "la valeur est le texte saisi");
        let racine = *a.racines().last().unwrap();
        assert_eq!(a.noeuds[racine].nom, "Palette de commandes");
        let liste = a.noeuds[racine].enfants[1];
        assert_eq!(a.noeuds[liste].role, Role::Liste);
        assert_eq!(a.noeuds[liste].nom, "Résultats, étape Commande");
        let lignes: Vec<&Noeud> = a.noeuds[liste].enfants.iter().map(|&k| &a.noeuds[k]).collect();
        assert_eq!(lignes.iter().map(|n| n.nom.as_str()).collect::<Vec<_>>(), ["Copier", "Copier le chemin", "Coller"]);
        assert_eq!(lignes.iter().map(|n| n.selectionne).collect::<Vec<_>>(), [false, true, false], "une seule ligne en surbrillance");
        assert_eq!(lignes[1].touche, "Ctrl+C");
        assert!(lignes[2].invoquer.is_none() && !lignes[2].actif, "une ligne grisée ne s'exécute pas");
        assert_eq!(a.annonce, Some(a.noeuds[liste].enfants[1]));
    }

    #[test]
    fn palette_noms_en_doublon_distingues() {
        let mut p = palette_essai();
        p.lignes = vec![ligne("rapport.pdf", "C:\\A"), ligne("rapport.pdf", "C:\\B"), ligne("notes.txt", "x"), ligne("notes.txt", "x")];
        let a = Arbre::construire(Some(&p), None, &[], 0, "");
        verifier(&a);
        let noms: Vec<&str> = a.noeuds.iter().filter(|n| n.role == Role::ElementListe).map(|n| n.nom.as_str()).collect();
        assert_eq!(noms[0], "rapport.pdf, C:\\A, COMMANDES");
        assert_ne!(noms[0], noms[1]);
        assert_eq!(noms[2], "notes.txt, 1 sur 2", "même aide : le rang départage");
        assert_eq!(noms[3], "notes.txt, 2 sur 2");
    }

    #[test]
    fn menu_roles_etats_et_sous_menu() {
        let ligne_menu = |l: &str, actif: bool, genre: GenreLu| LigneMenuLue { libelle: l.into(), raccourci: String::new(), coche: false, actif, genre };
        let niveaux = vec![
            NiveauLu {
                origine: String::new(),
                rang_origine: 0,
                lignes: vec![ligne_menu("OUVRIR", true, GenreLu::Normal), ligne_menu("", true, GenreLu::Ignoree), ligne_menu("OUVRIR AVEC ▸", true, GenreLu::Sous), ligne_menu("● TRIER", false, GenreLu::Normal)],
                survol: Some(2),
            },
            NiveauLu { origine: "OUVRIR AVEC ▸".into(), rang_origine: 2, lignes: vec![ligne_menu("BLOC-NOTES", true, GenreLu::Normal)], survol: None },
        ];
        let a = Arbre::construire(None, Some(&niveaux), &[], 0, "");
        verifier(&a);
        assert_eq!(a.modale, Some(Couche::Menu));
        let par_nom = |nom: &str| a.noeuds.iter().position(|n| n.nom == nom).unwrap_or_else(|| panic!("« {nom} » absent"));
        let avec = par_nom("OUVRIR AVEC");
        assert_eq!(a.noeuds[avec].role, Role::ElementMenu, "nom sans glyphe de sous-menu");
        assert_eq!(a.focus, Some(avec), "la ligne survolée a le focus");
        assert!(!a.noeuds[par_nom("TRIER")].actif && a.noeuds[par_nom("TRIER")].invoquer.is_none(), "ligne grisée : désactivée");
        assert!(a.noeuds[par_nom("TRIER")].selectionne, "la puce ● devient l'état coché");
        assert_eq!(a.noeuds[par_nom("OUVRIR")].invoquer, Some(ActionUia::MenuActiver(0, 0)));
        assert!(a.noeuds.iter().all(|n| n.role != Role::ElementMenu || !n.nom.is_empty()), "la séparation n'est pas un nœud");
        // Le sous-menu est l'enfant de sa ligne
        let sous = par_nom("BLOC-NOTES");
        let menu_sous = a.noeuds[sous].parent;
        assert_eq!((a.noeuds[menu_sous].role, a.noeuds[menu_sous].nom.as_str(), a.noeuds[menu_sous].parent), (Role::Menu, "OUVRIR AVEC", avec));
        assert_eq!(a.noeuds[par_nom("BLOC-NOTES")].invoquer, Some(ActionUia::MenuActiver(1, 0)));
    }

    #[test]
    fn onglets_et_barre_de_chemin() {
        let a = Arbre::construire(None, None, &onglets(), 1, "CE PC › DOCUMENTS");
        verifier(&a);
        assert_eq!(a.modale, None);
        assert_eq!(a.focus, None, "sans modale, le focus reste à la liste (ligne)");
        let barre = a.racines()[0];
        assert_eq!((a.noeuds[barre].role, a.noeuds[barre].nom.as_str()), (Role::BarreOnglets, "Onglets"));
        let o: Vec<&Noeud> = a.noeuds[barre].enfants.iter().map(|&k| &a.noeuds[k]).collect();
        assert_eq!(o.iter().map(|n| (n.nom.as_str(), n.selectionne)).collect::<Vec<_>>(), [("DOCUMENTS", false), ("TÉLÉCHARGEMENTS", true)]);
        let chemin = &a.noeuds[a.racines()[1]];
        assert_eq!((chemin.nom.as_str(), chemin.valeur.as_str(), chemin.couche), ("Barre de chemin", "CE PC › DOCUMENTS", Couche::Chemin));
        // Deux onglets de même titre se distinguent
        let b = Arbre::construire(None, None, &["A".into(), "A".into()], 0, "");
        verifier(&b);
        assert_ne!(b.noeuds[2].nom, b.noeuds[3].nom);
    }

    #[test]
    fn actions_refusees_quand_la_modale_n_est_pas_la_bonne() {
        let a = Arbre::construire(Some(&palette_essai()), None, &onglets(), 0, "");
        let ligne0 = a.noeuds.iter().position(|n| n.role == Role::ElementListe).unwrap();
        let onglet = a.noeuds.iter().position(|n| n.role == Role::Onglet).unwrap();
        assert_eq!(a.action_permise(ligne0, false), Ok((ActionUia::PaletteLancer(0), "Copier|Vers un dossier".into())));
        assert_eq!(a.action_permise(ligne0, true).map(|r| r.0), Ok(ActionUia::PaletteChoisir(0)));
        assert_eq!(a.action_permise(onglet, true), Err(Refus::Autre), "palette ouverte : les onglets n'agissent pas");
        assert_eq!(a.action_permise(0, false), Err(Refus::Absent), "la racine n'agit pas");
        assert_eq!(a.action_permise(99, false), Err(Refus::Absent));
        let grise = a.noeuds.iter().position(|n| n.nom == "Coller").unwrap();
        assert_eq!(a.action_permise(grise, false), Err(Refus::Absent));
        // Sans modale, une ancienne ligne de palette (arbre périmé conservé par un lecteur) est refusée, un onglet passe
        let libre = Arbre::construire(None, None, &onglets(), 0, "");
        assert_eq!(libre.action_permise(2, true).map(|r| r.0), Ok(ActionUia::OngletAller(0)));
        // Un menu ouvert refuse une action de palette
        let mut m = Arbre::construire(Some(&palette_essai()), None, &[], 0, "");
        m.modale = Some(Couche::Menu);
        assert_eq!(m.action_permise(m.noeuds.iter().position(|n| n.role == Role::ElementListe).unwrap(), false), Err(Refus::Autre));
    }

    #[test]
    fn empreinte_change_quand_le_rang_designe_un_autre_noeud() {
        let a = Arbre::construire(Some(&palette_essai()), None, &[], 0, "");
        let ligne1 = a.noeuds.iter().position(|n| n.nom == "Copier le chemin").unwrap();
        let mut p = palette_essai();
        p.lignes.remove(0);
        let b = Arbre::construire(Some(&p), None, &[], 0, "");
        assert_ne!(a.empreinte(ligne1), b.empreinte(ligne1), "même rang, autre ligne");
        assert_eq!(a.empreinte(ligne1), Arbre::construire(Some(&palette_essai()), None, &[], 0, "").empreinte(ligne1), "identique d'un dessin à l'autre");
        assert_eq!((a.empreinte(0), a.empreinte(99)), (None, None));
    }

    #[test]
    fn menu_sans_survol_donne_le_focus_a_sa_premiere_ligne_active() {
        let l = |t: &str, actif: bool| LigneMenuLue { libelle: t.into(), raccourci: String::new(), coche: false, actif, genre: GenreLu::Normal };
        let niveaux = vec![NiveauLu { origine: String::new(), rang_origine: 0, lignes: vec![l("COLLER", false), l("OUVRIR", true)], survol: None }];
        let a = Arbre::construire(None, Some(&niveaux), &[], 0, "");
        verifier(&a);
        assert_eq!(a.focus.map(|f| a.noeuds[f].nom.as_str()), Some("OUVRIR"));
        let tout_grise = vec![NiveauLu { origine: String::new(), rang_origine: 0, lignes: vec![l("COLLER", false)], survol: None }];
        let b = Arbre::construire(None, Some(&tout_grise), &[], 0, "");
        assert_eq!(b.focus.map(|f| b.noeuds[f].role), Some(Role::Menu), "sans ligne active, le menu");
    }

    #[test]
    fn carte_de_conversion_expose_ses_boutons_et_le_focus() {
        use crate::carte_conversion::Sortie;
        let mut c = Carte::nouvelle(Sortie::Image(crate::images::Traitement::Jpg), vec!["C:\\a\\photo.png".into()]);
        let mut a = Arbre::construire(None, None, &onglets(), 0, "");
        a.carte(&c);
        verifier(&a);
        assert_eq!(a.modale, Some(Couche::Carte));
        let noms: Vec<&str> = a.noeuds.iter().filter(|n| n.role == Role::Bouton).map(|n| n.nom.as_str()).collect();
        assert_eq!(noms, ["QUALITÉ : 90 %", "ENVOYER L'ORIGINAL À LA CORBEILLE APRÈS, décochée", "CONVERTIR", "ANNULER"]);
        let focus = a.focus.expect("la carte a le focus");
        assert_eq!(a.noeuds[focus].identite, identite_carte(&c, Element::Reglage));
        assert_eq!(a.action_permise(focus, false), Ok((ActionUia::CarteActiver(Element::Reglage), identite_carte(&c, Element::Reglage))));
        let onglet = a.noeuds.iter().position(|n| n.role == Role::Onglet).unwrap();
        assert_eq!(a.action_permise(onglet, true), Err(Refus::Autre), "carte ouverte : les onglets n'agissent pas");
        c.activer(Element::Corbeille);
        let mut b = Arbre::construire(None, None, &[], 0, "");
        b.carte(&c);
        assert!(b.noeuds.iter().any(|n| n.nom.ends_with(", cochée")));
        // Carte fermée : un ancien nœud est refusé
        let mut libre = a.clone();
        libre.modale = None;
        assert_eq!(libre.action_permise(focus, false), Err(Refus::Autre));
    }

    #[test]
    fn ligne_grisee_se_choisit_mais_ne_se_lance_pas() {
        let a = Arbre::construire(Some(&palette_essai()), None, &[], 0, "");
        // La troisième ligne est grisée
        assert!(a.offre(ActionUia::PaletteChoisir(2), "Coller|Rien à coller"));
        assert!(!a.offre(ActionUia::PaletteLancer(2), "Coller|Rien à coller"));
        assert!(a.offre(ActionUia::PaletteLancer(0), "Copier|Vers un dossier"));
        assert!(!a.offre(ActionUia::PaletteChoisir(0), "Copier|Ailleurs"), "identité changée");
    }

    #[test]
    fn la_modale_au_premier_plan_refuse_les_couches_dessous() {
        use crate::carte_conversion::Sortie;
        let c = Carte::nouvelle(Sortie::Image(crate::images::Traitement::Jpg), vec!["C:\\a\\photo.png".into()]);
        let carte = (ActionUia::CarteActiver(Element::Convertir), identite_carte(&c, Element::Convertir));
        let palette = (ActionUia::PaletteLancer(0), "Copier|Vers un dossier");
        let visite = Visite { ecran: 0, passer_choisi: false };
        let passer = identite_visite(&visite, true);
        let ligne = |t: &str| LigneMenuLue { libelle: t.into(), raccourci: String::new(), coche: false, actif: true, genre: GenreLu::Normal };
        let menu = [NiveauLu { origine: String::new(), rang_origine: 0, lignes: vec![ligne("COLLER")], survol: None }];

        // Carte seule : elle agit, les onglets dessous non
        let mut a = Arbre::construire(None, None, &onglets(), 0, "");
        a.carte(&c);
        assert!(a.offre(carte.0, &carte.1));
        assert!(!a.offre(ActionUia::OngletAller(1), "TÉLÉCHARGEMENTS"));

        // Palette devant la carte
        let mut a = Arbre::construire(Some(&palette_essai()), None, &onglets(), 0, "");
        a.carte(&c);
        assert!(a.offre(palette.0, palette.1) && !a.offre(carte.0, &carte.1));
        assert_eq!(a.noeuds[a.focus.unwrap()].couche, Couche::Palette);

        // Visite devant la palette et la carte
        a.visite(&visite);
        assert!(a.offre(ActionUia::VisiteActiver(true), &passer));
        assert!(!a.offre(palette.0, palette.1) && !a.offre(carte.0, &carte.1));

        // Menu devant la visite et la carte
        let mut a = Arbre::construire(None, Some(&menu), &onglets(), 0, "");
        a.carte(&c);
        a.visite(&visite);
        assert!(a.offre(ActionUia::MenuActiver(0, 0), "COLLER"));
        assert!(!a.offre(ActionUia::VisiteActiver(true), &passer) && !a.offre(carte.0, &carte.1));
    }

    #[test]
    fn identite_de_carte_et_de_menu_suit_ce_qui_sera_fait() {
        use crate::carte_conversion::Sortie;
        use crate::ffmpeg::Action;
        let image = |chemin: &str| Carte::nouvelle(Sortie::Image(crate::images::Traitement::Jpg), vec![chemin.into()]);
        let de = |c: &Carte| identite_carte(c, Element::Convertir);
        assert_eq!(de(&image("C:\\a.png")), de(&image("C:\\a.png")));
        assert_ne!(de(&image("C:\\a.png")), de(&image("C:\\b.png")), "autre fichier");
        let chemins = vec!["C:\\a.png".to_string()];
        assert_ne!(de(&image("C:\\a.png")), de(&Carte::nouvelle(Sortie::Image(crate::images::Traitement::Png), chemins)), "autre sortie");
        let ffmpeg = |action| Carte::nouvelle(Sortie::Ffmpeg(action), Vec::new());
        assert_ne!(de(&ffmpeg(Action::Telecharger)), de(&ffmpeg(Action::Supprimer)), "SUPPRIMER ffmpeg");

        let ligne = |t: &str| LigneMenuLue { libelle: t.into(), raccourci: String::new(), coche: false, actif: true, genre: GenreLu::Normal };
        let menu = [NiveauLu { origine: String::new(), rang_origine: 0, lignes: vec![ligne("SUPPRIMER")], survol: None }];
        let pour = |cible: &str| {
            let mut a = Arbre::construire(None, Some(&menu), &[], 0, "");
            a.cible_menu(cible);
            a
        };
        let lu = pour("a.txt");
        let identite = lu.noeuds.iter().find(|n| n.role == Role::ElementMenu).unwrap().identite.clone();
        assert!(lu.offre(ActionUia::MenuActiver(0, 0), &identite));
        assert!(!pour("b.txt").offre(ActionUia::MenuActiver(0, 0), &identite), "autre cible");
    }

    #[test]
    fn outil_desactive_sans_action() {
        let mut a = Arbre::construire(None, None, &[], 0, "");
        a.barre(&[(Outil::Coller, false), (Outil::Copier, true)], Outil::Coller);
        let boutons: Vec<&Noeud> = a.noeuds.iter().filter(|n| n.role == Role::Bouton).collect();
        assert_eq!((boutons[0].actif, boutons[0].invoquer), (false, None));
        assert!(!a.offre(ActionUia::OutilActiver(Outil::Coller), &boutons[0].identite));
        assert!(a.offre(ActionUia::OutilActiver(Outil::Copier), &boutons[1].identite));
    }

    #[test]
    fn structure_signalee_sur_la_seule_couche_changee() {
        let arbre = |sortie: &str, journal: bool| {
            let mut a = Arbre::construire(None, None, &onglets(), 0, "");
            let lignes = vec![sortie.to_string()];
            a.terminal(&TerminalLu { onglets: vec!["CMD".into()], lignes, journal, focus: true, ..Default::default() });
            a
        };
        let e = evenements(&arbre("a", false), &arbre("a", true));
        let racine = *arbre("a", true).racines().last().unwrap();
        assert_eq!((e.structure, e.structure_noeud), (true, Some(racine)));
        // La sortie qui change ne change pas la structure, et son annonce est différée
        let e = evenements(&arbre("a", false), &arbre("b", false));
        assert_eq!((e.structure, e.structure_noeud, e.differe, e.dit.as_deref()), (false, None, true, Some("b")));
        // Une couche qui apparaît se dit sur la fenêtre
        let e = evenements(&Arbre::construire(None, None, &onglets(), 0, ""), &arbre("a", false));
        assert_eq!((e.structure, e.structure_noeud), (true, None));
    }

    #[test]
    fn cle_de_structure_ignore_saisie_et_surbrillance() {
        let a = Arbre::construire(Some(&palette_essai()), None, &[], 0, "");
        let mut p = palette_essai();
        p.saisie = "copi".into();
        p.choix = 0;
        assert_eq!(a.cle_structure(), Arbre::construire(Some(&p), None, &[], 0, "").cle_structure());
        p.lignes.pop();
        assert_ne!(a.cle_structure(), Arbre::construire(Some(&p), None, &[], 0, "").cle_structure());
        assert_ne!(a.cle_structure(), Arbre::construire(None, None, &[], 0, "").cle_structure(), "ouverture et fermeture se voient");
    }

    #[test]
    fn nom_propre_retire_les_glyphes() {
        assert_eq!(nom_propre("OUVRIR AVEC ▸"), "OUVRIR AVEC");
        assert_eq!(nom_propre("● TRIER"), "TRIER");
        assert_eq!(nom_propre("\u{E713} RÉGLAGES"), "RÉGLAGES");
        assert_eq!(nom_propre("COPIE · 3 ÉLÉMENTS"), "COPIE · 3 ÉLÉMENTS");
        assert_eq!(nom_propre("  A   B "), "A B");
    }

    /// Conversions depuis les vrais types : le modèle lit bien la palette et le menu de l'application
    #[test]
    fn conversions_depuis_palette_et_menu() {
        use crate::dossier::Emplacement;
        use crate::icones::Icone;
        use crate::menu::{Genre, Ligne};
        let mut p = Palette::nouvelle();
        p.saisie = crate::edition::Edition::nouveau(0, "abc", false);
        p.items = vec![crate::palette::Item { libelle: "Ouvrir".into(), detail: "ici".into(), raccourci: "Entrée".into(), icone: Icone::Dossier, action: crate::palette::Action::Aller(Emplacement::CePC), groupe: "LIEUX", grise: false }];
        let l = palette_lue(&p);
        assert_eq!((l.saisie.as_str(), l.lignes.len(), l.lignes[0].groupe.as_str()), ("abc", 1, "LIEUX"));
        let m = Menu::nouveau(
            vec![Ligne { libelle: "Ouvrir".into(), raccourci: "Entrée".into(), coche: false, actif: true, genre: Genre::Separation }, Ligne { libelle: "Coller".into(), raccourci: String::new(), coche: false, actif: false, genre: Genre::PlusOptions }],
            10.0,
            10.0,
            200.0,
            (0.0, 0.0, 800.0, 600.0),
            8.0,
        );
        let n = menu_lu(&m);
        assert_eq!((n.len(), n[0].lignes[0].genre, n[0].lignes[1].genre), (1, GenreLu::Ignoree, GenreLu::Normal));
        let a = Arbre::construire(None, Some(&n), &[], 0, "");
        verifier(&a);
    }

    fn fiche(chemin: &str, taille: u64, modif: u64) -> Fiche {
        let nom = chemin.rsplit('\\').next().unwrap_or(chemin);
        Fiche { chemin: chemin.into(), entree: crate::dossier::entree_fichier(nom, taille, modif, false) }
    }

    fn conflits() -> Conflits {
        let un = |n: &str| crate::conflit::Conflit { source: fiche(&format!("C:\\a\\{n}"), 20, 200_000_000), cible: fiche(&format!("C:\\b\\{n}"), 10, 0), choix: None };
        Conflits { genre: crate::operations::Genre::Copier, dest: "C:\\b".into(), libres: Vec::new(), liste: vec![un("photo.png"), un("notes.txt")], rang: 0, vides: Vec::new(), trace: crate::app::Trace::Aucune, apres: Vec::new() }
    }

    fn boutons(a: &Arbre) -> Vec<(&str, &str)> {
        a.noeuds.iter().filter(|n| n.role == Role::Bouton).map(|n| (n.nom.as_str(), n.touche.as_str())).collect()
    }

    fn focalise(a: &Arbre) -> &Noeud {
        &a.noeuds[a.focus.expect("un nœud a le focus")]
    }

    #[test]
    fn conflit_expose_comparaison_et_boutons_avec_leur_lettre() {
        let mut c = conflits();
        let mut a = Arbre::construire(None, None, &onglets(), 0, "");
        a.conflit(&c);
        verifier(&a);
        assert_eq!(a.modale, Some(Couche::Conflit));
        let texte = &focalise(&a).nom;
        assert!(texte.starts_with("Conflit 1 sur 2 : photo.png. Arrive par copie : "), "{texte}");
        assert!(texte.contains("plus récent, plus grand. Déjà là : "), "{texte}");
        assert_eq!(boutons(&a).iter().map(|b| b.1).collect::<Vec<_>>(), ["R", "G", "N", "I", "Échap"]);
        let r = a.noeuds.iter().position(|n| n.touche == "R").unwrap();
        assert_eq!(a.action_permise(r, false).map(|x| x.0), Ok(ActionUia::ConflitChoisir(Choix::Remplacer)));
        let identite = a.noeuds[r].identite.clone();
        assert!(a.offre(ActionUia::ConflitChoisir(Choix::Remplacer), &identite));
        assert!(!a.offre(ActionUia::ConflitChoisir(Choix::Ignorer), &identite), "identité d'un autre bouton");
        assert!(a.noeuds[r].aide.contains("2 sans réponse"));
        let onglet = a.noeuds.iter().position(|n| n.role == Role::Onglet).unwrap();
        assert_eq!(a.action_permise(onglet, true), Err(Refus::Autre), "les onglets n'agissent pas sous la carte");
        // Conflit suivant : la comparaison change (focus relu) et les anciens boutons ne désignent plus rien
        c.deplacer(1);
        let mut b = Arbre::construire(None, None, &onglets(), 0, "");
        b.conflit(&c);
        assert!(evenements(&a, &b).focus);
        assert_ne!(a.empreinte(r), b.empreinte(r));
        // Carte partie : un ancien bouton est refusé
        a.modale = None;
        assert_eq!(a.action_permise(r, false), Err(Refus::Autre));
    }

    #[test]
    fn lot_expose_champs_apercu_etat_et_boutons() {
        use crate::edition::Edition;
        let champ = |t: &str| Edition::champ(t);
        let mut l = Lot {
            dossier: "C:\\dossier\\inexistant".into(),
            noms: vec!["a.txt".into(), "b.txt".into()],
            dates: vec![0, 0],
            champs: [champ("note {n}"), champ(""), champ("")],
            focus: 0,
            regex: false,
            defilement: 0,
        };
        let mut a = Arbre::default();
        a.lot(&l);
        verifier(&a);
        assert_eq!(a.modale, Some(Couche::Lot));
        assert_eq!((focalise(&a).role, focalise(&a).nom.as_str(), focalise(&a).valeur.as_str()), (Role::Champ, "Motif", "note {n}"));
        assert!(a.noeuds.iter().any(|n| n.nom == "a.txt devient note 1.txt"));
        assert_eq!(a.dit.as_deref(), Some("2 à renommer"));
        assert_eq!(boutons(&a), [("Expressions régulières : non", "Ctrl+R"), ("VALIDER", "Entrée"), ("ANNULER", "Échap")]);
        // Frappe : même champ au focus, sa valeur change, l'état ne se répète pas
        l.champs[0] = champ("notes {n}");
        let mut b = Arbre::default();
        b.lot(&l);
        let e = evenements(&a, &b);
        assert_eq!((e.focus, e.valeur, e.dit), (false, Some(("note {n}".into(), "notes {n}".into())), None));
        // Deux noms identiques : erreur dite, VALIDER désactivé
        l.champs[0] = champ("x");
        l.focus = 1;
        let mut c = Arbre::default();
        c.lot(&l);
        verifier(&c);
        assert!(evenements(&b, &c).focus, "champ suivant");
        let valider = c.noeuds.iter().position(|n| n.nom == "VALIDER").unwrap();
        assert!(!c.noeuds[valider].actif);
        assert_eq!(c.action_permise(valider, false), Err(Refus::Absent));
        assert!(c.dit.as_deref().is_some_and(|d| d.starts_with("DEUX ÉLÉMENTS")), "{:?}", c.dit);
    }

    #[test]
    fn galerie_expose_element_et_gestes() {
        let mut g = Galerie::vierge(3, "doc.pdf".into(), "PDF · 2 Mo".into(), crate::icones::Icone::Dossier, None, "pdf".into());
        // Sans chemin, un coup d'œil vierge se dit déjà chargé : on le remet en attente
        g.charge = false;
        let mut a = Arbre::default();
        a.galerie(&g, 1, 4);
        verifier(&a);
        assert_eq!(a.modale, Some(Couche::Galerie));
        assert_eq!(focalise(&a).nom, "doc.pdf, PDF, 2 Mo, élément 2 sur 4");
        assert_eq!(focalise(&a).valeur, "Chargement");
        assert_eq!(boutons(&a).iter().map(|b| b.0).collect::<Vec<_>>(), ["Élément précédent", "Élément suivant", "FERMER"]);
        // Fin du chargement : annoncée, le focus ne bouge pas
        g.charge = true;
        g.pages = 5;
        let mut b = Arbre::default();
        b.galerie(&g, 1, 4);
        verifier(&b);
        let e = evenements(&a, &b);
        assert_eq!((e.focus, e.dit.as_deref()), (false, Some("Aucun aperçu, page 1 sur 5")));
        assert!(b.noeuds.iter().any(|n| n.invoquer == Some(ActionUia::GaleriePage(1))));
        // Fermeture : la liste reprend le focus
        assert!(evenements(&b, &Arbre::default()).focus_rendu);
    }

    #[test]
    fn volet_expose_nom_informations_et_texte() {
        let v = VoletLu { nom: "a.rs".into(), infos: vec![("TAILLE".into(), "2 Ko".into())], texte: "x".repeat(5000) };
        let mut a = Arbre::default();
        a.volet(Ok(&v));
        verifier(&a);
        assert_eq!((a.modale, a.focus), (None, None), "le volet ne prend pas le focus");
        let noms: Vec<&str> = a.noeuds.iter().skip(2).map(|n| n.nom.as_str()).collect();
        assert_eq!(noms, ["a.rs", "TAILLE : 2 Ko", "Texte de l'aperçu"]);
        assert_eq!(a.noeuds.last().unwrap().valeur.len(), MAX_TEXTE);
        let mut b = Arbre::default();
        b.volet(Err("AUCUN APERÇU"));
        verifier(&b);
        assert_eq!(b.noeuds.last().unwrap().nom, "AUCUN APERÇU");
    }

    #[test]
    fn terminal_expose_onglets_sortie_saisie_et_annonce_la_sortie() {
        let mut t = TerminalLu { onglets: vec!["projet".into(), "projet".into()], lignes: vec!["PS> dir".into(), "a.txt".into(), "PS> ".into(), String::new()], curseur: Some(2), saisie: "git st".into(), focus: true, ..Default::default() };
        let mut a = Arbre::default();
        a.terminal(&t);
        verifier(&a);
        assert_eq!(a.modale, None);
        assert_eq!((focalise(&a).nom.as_str(), focalise(&a).valeur.as_str()), ("Ligne de commande", "git st"));
        assert_eq!(a.dit.as_deref(), Some("a.txt"));
        assert_eq!(a.noeuds.iter().find(|n| n.nom == "Sortie du terminal").unwrap().valeur, "PS> dir\na.txt\nPS>");
        let second = a.noeuds.iter().position(|n| n.choisir == Some(ActionUia::TerminalOnglet(1))).unwrap();
        assert_eq!(a.action_permise(second, true).map(|r| r.0), Ok(ActionUia::TerminalOnglet(1)));
        // Nouvelle sortie : annoncée, sans déplacer le focus ni refaire la structure
        t.lignes = vec!["a.txt".into(), "b.txt".into(), "PS> ".into()];
        let mut b = Arbre::default();
        b.terminal(&t);
        let e = evenements(&a, &b);
        assert_eq!((e.structure, e.focus, e.dit.as_deref()), (false, false, Some("b.txt")));
        // Le clavier revient à la liste : plus de focus ni d'annonce, la ligne le reprend
        t.focus = false;
        let mut c = Arbre::default();
        c.terminal(&t);
        assert_eq!((c.focus, c.dit.clone()), (None, None));
        assert!(evenements(&b, &c).focus_rendu);
        // Journal : sa liste, et son onglet ne se rechoisit pas
        t.journal = true;
        t.operations = vec!["12:00 COPIE a.txt".into()];
        let mut d = Arbre::default();
        d.terminal(&t);
        verifier(&d);
        assert!(d.noeuds.iter().any(|n| n.nom == "12:00 COPIE a.txt"));
        assert!(d.noeuds.iter().any(|n| n.nom == "JOURNAL" && n.selectionne && n.choisir.is_none()));
    }

    /// Point 8 de la relecture : 300 lignes de même nom se distinguent en un seul passage
    #[test]
    fn beaucoup_de_doublons_restent_distincts() {
        let mut p = palette_essai();
        p.lignes = (0..300).map(|_| ligne("pareil", "")).collect();
        let debut = std::time::Instant::now();
        let a = Arbre::construire(Some(&p), None, &[], 0, "");
        println!("arbre de 300 doublons : {:?}", debut.elapsed());
        verifier(&a);
        assert_eq!(a.noeuds.last().unwrap().nom, "pareil, 300 sur 300");
    }
}
