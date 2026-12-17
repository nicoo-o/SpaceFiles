// Rendu de la grille d'un terminal (T2b) : sort de rendu.rs pour garder celui-ci lisible.
// Le texte se dessine par « plages » de cellules aux attributs identiques (un DrawText par plage, pas par case) ; tout ce qui
// n'est pas de l'ASCII imprimable est posé case par case, car une police de secours n'a pas la chasse de la police mono et
// décalerait le reste de la ligne. La traduction des attributs en couleurs (`style_de`) est pure et testée sans fenêtre.

use super::*;
use crate::terminal::panneau::Panneau;
use crate::terminal::vt::{Attr, Couleur};

/// Ce que le dessin du panneau a besoin de savoir d'un terminal affiché.
pub struct VueTerminal<'a> {
    pub panneau: &'a Panneau,
    /// Le clavier va-t-il au terminal ? (curseur plein ; sinon, simple contour)
    pub focus: bool,
    /// Dossier de chaque onglet du panneau, dans l'ordre (T4a) : le dessin en fait les libellés selon la place
    pub onglets: Vec<String>,
    /// Rang de l'onglet dont `panneau` est l'état
    pub actif: usize,
    /// T4c : l'onglet JOURNAL est affiché (les opérations, de la plus ancienne à la plus récente) ; `None` = un shell est affiché
    pub journal: Option<&'a [crate::journal::Operation]>,
    /// T5 : la ligne en cours de saisie (tenue par SpaceFiles à l'invite), dessinée par-dessus la rangée du curseur du shell,
    /// avec sa suggestion grise et son propre curseur ; `None` = le curseur du shell suffit
    pub ligne: Option<crate::terminal::panneau::ligne::VueLigne>,
}

/// Taille du texte du terminal en DIP, avant « Taille du texte » (JetBrains Mono, décision D-T1) : le jeton `TAILLE_TEXTE`
const TAILLE_TERMINAL: f32 = TAILLE_TEXTE;

const FG_DEFAUT: D2D1_COLOR_F = rgba(0xE6, 0xE6, 0xE6, 1.0);
const FG_GRAS: D2D1_COLOR_F = rgba(255, 255, 255, 1.0);
/// Fond d'une cellule vidéo inverse sans fond propre : le noir du panneau
const FOND_TERMINAL: D2D1_COLOR_F = VOILE;
/// Fond de la sélection de texte, peint sous le texte : alpha de rôle « sélection de texte » (comme `ACCENT_VISE`, 0,5), sinon
/// le Contraste élevé le prendrait pour un trait et peindrait `COLOR_HOTLIGHT` opaque sous les lettres. Passé de 0,32 à 0,5 :
/// fond un peu plus marqué, texte `FG_DEFAUT` toujours lisible dessus.
const SELECTION: D2D1_COLOR_F = rgba(0xE8, 0xA6, 0x6B, 0.5);
const CURSEUR: D2D1_COLOR_F = rgba(255, 255, 255, 0.85);
/// La suggestion tirée de l'historique (texte lu : 4,5:1) : un gris moyen, 5,32:1 sur le noir. Sur le fond clair le même gris
/// ne faisait que 3,69:1 (audit S7-02) : `SUGGESTION_CLAIR` (#6E6E6E, 4,76:1), choisi par `suggestion()`.
const SUGGESTION: D2D1_COLOR_F = rgba(0x80, 0x80, 0x80, 1.0);
const SUGGESTION_CLAIR: D2D1_COLOR_F = rgba(0x6E, 0x6E, 0x6E, 1.0);
/// T12 : badge d'un bloc en erreur, le rouge ANSI du thème (5,67:1 sur le noir, voir les tests de contraste T10)
const BADGE_ERREUR: D2D1_COLOR_F = rgba(0xE5, 0x53, 0x4B, 1.0);
/// `BADGE_ERREUR` en thème clair : le rouge ANSI clair (`ANSI_CLAIR[1]`), 5,0:1 sur #F7F7F8 (l'autre ne faisait que 3,46:1)
const BADGE_ERREUR_CLAIR: D2D1_COLOR_F = rgba(0xCF, 0x22, 0x2E, 1.0);
/// T12 : filet entre deux blocs (un trait d'un pixel). #5E5E5E : 3,24:1 sur le noir, le seuil de 3:1 d'un trait (audit S7-02 ;
/// l'ancien #404040 faisait 2,03:1). Inchangé en clair, où il fait 6,06:1.
const FILET_BLOC: D2D1_COLOR_F = rgba(0x5E, 0x5E, 0x5E, 1.0);

/// Gris des suggestions et des descriptions, selon le thème effectif
fn suggestion() -> D2D1_COLOR_F {
    if crate::theme::clair() { SUGGESTION_CLAIR } else { SUGGESTION }
}

/// Rouge du badge d'erreur, selon le thème effectif
fn badge_erreur() -> D2D1_COLOR_F {
    if crate::theme::clair() { BADGE_ERREUR_CLAIR } else { BADGE_ERREUR }
}

/// Texte par défaut du panneau : en Contraste élevé de Windows, le blanc pur, que `theme::contraste` envoie sur la couleur de
/// texte du système (le gris E6E6E6 n'est pas recoloré et serait illisible sur un fond système clair ; audit S7-07).
fn fg_defaut_pour(clair: bool, contraste_eleve: bool) -> D2D1_COLOR_F {
    if contraste_eleve {
        FG_GRAS
    } else if clair {
        FG_DEFAUT_CLAIR
    } else {
        FG_DEFAUT
    }
}

fn fg_defaut() -> D2D1_COLOR_F {
    fg_defaut_pour(crate::theme::clair(), crate::theme::contraste_windows_actif())
}

