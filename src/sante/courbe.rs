// Courbes de la page « Vue d'ensemble » (S1) : logique PURE qui transforme un anneau de 60 relevés en segments de
// polyligne normalisés (x et y de 0 à 1), sans rien dessiner. Un trou de l'anneau (`None`) COUPE la courbe : deux points
// de part et d'autre d'un trou ne sont jamais reliés, rien n'est interpolé (une valeur inventée serait un mensonge).
// L'anneau n'étant pas toujours plein, la série est alignée à droite : le plus récent est toujours à droite, la place
// non encore remplie à gauche est vide.

use super::anneau::{Anneau, CAPACITE};

/// Au-delà de ce pourcentage (temps actif du disque, mémoire utilisée), la courbe prend la couleur d'accent.
pub const SEUIL_ACCENT: f32 = 90.0;

/// Un point normalisé : (x, y) de 0 à 1, y = 0 en bas.
pub type Point = (f32, f32);

/// Série de `CAPACITE` emplacements, le plus récent à droite ; les emplacements sans relevé sont `None`.
pub type Serie = [Option<f32>; CAPACITE];

/// L'anneau étalé sur `CAPACITE` emplacements, aligné à droite.
pub fn serie(a: &Anneau) -> Serie {
    let mut s: Serie = [None; CAPACITE];
    let decalage = CAPACITE - a.longueur();
    for (i, v) in a.iter().enumerate() {
        s[decalage + i] = v;
    }
    s
}

/// Somme de deux anneaux, emplacement par emplacement : `None` dès qu'un des deux manque (jamais une demi-somme).
/// Sert à l'empilement du CPU (utilisateur + noyau).
pub fn serie_somme(a: &Anneau, b: &Anneau) -> Serie {
    let (sa, sb) = (serie(a), serie(b));
    let mut s: Serie = [None; CAPACITE];
    for i in 0..CAPACITE {
        s[i] = match (sa[i], sb[i]) {
            (Some(x), Some(y)) => Some(x + y),
            _ => None,
        };
    }
    s
}

/// Segments continus de la série, normalisés : x = rang / (CAPACITE - 1), y = valeur / `maxi` bornée à [0, 1]. Une valeur
/// absente ferme le segment en cours. Un segment d'un seul point est gardé (un relevé isolé reste visible).
pub fn segments(serie: &[Option<f32>], maxi: f32) -> Vec<Vec<Point>> {
    let maxi = if maxi.is_finite() && maxi > 0.0 { maxi } else { 1.0 };
    let pas = 1.0 / (CAPACITE as f32 - 1.0);
    let mut sortie: Vec<Vec<Point>> = Vec::new();
    let mut courant: Vec<Point> = Vec::new();
    for (i, v) in serie.iter().enumerate() {
        match v {
            Some(v) => courant.push((i as f32 * pas, (v / maxi).clamp(0.0, 1.0))),
            None => {
                if !courant.is_empty() {
                    sortie.push(std::mem::take(&mut courant));
                }
            }
        }
    }
    if !courant.is_empty() {
        sortie.push(courant);
    }
    sortie
}

/// Échelle d'un débit : le plus petit « beau » nombre (1, 2 ou 5 fois une puissance de dix) qui contient toutes les valeurs,
/// jamais en dessous de `plancher` (un disque au repos ne doit pas grossir un bruit de quelques octets).
pub fn echelle_debit(series: &[&[Option<f32>]], plancher: f32) -> f32 {
    let plancher = plancher.max(1.0);
    let max = series.iter().flat_map(|s| s.iter().flatten()).fold(0.0_f32, |m, &v| m.max(v));
    if max <= plancher {
        return plancher;
    }
    let dizaine = 10.0_f32.powf(max.log10().floor());
    for m in [1.0, 2.0, 5.0, 10.0] {
        if m * dizaine >= max {
            return m * dizaine;
        }
    }
    10.0 * dizaine
}

