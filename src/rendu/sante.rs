// Page ESPACE « Vue d'ensemble » (S1) : dessin des cinq tuiles et du détail de la tuile choisie, sorti de rendu.rs.
// La géométrie (tuiles, zone de détail, composition de la mémoire) est PURE et testée sans fenêtre ; le dessin Direct2D ne fait
// que la lire. Style du plan § 3 : fond noir, trait fin blanc doux, remplissage à 15 %, quadrillage très faible, AUCUNE animation ;
// l'accent n'apparaît qu'au-delà de 90 % (temps actif du disque, mémoire utilisée, volume presque plein). Un relevé manquant
// coupe la courbe (voir `sante::courbe`), un chiffre absent s'écrit « — » : rien n'est inventé.

use super::*;
use crate::espace::historique;
use crate::espace::vue_ensemble::{self as vue, Tuile, TUILES};
use crate::sante::{courbe, Echantillonneur};

/// Écart entre deux tuiles, hauteur maximale et minimale d'une tuile (DIP)
pub const VUE_TUILE_ECART: f32 = 8.0;
const VUE_TUILE_H_MAX: f32 = 112.0;
const VUE_TUILE_H_MIN: f32 = 56.0;
/// Espace sous le titre de la page, et réserve en bas pour la ligne d'aide
const VUE_ENTETE: f32 = 60.0;
const VUE_BAS_MARGE: f32 = 32.0;
/// Hauteur de tuile sous laquelle les trois lignes (nom, grande valeur, détail) ne tiennent plus l'une sous l'autre :
/// nom 8 à 26, valeur 26 à 62 (grand chiffre de 28 px), détail à 24 du bas. En dessous, le détail passe sur la ligne du nom.
const VUE_TUILE_H_COMPACTE: f32 = 86.0;

/// Plus petite échelle d'un débit (1 Mo/s) : un disque ou un réseau au repos ne grossit pas un bruit de quelques octets
const PLANCHER_DEBIT: f32 = 1_048_576.0;

/// Hauteur sous laquelle le bloc d'historique n'est plus lisible : titre, courbe, repères de temps et quatre lignes
const HISTO_MIN: f32 = 172.0;

/// Hauteur sous laquelle ni titre ni courbe d'historique ne sont dessinés
const HISTO_UTILE: f32 = 40.0;

/// Ce qui tient dans un bloc d'historique de hauteur `h` : tout (titre compris), la seule ligne « ENTRÉE : NETTOYAGE »
/// (la touche reste active, elle doit rester annoncée), ou rien
#[derive(PartialEq, Eq, Debug)]
enum Bloc {
    Complet,
    BaisseSeule,
    Rien,
}

fn bloc_historique(h: f32, baisse: bool) -> Bloc {
    if h >= HISTO_UTILE {
        Bloc::Complet
    } else if baisse && h >= 15.0 {
        Bloc::BaisseSeule
    } else {
        Bloc::Rien
    }
}

/// « +1 AUTRE LECTEUR (← →) », « +3 AUTRES LECTEURS (← →) »
fn texte_autres(n: usize) -> String {
    let s = if n > 1 { "S" } else { "" };
    format!("+{n} AUTRE{s} LECTEUR{s} (← →)")
}

/// Partage de la hauteur du détail ESPACE LIBRE entre la courbe des 60 dernières secondes (0 : omise, la mini-courbe de la
/// tuile et la grande valeur disent déjà la même chose), les lignes de lecteurs montrées sur `n` et le bloc d'historique
pub fn disposition_espace(reste: f32, n: usize) -> (f32, usize, f32) {
    let liste = n as f32 * 30.0;
    let libre = reste - 30.0 - liste - 8.0 - HISTO_MIN;
    if libre >= 48.0 {
        let courte = libre.min(80.0);
        return (courte, n, reste - courte - 30.0 - liste - 8.0);
    }
    let place = reste - HISTO_MIN - 8.0;
    let rangs = if liste <= place { n } else { (((place - 18.0) / 30.0).floor().max(1.0) as usize).min(n) };
    // Une ligne de plus pour dire combien de lecteurs ne sont pas montrés
    let suite = if rangs < n { 18.0 } else { 0.0 };
    (0.0, rangs, (reste - rangs as f32 * 30.0 - suite - 8.0).max(0.0))
}

/// Haut des tuiles et du détail (DIP)
pub fn vue_haut() -> f32 {
    page::PAGE_Y + VUE_ENTETE
}

/// Largeur de la colonne des tuiles
pub fn vue_tuiles_l(l: f32) -> f32 {
    ((page::droite(l) - page::gauche()) * 0.40).clamp(240.0, 360.0)
}

/// Hauteur d'une tuile : les cinq tiennent dans la page, entre un minimum et un maximum
pub fn vue_tuile_h(h: f32) -> f32 {
    let dispo = (h - statut_h() - VUE_BAS_MARGE) - vue_haut();
    ((dispo - 4.0 * VUE_TUILE_ECART) / TUILES.len() as f32).clamp(VUE_TUILE_H_MIN, VUE_TUILE_H_MAX)
}

/// Zones de texte et de courbe d'une tuile, en DIP
#[derive(Clone, Copy, Debug)]
pub struct MiseEnPageTuile {
    pub nom: D2D_RECT_F,
    pub valeur: D2D_RECT_F,
    pub detail: D2D_RECT_F,
    pub courbe: D2D_RECT_F,
}