/// Les 16 couleurs ANSI : lisibles sur fond noir (le « noir » est un gris sombre, sinon il disparaît).
/// Le noir (#2B2B2B, 1,48:1 sur le noir) et le noir vif (#6B6B6B, 3,94:1) restent tels quels EN CONNAISSANCE DE CAUSE (audit
/// S7-02, décision de l'auteur du 28/11/2026) : c'est la convention des terminaux, un programme qui écrit en « noir » attend
/// ce rendu ; le relever changerait la sortie des outils. Le noir ANSI n'est donc pas soumis au seuil de 4,5:1.
const ANSI: [(u8, u8, u8); 16] = [
    (0x2B, 0x2B, 0x2B),
    (0xE5, 0x53, 0x4B),
    (0x7D, 0xBE, 0x6C),
    // Jaune = l'orange d'accent de Nothing (`theme::ACCENT`), son vif en est l'éclaircie
    (0xE8, 0xA6, 0x6B),
    (0x5C, 0x9D, 0xED),
    (0xC6, 0x78, 0xDD),
    (0x56, 0xB6, 0xC2),
    // Blanc = le blanc du texte du panneau (`FG_DEFAUT`)
    (0xE6, 0xE6, 0xE6),
    (0x6B, 0x6B, 0x6B),
    (0xFF, 0x6B, 0x63),
    (0x98, 0xD9, 0x82),
    (0xF5, 0xC4, 0x94),
    (0x7B, 0xB2, 0xFF),
    (0xDA, 0x8F, 0xF0),
    (0x73, 0xCF, 0xDB),
    (0xFF, 0xFF, 0xFF),
];

/// Texte par défaut en thème clair (19/11/2026, retour de l'auteur : la sortie de `ping` en E6E6E6 sur fond clair était
/// invisible). Aucune composante sous 0,1 à la fois : `theme::vers_clair` prendrait ces teintes pour un fond noir.
const FG_DEFAUT_CLAIR: D2D1_COLOR_F = rgba(0x24, 0x29, 0x2E, 1.0);
const FG_GRAS_CLAIR: D2D1_COLOR_F = rgba(0x1C, 0x1C, 0x1C, 1.0);

/// Les 16 couleurs ANSI en thème clair : mêmes teintes que `ANSI`, assombries pour dépasser 4,5:1 sur le fond #F7F7F8
/// (le « blanc » devient un gris moyen, le « blanc vif » reste blanc pur : `vers_clair` en fait l'encre).
const ANSI_CLAIR: [(u8, u8, u8); 16] = [
    (0x24, 0x29, 0x2E),
    (0xCF, 0x22, 0x2E),
    (0x11, 0x63, 0x29),
    // Jaune = `theme::ACCENT_CLAIR`, l'accent des surfaces claires
    (0x8A, 0x52, 0x17),
    (0x05, 0x50, 0xAE),
    (0x82, 0x50, 0xDF),
    (0x1B, 0x7C, 0x83),
    (0x6E, 0x77, 0x81),
    (0x57, 0x60, 0x6A),
    (0xA4, 0x0E, 0x26),
    (0x1A, 0x7F, 0x37),
    (0x63, 0x3C, 0x01),
    (0x09, 0x69, 0xDA),
    (0x6A, 0x3F, 0xC4),
    (0x14, 0x7C, 0x8C),
    (0xFF, 0xFF, 0xFF),
];

/// Comme `rvb_indexe`, avec la palette du thème : seules les 16 premières couleurs changent (cube et gris restent).
fn rvb_du_theme(i: u8, clair: bool) -> (u8, u8, u8) {
    if clair && i < 16 {
        ANSI_CLAIR[i as usize]
    } else {
        rvb_indexe(i)
    }
}

/// Couleur d'un indice de la palette 256 : 0-15 ANSI, 16-231 cube 6 × 6 × 6, 232-255 gris
pub(super) fn rvb_indexe(i: u8) -> (u8, u8, u8) {
    match i {
        0..=15 => ANSI[i as usize],
        16..=231 => {
            let k = i - 16;
            let niveau = |n: u8| if n == 0 { 0 } else { 55 + 40 * n };
            (niveau(k / 36), niveau((k / 6) % 6), niveau(k % 6))
        }
        _ => {
            let g = 8 + 10 * (i - 232);
            (g, g, g)
        }
    }
}

/// Ce qu'on dessine pour une cellule une fois les attributs résolus
#[derive(Clone, Copy)]
pub(super) struct Style {
    pub fg: D2D1_COLOR_F,
    /// `None` : le fond du panneau, rien à remplir
    pub bg: Option<D2D1_COLOR_F>,
    pub souligne: bool,
    pub barre: bool,
    pub cache: bool,
}

/// Traduit les attributs d'une cellule en couleurs. Le gras éclaircit (les 8 premières couleurs passent aux 8 suivantes) :
/// la police n'a qu'une graisse, on ne la simule jamais. L'inverse échange avant/arrière-plan ; le pâle baisse l'opacité du texte.
pub(super) fn style_de(a: &Attr) -> Style {
    let mut s = style_pour(a, crate::theme::clair());
    // Contraste élevé : le texte par défaut passe par le blanc pur (voir `fg_defaut_pour`) ; une cellule en vidéo inverse garde
    // ses couleurs (son fond est la couleur par défaut, le texte reste celui du programme)
    if crate::theme::contraste_windows_actif() && matches!(a.fg, Couleur::Defaut) && !a.a(Attr::INVERSE) {
        s.fg = D2D1_COLOR_F { a: s.fg.a, ..fg_defaut_pour(false, true) };
    }
    s
}

