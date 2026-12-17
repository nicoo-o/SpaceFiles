// Page ESPACE « Automatique » (S3) : dessin des quatre règles, de l'aperçu d'une règle et de la confirmation. L'état, les touches et
// les textes sont dans `espace/automatique.rs` (le dessin ne fait que les lire) ; la géométrie des lignes et des cases est celle de
// NETTOYAGE (`net_plage`, `net_rect_ligne`, `net_zone_case`), partagée avec la souris. Style : fond noir, trait fin, l'accent
// seulement sur le geste qui met à la Corbeille. Rien n'est animé.

use super::*;
use crate::espace::automatique::{Etape, BOUTON_APERCU};
use crate::espace::regles::Regle;

/// Largeur du bouton APERÇU d'une règle, et du geste « TOUT METTRE À LA CORBEILLE » (DIP)
const AUTO_APERCU_L: f32 = 96.0;
const AUTO_PRINCIPAL_L: f32 = 300.0;

/// Bouton APERÇU de la règle dessinée au rang `rang` de la plage (DIP)
pub fn auto_bouton_apercu(l: f32, rang: usize) -> D2D_RECT_F {
    let r = net_rect_ligne(l, rang);
    rect(r.right - 8.0 - AUTO_APERCU_L, r.top + 13.0, AUTO_APERCU_L, 28.0)
}

/// Geste « TOUT METTRE À LA CORBEILLE » : un bouton principal élargi, à la place du bouton SUPPRIMER de NETTOYAGE
pub fn auto_bouton_principal(l: f32, h: f32) -> D2D_RECT_F {
    let (droite, y) = (page::droite(l), h - statut_h() - 38.0);
    rect(droite - AUTO_PRINCIPAL_L, y, AUTO_PRINCIPAL_L, 30.0)
}

/// Sous la souris : (numéro de bouton, rectangle) des boutons de la page selon l'étape. Même liste pour le dessin et pour la souris.
pub fn auto_boutons(a: &espace::automatique::Auto, l: f32, h: f32) -> Vec<(usize, D2D_RECT_F)> {
    match a.etape {
        Etape::Regles => {
            let (debut, fin) = net_plage(a.nb_lignes(), a.vue.focus, a.vue.debut, h);
            // Seules les quatre règles ont un APERÇU ; les lignes de déclencheurs se règlent à la case et au clavier
            let mut v: Vec<(usize, D2D_RECT_F)> = (debut..fin).filter(|k| *k < 4).map(|k| (BOUTON_APERCU + k, auto_bouton_apercu(l, k - debut))).collect();
            v.push((espace::NET_SUPPRIMER, auto_bouton_principal(l, h)));
            v
        }
        Etape::Tout if !a.calcul => vec![(espace::NET_CONFIRMER, net_bouton(l, h, espace::NET_CONFIRMER)), (espace::NET_ANNULER, net_bouton(l, h, espace::NET_ANNULER))],
        Etape::Apercu if !a.calcul => vec![(espace::NET_SUPPRIMER, auto_bouton_principal(l, h))],
        Etape::Confirmation => vec![(espace::NET_CONFIRMER, net_bouton(l, h, espace::NET_CONFIRMER)), (espace::NET_ANNULER, net_bouton(l, h, espace::NET_ANNULER))],
        _ => Vec::new(),
    }
}