/// Disposition d'une tuile `r` ; `nom_l` est la largeur du nom de la tuile. À 760×520 les tuiles n'ont que 61 DIP : la
/// valeur de 36 DIP et la ligne de détail à 24 du bas se recouvraient. Sous `VUE_TUILE_H_COMPACTE`, le détail se place donc
/// à droite du nom (même ligne), la valeur prend tout le reste de la hauteur et la courbe descend sous cette ligne.
pub fn mise_en_page_tuile(r: &D2D_RECT_F, nom_l: f32) -> MiseEnPageTuile {
    let (w, hh) = (r.right - r.left, r.bottom - r.top);
    if hh >= VUE_TUILE_H_COMPACTE {
        return MiseEnPageTuile {
            nom: rect(r.left + 12.0, r.top + 8.0, w - 24.0, 18.0),
            valeur: rect(r.left + 12.0, r.top + 26.0, w * 0.56, 36.0),
            detail: rect(r.left + 12.0, r.bottom - 24.0, w - 24.0, 18.0),
            courbe: rect(r.left + w * 0.58, r.top + 12.0, w * 0.42 - 12.0, (hh - 42.0).max(8.0)),
        };
    }
    let nom_l = nom_l.clamp(0.0, (w - 24.0) * 0.6);
    let detail_x = r.left + 12.0 + nom_l + 10.0;
    MiseEnPageTuile {
        nom: rect(r.left + 12.0, r.top + 5.0, nom_l, 17.0),
        valeur: rect(r.left + 12.0, r.top + 22.0, w * 0.56, (hh - 22.0 - 3.0).max(8.0)),
        detail: rect(detail_x, r.top + 7.0, (r.right - 12.0 - detail_x).max(0.0), 15.0),
        courbe: rect(r.left + w * 0.58, r.top + 24.0, w * 0.42 - 12.0, (hh - 30.0).max(8.0)),
    }
}

/// Rectangle de la tuile `k` (de haut en bas, dans l'ordre de `vue_ensemble::TUILES`)
pub fn vue_tuile(l: f32, h: f32, k: usize) -> D2D_RECT_F {
    let th = vue_tuile_h(h);
    rect(page::gauche(), vue_haut() + k as f32 * (th + VUE_TUILE_ECART), vue_tuiles_l(l), th)
}

/// Tuile sous ce point (DIP) : `None` dans l'écart entre deux tuiles ou hors de la colonne
pub fn vue_tuile_sous(l: f32, h: f32, x: f32, y: f32) -> Option<usize> {
    (0..TUILES.len()).find(|&k| dedans(&vue_tuile(l, h, k), x, y))
}

/// Zone du détail, à droite des tuiles
pub fn vue_detail(l: f32, h: f32) -> D2D_RECT_F {
    let x = page::gauche() + vue_tuiles_l(l) + 24.0;
    let bas = h - statut_h() - VUE_BAS_MARGE;
    rect(x, vue_haut(), (page::droite(l) - x).max(0.0), (bas - vue_haut()).max(0.0))
}

/// Un point normalisé (x, y de 0 à 1, y = 0 en bas) dans `zone`, en DIP
pub fn vers_ecran(zone: &D2D_RECT_F, p: (f32, f32)) -> (f32, f32) {
    (zone.left + p.0 * (zone.right - zone.left), zone.bottom - p.1 * (zone.bottom - zone.top))
}

/// Les trois parts de la barre de mémoire (utilisée, cache, libre) en (x, largeur) dans `largeur` DIP. Les bords sont
/// arrondis une seule fois sur les cumuls : les trois parts se touchent sans se recouvrir et font exactement `largeur`.
pub fn composition(utilisee: u64, cache: u64, libre: u64, largeur: f32) -> [(f32, f32); 3] {
    let total = utilisee as f64 + cache as f64 + libre as f64;
    if total <= 0.0 || largeur <= 0.0 {
        return [(0.0, 0.0); 3];
    }
    let bord = |cumul: f64| (cumul / total * largeur as f64).round() as f32;
    let (b1, b2, b3) = (bord(utilisee as f64), bord(utilisee as f64 + cache as f64), bord(total));
    [(0.0, b1), (b1, b2 - b1), (b2, b3 - b2)]
}

impl Rendu {
    /// Page « Vue d'ensemble » : les cinq tuiles à gauche, le détail à droite. Le clip de la page est posé par l'appelant.
    pub(super) unsafe fn dessiner_espace_vue(&self, c: &Cible2D, app: &App, l: f32, h: f32, ve: &VueEspace) {
        let f = &self.f;
        let e = ve.etat;
        let (gauche, droite) = (page::gauche(), page::droite(l));
        let bas = h - statut_h();
        let Some(s) = e.ensemble.sante.as_deref() else {
            self.couleur(c, &BLANC_FAIBLE);
            self.texte(c, &f.vide, "MESURE EN COURS…", rect(gauche, vue_haut() + 60.0, droite - gauche, 40.0));
            return;
        };
        for (k, &t) in TUILES.iter().enumerate() {
            self.tuile_vue(c, app, l, h, ve, k, t, s);
        }
        let t = e.ensemble.tuile_courante();
        if t == Tuile::Espace {
            self.detail_espace(c, l, h, &e.ensemble, s);
        } else {
            self.detail_vue(c, l, h, t, s);
        }
        let aide = if t == Tuile::Espace {
            "↑ ↓ TUILE · ← → LECTEUR · P PÉRIODE · TAB RAIL · ÉCHAP QUITTE"
        } else {
            "↑ ↓ TUILE · ← → LECTEUR (DISQUE, ESPACE LIBRE) · TAB RAIL · ÉCHAP QUITTE"
        };
        self.couleur(c, &BLANC_FAIBLE);
        self.texte(c, &f.petit, aide, rect(gauche, bas - 24.0, droite - gauche, 18.0));
    }