/// `style_de` avec le thème passé en paramètre (testable sans état global).
pub(super) fn style_pour(a: &Attr, clair: bool) -> Style {
    let gras = a.a(Attr::GRAS);
    let fg_propre = match a.fg {
        Couleur::Defaut => None,
        Couleur::Indexee(i) => {
            let i = if gras && i < 8 { i + 8 } else { i };
            let (r, g, b) = rvb_du_theme(i, clair);
            Some(rgba(r, g, b, 1.0))
        }
        Couleur::Rvb(r, g, b) => Some(rgba(r, g, b, 1.0)),
    };
    let bg_propre = match a.bg {
        Couleur::Defaut => None,
        Couleur::Indexee(i) => {
            let (r, g, b) = rvb_du_theme(i, clair);
            Some(rgba(r, g, b, 1.0))
        }
        Couleur::Rvb(r, g, b) => Some(rgba(r, g, b, 1.0)),
    };
    let (defaut, defaut_gras) = if clair { (FG_DEFAUT_CLAIR, FG_GRAS_CLAIR) } else { (FG_DEFAUT, FG_GRAS) };
    let fg_effectif = fg_propre.unwrap_or(if gras { defaut_gras } else { defaut });
    let (mut fg, bg) = if a.a(Attr::INVERSE) { (bg_propre.unwrap_or(FOND_TERMINAL), Some(fg_effectif)) } else { (fg_effectif, bg_propre) };
    if a.a(Attr::PALE) {
        fg.a *= 0.6;
    }
    Style { fg, bg, souligne: a.a(Attr::SOULIGNE), barre: a.a(Attr::BARRE), cache: a.a(Attr::CACHE) }
}

/// Format du texte du terminal : mono, sans retour à la ligne, en haut à gauche, sans points de suspension
/// (le trimming de `format_mono` est fait pour des noms, pas pour une grille).
pub(super) fn format_terminal(dw: &IDWriteFactory) -> Result<IDWriteTextFormat> {
    unsafe {
        let col = collection_mono(dw);
        let nom = if col.is_some() { POLICE_TEXTE } else { POLICE_TEXTE_SECOURS };
        let f = dw.CreateTextFormat(
            &HSTRING::from(nom),
            col.as_ref(),
            DWRITE_FONT_WEIGHT_NORMAL,
            DWRITE_FONT_STYLE_NORMAL,
            DWRITE_FONT_STRETCH_NORMAL,
            TAILLE_TERMINAL * crate::reglages::echelle_texte(),
            &HSTRING::from("fr-fr"),
        )?;
        f.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
        Ok(f)
    }
}

/// Largeur et hauteur d'une cellule en DIP : la largeur est celle de 20 « M » divisée par 20 (une police mono a la même
/// avance partout ; mesurer vingt caractères évite l'arrondi d'un seul), la hauteur celle d'une ligne, arrondie au DIP.
pub(super) fn mesurer_cellule(dw: &IDWriteFactory, format: &IDWriteTextFormat) -> (f32, f32) {
    let m: Vec<u16> = "M".repeat(20).encode_utf16().collect();
    unsafe {
        let Ok(layout) = dw.CreateTextLayout(&m, format, 10_000.0, 1_000.0) else { return (8.0, 17.0) };
        let mut mesure = DWRITE_TEXT_METRICS::default();
        if layout.GetMetrics(&mut mesure).is_err() || mesure.width <= 0.0 || mesure.height <= 0.0 {
            return (8.0, 17.0);
        }
        (mesure.width / 20.0, mesure.height.round().max(1.0))
    }
}

impl Rendu {
    /// Taille d'une cellule du terminal en DIP (largeur, hauteur) : sert à compter les colonnes et les lignes d'une zone.
    pub fn cellule_terminal(&self) -> (f32, f32) {
        self.cellule_terminal
    }

