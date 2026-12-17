// Clavier dans la fenêtre : touches de la page, de l'arbre, de la palette, du conflit, du lot et de la galerie, édition de texte.

use crate::*;
/// Touches de la page des réglages. Faux : touche non prise.
pub(crate) unsafe fn touche_page(hwnd: HWND, f: &mut Fenetre, vk: VIRTUAL_KEY, ctrl: bool, maj: bool, alt: bool) -> bool {
    let hauteur = hauteur_page(hwnd, f);
    if let Some(fo) = &mut f.page.formulaire {
        match vk {
            VK_ESCAPE => fermer_formulaire(f),
            VK_TAB if maj => fo.deplacer(-1),
            VK_TAB | VK_DOWN => fo.deplacer(1),
            VK_UP => fo.deplacer(-1),
            VK_RETURN if fo.focus == page::F_ANNULER => fermer_formulaire(f),
            VK_RETURN => soumettre(hwnd, f),
            VK_SPACE if fo.focus == page::F_GENRE => fo.changer_sorte(1),
            VK_SPACE if fo.focus == page::F_ANNULER => fermer_formulaire(f),
            VK_SPACE if fo.focus == page::F_AJOUTER => soumettre(hwnd, f),
            VK_LEFT | VK_RIGHT if fo.focus == page::F_GENRE => fo.changer_sorte(if vk == VK_LEFT { -1 } else { 1 }),
            VK_LEFT if fo.focus == page::F_ANNULER => fo.focus = page::F_AJOUTER,
            VK_RIGHT if fo.focus == page::F_AJOUTER => fo.focus = page::F_ANNULER,
            _ => {
                let Some(ed) = fo.champ() else { return true };
                match vk {
                    VK_LEFT => ed.gauche(maj),
                    VK_RIGHT => ed.droite(maj),
                    VK_HOME => ed.aller(0, maj),
                    VK_END => ed.aller(ed.texte.len(), maj),
                    VK_BACK => ed.effacer_arriere(),
                    VK_DELETE => ed.effacer_avant(),
                    VK_A if ctrl => ed.tout(),
                    VK_V if ctrl => {
                        if let Some(s) = operations::lire_texte(hwnd) {
                            ed.inserer(&s);
                        }
                    }
                    _ => return true,
                }
                // Le texte a changé : un nouvel essai vérifie de nouveau
                fo.forcer = false;
            }
        }
        return true;
    }
    let lignes = f.lignes();
    match vk {
        VK_ESCAPE | VK_BACK | VK_BROWSER_BACK => quitter_reglages(hwnd, f),
        VK_LEFT if alt => quitter_reglages(hwnd, f),
        // Maj+↑↓ sur un dossier épinglé : il change de place dans le volet (le focus le suit)
        VK_UP | VK_DOWN if maj && matches!(lignes.get(f.page.focus).map(|l| l.element), Some(Element::Epingle(_))) => {
            let Some(Element::Epingle(i)) = lignes.get(f.page.focus).map(|l| l.element) else { return true };
            let n = reglages::actuels().epingles.len();
            let j = if vk == VK_UP { i.checked_sub(1) } else { (i + 1 < n).then_some(i + 1) };
            if let Some(j) = j {
                reglages::modifier(|r| r.epingles.swap(i, j));
                f.page.focus = if j > i { f.page.focus + 1 } else { f.page.focus - 1 };
                f.rafraichir_lieux();
            }
        }
        // Tab, Maj+Tab, Ctrl+PgDn, Ctrl+PgUp : catégorie suivante ou précédente du rail
        VK_TAB if !ctrl && !alt => f.page.changer_categorie(&lignes, if maj { -1 } else { 1 }),
        VK_PRIOR | VK_NEXT if ctrl && !alt => f.page.changer_categorie(&lignes, if vk == VK_PRIOR { -1 } else { 1 }),
        // Une page sans carte à choisir (Raccourcis) défile à la place
        VK_UP | VK_DOWN | VK_PRIOR | VK_NEXT | VK_HOME | VK_END if !f.page.a_des_choix(&lignes) => {
            let pas = match vk {
                VK_UP => -page::INFO_H,
                VK_DOWN => page::INFO_H,
                VK_PRIOR => -hauteur,
                VK_NEXT => hauteur,
                VK_HOME => -1.0e6,
                _ => 1.0e6,
            };
            f.page.defiler(&lignes, pas, hauteur);
        }
        VK_UP => f.page.deplacer(&lignes, -1),
        VK_DOWN => f.page.deplacer(&lignes, 1),
        VK_PRIOR | VK_NEXT => {
            for _ in 0..6 {
                f.page.deplacer(&lignes, if vk == VK_PRIOR { -1 } else { 1 });
            }
        }
        VK_HOME => f.page.extreme(&lignes, true),
        VK_END => f.page.extreme(&lignes, false),
        VK_RETURN | VK_SPACE => activer_reglage(hwnd, f, f.page.focus, 0),
        VK_LEFT | VK_RIGHT if !alt => {
            if matches!(lignes.get(f.page.focus).map(|l| &l.valeur), Some(page::Valeur::Choix(_) | page::Valeur::Interrupteur(_) | page::Valeur::Segments(..))) {
                activer_reglage(hwnd, f, f.page.focus, if vk == VK_LEFT { -1 } else { 1 });
            }
        }
        VK_DELETE => {
            let retire = match lignes.get(f.page.focus).map(|l| l.element) {
                Some(Element::Ajoute(i)) => {
                    retirer_stockage(f, i);
                    true
                }
                Some(Element::Epingle(i)) => {
                    reglages::modifier(|r| {
                        if i < r.epingles.len() {
                            r.epingles.remove(i);
                        }
                    });
                    f.rafraichir_lieux();
                    true
                }
                Some(Element::Exclu(_) | Element::Regle(_)) => {
                    activer_reglage(hwnd, f, f.page.focus, 0);
                    true
                }
                // Suppr sur une touche modifiée : celle d'origine revient, sans passer par la capture
                Some(Element::Raccourci(i)) => {
                    reglages::modifier(|r| r.raccourcis = palette::raccourcis_avec(&r.raccourcis, i, None));
                    f.app.annoncer("TOUCHE D'ORIGINE RÉTABLIE", false);
                    false
                }
                _ => false,
            };
            if retire {
                let lignes = f.lignes();
                f.page.reajuster(&lignes);
            }
        }
        _ => return false,
    }
    if f.app.emplacement == Emplacement::Reglages {
        let lignes = f.lignes();
        f.page.montrer(&lignes, hauteur);
    }
    true
}