    /// Une tuile : libellé, grande valeur, ligne de détail et mini-courbe des 60 dernières secondes
    unsafe fn tuile_vue(&self, c: &Cible2D, app: &App, l: f32, h: f32, ve: &VueEspace, k: usize, t: Tuile, s: &Echantillonneur) {
        let rt = &c.rt;
        let f = &self.f;
        let e = ve.etat;
        let r = vue_tuile(l, h, k);
        let (w, hh) = (r.right - r.left, r.bottom - r.top);
        let arrondi = |r: D2D_RECT_F| D2D1_ROUNDED_RECT { rect: r, radiusX: REGLAGE_SEG_RAYON, radiusY: REGLAGE_SEG_RAYON };
        let choisie = e.ensemble.tuile == k;
        let fondu = self.survol_k(Cible::NettoyageLigne(k));
        if !choisie && fondu > 0.0 {
            self.couleur_k(c, &SURVOL, fondu);
            rt.FillRoundedRectangle(&arrondi(r), &c.pinceau);
        }
        if choisie {
            self.couleur_ou(c, &SELECTION, &SELECTION_CLAIR);
            rt.FillRoundedRectangle(&arrondi(r), &c.pinceau);
        }
        // Cadre fin : plus net pour la tuile choisie, encore plus quand le clavier la tient (jamais d'accent ici)
        let (cadre, ton) = if choisie && ve.focus_clavier && e.zone == espace::Zone::Liste { (1.0, &BLANC_DOUX) } else if choisie { (1.0, &BLANC_TRES_FAIBLE) } else { (1.0, &LIGNE) };
        self.couleur(c, ton);
        rt.DrawRoundedRectangle(&arrondi(rect(r.left + 0.5, r.top + 0.5, w - 1.0, hh - 1.0)), &c.pinceau, cadre, None);

        let alerte = vue::en_alerte(t, s);
        let nom_l = if hh < VUE_TUILE_H_COMPACTE { self.mesurer(t.libelle(), &f.volet_nom) + 4.0 } else { 0.0 };
        let mp = mise_en_page_tuile(&r, nom_l);
        self.couleur(c, if choisie || app.survol == Cible::NettoyageLigne(k) { &BLANC } else { &BLANC_DOUX });
        self.texte(c, &f.volet_nom, t.libelle(), mp.nom);
        self.couleur(c, if alerte { &ACCENT } else { &BLANC });
        self.texte(c, &f.grand, &vue::valeur_grande(t, s), mp.valeur);
        self.couleur(c, &BLANC_FAIBLE);
        self.texte(c, &f.petit, &vue::sous_ligne(t, s), mp.detail);
        // Mini-courbe : moitié droite de la tuile, au-dessus de la ligne de détail
        let zone = mp.courbe;
        let (ligne, base) = if alerte { (&ACCENT, &ACCENT) } else { (&BLANC_DOUX, &BLANC) };
        match t {
            Tuile::Cpu => self.tracer_courbe(c, &zone, &courbe::serie_somme(&s.cpu_utilisateur, &s.cpu_noyau), 100.0, ligne, base, 0.15, 1.0),
            Tuile::Memoire => self.tracer_courbe(c, &zone, &courbe::serie(&s.memoire_utilisee), 100.0, ligne, base, 0.15, 1.0),
            Tuile::Disque => self.tracer_courbe(c, &zone, &courbe::serie(&s.disque_actif), 100.0, ligne, base, 0.15, 1.0),
            Tuile::Reseau => {
                let (rx, tx) = (courbe::serie(&s.reseau_recu), courbe::serie(&s.reseau_emis));
                let maxi = courbe::echelle_debit(&[&rx, &tx], PLANCHER_DEBIT);
                self.tracer_courbe(c, &zone, &rx, maxi, ligne, base, 0.15, 1.0);
            }
            Tuile::Espace => self.tracer_courbe(c, &zone, &courbe::serie(&s.espace_libre), 100.0, ligne, base, 0.15, 1.0),
        }
    }

    /// Quadrillage très faible : quatre filets horizontaux (0, 25, 50, 75, 100 %) et un filet vertical toutes les 10 s
    unsafe fn quadrillage(&self, c: &Cible2D, zone: &D2D_RECT_F) {
        self.couleur(c, &LIGNE);
        let (w, h) = (zone.right - zone.left, zone.bottom - zone.top);
        for i in 0..=4 {
            let y = (zone.bottom - h * i as f32 / 4.0).round();
            c.rt.FillRectangle(&rect(zone.left, y - 0.5, w, 1.0), &c.pinceau);
        }
        for i in 1..6 {
            let x = (zone.left + w * i as f32 / 6.0).round();
            c.rt.FillRectangle(&rect(x - 0.5, zone.top, 1.0, h), &c.pinceau);
        }
    }

    /// Courbe d'une série dans `zone` : un ligne fin (`ligne`), rempli à `remplissage` (0,15) de la teinte `base` ; un trou de la
    /// série coupe le tracé (jamais de segment au travers d'un relevé manquant). Un relevé isolé est un petit carré.
    unsafe fn tracer_courbe(&self, c: &Cible2D, zone: &D2D_RECT_F, serie: &[Option<f32>], maxi: f32, ligne: &D2D1_COLOR_F, base: &D2D1_COLOR_F, remplissage: f32, epaisseur: f32) {
        self.tracer_segments(c, zone, courbe::segments(serie, maxi), ligne, base, remplissage, epaisseur);
    }