    /// Dessine la grille dans `zone` : fonds, sélection, texte, décorations, puis curseur. Tout est rogné à la zone.
    ///
    /// # Safety
    /// Fil d'interface seulement, entre `BeginDraw` et `EndDraw` : `c` doit être la cible de rendu valide de la fenêtre.
    pub(super) unsafe fn dessiner_grille_terminal(&self, c: &Cible2D, zone: D2D_RECT_F, v: &VueTerminal) {
        let (cw, ch) = self.cellule_terminal;
        if zone.right - zone.left < cw || zone.bottom - zone.top < ch {
            return;
        }
        let rt = &c.rt;
        rt.PushAxisAlignedClip(&zone, D2D1_ANTIALIAS_MODE_ALIASED);
        let p = v.panneau;
        let vt = p.terminal();
        let rangees = (((zone.bottom - zone.top) / ch).floor() as usize).min(vt.lignes());
        // Bord gauche de la colonne `k`, calé sur le pixel : deux fonds voisins ne laissent pas de filet clair entre eux
        let x_de = |k: usize| zone.left + (k as f32 * cw).round();
        let y_de = |i: usize| zone.top + i as f32 * ch;

        for i in 0..rangees {
            let Some(ligne) = p.ligne_visible(i) else { continue };
            let y = y_de(i);
            let colonnes = ligne.len().min(vt.colonnes());
            // 1. Fonds (un rectangle par plage de même fond)
            let mut k = 0;
            while k < colonnes {
                let st = style_de(&ligne[k].attr);
                let mut fin = k + 1;
                while fin < colonnes && style_de(&ligne[fin].attr).bg.map(|b| (b.r, b.g, b.b)) == st.bg.map(|b| (b.r, b.g, b.b)) {
                    fin += 1;
                }
                if let Some(bg) = st.bg {
                    self.couleur(c, &bg);
                    rt.FillRectangle(&rect(x_de(k), y, x_de(fin) - x_de(k), ch), &c.pinceau);
                }
                k = fin;
            }
            // 2. Sélection
            if let Some((debut, fin)) = p.selection_sur_rangee(i) {
                let fin = fin.min(vt.colonnes());
                if fin > debut {
                    self.couleur(c, &SELECTION);
                    rt.FillRectangle(&rect(x_de(debut), y, x_de(fin) - x_de(debut), ch), &c.pinceau);
                }
            }
            // 3. Texte, par plages de même attribut ; l'ASCII s'enchaîne, le reste se pose case par case
            let mut k = 0;
            while k < colonnes {
                let cel = ligne[k];
                if cel.largeur == 0 || (cel.c == ' ' && !cel.attr.a(Attr::SOULIGNE) && !cel.attr.a(Attr::BARRE)) {
                    k += 1;
                    continue;
                }
                let st = style_de(&cel.attr);
                let ascii = cel.c.is_ascii_graphic() || cel.c == ' ';
                if !ascii {
                    let w = if cel.largeur >= 2 { 2 } else { 1 };
                    self.glyphes_terminal(c, &st, &cel.c.to_string(), x_de(k), y, x_de(k + w) - x_de(k));
                    k += w.max(1);
                    continue;
                }
                let mut fin = k + 1;
                let mut texte = String::new();
                texte.push(cel.c);
                while fin < colonnes && ligne[fin].attr == cel.attr && (ligne[fin].c.is_ascii_graphic() || ligne[fin].c == ' ') && ligne[fin].largeur == 1 {
                    texte.push(ligne[fin].c);
                    fin += 1;
                }
                self.glyphes_terminal(c, &st, &texte, x_de(k), y, x_de(fin) - x_de(k));
                k = fin;
            }
            // 3 ter. T12 : blocs de commandes. Un filet gris au-dessus de chaque bloc (sauf le premier) les sépare sans
            // prendre de rangée ; le badge (lignes repliées, code, durée) se pose à droite de la ligne de commande, et
            // seulement s'il reste une case libre entre le texte et lui : il ne cache jamais la sortie.
            let (trait_haut, badge) = p.decor_rangee(i);
            if trait_haut {
                self.couleur(c, &FILET_BLOC);
                rt.FillRectangle(&rect(zone.left, y, zone.right - zone.left, 1.0), &c.pinceau);
            }
            if let Some((texte, erreur)) = badge {
                let fin_texte = ligne[..colonnes].iter().rposition(|cel| cel.c != ' ' && cel.largeur > 0).map_or(0, |k| k + 1);
                let n = texte.chars().count();
                let col_badge = vt.colonnes().saturating_sub(n + 1);
                if fin_texte + 1 < col_badge {
                    self.couleur(c, &FOND_TERMINAL);
                    rt.FillRectangle(&rect(x_de(col_badge), y, x_de(vt.colonnes()) - x_de(col_badge), ch), &c.pinceau);
                    let st = Style { fg: if erreur { badge_erreur() } else { suggestion() }, bg: None, souligne: false, barre: false, cache: false };
                    // Case par case : « ▸ » et « · » ne sont pas ASCII, une police de secours décalerait la suite
                    for (k, car) in texte.chars().enumerate() {
                        let x = col_badge + k;
                        self.glyphes_terminal(c, &st, &car.to_string(), x_de(x), y, x_de(x + 1) - x_de(x));
                    }
                }
            }
        }

        // 3 bis. T5 : la ligne en cours de saisie, sur la rangée du curseur du shell (qui n'a rien reçu), puis sa suggestion grise
        if let (Some(l), Some(rangee)) = (&v.ligne, p.rangee_du_curseur()) {
            if rangee < rangees {
                let y = y_de(rangee);
                // Le texte par défaut du thème (E6E6E6 serait invisible sur le fond clair, `vers_clair` ne le touche pas)
                let fg = fg_defaut();
                let normal = Style { fg, bg: None, souligne: false, barre: false, cache: false };
                // Fond propre sous la ligne et sa suggestion : une invite à droite (oh-my-posh…) ne se superpose pas au texte tapé
                let fin_col = (l.col + l.visibles.len() + l.suggestion.len()).min(vt.colonnes());
                self.couleur(c, &FOND_TERMINAL);
                rt.FillRectangle(&rect(x_de(l.col), y, x_de(fin_col) - x_de(l.col), ch), &c.pinceau);
                let gris = Style { fg: suggestion(), ..normal };
                for (suite, st) in [(&l.visibles, &normal), (&l.suggestion, &gris)] {
                    let debut = if std::ptr::eq(suite, &l.visibles) { l.col } else { l.col + l.visibles.len() };
                    if suite.iter().all(|ch| ch.is_ascii_graphic() || *ch == ' ') {
                        let texte: String = suite.iter().collect();
                        self.glyphes_terminal(c, st, &texte, x_de(debut), y, x_de(debut + suite.len()) - x_de(debut));
                    } else {
                        // Hors ASCII : case par case, comme la grille (une police de secours décalerait la suite)
                        for (k, ch) in suite.iter().enumerate() {
                            self.glyphes_terminal(c, st, &ch.to_string(), x_de(debut + k), y, x_de(debut + k + 1) - x_de(debut + k));
                        }
                    }
                }
                // T6 : badge CMD / PS tout à droite de la rangée, seulement s'il reste une case libre entre la ligne et lui
                let badge = l.badge_affiche();
                let col_badge = vt.colonnes().saturating_sub(badge.len());
                if fin_col + 1 < col_badge {
                    self.couleur(c, &FOND_TERMINAL);
                    rt.FillRectangle(&rect(x_de(col_badge), y, x_de(vt.colonnes()) - x_de(col_badge), ch), &c.pinceau);
                    self.glyphes_terminal(c, &gris, &badge, x_de(col_badge), y, x_de(vt.colonnes()) - x_de(col_badge));
                }
            }
        }

        // 4. Curseur (visible seulement tant qu'on regarde l'écran courant) ; avec une ligne de saisie, c'est le sien
        if let (Some(rangee), true) = (p.rangee_du_curseur(), vt.curseur_visible() && p.actif()) {
            let col = match &v.ligne {
                Some(l) => l.col + l.curseur,
                None => vt.curseur().0,
            };
            if rangee < rangees && col < vt.colonnes() {
                let (x, y) = (x_de(col), y_de(rangee));
                let (x2, forme) = (x_de(col + 1), vt.forme_curseur());
                if !v.focus {
                    self.couleur(c, &CURSEUR);
                    rt.DrawRectangle(&rect(x + 0.5, y + 0.5, x2 - x - 1.0, ch - 1.0), &c.pinceau, 1.0, None);
                } else {
                    self.couleur(c, &CURSEUR);
                    match forme {
                        3 | 4 => rt.FillRectangle(&rect(x, y + ch - 2.0, x2 - x, 2.0), &c.pinceau),
                        5 | 6 => rt.FillRectangle(&rect(x, y, 2.0, ch), &c.pinceau),
                        _ => {
                            rt.FillRectangle(&rect(x, y, x2 - x, ch), &c.pinceau);
                            // Le caractère sous le bloc reste lisible : redessiné en noir
                            let sous = Style { fg: FOND_TERMINAL, bg: None, souligne: false, barre: false, cache: false };
                            if let Some(l) = &v.ligne {
                                if let Some(ch) = l.sous_curseur().filter(|ch| *ch != ' ') {
                                    self.glyphes_terminal(c, &sous, &ch.to_string(), x, y, x2 - x);
                                }
                            } else if let Some(cel) = p.ligne_visible(rangee).and_then(|l| l.get(col)) {
                                if cel.c != ' ' && cel.largeur != 0 {
                                    self.glyphes_terminal(c, &sous, &cel.c.to_string(), x, y, x2 - x);
                                }
                            }
                        }
                    }
                }
            }
        }
        // 5. T7 : le menu de complétion ouvert par Tab, sous la rangée du curseur (au-dessus faute de place), par-dessus la grille
        if let (Some(l), Some(rangee)) = (&v.ligne, p.rangee_du_curseur()) {
            if let Some(menu) = &l.menu {
                self.dessiner_menu_completion(c, menu, l.col, rangee, rangees, vt.colonnes(), &x_de, &y_de);
            }
        }
        rt.PopAxisAlignedClip();
    }