/// Touches d'édition communes aux champs (palette, renommage par lot). Faux : touche non prise.
pub(crate) unsafe fn editer(hwnd: HWND, ed: &mut Edition, vk: VIRTUAL_KEY, ctrl: bool, maj: bool) -> bool {
    match vk {
        VK_LEFT => ed.gauche(maj),
        VK_RIGHT => ed.droite(maj),
        VK_HOME => ed.aller(0, maj),
        VK_END => ed.aller(ed.texte.len(), maj),
        VK_BACK => ed.effacer_arriere(),
        VK_DELETE => ed.effacer_avant(),
        VK_A if ctrl => ed.tout(),
        VK_C if ctrl => operations::copier_texte(hwnd, &ed.texte_choisi()),
        VK_X if ctrl => {
            let s = ed.couper();
            operations::copier_texte(hwnd, &s);
        }
        VK_V if ctrl => {
            if let Some(s) = operations::lire_texte(hwnd) {
                ed.inserer(&s.replace(['\r', '\n'], " "));
            }
        }
        _ => return false,
    }
    true
}

/// Clavier dans l'arbre du volet : ↑↓ Début Fin déplacent, → déplie ou descend, ← replie ou remonte,
/// Entrée ouvre le dossier, Échap rend la main à la liste. Faux : touche non prise.
pub(crate) unsafe fn touche_arbre(hwnd: HWND, f: &mut Fenetre, vk: VIRTUAL_KEY) -> bool {
    let lignes = f.app.lignes_arbre();
    if lignes.is_empty() {
        f.app.arbre_focus = false;
        return false;
    }
    let courant = f.app.dossier().map(arbre::cle).unwrap_or_default();
    let sous_curseur = f.app.arbre_curseur.clone().unwrap_or(courant);
    let n = lignes.len();
    let i = lignes.iter().position(|l| arbre::cle(&l.chemin) == sous_curseur).unwrap_or(0);
    let l = &lignes[i];
    let mut j = i;
    match vk {
        VK_UP => j = i.saturating_sub(1),
        VK_DOWN => j = (i + 1).min(n - 1),
        VK_HOME => j = 0,
        VK_END => j = n - 1,
        VK_RIGHT => {
            if l.ouvert && l.enfants == Some(true) {
                j = (i + 1).min(n - 1);
            } else if l.enfants != Some(false) {
                arbre::deplier(&l.chemin);
            }
        }
        VK_LEFT => {
            if l.ouvert {
                arbre::replier(&l.chemin);
            } else if let Some(p) = (0..i).rev().find(|&k| lignes[k].profondeur < l.profondeur) {
                j = p;
            }
        }
        VK_RETURN => f.app.naviguer(hwnd, Emplacement::dossier(&l.chemin)),
        VK_ESCAPE => f.app.arbre_focus = false,
        _ => return false,
    }
    f.app.arbre_curseur = Some(arbre::cle(&lignes[j].chemin));
    montrer_ligne_arbre(hwnd, f, j);
    true
}