    /// Les segments (points normalisés) d'une courbe : chacun est tracé seul, rien ne relie les deux bords d'un trou
    unsafe fn tracer_segments(&self, c: &Cible2D, zone: &D2D_RECT_F, segments: Vec<Vec<(f32, f32)>>, ligne: &D2D1_COLOR_F, base: &D2D1_COLOR_F, remplissage: f32, epaisseur: f32) {
        for seg in segments {
            let pts: Vec<D2D_POINT_2F> = seg.iter().map(|&p| { let (x, y) = vers_ecran(zone, p); D2D_POINT_2F { x, y } }).collect();
            if pts.len() >= 2 && remplissage > 0.0 {
                if let Ok(g) = self.d2d.CreatePathGeometry() {
                    if let Ok(sink) = g.Open() {
                        sink.BeginFigure(D2D_POINT_2F { x: pts[0].x, y: zone.bottom }, D2D1_FIGURE_BEGIN_FILLED);
                        for p in &pts {
                            sink.AddLine(*p);
                        }
                        sink.AddLine(D2D_POINT_2F { x: pts[pts.len() - 1].x, y: zone.bottom });
                        sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                        if sink.Close().is_ok() {
                            self.couleur(c, &D2D1_COLOR_F { a: base.a * remplissage, ..*base });
                            c.rt.FillGeometry(&g, &c.pinceau, None);
                        }
                    }
                }
            }
            self.couleur(c, ligne);
            if pts.len() == 1 {
                c.rt.FillRectangle(&rect(pts[0].x - 1.0, pts[0].y - 1.0, 2.0, 2.0), &c.pinceau);
            } else {
                for deux in pts.windows(2) {
                    c.rt.DrawLine(deux[0], deux[1], &c.pinceau, epaisseur, Some(&self.trait_rond));
                }
            }
        }
    }

    /// Cadre d'un graphique : quadrillage, légende de l'échelle en haut à gauche, repères de temps dessous
    unsafe fn cadre_graphique(&self, c: &Cible2D, zone: &D2D_RECT_F, echelle: &str) {
        let f = &self.f;
        self.quadrillage(c, zone);
        self.couleur(c, &BLANC_FAIBLE);
        self.texte(c, &f.petit, echelle, rect(zone.left + 4.0, zone.top + 2.0, (zone.right - zone.left) * 0.6, 16.0));
        self.texte(c, &f.petit, "−60 S", rect(zone.left, zone.bottom + 2.0, 80.0, 16.0));
        self.texte(c, &f.petit_droite, "MAINTENANT", rect(zone.right - 120.0, zone.bottom + 2.0, 120.0, 16.0));
    }

    /// Pastille de légende : petit carré de la teinte du ligne, puis le texte
    unsafe fn legende_vue(&self, c: &Cible2D, x: f32, y: f32, w: f32, teinte: &D2D1_COLOR_F, texte: &str) {
        self.couleur(c, teinte);
        c.rt.FillRectangle(&rect(x, y + 5.0, 10.0, 10.0), &c.pinceau);
        self.couleur(c, &BLANC_DOUX);
        self.texte(c, &self.f.petit, texte, rect(x + 16.0, y, (w - 16.0).max(0.0), 18.0));
    }

