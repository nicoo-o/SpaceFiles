// Anneau de 60 points (une minute à 1 s) : l'historique court d'une mesure de la page « Santé du PC ».
// Un relevé manquant est un TROU explicite (`None`), jamais interpolé ni remplacé par 0 : la courbe doit
// montrer qu'on n'a pas mesuré, pas inventer une valeur. Taille fixe, sans allocation : `vider()` remet à zéro.

/// Nombre de points gardés (60 relevés à 1 s = la dernière minute).
pub const CAPACITE: usize = 60;

#[derive(Clone, Debug)]
pub struct Anneau {
    points: [Option<f32>; CAPACITE],
    /// Indice du plus ancien point quand l'anneau est plein, sinon 0.
    debut: usize,
    longueur: usize,
}

impl Default for Anneau {
    fn default() -> Self {
        Self::nouveau()
    }
}

impl Anneau {
    pub const fn nouveau() -> Self {
        Anneau { points: [None; CAPACITE], debut: 0, longueur: 0 }
    }

    /// Ajoute un relevé (`None` = trou). Plein : le plus ancien est écrasé.
    pub fn pousser(&mut self, valeur: Option<f32>) {
        // Une valeur non finie (NaN, infini) est un relevé raté : trou, jamais propagée dans la courbe.
        let valeur = valeur.filter(|v| v.is_finite());
        if self.longueur < CAPACITE {
            self.points[(self.debut + self.longueur) % CAPACITE] = valeur;
            self.longueur += 1;
        } else {
            self.points[self.debut] = valeur;
            self.debut = (self.debut + 1) % CAPACITE;
        }
    }

    #[allow(dead_code)] // testé, pas encore appelé par la page
    pub fn pousser_trou(&mut self) {
        self.pousser(None);
    }

    pub fn longueur(&self) -> usize {
        self.longueur
    }

    #[allow(dead_code)] // testé, pas encore appelé par la page
    pub fn est_vide(&self) -> bool {
        self.longueur == 0
    }

    /// Du plus ancien au plus récent ; les trous sortent en `None`.
    pub fn iter(&self) -> impl Iterator<Item = Option<f32>> + '_ {
        (0..self.longueur).map(move |i| self.points[(self.debut + i) % CAPACITE])
    }

    /// Dernier relevé poussé (`None` si vide ou si c'est un trou).
    pub fn dernier(&self) -> Option<f32> {
        if self.longueur == 0 {
            return None;
        }
        self.points[(self.debut + self.longueur - 1) % CAPACITE]
    }

    /// (minimum, maximum) des valeurs présentes ; `None` s'il n'y en a aucune. Les trous sont ignorés.
    #[allow(dead_code)] // testé, pas encore appelé par la page
    pub fn bornes(&self) -> Option<(f32, f32)> {
        self.iter().flatten().fold(None, |acc, v| match acc {
            None => Some((v, v)),
            Some((mn, mx)) => Some((mn.min(v), mx.max(v))),
        })
    }

    /// Remet l'anneau à zéro (sortie de la page).
    pub fn vider(&mut self) {
        *self = Self::nouveau();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn anneau_vide_sans_bornes_ni_dernier() {
        let a = Anneau::nouveau();
        assert!(a.est_vide());
        assert_eq!(a.longueur(), 0);
        assert_eq!(a.bornes(), None);
        assert_eq!(a.dernier(), None);
        assert_eq!(a.iter().count(), 0);
    }

    #[test]
    fn anneau_garde_l_ordre_du_plus_ancien_au_plus_recent() {
        let mut a = Anneau::nouveau();
        for v in [1.0, 2.0, 3.0] {
            a.pousser(Some(v));
        }
        let lus: Vec<_> = a.iter().collect();
        assert_eq!(lus, vec![Some(1.0), Some(2.0), Some(3.0)]);
        assert_eq!(a.dernier(), Some(3.0));
    }

    #[test]
    fn anneau_deborde_en_ecrasant_le_plus_ancien() {
        let mut a = Anneau::nouveau();
        for i in 0..(CAPACITE + 10) {
            a.pousser(Some(i as f32));
        }
        assert_eq!(a.longueur(), CAPACITE);
        let lus: Vec<_> = a.iter().map(|v| v.unwrap()).collect();
        assert_eq!(lus.first().copied(), Some(10.0));
        assert_eq!(lus.last().copied(), Some((CAPACITE + 9) as f32));
        assert!(lus.windows(2).all(|w| w[0] < w[1]));
    }

    #[test]
    fn anneau_trou_reste_un_trou_et_n_entre_pas_dans_les_bornes() {
        let mut a = Anneau::nouveau();
        a.pousser(Some(5.0));
        a.pousser_trou();
        a.pousser(Some(2.0));
        a.pousser(Some(f32::NAN));
        let lus: Vec<_> = a.iter().collect();
        assert_eq!(lus, vec![Some(5.0), None, Some(2.0), None]);
        assert_eq!(a.bornes(), Some((2.0, 5.0)));
        assert_eq!(a.dernier(), None, "le dernier relevé est un trou");
    }

    #[test]
    fn anneau_vider_remet_a_zero() {
        let mut a = Anneau::nouveau();
        for i in 0..(CAPACITE + 5) {
            a.pousser(Some(i as f32));
        }
        a.vider();
        assert!(a.est_vide());
        assert_eq!(a.bornes(), None);
        a.pousser(Some(7.0));
        assert_eq!(a.iter().collect::<Vec<_>>(), vec![Some(7.0)]);
    }

    #[test]
    fn anneau_capacite_constante_de_60() {
        assert_eq!(CAPACITE, 60);
    }
}