/// Le relevé dépasse-t-il le seuil d'accent ? Un trou ne dépasse rien.
pub fn depasse_seuil(v: Option<f32>) -> bool {
    v.is_some_and(|v| v > SEUIL_ACCENT)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn anneau(valeurs: &[Option<f32>]) -> Anneau {
        let mut a = Anneau::nouveau();
        for v in valeurs {
            a.pousser(*v);
        }
        a
    }

    #[test]
    fn courbe_anneau_vide_sans_segment() {
        assert!(segments(&serie(&Anneau::nouveau()), 100.0).is_empty());
    }

    #[test]
    fn courbe_serie_alignee_a_droite() {
        let s = serie(&anneau(&[Some(1.0), Some(2.0)]));
        assert_eq!(s[CAPACITE - 1], Some(2.0));
        assert_eq!(s[CAPACITE - 2], Some(1.0));
        assert_eq!(s[CAPACITE - 3], None);
        assert_eq!(s[0], None);
    }

    #[test]
    fn courbe_trou_coupe_le_trace_sans_interpoler() {
        let s = serie(&anneau(&[Some(10.0), Some(20.0), None, Some(30.0), Some(40.0), Some(50.0)]));
        let seg = segments(&s, 100.0);
        assert_eq!(seg.len(), 2, "un trou = deux segments, jamais relies");
        assert_eq!(seg[0].len(), 2);
        assert_eq!(seg[1].len(), 3);
        // Le dernier point du premier segment et le premier du second ne sont pas voisins : le trou est entre eux.
        let ecart = seg[1][0].0 - seg[0][1].0;
        assert!((ecart - 2.0 / 59.0).abs() < 1e-6);
    }

    #[test]
    fn courbe_point_isole_est_garde() {
        let seg = segments(&serie(&anneau(&[Some(5.0), None, Some(7.0)])), 10.0);
        assert_eq!(seg.len(), 2);
        assert_eq!(seg[0].len(), 1);
        assert_eq!(seg[1].len(), 1);
    }

    #[test]
    fn courbe_normalisation_et_bornes() {
        let seg = segments(&serie(&anneau(&[Some(50.0), Some(250.0), Some(-5.0)])), 100.0);
        let ys: Vec<f32> = seg[0].iter().map(|p| p.1).collect();
        assert_eq!(ys, vec![0.5, 1.0, 0.0]);
        // Le plus récent est exactement à x = 1.
        assert_eq!(seg[0].last().unwrap().0, 1.0);
        // Maximum invalide : repli sur 1, pas de division par zéro.
        let s0 = segments(&serie(&anneau(&[Some(0.5)])), 0.0);
        assert_eq!(s0[0][0].1, 0.5);
    }

    #[test]
    fn courbe_somme_manque_si_un_terme_manque() {
        let a = anneau(&[Some(10.0), Some(20.0), None]);
        let b = anneau(&[Some(1.0), None, Some(3.0)]);
        let s = serie_somme(&a, &b);
        assert_eq!(&s[CAPACITE - 3..], &[Some(11.0), None, None]);
    }

    #[test]
    fn courbe_echelle_debit_en_un_deux_cinq() {
        let plancher = 1_048_576.0;
        let petit = serie(&anneau(&[Some(10.0), Some(900.0)]));
        assert_eq!(echelle_debit(&[&petit], plancher), plancher, "au repos : le plancher");
        let un: Serie = serie(&anneau(&[Some(3_000_000.0)]));
        assert_eq!(echelle_debit(&[&un], plancher), 5_000_000.0);
        let deux: Serie = serie(&anneau(&[Some(1_500_000.0)]));
        assert_eq!(echelle_debit(&[&deux], plancher), 2_000_000.0);
        let dix: Serie = serie(&anneau(&[Some(7_000_000.0), None]));
        assert_eq!(echelle_debit(&[&dix, &un], plancher), 10_000_000.0);
        assert_eq!(echelle_debit(&[], plancher), plancher);
    }

    #[test]
    fn courbe_seuil_d_accent_strictement_au_dela_de_90() {
        assert!(!depasse_seuil(None));
        assert!(!depasse_seuil(Some(90.0)));
        assert!(depasse_seuil(Some(90.1)));
        assert!(depasse_seuil(Some(100.0)));
        assert!(!depasse_seuil(Some(0.0)));
    }
}