    /// Le menu de complétion : un cadre, une rangée par candidat (nom, puis description en gris), la rangée choisie en
    /// surbrillance. Posé sous la rangée du curseur s'il y a la place, sinon au-dessus ; rien si aucun des deux ne convient.
    ///
    /// # Safety
    /// Mêmes conditions que `dessiner_grille_terminal` (appelée seulement d'elle).
    #[allow(clippy::too_many_arguments)]
    unsafe fn dessiner_menu_completion(
        &self,
        c: &Cible2D,
        menu: &crate::terminal::panneau::ligne::VueMenu,
        col: usize,
        rangee: usize,
        rangees: usize,
        colonnes: usize,
        x_de: &dyn Fn(usize) -> f32,
        y_de: &dyn Fn(usize) -> f32,
    ) {
        use crate::terminal::completion::Genre;
        // T8 : la bulle d'explication (F1) prend le cadre du menu : texte seul, collée à gauche, pied gris en dernière rangée
        let col = if menu.texte { 0 } else { col };
        let pied = menu.texte && !menu.pied.is_empty();
        let pied_n = usize::from(pied);
        let mut n = menu.lignes.len() + pied_n;
        let place = colonnes.saturating_sub(col);
        if menu.lignes.is_empty() || place < 12 {
            return;
        }
        let libre_bas = rangees.saturating_sub(rangee + 1);
        let premiere = if n <= libre_bas {
            rangee + 1
        } else if rangee >= n {
            rangee - n
        } else {
            // Panneau trop bas pour la bulle entière (constaté à l'écran le 22/11 : une bulle de T15 de 8 rangées dans un panneau
            // de 10 disparaissait sans rien dire) : on montre ce qui tient dans la plus grande place plutôt que rien
            let libre = libre_bas.max(rangee);
            if libre < 1 + pied_n {
                return;
            }
            n = libre;
            if libre_bas >= rangee { rangee + 1 } else { rangee - n }
        };
        let nb = n - pied_n;
        let nom_de = |l: &crate::terminal::panneau::ligne::LigneMenu| -> String {
            if l.genre == Genre::Dossier { format!("{}\\", l.nom) } else { l.nom.clone() }
        };
        let plafond_nom = if menu.texte { 76 } else { 40 };
        let mut largeur_nom = menu.lignes.iter().map(|l| nom_de(l).chars().count()).max().unwrap_or(0).min(plafond_nom);
        if pied {
            largeur_nom = largeur_nom.max(menu.pied.chars().count().min(plafond_nom));
        }
        let largeur_desc = menu.lignes.iter().map(|l| l.description.chars().count()).max().unwrap_or(0);
        let interieur = largeur_nom + if largeur_desc > 0 { 2 + largeur_desc } else { 0 };
        // Une case de marge de chaque côté
        let largeur = (interieur + 2).min(place).min(if menu.texte { 80 } else { 60 });
        let (rt, ch) = (&c.rt, self.cellule_terminal.1);
        let (x0, y0) = (x_de(col), y_de(premiere));
        let (w_px, h_px) = (x_de(col + largeur) - x0, ch * n as f32);
        self.couleur(c, &FOND_TERMINAL);
        rt.FillRectangle(&rect(x0, y0, w_px, h_px), &c.pinceau);
        let fg = fg_defaut();
        let normal = Style { fg, bg: None, souligne: false, barre: false, cache: false };
        let gris = Style { fg: suggestion(), ..normal };
        let tronquer = |t: &str, max: usize| -> String {
            if t.chars().count() <= max {
                t.to_string()
            } else {
                t.chars().take(max.saturating_sub(1)).chain(std::iter::once('…')).collect()
            }
        };
        for (k, l) in menu.lignes.iter().take(nb).enumerate() {
            let y = y_de(premiere + k);
            if menu.selection == Some(k) && !menu.texte {
                self.couleur(c, &SELECTION);
                rt.FillRectangle(&rect(x0, y, w_px, ch), &c.pinceau);
            }
            let dispo = largeur.saturating_sub(2);
            let nom = tronquer(&nom_de(l), largeur_nom.min(dispo));
            self.glyphes_terminal(c, &normal, &nom, x_de(col + 1), y, x_de(col + 1 + nom.chars().count()) - x_de(col + 1));
            let reste = dispo.saturating_sub(largeur_nom + 2);
            if reste > 3 && !l.description.is_empty() {
                let desc = tronquer(&l.description, reste);
                let cd = col + 1 + largeur_nom + 2;
                self.glyphes_terminal(c, &gris, &desc, x_de(cd), y, x_de(cd + desc.chars().count()) - x_de(cd));
            }
        }
        if pied {
            let dispo = largeur.saturating_sub(2);
            let t = tronquer(&menu.pied, dispo);
            let y = y_de(premiere + nb);
            self.glyphes_terminal(c, &gris, &t, x_de(col + 1), y, x_de(col + 1 + t.chars().count()) - x_de(col + 1));
        }
        // Un trait fin autour, pour détacher le menu de la grille
        self.couleur(c, &suggestion());
        rt.DrawRectangle(&rect(x0 + 0.5, y0 + 0.5, w_px - 1.0, h_px - 1.0), &c.pinceau, 1.0, None);
    }