pub(crate) unsafe fn touche_palette(hwnd: HWND, f: &mut Fenetre, vk: VIRTUAL_KEY, ctrl: bool, maj: bool) {
    let Some(p) = &mut f.palette else { return };
    // Une commande vient d'être lancée (yeux contents, 160 ms) : la palette n'écoute plus
    if p.lance {
        return;
    }
    match vk {
        VK_ESCAPE => f.palette = None,
        // Ctrl+K et Ctrl+Maj+P ferment la palette comme ils l'ouvrent
        _ if bascule_palette(vk, ctrl, touche(VK_MENU), maj) => f.palette = None,
        // Entrée : l'étape suivante, ou la commande part ; Ctrl+Entrée : valide le dossier visé comme « ici »
        VK_RETURN => lancer_palette(hwnd, f, ctrl),
        VK_UP => p.deplacer(-1),
        VK_DOWN => p.deplacer(1),
        // Tab garde son rôle de flèche : les catégories du lot 15A ont laissé la place aux étapes
        VK_TAB => p.deplacer(if maj { -1 } else { 1 }),
        VK_PRIOR => p.deplacer(-8),
        VK_NEXT => p.deplacer(8),
        // Retour arrière sur un champ vide : l'étape précédente
        VK_BACK if p.est_assistant() && p.saisie.texte.is_empty() => {
            if p.reculer() {
                f.remplir_palette();
            }
        }
        // ← sur un champ vide : l'étape précédente, comme Retour arrière ; → sur un champ vide : l'étape suivante, comme Entrée. Champ
        // non vide : ces flèches déplacent le curseur de texte (elles tombent dans `editer`).
        VK_LEFT if p.est_assistant() && p.saisie.texte.is_empty() && !ctrl && !maj => {
            if p.reculer() {
                f.remplir_palette();
            }
        }
        VK_RIGHT if p.est_assistant() && p.saisie.texte.is_empty() && !ctrl && !maj => lancer_palette(hwnd, f, false),
        // Ctrl+Z sur le résultat : « Annuler », seulement si ce résultat a une entrée à défaire (un renommage échoué, la copie d'un
        // chemin ou une compression n'en ont pas : Ctrl+Z défairait sinon une autre action de la pile globale)
        VK_Z if ctrl && p.peut_defaire() => defaire_etape(hwnd, f),
        _ if !p.accepte_saisie() => {}
        _ => {
            let avant = p.requete();
            if editer(hwnd, &mut p.saisie, vk, ctrl, maj) {
                p.choix = 0;
                // Les yeux de Pixel clignent 120 ms après une frappe (`input`), pas après ← → ou Ctrl+A
                let change = p.requete() != avant;
                f.remplir_palette();
                if change {
                    armer_clignement_palette(hwnd);
                }
            }
        }
    }
    lectures_palette(hwnd, f);
}