impl Rendu {
    /// Page AUTOMATIQUE : aiguille selon l'étape
    pub(super) unsafe fn dessiner_espace_automatique(&self, c: &Cible2D, app: &App, l: f32, h: f32, ve: &VueEspace) {
        let a = &ve.etat.auto;
        let f = &self.f;
        let (gauche, droite) = (page::gauche(), page::droite(l));
        let (haut, bas) = (page::PAGE_Y, h - statut_h());
        let rt = &c.rt;
        match a.etape {
            Etape::Confirmation => return self.dessiner_auto_confirmation(c, app, l, h, ve),
            Etape::Tout if !a.calcul => return self.dessiner_auto_tout(c, app, l, h, ve),
            Etape::Bilan => return self.dessiner_auto_bilan(c, l, h, ve),
            Etape::Journal => return self.dessiner_auto_journal(c, l, h, ve),
            Etape::Travail => {
                self.couleur(c, &BLANC_DOUX);
                self.texte(c, &f.volet, &a.sous_titre(), rect(gauche, haut + 50.0, droite - gauche - 16.0, 22.0));
                self.couleur(c, &BLANC_FAIBLE);
                self.texte(c, &f.vide, "Mise à la Corbeille en cours… le bilan s'affiche à la fin", rect(gauche, haut + 120.0, droite - gauche, 40.0));
                return;
            }
            _ => {}
        }
        // Un aperçu préparé par un déclencheur attend le clic : le signal prend la place du sous-titre (accent)
        let signal = if a.etape == Etape::Regles && a.vue.message.is_none() { crate::espace::declencheurs::bandeau() } else { None };
        self.couleur(c, if signal.is_some() { &ACCENT } else { &BLANC_DOUX });
        self.texte(c, &f.volet, &signal.unwrap_or_else(|| a.sous_titre()), rect(gauche, haut + 50.0, droite - gauche - 16.0, 22.0));
        if a.calcul {
            self.couleur(c, &BLANC_FAIBLE);
            self.texte(c, &f.vide, "Calcul de l'aperçu en cours… ÉCHAP annule", rect(gauche, haut + 120.0, droite - gauche, 40.0));
            return;
        }
        let liste_y = haut + 84.0;
        rt.PushAxisAlignedClip(&rect(REGLAGES_NAV + 2.0, liste_y - 2.0, l - REGLAGES_NAV - 2.0, (bas - liste_y + 2.0).max(0.0)), D2D1_ANTIALIAS_MODE_ALIASED);
        let regles = a.etape == Etape::Regles;
        let caches = a.regle == Regle::Caches;
        let vue = if regles { &a.vue } else { &a.liste };
        let n = a.nb_lignes();
        let (debut, fin) = net_plage(n, vue.focus, vue.debut, h);
        let (taille_l, valeur_l) = (92.0_f32, 130.0_f32);
        for k in debut..fin {
            let rang = k - debut;
            let y = liste_y + rang as f32 * NET_PAS;
            let fond = D2D1_ROUNDED_RECT { rect: net_rect_ligne(l, rang), radiusX: RAYON_PETIT, radiusY: RAYON_PETIT };
            if k == vue.focus {
                self.couleur_ou(c, &SELECTION, &SELECTION_CLAIR);
                rt.FillRoundedRectangle(&fond, &c.pinceau);
                if ve.focus_clavier && ve.etat.zone == espace::Zone::Liste {
                    self.couleur(c, &ACCENT_BORD);
                    rt.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: rect(gauche - 7.5, y + 0.5, droite - gauche + 15.0, NET_PAS - 5.0), radiusX: RAYON_PETIT, radiusY: RAYON_PETIT }, &c.pinceau, 1.0, None);
                }
            } else {
                let fondu = self.survol_k(Cible::NettoyageLigne(k)).max(self.survol_k(Cible::NettoyageCase(k)));
                if fondu > 0.0 {
                    self.couleur_k(c, &SURVOL, fondu);
                    rt.FillRoundedRectangle(&fond, &c.pinceau);
                }
            }
            if regles {
                let (nom, detail, etat) = a.ligne_regle(k);
                let active = a.ligne_active(k);
                // Case = règle activée
                self.dessiner_case_auto(c, app, k, rang, active);
                let x_bouton = auto_bouton_apercu(l, rang).left;
                let x_valeur = x_bouton - valeur_l - 12.0;
                let (xt, zone_texte) = (gauche + 32.0, (x_valeur - gauche - 44.0).max(40.0));
                self.couleur(c, if active { &BLANC } else { &BLANC_DOUX });
                self.texte(c, &f.liste, &nom, rect(xt, y + 2.0, zone_texte, 24.0));
                self.couleur(c, &BLANC_FAIBLE);
                self.texte(c, &f.petit, &detail, rect(xt, y + 26.0, zone_texte, 20.0));
                self.couleur(c, if active { &BLANC } else { &BLANC_FAIBLE });
                self.texte(c, &f.petit_droite, &etat, rect(x_valeur, y, valeur_l, NET_PAS - 4.0));
                if k < 4 {
                    let b = auto_bouton_apercu(l, rang);
                    self.bouton_nettoyage(c, app, BOUTON_APERCU + k, b, "APERÇU", false, active);
                }
            } else if let Some((titre, detail, valeur, coche, garde)) = a.ligne_apercu(k) {
                let xt = if caches {
                    gauche + 8.0
                } else {
                    self.dessiner_case_auto(c, app, k, rang, coche);
                    gauche + 32.0
                };
                let x_taille = droite - taille_l;
                let zone_texte = (x_taille - xt - 16.0).max(40.0);
                self.couleur(c, if garde { &BLANC_DOUX } else { &BLANC });
                self.texte(c, &f.liste, &titre, rect(xt, y + 2.0, zone_texte, 24.0));
                self.couleur(c, &BLANC_FAIBLE);
                self.texte(c, &f.petit, &detail, rect(xt, y + 26.0, zone_texte, 20.0));
                self.couleur(c, if garde { &ACCENT } else { &BLANC });
                self.texte(c, &f.petit_droite, &valeur, rect(x_taille, y, taille_l, NET_PAS - 4.0));
            }
        }
        if !regles && n == 0 {
            self.couleur(c, &BLANC_FAIBLE);
            self.texte(c, &f.vide, "Rien à proposer pour cette règle · ÉCHAP revient aux règles", rect(gauche, liste_y + 20.0, droite - gauche, 40.0));
        }
        // Bas de page : le total et les touches à gauche ; le geste « TOUT METTRE À LA CORBEILLE » à droite
        if regles {
            self.couleur(c, &BLANC_DOUX);
            let aide = if a.vue.focus == 2 {
                "ESPACE active · D choisit le dossier · ENTRÉE ou APERÇU calcule la liste"
            } else if a.vue.focus >= 4 {
                "ESPACE active · ← → règlent le seuil ou le planning · rien ne part sans votre clic"
            } else {
                "ESPACE active · ← → règlent le seuil · ENTRÉE ou APERÇU calcule la liste"
            };
            let reste = (auto_bouton_principal(l, h).left - gauche - 16.0).max(40.0);
            self.texte(c, &f.petit, aide, rect(gauche, bas - 40.0, reste, 18.0));
            self.couleur(c, &BLANC_FAIBLE);
            self.texte(c, &f.petit, "T tout nettoyer · J journal des nettoyages", rect(gauche, bas - 22.0, reste, 18.0));
            self.bouton_nettoyage(c, app, espace::NET_SUPPRIMER, auto_bouton_principal(l, h), "TOUT NETTOYER", true, true);
        } else {
            let b = auto_bouton_principal(l, h);
            let reste = (b.left - gauche - 16.0).max(40.0);
            self.couleur(c, &BLANC_DOUX);
            self.texte(c, &f.petit, &a.total_apercu(), rect(gauche, bas - 40.0, reste, 18.0));
            self.couleur(c, &BLANC_FAIBLE);
            self.texte(c, &f.petit, if caches { "ENTRÉE confirme · R recalcule · ÉCHAP revient" } else { "ESPACE coche · V tout · R recalcule · ÉCHAP revient" }, rect(gauche, bas - 22.0, reste, 18.0));
            let pret = a.a_appliquer();
            self.bouton_nettoyage(c, app, espace::NET_SUPPRIMER, b, "TOUT METTRE À LA CORBEILLE", true, pret);
        }
        rt.PopAxisAlignedClip();
    }

    /// Écran unique de « Tout nettoyer » : une ligne par règle (nombre, taille) ; ENTRÉE applique, ÉCHAP annule
    unsafe fn dessiner_auto_tout(&self, c: &Cible2D, app: &App, l: f32, h: f32, ve: &VueEspace) {
        let a = &ve.etat.auto;
        let f = &self.f;
        let (gauche, droite) = (page::gauche(), page::droite(l));
        let (haut, bas) = (page::PAGE_Y, h - statut_h());
        self.couleur(c, &BLANC);
        self.texte(c, &f.volet, &a.question_tout(), rect(gauche, haut + 50.0, droite - gauche - 16.0, 22.0));
        let Some(p) = a.tout.as_ref() else { return };
        c.rt.PushAxisAlignedClip(&rect(REGLAGES_NAV + 2.0, haut + 82.0, l - REGLAGES_NAV - 2.0, (bas - haut - 82.0).max(0.0)), D2D1_ANTIALIAS_MODE_ALIASED);
        let taille_l = 360.0_f32;
        let mut y = haut + 90.0;
        for (nom, detail) in p.lignes() {
            self.couleur(c, &BLANC);
            self.texte(c, &f.liste, &nom, rect(gauche, y, (droite - gauche - taille_l - 12.0).max(40.0), 24.0));
            self.couleur(c, &BLANC_DOUX);
            self.texte(c, &f.petit_droite, &detail, rect(droite - taille_l, y, taille_l, 24.0));
            y += 40.0;
        }
        for n in &p.notes {
            self.couleur(c, &BLANC_FAIBLE);
            self.texte(c, &f.petit, n, rect(gauche, y, droite - gauche, 20.0));
            y += 22.0;
        }
        if p.declencheur != crate::espace::regles::Declencheur::Manuel {
            self.couleur(c, &BLANC_FAIBLE);
            self.texte(c, &f.petit, &format!("Aperçu préparé par le déclencheur {}", p.declencheur.libelle()), rect(gauche, y, droite - gauche, 20.0));
        }
        let reste = (net_bouton(l, h, espace::NET_CONFIRMER).left - gauche - 16.0).max(40.0);
        self.couleur(c, &BLANC_DOUX);
        self.texte(c, &f.petit, "Corbeille de Windows : récupérable · les caches directs sont effacés", rect(gauche, bas - 40.0, reste, 18.0));
        self.couleur(c, &ACCENT);
        self.texte(c, &f.petit, "ENTRÉE confirme · ÉCHAP annule", rect(gauche, bas - 22.0, reste, 18.0));
        self.bouton_nettoyage(c, app, espace::NET_CONFIRMER, net_bouton(l, h, espace::NET_CONFIRMER), "CONFIRMER", true, true);
        self.bouton_nettoyage(c, app, espace::NET_ANNULER, net_bouton(l, h, espace::NET_ANNULER), "ANNULER", false, true);
        c.rt.PopAxisAlignedClip();
    }

    /// Bilan de « Tout nettoyer » : espace libre avant / après, puis supprimés, ignorés et refusés par règle
    unsafe fn dessiner_auto_bilan(&self, c: &Cible2D, l: f32, h: f32, ve: &VueEspace) {
        let a = &ve.etat.auto;
        let f = &self.f;
        let (gauche, droite) = (page::gauche(), page::droite(l));
        let (haut, bas) = (page::PAGE_Y, h - statut_h());
        let Some(b) = a.bilan_tout.as_ref() else { return };
        self.couleur(c, &BLANC);
        self.texte(c, &f.volet, &b.entete(), rect(gauche, haut + 50.0, droite - gauche - 16.0, 22.0));
        let mut y = haut + 90.0;
        for (nom, detail) in b.lignes() {
            self.couleur(c, &BLANC);
            self.texte(c, &f.liste, &nom, rect(gauche, y, droite - gauche, 24.0));
            self.couleur(c, &BLANC_DOUX);
            self.texte(c, &f.petit, &detail, rect(gauche, y + 24.0, droite - gauche, 20.0));
            y += 54.0;
        }
        self.couleur(c, &BLANC_DOUX);
        self.texte(c, &f.petit, &format!("Total : {} · {} · déclencheur {}", crate::espace::regles::pluriel(b.supprimes(), "supprimé", "supprimés"), systeme::taille(b.octets()), b.declencheur.libelle()), rect(gauche, y, droite - gauche, 20.0));
        self.couleur(c, &BLANC_FAIBLE);
        self.texte(c, &f.petit, "ENTRÉE ou ÉCHAP revient aux règles · le détail est dans le journal (J)", rect(gauche, bas - 22.0, droite - gauche, 18.0));
    }

    /// Journal consultable : les 20 dernières exécutions (date, règle, déclencheur, fichiers, taille)
    unsafe fn dessiner_auto_journal(&self, c: &Cible2D, l: f32, h: f32, ve: &VueEspace) {
        let a = &ve.etat.auto;
        let f = &self.f;
        let (gauche, droite) = (page::gauche(), page::droite(l));
        let (haut, bas) = (page::PAGE_Y, h - statut_h());
        self.couleur(c, &BLANC_DOUX);
        self.texte(c, &f.volet, &a.sous_titre(), rect(gauche, haut + 50.0, droite - gauche - 16.0, 22.0));
        let liste_y = haut + 84.0;
        c.rt.PushAxisAlignedClip(&rect(REGLAGES_NAV + 2.0, liste_y - 2.0, l - REGLAGES_NAV - 2.0, (bas - liste_y + 2.0).max(0.0)), D2D1_ANTIALIAS_MODE_ALIASED);
        let n = a.nb_lignes();
        if n == 0 {
            self.couleur(c, &BLANC_FAIBLE);
            self.texte(c, &f.vide, "Aucun nettoyage enregistré · ÉCHAP revient aux règles", rect(gauche, liste_y + 20.0, droite - gauche, 40.0));
        }
        let (debut, fin) = net_plage(n, a.liste.focus, a.liste.debut, h);
        let valeur_l = 120.0_f32;
        for k in debut..fin {
            let rang = k - debut;
            let y = liste_y + rang as f32 * NET_PAS;
            if k == a.liste.focus {
                self.couleur_ou(c, &SELECTION, &SELECTION_CLAIR);
                c.rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: net_rect_ligne(l, rang), radiusX: RAYON_PETIT, radiusY: RAYON_PETIT }, &c.pinceau);
            }
            if let Some((titre, detail, valeur)) = a.ligne_journal(k) {
                self.couleur(c, &BLANC);
                self.texte(c, &f.liste, &titre, rect(gauche + 8.0, y + 2.0, (droite - gauche - valeur_l - 24.0).max(40.0), 24.0));
                self.couleur(c, &BLANC_FAIBLE);
                self.texte(c, &f.petit, &detail, rect(gauche + 8.0, y + 26.0, (droite - gauche - valeur_l - 24.0).max(40.0), 20.0));
                self.couleur(c, &BLANC_DOUX);
                self.texte(c, &f.petit_droite, &valeur, rect(droite - valeur_l, y, valeur_l, NET_PAS - 4.0));
            }
        }
        self.couleur(c, &BLANC_FAIBLE);
        self.texte(c, &f.petit, "↑ ↓ parcourent · ÉCHAP revient aux règles", rect(gauche, bas - 22.0, droite - gauche, 18.0));
        c.rt.PopAxisAlignedClip();
    }

    /// Case à cocher d'une ligne : contour fin, remplie d'accent quand elle est cochée (même dessin que NETTOYAGE)
    unsafe fn dessiner_case_auto(&self, c: &Cible2D, app: &App, k: usize, rang: usize, cochee: bool) {
        let rt = &c.rt;
        let case = D2D1_ROUNDED_RECT { rect: net_rect_case(rang), radiusX: RAYON_PETIT, radiusY: RAYON_PETIT };
        if cochee {
            self.couleur(c, &ACCENT);
            rt.FillRoundedRectangle(&case, &c.pinceau);
        } else {
            self.couleur(c, if app.survol == Cible::NettoyageCase(k) { &BLANC } else { &BLANC_FAIBLE });
            rt.DrawRoundedRectangle(&case, &c.pinceau, 1.5, None);
        }
    }

    /// Confirmation : la question nomme le nombre de fichiers et la taille ; la liste montre ce qui part. Les caches reprennent
    /// la carte de NETTOYAGE (mode de chaque cache). Entrée confirme, Échap annule.
    unsafe fn dessiner_auto_confirmation(&self, c: &Cible2D, app: &App, l: f32, h: f32, ve: &VueEspace) {
        let a = &ve.etat.auto;
        let f = &self.f;
        let rt = &c.rt;
        let (gauche, droite) = (page::gauche(), page::droite(l));
        let (haut, bas) = (page::PAGE_Y, h - statut_h());
        if a.regle == Regle::Caches {
            if let Some(ap) = a.apercu.as_ref() {
                self.dessiner_confirmation_nettoyage(c, app, l, h, &ap.caches);
                return;
            }
        }
        self.couleur(c, &BLANC);
        self.texte(c, &f.volet, &a.question(), rect(gauche, haut + 50.0, droite - gauche - 16.0, 22.0));
        let (liste_y, taille_l) = (haut + 84.0, 92.0_f32);
        let zone_bas = bas - 48.0;
        rt.PushAxisAlignedClip(&rect(REGLAGES_NAV + 2.0, liste_y - 2.0, l - REGLAGES_NAV - 2.0, (bas - liste_y + 2.0).max(0.0)), D2D1_ANTIALIAS_MODE_ALIASED);
        let coches = a.candidats_coches();
        let x_taille = droite - taille_l;
        let mut affiches = 0;
        for (i, cand) in coches.iter().enumerate() {
            let y = liste_y + i as f32 * 40.0;
            if y + 40.0 > zone_bas + 4.0 {
                break;
            }
            affiches += 1;
            self.couleur(c, &BLANC);
            self.texte(c, &f.liste, &cand.chemin.display().to_string(), rect(gauche, y, (x_taille - gauche - 12.0).max(40.0), 22.0));
            self.couleur(c, &BLANC_FAIBLE);
            self.texte(c, &f.petit, &cand.raison, rect(gauche, y + 20.0, (x_taille - gauche - 12.0).max(40.0), 18.0));
            self.couleur(c, &BLANC);
            self.texte(c, &f.petit_droite, &systeme::taille(cand.octets), rect(x_taille, y, taille_l, 36.0));
        }
        let reste = (net_bouton(l, h, espace::NET_CONFIRMER).left - gauche - 16.0).max(40.0);
        let suite = if coches.len() > affiches { format!(" · {} autres non listés", coches.len() - affiches) } else { String::new() };
        self.couleur(c, &BLANC_DOUX);
        self.texte(c, &f.petit, &format!("Corbeille de Windows : récupérable{suite}"), rect(gauche, bas - 40.0, reste, 18.0));
        self.couleur(c, &ACCENT);
        self.texte(c, &f.petit, "ENTRÉE confirme · ÉCHAP annule", rect(gauche, bas - 22.0, reste, 18.0));
        self.bouton_nettoyage(c, app, espace::NET_CONFIRMER, net_bouton(l, h, espace::NET_CONFIRMER), "CONFIRMER", true, true);
        self.bouton_nettoyage(c, app, espace::NET_ANNULER, net_bouton(l, h, espace::NET_ANNULER), "ANNULER", false, true);
        rt.PopAxisAlignedClip();
    }
}
