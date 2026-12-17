// F2, découvrabilité : la visite guidée de trois écrans du premier lancement. Ici l'état, le clavier, la condition d'affichage et
// les textes (fonctions pures, testées) ; le dessin est dans `rendu.rs`, la couche clavier et souris dans `fenetre/`, la lecture
// par le Narrateur dans `arbre_uia.rs`.

use crate::palette::{Commande, COMMANDES};

pub const NB_ECRANS: usize = 3;

/// Écran affiché et bouton choisi. Au départ « SUIVANT » : Entrée avance.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Visite {
    pub ecran: usize,
    pub passer_choisi: bool,
}

/// La visite n'est due qu'à un profil sans réglages (`visite_vue` faux, voir `reglages.rs`). Un fichier illisible n'est pas un
/// profil neuf : montrer la visite à un utilisateur dont les réglages sont verrouillés serait faux, et elle ne pourrait pas
/// être notée comme vue. Le processus `--resident`, sans fenêtre, quitte `main` avant d'arriver ici.
pub fn a_montrer(visite_vue: bool, reglages_illisibles: bool) -> bool {
    !visite_vue && !reglages_illisibles
}

impl Visite {
    pub fn dernier(&self) -> bool {
        self.ecran + 1 >= NB_ECRANS
    }

    /// Libellé du bouton principal
    pub fn libelle_suivant(&self) -> &'static str {
        if self.dernier() {
            "TERMINER"
        } else {
            "SUIVANT"
        }
    }

    /// Avance d'un écran ; vrai quand la visite est finie
    pub fn avancer(&mut self) -> bool {
        if self.dernier() {
            return true;
        }
        self.ecran += 1;
        self.passer_choisi = false;
        false
    }

    /// Actionne un des deux boutons (Entrée, clic, Narrateur) ; vrai : fermer
    pub fn activer(&mut self, passer: bool) -> bool {
        passer || self.avancer()
    }

    /// Une touche sur la visite ; vrai : fermer. Échap (`VK_ESCAPE`) est traité par l'appelant, comme pour les autres cartes.
    pub fn touche(&mut self, vk: u16) -> bool {
        match vk {
            // Entrée, Espace : le bouton choisi
            0x0D | 0x20 => return self.activer(self.passer_choisi),
            // → ↓ : écran suivant (au dernier, la visite se ferme)
            0x27 | 0x28 => return self.avancer(),
            // ← ↑ : écran précédent
            0x25 | 0x26 => {
                self.ecran = self.ecran.saturating_sub(1);
                self.passer_choisi = false;
            }
            // Tab : d'un bouton à l'autre
            0x09 => self.passer_choisi = !self.passer_choisi,
            _ => {}
        }
        false
    }

    pub fn titre(&self) -> &'static str {
        match self.ecran {
            0 => "LA PALETTE",
            1 => "AU CLAVIER",
            _ => "APERÇU ET RÉGLAGES",
        }
    }

    /// Les phrases de l'écran, avec les touches réellement en vigueur (relancée depuis la palette, la visite suit les choix de
    /// l'utilisateur)
    pub fn lignes(&self) -> [String; 3] {
        match self.ecran {
            0 => [
                format!("{} ouvre la palette.", touche(Commande::Palette)),
                "Tapez quelques lettres, puis ENTRÉE.".to_string(),
                "Chaque commande y montre sa touche.".to_string(),
            ],
            1 => [
                "Flèches : choisir · ENTRÉE : ouvrir.".to_string(),
                "Tapez pour filtrer la liste, ÉCHAP efface.".to_string(),
                format!("F10 : barre d'outils · {} : aide.", touche(Commande::Aide)),
            ],
            _ => [
                format!("{} : coup d'œil sur l'élément choisi.", touche(Commande::Galerie)),
                format!("{} : volet d'aperçu.", touche(Commande::Apercu)),
                format!("{} : réglages.", touche(Commande::Reglages)),
            ],
        }
    }
}

fn touche(c: Commande) -> String {
    let defaut = COMMANDES.iter().find(|x| x.0 == c).map_or("", |x| x.2);
    crate::palette::raccourci_affiche(c, defaut)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn montree_seulement_a_un_profil_neuf_et_lisible() {
        assert!(a_montrer(false, false));
        assert!(!a_montrer(true, false), "déjà vue, ou utilisateur existant");
        assert!(!a_montrer(false, true), "réglages illisibles : ce n'est pas un profil neuf");
    }

    #[test]
    fn entree_et_fleches_avancent_retour_possible() {
        let mut v = Visite::default();
        assert!(!v.touche(0x0D));
        assert_eq!(v.ecran, 1);
        assert!(!v.touche(0x25));
        assert_eq!(v.ecran, 0);
        assert!(!v.touche(0x25), "avant le premier écran : rien");
        assert!(!v.touche(0x27));
        assert!(!v.touche(0x28));
        assert_eq!((v.ecran, v.libelle_suivant()), (2, "TERMINER"));
        assert!(v.touche(0x0D), "Entrée sur le dernier écran ferme");
        assert!(v.touche(0x27), "flèche sur le dernier écran ferme aussi");
    }

    #[test]
    fn tab_choisit_passer_et_les_autres_touches_ne_font_rien() {
        let mut v = Visite::default();
        assert!(!v.touche(0x41));
        assert_eq!(v, Visite::default());
        assert!(!v.touche(0x09));
        assert!(v.passer_choisi);
        assert!(v.touche(0x20), "Espace sur PASSER ferme");
    }

    #[test]
    fn trois_ecrans_nomment_les_touches_annoncees() {
        let texte: String = (0..NB_ECRANS)
            .map(|ecran| {
                let v = Visite { ecran, passer_choisi: false };
                format!("{}\n{}\n", v.titre(), v.lignes().join("\n"))
            })
            .collect();
        for t in ["CTRL+K", "ENTRÉE", "ÉCHAP", "F10", "F1", "ESPACE", "ALT+P", "CTRL+,"] {
            assert!(texte.contains(t), "{t} absent de la visite :\n{texte}");
        }
    }
}