/// Entrée (ou clic sur une ligne). Dans la palette à étapes, `Palette::entrer` change d'étape ou rend la commande prête ; une commande
/// générale (« Partout ») ou un lieu part comme avant : les yeux de Pixel passent contents (`palRun`), la commande suit 160 ms plus tard.
/// Sans animation, sans yeux ou dans un mode qui demande un nom : elle part tout de suite.
pub(crate) unsafe fn lancer_palette(hwnd: HWND, f: &mut Fenetre, ctrl: bool) {
    let Some(p) = f.palette.as_mut().filter(|p| !p.lance) else { return };
    if !p.est_assistant() {
        executer_palette(hwnd, f);
        return;
    }
    match p.entrer(ctrl) {
        palette::Suite::Rien => f.remplir_palette(),
        palette::Suite::Executer(ex) => executer_etape(hwnd, f, ex),
        palette::Suite::Defaire => defaire_etape(hwnd, f),
        palette::Suite::Lancer => {
            let attendre = reglages::animations_actives() && reglages::yeux_pixel_actifs();
            if !attendre || p.items.is_empty() {
                executer_palette(hwnd, f);
            } else {
                p.lance = true;
                // SAFETY: fil d'interface, `hwnd` est la fenêtre principale vivante
                if SetTimer(hwnd, minuteries::MINUTERIE_PALETTE_LANCE, palette::LANCEMENT_MS, None) == 0 {
                    // Sans minuterie rien ne refermerait la palette : la commande part tout de suite
                    p.lance = false;
                    executer_palette(hwnd, f);
                }
            }
        }
    }
    lectures_palette(hwnd, f);
}

/// Carte des conflits : R G N I (Maj : pour tous les restants), ← → pour passer de l'un à l'autre, Échap abandonne
/// `modif` : Ctrl ou Alt tenu. Alt+← (retour) ou Ctrl+Tab ne doivent pas faire avancer la carte, ni Ctrl+R répondre « R ».
pub(crate) unsafe fn touche_conflit(hwnd: HWND, a: &mut App, vk: VIRTUAL_KEY, maj: bool, modif: bool) {
    let Some(c) = a.conflits.as_mut() else { return };
    if modif && vk != VK_ESCAPE {
        return;
    }
    match vk {
        VK_ESCAPE => a.abandonner_conflits(hwnd),
        VK_LEFT | VK_UP => c.deplacer(-1),
        VK_RIGHT | VK_DOWN | VK_TAB => c.deplacer(1),
        _ => {
            if let Some(choix) = char::from_u32(vk.0 as u32).and_then(conflit::Choix::de_touche) {
                choisir_conflit(hwnd, a, choix, maj);
            }
        }
    }
}

/// Réponse au conflit affiché ; quand tout est répondu, l'opération part
pub(crate) unsafe fn choisir_conflit(hwnd: HWND, a: &mut App, choix: conflit::Choix, tous: bool) {
    let Some(c) = a.conflits.as_mut() else { return };
    sons::jouer(sons::Son::Tic);
    if c.choisir(choix, tous) {
        let Some(c) = a.conflits.take() else { return };
        let (genre, vides, trace, apres) = (c.genre, c.vides.clone(), c.trace, c.apres.clone());
        a.lancer_elements(hwnd, genre, c.elements(), vides, trace, apres);
    }
}

/// Visite guidée : Entrée et flèches avancent ou reculent, Tab change de bouton, Échap passe
pub(crate) unsafe fn touche_visite(hwnd: HWND, f: &mut Fenetre, vk: VIRTUAL_KEY) {
    let Some(v) = f.visite.as_mut() else { return };
    match vk {
        VK_ESCAPE => f.visite = None,
        _ => {
            if v.touche(vk.0) {
                f.visite = None;
            }
        }
    }
    let _ = InvalidateRect(hwnd, None, false);
}

/// Carte de conversion : tout au clavier (Tab, flèches, Espace, Entrée), Échap ferme sans rien lancer
pub(crate) unsafe fn touche_carte(hwnd: HWND, f: &mut Fenetre, vk: VIRTUAL_KEY, maj: bool) {
    let Some(c) = f.carte_conv.as_mut() else { return };
    match vk {
        VK_ESCAPE => f.carte_conv = None,
        _ => {
            let effet = c.touche(vk.0, maj);
            agir_carte(hwnd, f, effet);
        }
    }
}

/// Suite d'un geste sur la carte de conversion (clavier, souris ou UI Automation)
pub(crate) unsafe fn agir_carte(hwnd: HWND, f: &mut Fenetre, effet: crate::carte_conversion::Effet) {
    use crate::carte_conversion::Effet;
    match effet {
        Effet::Rien => {}
        Effet::Fermer => f.carte_conv = None,
        Effet::Lancer => {
            if let Some(c) = f.carte_conv.take() {
                match c.sortie {
                    crate::carte_conversion::Sortie::Ffmpeg(a) => f.app.agir_ffmpeg(hwnd, a),
                    _ => f.app.lancer_conversion(hwnd, c),
                }
            }
        }
    }
}