    /// Une plage de texte et ses décorations (souligné, barré) ; une plage « cachée » ne dessine rien.
    ///
    /// # Safety
    /// Mêmes conditions que `dessiner_grille_terminal` (appelée seulement d'elle).
    unsafe fn glyphes_terminal(&self, c: &Cible2D, st: &Style, texte: &str, x: f32, y: f32, largeur: f32) {
        let (_, ch) = self.cellule_terminal;
        if st.cache || largeur <= 0.0 {
            return;
        }
        self.couleur(c, &st.fg);
        if !texte.chars().all(|t| t == ' ') {
            let utf16: Vec<u16> = texte.encode_utf16().collect();
            c.rt.DrawText(&utf16, &self.f.terminal, &rect(x, y, largeur + self.cellule_terminal.0, ch), &c.pinceau, D2D1_DRAW_TEXT_OPTIONS_NONE, DWRITE_MEASURING_MODE_NATURAL);
        }
        if st.souligne {
            c.rt.FillRectangle(&rect(x, y + ch - 2.0, largeur, 1.0), &c.pinceau);
        }
        if st.barre {
            c.rt.FillRectangle(&rect(x, y + (ch / 2.0).floor(), largeur, 1.0), &c.pinceau);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fond_de_selection_hors_zone_interdite_du_contraste_eleve() {
        // Un fond de sélection sous du texte ne doit pas tomber entre les seuils de `theme.rs` (aplat `COLOR_HOTLIGHT`)
        assert!(crate::theme::alpha_fond_selection_texte_valide(SELECTION.a), "alpha {} dans la zone interdite", SELECTION.a);
        assert!(crate::theme::alpha_fond_selection_texte_valide(crate::theme::ACCENT_VISE.a));
        assert!(!crate::theme::alpha_fond_selection_texte_valide(0.32), "0,32 est l'ancienne valeur fautive");
    }

    /// Les tests sombres ne dépendent pas du thème global (un autre test pourrait le changer)
    fn style_de(a: &Attr) -> Style {
        style_pour(a, false)
    }

    fn rvb(c: &D2D1_COLOR_F) -> (u8, u8, u8) {
        ((c.r * 255.0).round() as u8, (c.g * 255.0).round() as u8, (c.b * 255.0).round() as u8)
    }

    #[test]
    fn la_palette_256_a_ses_trois_zones() {
        assert_eq!(rvb_indexe(1), (0xE5, 0x53, 0x4B));
        assert_eq!(rvb_indexe(15), (255, 255, 255));
        // Cube : 16 = noir, 21 = bleu pur (niveau 5 sur la dernière composante), 231 = blanc
        assert_eq!(rvb_indexe(16), (0, 0, 0));
        assert_eq!(rvb_indexe(21), (0, 0, 255));
        assert_eq!(rvb_indexe(196), (255, 0, 0));
        assert_eq!(rvb_indexe(231), (255, 255, 255));
        // Gris : 232 = 8, 255 = 238
        assert_eq!(rvb_indexe(232), (8, 8, 8));
        assert_eq!(rvb_indexe(255), (238, 238, 238));
    }

    #[test]
    fn les_attributs_par_defaut_donnent_le_texte_clair_sans_fond() {
        let s = style_de(&Attr::default());
        assert_eq!(rvb(&s.fg), (0xE6, 0xE6, 0xE6));
        assert!(s.bg.is_none() && !s.souligne && !s.barre && !s.cache);
    }

    #[test]
    fn le_gras_eclaircit_les_huit_premieres_couleurs_seulement() {
        let attr = |i| Attr { fg: Couleur::Indexee(i), bg: Couleur::Defaut, drapeaux: Attr::GRAS };
        assert_eq!(rvb(&style_de(&attr(1)).fg), rvb_indexe(9), "rouge gras = rouge vif");
        assert_eq!(rvb(&style_de(&attr(9)).fg), rvb_indexe(9), "déjà vif : inchangé");
        assert_eq!(rvb(&style_de(&attr(100)).fg), rvb_indexe(100), "au-delà de 8 : inchangé");
        let defaut = Attr { drapeaux: Attr::GRAS, ..Attr::default() };
        assert_eq!(rvb(&style_de(&defaut).fg), (255, 255, 255), "texte par défaut en gras : blanc");
    }

    #[test]
    fn l_inverse_echange_les_couleurs_meme_par_defaut() {
        let s = style_de(&Attr { drapeaux: Attr::INVERSE, ..Attr::default() });
        assert_eq!(rvb(&s.bg.expect("fond")), (0xE6, 0xE6, 0xE6), "le fond prend le texte par défaut");
        assert_eq!(rvb(&s.fg), (0, 0, 0), "le texte prend le noir du panneau");
        let s = style_de(&Attr { fg: Couleur::Rvb(10, 20, 30), bg: Couleur::Rvb(200, 100, 50), drapeaux: Attr::INVERSE });
        assert_eq!((rvb(&s.fg), rvb(&s.bg.unwrap())), ((200, 100, 50), (10, 20, 30)));
    }

    /// Rapport de contraste WCAG entre deux couleurs opaques
    fn contraste_wcag(a: (u8, u8, u8), b: (u8, u8, u8)) -> f32 {
        let lum = |(r, g, b): (u8, u8, u8)| {
            let l = |v: u8| {
                let v = v as f32 / 255.0;
                if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
            };
            0.2126 * l(r) + 0.7152 * l(g) + 0.0722 * l(b)
        };
        let (x, y) = (lum(a), lum(b));
        (x.max(y) + 0.05) / (x.min(y) + 0.05)
    }

    /// Thème clair : le texte par défaut est foncé et lisible sur le fond clair (le défaut vu par l'auteur : E6E6E6 sur #F7F7F8)
    #[test]
    fn le_theme_clair_donne_un_texte_par_defaut_fonce_et_lisible() {
        let fond_clair = (247, 247, 248);
        let s = style_pour(&Attr::default(), true);
        assert!(contraste_wcag(rvb(&s.fg), fond_clair) >= 7.0, "texte par défaut : {:?}", rvb(&s.fg));
        let gras = style_pour(&Attr { drapeaux: Attr::GRAS, ..Attr::default() }, true);
        assert!(contraste_wcag(rvb(&gras.fg), fond_clair) >= 7.0, "gras par défaut : {:?}", rvb(&gras.fg));
        // En sombre, rien ne change
        assert_eq!(rvb(&style_pour(&Attr::default(), false).fg), (0xE6, 0xE6, 0xE6));
    }

    /// Thème clair : les couleurs ANSI 1 à 14 restent lisibles (4,5:1 au moins) sur le fond clair, gras compris
    #[test]
    fn les_couleurs_ansi_du_theme_clair_sont_lisibles() {
        let fond_clair = (247, 247, 248);
        for i in 0..15u8 {
            let c = rvb_du_theme(i, true);
            let r = contraste_wcag(c, fond_clair);
            // Le « blanc » ANSI 7 est un gris atténué : 3:1 suffit (texte secondaire, souvent un fond de cellule)
            let seuil = if i == 7 { 3.0 } else { 4.5 };
            assert!(r >= seuil, "ANSI {i} = {c:?} : {r:.2}:1 sur le fond clair");
        }
        // Aucune teinte du thème clair ne tombe dans la règle « presque noir » de vers_clair (elle en ferait le fond clair)
        for (i, c) in ANSI_CLAIR.iter().enumerate().take(15) {
            assert!(!(c.0 < 26 && c.1 < 26 && c.2 < 26), "ANSI clair {i} serait pris pour un fond noir");
        }
        assert!(FG_DEFAUT_CLAIR.r > 0.1 && FG_GRAS_CLAIR.r > 0.1);
        // Au-delà de 16, le cube et les gris sont communs aux deux thèmes
        assert_eq!(rvb_du_theme(196, true), rvb_indexe(196));
    }

    /// T10 : thème sombre, les couleurs ANSI 1 à 15 dépassent 4,5:1 sur le noir du panneau (seuil écrit avant le code) ; le
    /// « noir » (0) est volontairement un gris sombre et le « noir vif » (8, texte pâle) n'a besoin que de 3:1
    #[test]
    fn les_couleurs_ansi_du_theme_sombre_sont_lisibles() {
        for i in 1..16u8 {
            let c = rvb_du_theme(i, false);
            let r = contraste_wcag(c, (0, 0, 0));
            let seuil = if i == 8 { 3.0 } else { 4.5 };
            assert!(r >= seuil, "ANSI {i} = {c:?} : {r:.2}:1 sur le noir");
        }
    }

    /// T10 : les jetons Nothing portent la palette : le jaune ANSI est l'orange d'accent (`theme::ACCENT`, `ACCENT_CLAIR` en
    /// clair), le blanc ANSI est le blanc du texte ; et rouge, jaune et vert restent distincts (un `git diff` se lit par ça)
    #[test]
    fn la_palette_ansi_est_projetee_sur_les_jetons_nothing() {
        let rvb = |c: &D2D1_COLOR_F| ((c.r * 255.0).round() as u8, (c.g * 255.0).round() as u8, (c.b * 255.0).round() as u8);
        assert_eq!(rvb_du_theme(3, false), rvb(&crate::theme::ACCENT));
        assert_eq!(rvb_du_theme(3, true), rvb(&crate::theme::ACCENT_CLAIR));
        assert_eq!(rvb_du_theme(7, false), rvb(&FG_DEFAUT));
        for clair in [false, true] {
            let d = |a: u8, b: u8| {
                let (x, y) = (rvb_du_theme(a, clair), rvb_du_theme(b, clair));
                let e = |p: u8, q: u8| (p as i32 - q as i32).pow(2);
                ((e(x.0, y.0) + e(x.1, y.1) + e(x.2, y.2)) as f32).sqrt()
            };
            // Rouge, jaune, vert, et leurs versions vives : au moins 60 d'écart deux à deux (distance RVB)
            for (a, b) in [(1, 3), (1, 2), (2, 3), (9, 11), (9, 10), (10, 11)] {
                assert!(d(a, b) >= 60.0, "ANSI {a} et {b} trop proches (clair = {clair}) : {:.0}", d(a, b));
            }
        }
    }

    /// S7-02 : suggestion et badge d'erreur (texte lu : 4,5:1) et filet de bloc (trait : 3:1) dans les deux thèmes ; le noir ANSI
    /// (#2B2B2B) reste sous 4,5:1 par convention des terminaux (documenté sur `ANSI`), le test le fige pour qu'un changement soit voulu
    #[test]
    fn suggestion_badge_et_filet_tiennent_leur_role() {
        let (noir, fond_clair) = ((0, 0, 0), (247, 247, 248));
        let t = |c: &D2D1_COLOR_F| rvb(c);
        for (theme, fond, sug, badge) in [("sombre", noir, SUGGESTION, BADGE_ERREUR), ("clair", fond_clair, SUGGESTION_CLAIR, BADGE_ERREUR_CLAIR)] {
            let r = contraste_wcag(t(&sug), fond);
            assert!(r >= 4.5, "suggestion en {theme} : {r:.2}:1 < 4,5:1");
            let r = contraste_wcag(t(&badge), fond);
            assert!(r >= 4.5, "badge d'erreur en {theme} : {r:.2}:1 < 4,5:1");
            let r = contraste_wcag(t(&FILET_BLOC), fond);
            assert!(r >= 3.0, "filet de bloc en {theme} : {r:.2}:1 < 3:1");
        }
        assert_eq!(t(&BADGE_ERREUR_CLAIR), ANSI_CLAIR[1], "le badge clair est le rouge ANSI clair");
        assert_eq!(t(&BADGE_ERREUR), ANSI[1], "le badge sombre est le rouge ANSI");
        // Le noir ANSI : choix assumé (fidélité à la palette des terminaux), pas une régression
        assert!(contraste_wcag(ANSI[0], noir) < 2.0);
    }

    /// S7-07 : en Contraste élevé de Windows le texte par défaut est le blanc pur (recoloré par `theme::contraste_avec_palette`
    /// en couleur de texte du système, lisible sur les palettes noire et blanche) ; hors Contraste élevé, rien ne change
    #[test]
    fn texte_par_defaut_du_terminal_en_contraste_eleve() {
        assert_eq!(rvb(&fg_defaut_pour(false, true)), (255, 255, 255));
        assert_eq!(rvb(&fg_defaut_pour(true, true)), (255, 255, 255));
        assert_eq!(rvb(&fg_defaut_pour(false, false)), (0xE6, 0xE6, 0xE6));
        assert_eq!(rvb(&fg_defaut_pour(true, false)), (0x24, 0x29, 0x2E));
        for (fenetre, texte) in [(rgba(0, 0, 0, 1.0), rgba(255, 255, 255, 1.0)), (rgba(255, 255, 255, 1.0), rgba(0, 0, 0, 1.0))] {
            let p = crate::theme::PaletteContraste { fenetre, texte, lien: texte, choix: texte, texte_choix: fenetre };
            let vu = crate::theme::contraste_avec_palette(&fg_defaut_pour(false, true), &p);
            assert!(contraste_wcag(rvb(&vu), rvb(&fenetre)) >= 4.5, "texte du terminal sur {:?}", rvb(&fenetre));
        }
    }

    #[test]
    fn pale_baisse_l_opacite_et_les_decorations_passent() {
        let s = style_de(&Attr { drapeaux: Attr::PALE | Attr::SOULIGNE | Attr::BARRE | Attr::CACHE, ..Attr::default() });
        assert!((s.fg.a - 0.6).abs() < 1e-6);
        assert!(s.souligne && s.barre && s.cache);
    }

    /// La cellule mesurée avec la vraie police est plausible : plus haute que large, sans être démesurée
    #[test]
    fn la_cellule_mesuree_est_plausible() {
        use windows::Win32::Graphics::DirectWrite::{DWriteCreateFactory, DWRITE_FACTORY_TYPE_SHARED};
        let dw: IDWriteFactory = unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED) }.expect("DirectWrite");
        let f = format_terminal(&dw).expect("format");
        let (cw, ch) = mesurer_cellule(&dw, &f);
        assert!((5.0..14.0).contains(&cw), "largeur de cellule {cw}");
        assert!((10.0..28.0).contains(&ch) && ch > cw, "hauteur de cellule {ch}");
    }
}