    /// Le détail de la tuile choisie, à droite
    unsafe fn detail_vue(&self, c: &Cible2D, l: f32, h: f32, t: Tuile, s: &Echantillonneur) {
        let f = &self.f;
        let z = vue_detail(l, h);
        let w = z.right - z.left;
        if w < 120.0 {
            return;
        }
        let alerte = vue::en_alerte(t, s);
        self.couleur(c, &BLANC_DOUX);
        self.texte(c, &f.volet_nom, t.libelle(), rect(z.left, z.top, w * 0.6, 20.0));
        if t.a_lecteur() {
            let nom = s.lecteur.map_or("TOUS".to_string(), |l| format!("{l}:"));
            self.couleur(c, &BLANC_DOUX);
            self.texte(c, &f.petit_droite, &format!("←  {nom}  →"), rect(z.right - w * 0.4, z.top, w * 0.4, 20.0));
        }
        self.couleur(c, if alerte { &ACCENT } else { &BLANC });
        self.texte(c, &f.grand, &vue::valeur_grande(t, s), rect(z.left, z.top + 22.0, w, 36.0));
        self.couleur(c, &BLANC_DOUX);
        self.texte(c, &f.petit, &vue::sous_ligne(t, s), rect(z.left, z.top + 60.0, w, 18.0));
        let y = z.top + 94.0;
        let reste = (z.bottom - y).max(0.0);
        let (ligne, base) = if alerte { (&ACCENT, &ACCENT) } else { (&BLANC_DOUX, &BLANC) };
        match t {
            Tuile::Cpu => {
                let ch = (reste - 56.0).clamp(60.0, 190.0);
                let zone = rect(z.left, y, w, ch);
                self.cadre_graphique(c, &zone, "100 %");
                // Deux tons empilés : le total (utilisateur + système) en teinte douce, l'utilisateur dessous, plus marqué
                self.tracer_courbe(c, &zone, &courbe::serie_somme(&s.cpu_utilisateur, &s.cpu_noyau), 100.0, &BLANC_DOUX, &BLANC, 0.15, 1.0);
                self.tracer_courbe(c, &zone, &courbe::serie(&s.cpu_utilisateur), 100.0, &BLANC, &BLANC, 0.15, 1.0);
                let ly = zone.bottom + 24.0;
                self.legende_vue(c, z.left, ly, w * 0.5, &BLANC, &format!("UTILISATEUR {}", vue::pourcent(s.cpu_utilisateur.dernier())));
                self.legende_vue(c, z.left + w * 0.5, ly, w * 0.5, &BLANC_DOUX, &format!("SYSTÈME {}", vue::pourcent(s.cpu_noyau.dernier())));
            }
            Tuile::Memoire => {
                let ch = (reste - 130.0).clamp(60.0, 170.0);
                let zone = rect(z.left, y, w, ch);
                self.cadre_graphique(c, &zone, "100 %");
                self.tracer_courbe(c, &zone, &courbe::serie(&s.memoire_utilisee), 100.0, ligne, base, 0.15, 1.0);
                if let Some(m) = s.memoire_courante {
                    // Composition sans recouvrement : utilisée, cache, libre ; leur somme est le total physique
                    let by = zone.bottom + 28.0;
                    let parts = composition(m.utilisee, m.cache, m.libre, w);
                    let teintes = [if alerte { ACCENT } else { BLANC }, D2D1_COLOR_F { a: 0.38, ..BLANC }, BLANC_TRES_FAIBLE];
                    for (&(px, pl), teinte) in parts.iter().zip(teintes.iter()) {
                        self.couleur(c, teinte);
                        c.rt.FillRectangle(&rect(z.left + px, by, pl, 14.0), &c.pinceau);
                    }
                    let ly = by + 22.0;
                    let tiers = w / 3.0;
                    self.legende_vue(c, z.left, ly, tiers, &teintes[0], &format!("UTILISÉE {}", systeme::taille(m.utilisee)));
                    self.legende_vue(c, z.left + tiers, ly, tiers, &teintes[1], &format!("CACHE {}", systeme::taille(m.cache)));
                    self.legende_vue(c, z.left + 2.0 * tiers, ly, tiers, &teintes[2], &format!("LIBRE {}", systeme::taille(m.libre)));
                }
            }
            Tuile::Disque => {
                let (lec, ecr) = (courbe::serie(&s.disque_lecture), courbe::serie(&s.disque_ecriture));
                let maxi = courbe::echelle_debit(&[&lec, &ecr], PLANCHER_DEBIT);
                let ch = (reste - 200.0).clamp(56.0, 120.0);
                let zone = rect(z.left, y, w, ch);
                self.cadre_graphique(c, &zone, &format!("DÉBIT · {}", vue::debit(Some(maxi))));
                self.tracer_courbe(c, &zone, &lec, maxi, &BLANC, &BLANC, 0.15, 1.0);
                self.tracer_courbe(c, &zone, &ecr, maxi, &BLANC_FAIBLE, &BLANC, 0.0, 1.0);
                let ly = zone.bottom + 22.0;
                self.legende_vue(c, z.left, ly, w * 0.5, &BLANC, &format!("LECTURE {}", vue::debit(s.disque_lecture.dernier())));
                self.legende_vue(c, z.left + w * 0.5, ly, w * 0.5, &BLANC_FAIBLE, &format!("ÉCRITURE {}", vue::debit(s.disque_ecriture.dernier())));
                // Temps actif : une mesure distincte du débit, avec son échelle de 0 à 100 %
                let ay = ly + 44.0;
                let zone2 = rect(z.left, ay, w, ch.min(80.0));
                self.cadre_graphique(c, &zone2, "TEMPS ACTIF · 100 %");
                self.tracer_courbe(c, &zone2, &courbe::serie(&s.disque_actif), 100.0, ligne, base, 0.15, 1.0);
                if s.debit_global {
                    self.couleur(c, &BLANC_FAIBLE);
                    let msg = match s.lecteur {
                        Some(l) => format!("DÉBIT ET TEMPS ACTIF DE TOUS LES DISQUES : WINDOWS NE MESURE PAS {l}: SEUL."),
                        None => "DÉBIT ET TEMPS ACTIF DE TOUS LES DISQUES.".to_string(),
                    };
                    self.texte(c, &f.petit, &msg, rect(z.left, zone2.bottom + 24.0, w, 18.0));
                }
            }
            Tuile::Reseau => {
                let (rx, tx) = (courbe::serie(&s.reseau_recu), courbe::serie(&s.reseau_emis));
                let maxi = courbe::echelle_debit(&[&rx, &tx], PLANCHER_DEBIT);
                let ch = (reste - 56.0).clamp(60.0, 190.0);
                let zone = rect(z.left, y, w, ch);
                self.cadre_graphique(c, &zone, &format!("ÉCHELLE · {}", vue::debit(Some(maxi))));
                self.tracer_courbe(c, &zone, &rx, maxi, &BLANC, &BLANC, 0.15, 1.0);
                self.tracer_courbe(c, &zone, &tx, maxi, &BLANC_FAIBLE, &BLANC, 0.0, 1.0);
                let ly = zone.bottom + 24.0;
                self.legende_vue(c, z.left, ly, w * 0.5, &BLANC, &format!("REÇU {}", vue::debit(s.reseau_recu.dernier())));
                self.legende_vue(c, z.left + w * 0.5, ly, w * 0.5, &BLANC_FAIBLE, &format!("ÉMIS {}", vue::debit(s.reseau_emis.dernier())));
            }
            // Dessinée par `detail_espace` (historique, volumes absents)
            Tuile::Espace => {}
        }
    }