pub(crate) unsafe fn touche_lot(hwnd: HWND, f: &mut Fenetre, vk: VIRTUAL_KEY, ctrl: bool, maj: bool) {
    let Some(l) = &mut f.lot else { return };
    match vk {
        VK_ESCAPE => f.lot = None,
        VK_RETURN => {
            let Some(l) = f.lot.take() else { return };
            match f.app.appliquer_lot(hwnd, &l) {
                Ok(0) => f.app.annoncer("RIEN À RENOMMER".to_string(), false),
                Ok(n) => {
                    f.app.annoncer(format!("{n} ÉLÉMENT{} RENOMMÉ{} · CTRL+Z POUR ANNULER", if n > 1 { "S" } else { "" }, if n > 1 { "S" } else { "" }), false);
                    sons::jouer(sons::Son::Fini);
                }
                Err((n, e)) => {
                    f.app.annoncer(e, true);
                    sons::jouer(sons::Son::Erreur);
                    // Formulaire rouvert seulement si rien n'a changé : sinon ses anciens noms n'existent plus
                    if n == 0 {
                        f.lot = Some(l);
                    }
                }
            }
        }
        VK_TAB | VK_DOWN if !maj => l.focus = (l.focus + 1) % 3,
        VK_TAB | VK_UP => l.focus = (l.focus + 2) % 3,
        VK_PRIOR => l.defilement = l.defilement.saturating_sub(8),
        VK_NEXT => l.defilement = (l.defilement + 8).min(l.noms.len().saturating_sub(1)),
        VK_R if ctrl => l.regex = !l.regex,
        _ => {
            let k = l.focus;
            editer(hwnd, &mut l.champs[k], vk, ctrl, maj);
        }
    }
}

/// Zoom arrière du coup d'œil : le « - » du pavé numérique, `VK_OEM_MINUS` (QWERTY), ou la touche qui donne « - » **sans Maj**
/// dans la disposition en cours (AZERTY : la touche 6). `VkKeyScanW` ne lit que la disposition, aucune entrée n'est simulée.
fn est_touche_moins(vk: VIRTUAL_KEY, maj: bool) -> bool {
    if vk == VK_SUBTRACT || vk == VK_OEM_MINUS {
        return true;
    }
    if maj {
        return false;
    }
    // SAFETY : appel sans pointeur ; renvoie -1 si le caractère n'existe pas dans la disposition.
    let r = unsafe { VkKeyScanW(u16::from(b'-')) };
    r != -1 && (r & 0x0100) == 0 && (r & 0xFF) as u16 == vk.0
}

