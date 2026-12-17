// État commun des listes simples des pages DÉMARRAGE et MÉMOIRE (E7, E8) : ligne choisie, première ligne montrée quand
// la molette a défilé, message sous la liste. Même comportement que PROGRAMMES (déplacements, clic, molette), écrit une
// seule fois : la page n'a plus qu'à dire combien de lignes elle a.

use super::Touche;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct VueListe {
    pub focus: usize,
    /// Première ligne montrée quand la molette a fait défiler la liste ; `None` : la liste suit la ligne choisie
    pub debut: Option<usize>,
    /// Dernier résultat ou refus, dit sous le titre
    pub message: Option<String>,
    /// Reste de molette inférieur à une ligne (pavé tactile)
    cran: f32,
}

impl VueListe {
    /// Garde la ligne choisie dans les bornes d'une liste de `n` lignes
    pub fn borner(&mut self, n: usize) {
        self.focus = self.focus.min(n.saturating_sub(1));
    }

    /// Déplacement au clavier ; vrai si la touche en était un
    pub fn deplacer(&mut self, t: Touche, n: usize) -> bool {
        let dernier = n.saturating_sub(1);
        match t {
            Touche::Haut => self.focus = self.focus.saturating_sub(1),
            Touche::Bas => self.focus = (self.focus + 1).min(dernier),
            Touche::PageHaut | Touche::Debut => self.focus = 0,
            Touche::PageBas | Touche::Fin => self.focus = dernier,
            _ => return false,
        }
        self.debut = None;
        true
    }

    /// Clic sur la ligne `k` : la choisit sans bouger la liste (`debut` : première ligne montrée)
    pub fn cliquer(&mut self, k: usize, debut: usize, n: usize) {
        if k < n {
            self.focus = k;
            self.debut = Some(debut);
        }
    }

    /// Molette (positif = vers le haut, fractionnaire sur un pavé tactile)
    pub fn molette(&mut self, delta: f32, debut: usize, visibles: usize, n: usize) {
        if n == 0 {
            return;
        }
        let maxi = n.saturating_sub(visibles);
        self.cran -= delta * 2.0;
        let lignes = self.cran.trunc();
        self.cran -= lignes;
        let voulu = debut as f32 + lignes;
        if voulu < 0.0 || voulu > maxi as f32 {
            self.cran = 0.0;
        }
        self.debut = Some(voulu.clamp(0.0, maxi as f32) as usize);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deplacements_restent_dans_la_liste() {
        let mut v = VueListe::default();
        assert!(v.deplacer(Touche::Bas, 3));
        assert!(v.deplacer(Touche::Bas, 3));
        assert!(v.deplacer(Touche::Bas, 3));
        assert_eq!(v.focus, 2);
        assert!(v.deplacer(Touche::Debut, 3));
        assert_eq!(v.focus, 0);
        assert!(v.deplacer(Touche::Fin, 3));
        assert_eq!(v.focus, 2);
        assert!(v.deplacer(Touche::Haut, 0), "liste vide : pas de dépassement");
        assert!(!v.deplacer(Touche::Entree, 3), "Entrée n'est pas un déplacement");
    }

    #[test]
    fn clic_et_molette_gardent_les_bornes() {
        let mut v = VueListe::default();
        v.cliquer(5, 0, 3);
        assert_eq!((v.focus, v.debut), (0, None), "ligne hors liste : ignorée");
        v.cliquer(2, 1, 3);
        assert_eq!((v.focus, v.debut), (2, Some(1)));
        let mut m = VueListe::default();
        m.molette(-3.0, 0, 5, 20); // vers le bas : 6 lignes voulues
        assert_eq!(m.debut, Some(6));
        m.molette(-100.0, 6, 5, 20);
        assert_eq!(m.debut, Some(15), "ne dépasse pas la dernière page");
        m.molette(100.0, 15, 5, 20);
        assert_eq!(m.debut, Some(0));
        m.molette(1.0, 0, 5, 0);
    }

    #[test]
    fn borner_ramene_le_choix() {
        let mut v = VueListe { focus: 9, ..Default::default() };
        v.borner(4);
        assert_eq!(v.focus, 3);
        v.borner(0);
        assert_eq!(v.focus, 0);
    }
}