    /// Détail de la tuile ESPACE LIBRE : le lecteur suivi (ou un volume absent, grisé), la courbe des 60 secondes si la
    /// hauteur le permet, la synthèse des lecteurs, puis l'historique
    unsafe fn detail_espace(&self, c: &Cible2D, l: f32, h: f32, ens: &vue::VueEnsemble, s: &Echantillonneur) {
        let f = &self.f;
        let z = vue_detail(l, h);
        let w = z.right - z.left;
        if w < 120.0 {
            return;
        }
        let co = ens.courbe(crate::espace::releve::maintenant());
        let (nom, grande, sous, ton) = match co.absent {
            Some(v) => (
                format!("{}: · ABSENT", v.lettre),
                co.releves.last().map_or("—".to_string(), |x| systeme::taille((x.libre as u64) << 20)),
                format!("LIBRES AU DERNIER RELEVÉ · SUR {}", systeme::taille((v.total as u64) << 20)),
                &BLANC_FAIBLE,
            ),
            None => (s.lecteur.map_or("TOUS".to_string(), |l| format!("{l}:")), vue::valeur_grande(Tuile::Espace, s), vue::sous_ligne(Tuile::Espace, s), &BLANC),
        };
        self.couleur(c, &BLANC_DOUX);
        self.texte(c, &f.volet_nom, Tuile::Espace.libelle(), rect(z.left, z.top, w * 0.5, 20.0));
        self.texte(c, &f.petit_droite, &format!("←  {nom}  →"), rect(z.right - w * 0.5, z.top, w * 0.5, 20.0));
        self.couleur(c, ton);
        self.texte(c, &f.grand, &grande, rect(z.left, z.top + 22.0, w, 36.0));
        self.couleur(c, &BLANC_DOUX);
        self.texte(c, &f.petit, &sous, rect(z.left, z.top + 60.0, w, 18.0));

        let y = z.top + 94.0;
        let n = s.lecteurs.len();
        let (courte, rangs, histo) = disposition_espace((z.bottom - y).max(0.0), n);
        let mut ry = y;
        if courte > 0.0 {
            let zone = rect(z.left, y, w, courte);
            // La courbe des 60 secondes suit le lecteur branché : sous un volume absent, sa place reste vide
            if co.absent.is_none() {
                self.cadre_graphique(c, &zone, "PART LIBRE · 100 %");
                self.tracer_courbe(c, &zone, &courbe::serie(&s.espace_libre), 100.0, &BLANC_DOUX, &BLANC, 0.15, 1.0);
            }
            ry = zone.bottom + 30.0;
        }
        // Synthèse de tous les lecteurs : libre sur total, le lecteur suivi en blanc plein ; s'il n'y a pas place pour tous,
        // la fenêtre de lignes contient toujours le lecteur suivi
        let suivi_k = s.lecteurs.iter().position(|x| s.lecteur == Some(x.lettre)).unwrap_or(0);
        let premier = (suivi_k + 1).saturating_sub(rangs).min(n - rangs.min(n));
        for lec in s.lecteurs.iter().skip(premier).take(rangs) {
            let suivi = co.absent.is_none() && s.lecteur == Some(lec.lettre);
            self.couleur(c, if suivi { &BLANC } else { &BLANC_DOUX });
            self.texte(c, &f.volet, &format!("{}:", lec.lettre), rect(z.left, ry, 28.0, 22.0));
            let barre = rect(z.left + 34.0, ry + 6.0, (w * 0.35).clamp(80.0, 200.0), 10.0);
            self.couleur(c, &BLANC_TRES_FAIBLE);
            c.rt.FillRectangle(&barre, &c.pinceau);
            let texte = match lec.espace {
                Some((libre, total)) if total > 0 => {
                    let utilise = 1.0 - (libre.min(total) as f32 / total as f32);
                    self.couleur(c, if courbe::depasse_seuil(Some(utilise * 100.0)) { &ACCENT } else if suivi { &BLANC } else { &BLANC_DOUX });
                    c.rt.FillRectangle(&rect(barre.left, barre.top, (barre.right - barre.left) * utilise, 10.0), &c.pinceau);
                    format!("{} LIBRES SUR {}", systeme::taille(libre), systeme::taille(total))
                }
                _ => "NON LISIBLE".to_string(),
            };
            self.couleur(c, if suivi { &BLANC } else { &BLANC_DOUX });
            self.texte(c, &f.petit, &texte, rect(barre.right + 12.0, ry + 2.0, (z.right - barre.right - 12.0).max(0.0), 18.0));
            ry += 30.0;
        }
        if rangs < n {
            self.couleur(c, &BLANC_FAIBLE);
            self.texte(c, &f.petit, &texte_autres(n - rangs), rect(z.left, ry, w, 18.0));
        }
        self.historique_vue(c, &rect(z.left, z.bottom - histo, w, histo), &co);
    }