/// Coup d'œil : ← → passent à l'élément voisin ; ↑ ↓ et PgUp PgDn tournent les pages quand il y en a plusieurs (PDF, document,
/// long texte, archive, TIFF…), sinon ils passent aussi à l'élément voisin ; Ctrl+Début / Ctrl+Fin : première / dernière page.
pub(crate) unsafe fn touche_galerie(hwnd: HWND, f: &mut Fenetre, vk: VIRTUAL_KEY, ctrl: bool) {
    let n = f.app.entrees.len() as i64;
    let i = f.app.selection.unwrap_or(0) as i64;
    let aller = |f: &mut Fenetre, k: i64| {
        if n > 0 {
            f.app.choisir_seul(k.clamp(0, n - 1) as usize);
            f.app.montrer_selection();
            ouvrir_galerie(hwnd, f);
        }
    };
    let plusieurs_pages = f.galerie.as_ref().is_some_and(|g| g.pages > 1);
    let zoome = f.galerie.as_ref().is_some_and(|g| g.zoom > 1.005);
    let web = f.galerie.as_ref().is_some_and(|g| g.web);
    let maj = GetKeyState(VK_SHIFT.0 as i32) < 0;
    match vk {
        VK_ESCAPE | VK_SPACE => f.galerie = None,
        // Aperçu d'un gestionnaire Windows : Tab lui donne le clavier (il le rend par Tab ou Échap)
        VK_TAB if f.galerie.as_ref().is_some_and(|g| g.systeme) => crate::hote_apercu::prendre_le_focus(),
        // Zoom au clavier : + / − (rangée du haut ou pavé numérique), 0 revient à l'ajustement
        VK_OEM_PLUS | VK_ADD => zoomer_galerie(hwnd, f, 1.25, None),
        // « - » de la disposition en cours : sur AZERTY il est sur la touche 6 (0x36), pas sur VK_OEM_MINUS (défaut A5)
        v if est_touche_moins(v, maj) => zoomer_galerie(hwnd, f, 0.8, None),
        VK_NUMPAD0 | VIRTUAL_KEY(0x30) => ajuster_galerie(hwnd, f),
        // Maj + flèches : déplace l'image zoomée (sans zoom, elles gardent leur sens habituel)
        VK_LEFT if maj && zoome => deplacer_galerie(hwnd, f, 80.0, 0.0),
        VK_RIGHT if maj && zoome => deplacer_galerie(hwnd, f, -80.0, 0.0),
        VK_UP if maj && zoome => deplacer_galerie(hwnd, f, 0.0, 80.0),
        VK_DOWN if maj && zoome => deplacer_galerie(hwnd, f, 0.0, -80.0),
        // Page web : le clavier reste à la fenêtre (Espace, Entrée, Échap, ← → y fonctionnent) ; la page défile par script de l'hôte
        VK_UP | VK_DOWN | VK_PRIOR | VK_NEXT | VK_HOME | VK_END if web => crate::webvue::defiler(vk.0),
        VK_UP | VK_PRIOR if plusieurs_pages => page_galerie(hwnd, f, |p, _| p.saturating_sub(1)),
        VK_DOWN | VK_NEXT if plusieurs_pages => page_galerie(hwnd, f, |p, _| p.saturating_add(1)),
        VK_HOME if ctrl && plusieurs_pages => page_galerie(hwnd, f, |_, _| 0),
        VK_END if ctrl && plusieurs_pages => page_galerie(hwnd, f, |_, n| n - 1),
        VK_LEFT | VK_UP | VK_PRIOR => aller(f, i - 1),
        VK_RIGHT | VK_DOWN | VK_NEXT => aller(f, i + 1),
        VK_HOME => aller(f, 0),
        VK_END => aller(f, n - 1),
        VK_RETURN => {
            f.galerie = None;
            if let Some(k) = f.app.selection {
                f.app.ouvrir(hwnd, k);
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn nul() -> HWND {
        HWND(std::ptr::null_mut())
    }

    /// Frappe une touche sans Ctrl : ni le presse-papiers ni la fenêtre ne sont touchés, le HWND nul ne sert donc pas.
    fn taper(ed: &mut Edition, vk: VIRTUAL_KEY, maj: bool) -> bool {
        unsafe { editer(nul(), ed, vk, false, maj) }
    }

    #[test]
    fn les_fleches_deplacent_le_curseur_sans_toucher_au_texte() {
        let mut ed = Edition::champ("abc");
        assert_eq!(ed.curseur, 3);
        assert!(taper(&mut ed, VK_LEFT, false));
        assert_eq!(ed.curseur, 2);
        assert!(taper(&mut ed, VK_HOME, false));
        assert_eq!(ed.curseur, 0);
        assert!(taper(&mut ed, VK_RIGHT, false));
        assert_eq!(ed.curseur, 1);
        assert!(taper(&mut ed, VK_END, false));
        assert_eq!(ed.curseur, 3);
        assert_eq!(ed.valeur(), "abc");
    }

    #[test]
    fn maj_et_fleche_etend_la_selection_depuis_l_ancre() {
        let mut ed = Edition::champ("abc");
        assert!(taper(&mut ed, VK_LEFT, true));
        assert!(taper(&mut ed, VK_LEFT, true));
        assert_eq!(ed.selection(), (1, 3));
        assert_eq!(ed.texte_choisi(), "bc");
    }

    #[test]
    fn retour_arriere_et_suppr_effacent_de_chaque_cote_du_curseur() {
        let mut ed = Edition::champ("abc");
        assert!(taper(&mut ed, VK_BACK, false));
        assert_eq!(ed.valeur(), "ab");
        assert!(taper(&mut ed, VK_HOME, false));
        assert!(taper(&mut ed, VK_DELETE, false));
        assert_eq!(ed.valeur(), "b");
        // Au bord du texte, rien à effacer et rien ne plante
        assert!(taper(&mut ed, VK_BACK, false));
        assert_eq!(ed.valeur(), "b");
    }

    #[test]
    fn ctrl_a_choisit_tout_le_texte() {
        let mut ed = Edition::champ("abc");
        assert!(unsafe { editer(nul(), &mut ed, VK_A, true, false) });
        assert_eq!(ed.texte_choisi(), "abc");
    }

    #[test]
    fn une_touche_non_prise_est_rendue_a_l_appelant() {
        let mut ed = Edition::champ("abc");
        assert!(!taper(&mut ed, VK_F5, false));
        assert!(!taper(&mut ed, VK_ESCAPE, false));
        // A sans Ctrl est une lettre : elle arrive par WM_CHAR, pas ici
        assert!(!taper(&mut ed, VK_A, false));
        assert_eq!(ed.valeur(), "abc");
    }

    /// Audit S7-09 : chaque modale se ferme à Échap. Les handlers veulent une vraie fenêtre (HWND, Direct2D), qu'un test ne
    /// peut pas construire : le test lit donc la liste de `modale()` et exige, pour chacune, la ligne qui la ferme sur Échap
    /// (le menu, lui, a son état propre testé dans `menu.rs`). Une modale ajoutée sans ligne ici fait échouer le test.
    #[test]
    fn chaque_modale_se_ferme_a_echap() {
        let mod_rs = include_str!("mod.rs");
        let debut = mod_rs.find("pub(crate) fn modale(&self) -> bool").expect("fn modale introuvable");
        let corps = &mod_rs[debut..mod_rs[debut..].find("
    }
").map_or(mod_rs.len(), |k| debut + k)];
        // Les lignes cherchées sont assemblées pour ne pas se trouver elles-mêmes dans ce fichier
        let attendues: [(&str, String); 7] = [
            ("self.palette.is_some()", format!("VK_ESCAPE => f.{} = None", "palette")),
            ("self.lot.is_some()", format!("VK_ESCAPE => f.{} = None", "lot")),
            ("self.carte_conv.is_some()", format!("VK_ESCAPE => f.{} = None", "carte_conv")),
            ("self.visite.is_some()", format!("VK_ESCAPE => f.{} = None", "visite")),
            ("self.galerie.is_some()", format!("VK_ESCAPE | VK_SPACE => f.{} = None", "galerie")),
            ("a.conflits.is_some()", format!("VK_ESCAPE => a.abandonner{}(hwnd)", "_conflits")),
            ("self.menu.is_some()", "menu : Menu::touche(Échap), testé dans menu.rs".to_string()),
        ];
        let clavier = include_str!("clavier.rs");
        // Autant de modales dans `modale()` que dans la table : sinon une nouvelle modale échappe au test
        assert_eq!(corps.matches(".is_some()").count(), attendues.len(), "modale() a changé : compléter la table de ce test");
        for (condition, ligne) in attendues {
            assert!(corps.contains(condition), "`{condition}` n'est plus dans modale()");
            if !ligne.starts_with("menu") {
                assert!(clavier.contains(ligne.as_str()), "la modale `{condition}` ne se ferme plus à Échap : `{ligne}` a disparu de clavier.rs");
            }
        }
    }

    /// Défaut A5 : le zoom arrière du coup d'œil doit répondre au « - » de la disposition en cours (AZERTY : touche 6), jamais à
    /// une lettre, et jamais avec Maj.
    #[test]
    fn zoom_arriere_suit_le_moins_de_la_disposition() {
        assert!(est_touche_moins(VK_SUBTRACT, false));
        assert!(est_touche_moins(VK_OEM_MINUS, false));
        assert!(!est_touche_moins(VK_A, false));
        // SAFETY : lecture de la disposition, sans pointeur.
        let r = unsafe { VkKeyScanW(u16::from(b'-')) };
        if r != -1 && (r & 0x0100) == 0 {
            let vk = VIRTUAL_KEY((r & 0xFF) as u16);
            assert!(est_touche_moins(vk, false), "la touche qui donne « - » doit zoomer en arrière");
            if vk != VK_OEM_MINUS {
                assert!(!est_touche_moins(vk, true), "avec Maj, la touche du « - » (ex. 6 en AZERTY) ne zoome pas");
            }
        }
    }
}