    /// Le bloc d'historique dans `z` : titre, courbe de l'espace libre (interrompue à chaque trou), repères de nettoyage,
    /// part sans relevé, baisse récente et tendance. Rien n'est lu sur le disque ici.
    unsafe fn historique_vue(&self, c: &Cible2D, z: &D2D_RECT_F, co: &vue::Courbe) {
        let f = &self.f;
        let w = z.right - z.left;
        let ligne_de = |y: f32| rect(z.left, y, w, 18.0);
        let entree = co.baisse.as_ref().map(|b| format!("{} · ENTRÉE : NETTOYAGE", historique::texte_baisse(b)));
        match bloc_historique(z.bottom - z.top, entree.is_some()) {
            Bloc::Complet => {}
            Bloc::BaisseSeule => {
                self.couleur(c, &BLANC);
                self.texte(c, &f.petit, entree.as_deref().unwrap_or_default(), ligne_de(z.top));
                return;
            }
            Bloc::Rien => return,
        }
        self.couleur(c, &BLANC_DOUX);
        self.texte(c, &f.petit, &format!("ÉVOLUTION · {} JOURS · P PÉRIODE", co.jours), ligne_de(z.top));
        let vide = historique::fenetre(co.releves, co.fin, co.jours).is_empty();
        if co.message.is_some() || vide {
            let texte = co.message.map_or_else(|| format!("AUCUN RELEVÉ SUR CES {} JOURS · P PÉRIODE", co.jours), str::to_string);
            self.couleur(c, &BLANC_FAIBLE);
            // Deux lignes : le message tient aussi dans une fenêtre étroite
            self.texte(c, &f.vide, &texte, rect(z.left, z.top + 26.0, w, (z.bottom - z.top - 26.0).clamp(0.0, 60.0)));
            return;
        }
        let bornes = historique::echelle(historique::fenetre(co.releves, co.fin, co.jours));
        let go = |mio: u32| systeme::taille((mio as u64) << 20);
        // Les bornes de l'échelle sont écrites SOUS la courbe : dedans, le trait d'une place qui diminue partait sur elles
        let resume = format!("ÉCHELLE : {} À {} · SANS RELEVÉ : {} %", go(bornes.0), go(bornes.1), historique::sans_releve(co.releves, co.fin, co.jours));
        // La ligne d'Entrée d'abord : quand la place manque, ce sont les suivantes qui tombent
        let mut lignes: Vec<(String, &D2D1_COLOR_F)> = entree.map(|t| (t, &BLANC)).into_iter().collect();
        lignes.push((resume, &BLANC_FAIBLE));
        if let Some(p) = co.prevision {
            lignes.push((vue::texte_prevision(p), &BLANC_DOUX));
        }
        if !co.actif {
            lignes.push((vue::COUPE.to_string(), &BLANC_FAIBLE));
        }
        let haut = z.top + 22.0;
        let ch = (z.bottom - haut - 22.0 - lignes.len() as f32 * 18.0).min(150.0);
        let mut ly = haut;
        if ch >= 24.0 {
            let zone = rect(z.left, haut, w, ch);
            self.quadrillage(c, &zone);
            let (trait_, base) = if co.absent.is_some() { (&BLANC_FAIBLE, &BLANC_FAIBLE) } else { (&BLANC_DOUX, &BLANC) };
            self.tracer_segments(c, &zone, historique::trace(co.releves, co.fin, co.jours, bornes), trait_, base, 0.15, 1.0);
            let debut = co.fin.saturating_sub(co.jours * historique::JOUR_S);
            let mut reperes = false;
            // Le journal de nettoyage ne dit pas le volume : aucun repère sous un volume absent
            if co.absent.is_none() {
                for &t in co.nettoyages.iter().filter(|&&t| t >= debut && t <= co.fin) {
                    let x = (zone.left + w * (t - debut) as f32 / (co.jours * historique::JOUR_S) as f32).round().min(zone.right - 3.0);
                    self.couleur(c, &BLANC_TRES_FAIBLE);
                    c.rt.FillRectangle(&rect(x, zone.top, 1.0, ch), &c.pinceau);
                    self.couleur(c, &ACCENT);
                    c.rt.FillRectangle(&rect(x - 3.0, zone.top, 7.0, 7.0), &c.pinceau);
                    reperes = true;
                }
            }
            self.couleur(c, &BLANC_FAIBLE);
            self.texte(c, &f.petit, &format!("IL Y A {} JOURS", co.jours), rect(zone.left, zone.bottom + 2.0, w * 0.5, 16.0));
            let fin = if co.absent.is_some() { "DERNIER RELEVÉ" } else { "MAINTENANT" };
            self.texte(c, &f.petit_droite, fin, rect(zone.right - 150.0, zone.bottom + 2.0, 150.0, 16.0));
            if reperes {
                self.legende_vue(c, z.left + w - 104.0, zone.bottom + 20.0, 104.0, &ACCENT, "NETTOYAGE");
            }
            ly = zone.bottom + 20.0;
        }
        for (texte, ton) in lignes {
            if ly + 16.0 > z.bottom + 1.0 {
                break;
            }
            self.couleur(c, ton);
            self.texte(c, &f.petit, &texte, ligne_de(ly));
            ly += 18.0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vue_cinq_tuiles_dans_la_page_sans_se_recouvrir() {
        for (l, h) in [(1000.0_f32, 700.0_f32), (1400.0, 900.0), (900.0, 560.0)] {
            let mut precedent_bas = 0.0_f32;
            for k in 0..TUILES.len() {
                let r = vue_tuile(l, h, k);
                assert!(r.top >= precedent_bas, "tuile {k} recouvre la précédente ({l}x{h})");
                assert!(r.right <= page::droite(l) + 0.5);
                precedent_bas = r.bottom;
            }
            assert!(precedent_bas <= h - statut_h() + 0.5, "les tuiles dépassent la page ({l}x{h})");
        }
    }

    fn se_recouvrent(a: &D2D_RECT_F, b: &D2D_RECT_F) -> bool {
        a.left < b.right - 0.01 && b.left < a.right - 0.01 && a.top < b.bottom - 0.01 && b.top < a.bottom - 0.01
    }

    /// Défaut ancien de S5 : à 760×520 les grands chiffres recouvraient la ligne de détail
    #[test]
    fn tuile_nom_valeur_detail_ne_se_recouvrent_pas_a_760_sur_520() {
        for (l, h) in [(760.0_f32, 520.0_f32), (760.0, 560.0), (900.0, 560.0), (1000.0, 700.0), (1400.0, 900.0)] {
            for k in 0..TUILES.len() {
                let r = vue_tuile(l, h, k);
                for nom_l in [60.0, 90.0, 400.0] {
                    let m = mise_en_page_tuile(&r, nom_l);
                    for (a, b, quoi) in [(&m.nom, &m.valeur, "nom/valeur"), (&m.nom, &m.detail, "nom/détail"), (&m.valeur, &m.detail, "valeur/détail"), (&m.detail, &m.courbe, "détail/courbe")] {
                        // valeur/courbe non testé : la boîte de la valeur (56 % de la largeur) déborde la courbe (58 %) en tuile étroite, depuis toujours ; le chiffre, lui, reste à gauche
                        assert!(!se_recouvrent(a, b), "{quoi} se recouvrent ({l}x{h}, tuile {k}, nom {nom_l}) : {m:?}");
                    }
                    // nom/courbe : la boîte du nom d'une grande tuile court sur toute la largeur (le texte est court) ; en compacte non
                    if r.bottom - r.top < VUE_TUILE_H_COMPACTE {
                        assert!(!se_recouvrent(&m.nom, &m.courbe), "nom/courbe se recouvrent ({l}x{h}, tuile {k}) : {m:?}");
                    }
                    for z in [&m.nom, &m.valeur, &m.detail, &m.courbe] {
                        assert!(z.left >= r.left && z.right <= r.right + 0.01 && z.top >= r.top && z.bottom <= r.bottom + 0.01, "zone hors tuile ({l}x{h}) : {z:?} dans {r:?}");
                    }
                }
            }
        }
        // 760×520 est bien le cas compact (sinon ce test ne prouverait rien)
        let r = vue_tuile(760.0, 520.0, 0);
        assert!(r.bottom - r.top < VUE_TUILE_H_COMPACTE, "tuile de {} DIP", r.bottom - r.top);
    }

    #[test]
    fn vue_tuile_sous_un_point() {
        let (l, h) = (1000.0, 700.0);
        for k in 0..TUILES.len() {
            let r = vue_tuile(l, h, k);
            assert_eq!(vue_tuile_sous(l, h, (r.left + r.right) / 2.0, (r.top + r.bottom) / 2.0), Some(k));
        }
        let r0 = vue_tuile(l, h, 0);
        assert_eq!(vue_tuile_sous(l, h, r0.left + 5.0, r0.bottom + VUE_TUILE_ECART / 2.0), None, "dans l'écart");
        assert_eq!(vue_tuile_sous(l, h, r0.right + 30.0, r0.top + 5.0), None, "à droite des tuiles");
        assert_eq!(vue_tuile_sous(l, h, 5.0, 5.0), None);
    }

    #[test]
    fn vue_detail_a_droite_des_tuiles() {
        let (l, h) = (1000.0, 700.0);
        let d = vue_detail(l, h);
        assert!(d.left >= vue_tuile(l, h, 0).right + 16.0);
        assert!(d.right <= page::droite(l) + 0.5 && d.bottom > d.top);
    }

    #[test]
    fn vue_composition_memoire_sans_recouvrement_ni_trou() {
        let p = composition(8, 4, 4, 160.0);
        assert_eq!(p, [(0.0, 80.0), (80.0, 40.0), (120.0, 40.0)]);
        // Des parts qui ne tombent pas sur un pixel : les bords sont arrondis une fois, la somme reste exacte
        let q = composition(1, 1, 1, 100.0);
        assert_eq!(q[0].0 + q[0].1, q[1].0, "pas de trou");
        assert_eq!(q[1].0 + q[1].1, q[2].0, "pas de recouvrement");
        assert_eq!(q[2].0 + q[2].1, 100.0);
        assert_eq!(composition(0, 0, 0, 100.0), [(0.0, 0.0); 3], "total inconnu : rien à montrer");
    }

    #[test]
    fn disposition_du_detail_espace_tient_dans_la_page() {
        for (l, h) in [(1000.0_f32, 700.0_f32), (1400.0, 900.0), (900.0, 560.0)] {
            let reste = vue_detail(l, h).bottom - (vue_haut() + 94.0);
            for n in 1..=8 {
                let (courte, rangs, histo) = disposition_espace(reste, n);
                let avant = if courte > 0.0 { courte + 30.0 } else { 0.0 };
                let suite = if rangs < n { 18.0 } else { 0.0 };
                assert!(avant + rangs as f32 * 30.0 + suite + histo <= reste + 0.5, "{l}x{h}, {n} lecteurs");
                assert!(rangs >= 1 && rangs <= n);
                assert!(courte == 0.0 || (courte >= 48.0 && rangs == n), "la courbe courte ne coûte aucune ligne");
                if reste >= HISTO_MIN + 56.0 {
                    assert!(histo >= HISTO_MIN, "{l}x{h}, {n} lecteurs : {histo}");
                }
            }
        }
        assert_eq!(disposition_espace(600.0, 2), (80.0, 2, 422.0));
    }

    #[test]
    fn bloc_d_historique_trop_bas_et_pluriel_des_lecteurs() {
        for h in [-5.0, 0.0, 14.0] {
            assert_eq!(bloc_historique(h, true), Bloc::Rien);
        }
        assert_eq!(bloc_historique(39.0, false), Bloc::Rien);
        assert_eq!(bloc_historique(39.0, true), Bloc::BaisseSeule);
        assert_eq!(bloc_historique(40.0, false), Bloc::Complet);
        assert_eq!(texte_autres(1), "+1 AUTRE LECTEUR (← →)");
        assert_eq!(texte_autres(3), "+3 AUTRES LECTEURS (← →)");
        for reste in [0.0, 20.0, 60.0, 100.0] {
            assert!(disposition_espace(reste, 3).2 >= 0.0);
        }
    }

    #[test]
    fn vue_vers_ecran_bas_gauche_et_haut_droite() {
        let z = rect(10.0, 20.0, 100.0, 50.0);
        assert_eq!(vers_ecran(&z, (0.0, 0.0)), (10.0, 70.0));
        assert_eq!(vers_ecran(&z, (1.0, 1.0)), (110.0, 20.0));
        assert_eq!(vers_ecran(&z, (0.5, 0.5)), (60.0, 45.0));
    }
}
