// Carte de conversion (étape 17, C3) : « CONVERTIR EN … » ouvre une petite carte (format, qualité ou débit, destination, case
// « Corbeille après » décochée) avant de lancer quoi que ce soit. Ici : l'état de la carte et son clavier (données pures), le
// travail de conversion d'un lot (images, audio ou vidéo, hors du fil d'interface) et la règle qui dit quels originaux peuvent
// partir à la Corbeille. Le dessin est dans `rendu.rs`, les clics et les touches dans `fenetre/messages/`. La même carte sert de
// consentement avant de télécharger (ou supprimer) ffmpeg, ANNULER choisi d'avance (`ffmpeg.rs`).

use crate::images::Traitement;
use crate::media_ffmpeg as media;
use std::sync::atomic::{AtomicBool, Ordering};
use windows::Win32::UI::Input::KeyboardAndMouse::{VK_DOWN, VK_ESCAPE, VK_LEFT, VK_RETURN, VK_RIGHT, VK_SPACE, VK_TAB, VK_UP};

/// Qualités proposées (JPEG, HEIF, JXR) ; 90 est le réglage par défaut de l'encodeur JPEG de Windows
const QUALITES: &[u32] = &[40, 60, 75, 90, 95];
/// Débits MP3, en kb/s
const DEBITS_MP3: &[u32] = &[128, 192, 256, 320];
/// Débits M4A (AAC) et WMA, en kb/s (l'encodeur AAC de Windows s'arrête à 192)
const DEBITS: &[u32] = &[96, 128, 160, 192];
/// Qualités des conversions ffmpeg : rangs dans `NOMS_NIVEAUX`
const NIVEAUX: &[u32] = &[0, 1, 2];
const NOMS_NIVEAUX: [&str; 3] = ["LÉGÈRE", "NORMALE", "HAUTE"];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sortie {
    Image(Traitement),
    /// Rang dans `audio::CANDIDATS`
    Audio(usize),
    /// Vidéo ou audio par ffmpeg : rang dans `media_ffmpeg::FORMATS`
    Media(usize),
    /// PDF, images, zip ou CSV (`documents.rs`) : l'original est toujours gardé
    Document(crate::documents::Doc),
    /// Consentement : télécharger ou supprimer ffmpeg (aucun fichier à convertir)
    Ffmpeg(crate::ffmpeg::Action),
}

/// Le réglage que l'encodeur du format prend : son libellé, sa liste fermée et la valeur par défaut
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reglage {
    pub libelle: &'static str,
    pub valeurs: &'static [u32],
    pub defaut: u32,
    pub unite: &'static str,
}

impl Sortie {
    pub fn nom(self) -> &'static str {
        match self {
            Sortie::Image(Traitement::Jpg) => "JPG",
            Sortie::Image(Traitement::Png) => "PNG",
            Sortie::Image(Traitement::Vers(k)) => crate::images::CANDIDATS.get(k).map_or("?", |c| c.nom),
            Sortie::Image(_) => "?",
            Sortie::Audio(k) => crate::audio::CANDIDATS.get(k).map_or("?", |c| c.nom),
            Sortie::Media(k) => media::FORMATS.get(k).map_or("?", |f| f.nom),
            Sortie::Ffmpeg(_) => "FFMPEG",
            Sortie::Document(d) => d.nom(),
        }
    }

    /// `None` pour les formats sans perte, et pour ceux dont l'encodeur ne prend pas de qualité
    pub fn reglage(self) -> Option<Reglage> {
        let qualite = Reglage { libelle: "QUALITÉ", valeurs: QUALITES, defaut: 90, unite: "%" };
        let debit = |valeurs| Reglage { libelle: "DÉBIT", valeurs, defaut: 192, unite: "kb/s" };
        match (self, self.nom()) {
            (Sortie::Media(_), "FLAC" | "WAV") => None,
            (Sortie::Media(_), _) => Some(Reglage { libelle: "QUALITÉ", valeurs: NIVEAUX, defaut: 1, unite: "" }),
            (Sortie::Image(_), "JPG" | "HEIF" | "JXR") => Some(qualite),
            (Sortie::Audio(_), "MP3") => Some(debit(DEBITS_MP3)),
            (Sortie::Audio(_), "M4A (AAC)" | "WMA") => Some(debit(DEBITS)),
            _ => None,
        }
    }
}

/// Dit sur la carte, près de la case : ni les images (WIC) ni l'audio (PCM réencodé) ne gardent leurs métadonnées
pub const SANS_METADONNEES: &str = "LES MÉTADONNÉES NE SONT PAS RECOPIÉES";

/// Élément de la carte qui peut porter le focus
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Element {
    Reglage,
    Corbeille,
    Convertir,
    Annuler,
}

/// Ce que la fenêtre doit faire après une touche ou un clic
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Effet {
    Rien,
    Lancer,
    Fermer,
}

#[derive(Clone, Debug)]
pub struct Carte {
    pub sortie: Sortie,
    pub chemins: Vec<String>,
    /// Rang de la valeur choisie dans `Reglage::valeurs`
    choix: usize,
    /// « Envoyer l'original à la Corbeille après » : jamais cochée d'avance
    pub jeter: bool,
    pub focus: Element,
}

impl Carte {
    pub fn nouvelle(sortie: Sortie, chemins: Vec<String>) -> Self {
        let reglage = sortie.reglage();
        let choix = reglage.and_then(|r| r.valeurs.iter().position(|&v| v == r.defaut)).unwrap_or(0);
        let focus = match sortie {
            // Consentement : il faut CHOISIR « TÉLÉCHARGER » ou « SUPPRIMER », Entrée seule ne fait rien partir
            Sortie::Ffmpeg(_) => Element::Annuler,
            _ if reglage.is_some() => Element::Reglage,
            _ => Element::Convertir,
        };
        Carte { sortie, chemins, choix, jeter: false, focus }
    }

    /// Éléments dans l'ordre de Tab (et du haut vers le bas)
    pub fn elements(&self) -> Vec<Element> {
        let mut v = Vec::with_capacity(4);
        if self.sortie.reglage().is_some() {
            v.push(Element::Reglage);
        }
        if !matches!(self.sortie, Sortie::Ffmpeg(_) | Sortie::Document(_)) && !self.videos_toutes_gardees() {
            v.push(Element::Corbeille);
        }
        v.extend([Element::Convertir, Element::Annuler]);
        v
    }

    /// Nombre de vidéos dont on ne tire que le son : elles ne partent jamais à la Corbeille
    fn videos_gardees(&self) -> usize {
        let Sortie::Media(k) = self.sortie else { return 0 };
        let ext = |c: &str| std::path::Path::new(c).extension().and_then(|e| e.to_str()).unwrap_or("").to_string();
        self.chemins.iter().filter(|c| media::original(k, &ext(c), None) == media::Original::VideoGardee).count()
    }

    /// Extraction audio de vidéos seulement : la case Corbeille n'a pas lieu d'être
    fn videos_toutes_gardees(&self) -> bool {
        let n = self.videos_gardees();
        n > 0 && n == self.chemins.len()
    }

    /// Ce qu'il faut savoir avant de convertir, sous la case Corbeille (ou à sa place)
    pub fn notes(&self) -> Vec<&'static str> {
        match self.sortie {
            Sortie::Ffmpeg(_) => Vec::new(),
            Sortie::Document(d) => d.notes(),
            Sortie::Image(_) | Sortie::Audio(_) => vec![SANS_METADONNEES],
            Sortie::Media(media::GIF) => vec!["LE GIF N'A PAS DE SON", "ORIGINAL GARDÉ S'IL A DU SON OU D'AUTRES PISTES", "GIF : 60 PREMIÈRES SECONDES, ORIGINAL GARDÉ AU-DELÀ"],
            Sortie::Media(media::MP4 | media::MKV | media::WEBM) => vec!["SEULE LA 1RE PISTE VIDÉO ET AUDIO EST RECOPIÉE", "ORIGINAL GARDÉ S'IL A D'AUTRES PISTES OU SOUS-TITRES"],
            Sortie::Media(_) if self.videos_toutes_gardees() => vec!["LA VIDÉO D'ORIGINE EST TOUJOURS GARDÉE"],
            Sortie::Media(_) if self.videos_gardees() > 0 => vec!["LES VIDÉOS D'ORIGINE SONT TOUJOURS GARDÉES", "ORIGINAL GARDÉ S'IL A D'AUTRES PISTES"],
            Sortie::Media(_) => vec!["ORIGINAL GARDÉ S'IL A D'AUTRES PISTES"],
        }
    }

    /// Qualité (1 à 100) ou débit (kb/s) choisi, `None` sans réglage
    pub fn valeur(&self) -> Option<u32> {
        self.sortie.reglage().and_then(|r| r.valeurs.get(self.choix).copied())
    }

    pub fn texte_valeur(&self) -> String {
        match (self.sortie.reglage(), self.valeur()) {
            (Some(_), Some(v)) if matches!(self.sortie, Sortie::Media(_)) => NOMS_NIVEAUX.get(v as usize).copied().unwrap_or("?").to_string(),
            (Some(r), Some(v)) => format!("{v} {}", r.unite),
            _ => String::new(),
        }
    }

    pub fn titre(&self) -> String {
        match self.sortie {
            Sortie::Ffmpeg(_) => format!("{} FFMPEG", self.libelle_action()),
            Sortie::Media(k) if self.videos_toutes_gardees() => format!("EXTRAIRE LE SON EN {}", media::FORMATS.get(k).map_or("?", |f| f.nom)),
            _ => format!("CONVERTIR EN {}", self.sortie.nom()),
        }
    }

    /// Libellé du bouton qui agit
    pub fn libelle_action(&self) -> &'static str {
        match self.sortie {
            Sortie::Ffmpeg(crate::ffmpeg::Action::Telecharger) => "TÉLÉCHARGER",
            Sortie::Ffmpeg(crate::ffmpeg::Action::Supprimer) => "SUPPRIMER",
            _ => "CONVERTIR",
        }
    }

    /// Carte de ffmpeg : ce qu'il faut avoir lu avant d'accepter. Vide pour une conversion
    pub fn lignes_consentement(&self) -> Vec<String> {
        let Sortie::Ffmpeg(action) = self.sortie else { return Vec::new() };
        let dossier = crate::ffmpeg::dossier().map_or_else(|| "?".to_string(), |d| d.display().to_string());
        let nom = format!("NOM : {}", crate::ffmpeg::NOM);
        match action {
            crate::ffmpeg::Action::Telecharger => vec![
                nom,
                "SOURCE : github.com/GyanD (builds de gyan.dev)".to_string(),
                // Mébioctets arrondis, comme les tailles affichées par Windows
                format!("TAILLE : {} Mo", (crate::ffmpeg::TAILLE + (1 << 19)) >> 20),
                "LICENCE : GPLv3 · PROGRAMME SÉPARÉ".to_string(),
                "DOSSIER D'INSTALLATION :".to_string(),
                dossier,
            ],
            crate::ffmpeg::Action::Supprimer => vec![nom, "DOSSIER :".to_string(), dossier, "SUPPRESSION DÉFINITIVE, SANS CORBEILLE".to_string()],
        }
    }

    /// Nom du fichier seul, sinon leur nombre
    pub fn texte_fichiers(&self) -> String {
        match self.sortie {
            Sortie::Ffmpeg(crate::ffmpeg::Action::Telecharger) => return "RIEN N'EST TÉLÉCHARGÉ SANS VOTRE ACCORD".to_string(),
            Sortie::Ffmpeg(crate::ffmpeg::Action::Supprimer) => return "IL POURRA ÊTRE TÉLÉCHARGÉ À NOUVEAU".to_string(),
            _ => {}
        }
        match self.chemins.as_slice() {
            [c] => c.rsplit('\\').next().unwrap_or(c).to_string(),
            v => crate::app::App::pluriel(v.len(), "FICHIER"),
        }
    }

    pub fn texte_corbeille(&self) -> &'static str {
        if self.chemins.len() > 1 {
            "ENVOYER LES ORIGINAUX À LA CORBEILLE APRÈS"
        } else {
            "ENVOYER L'ORIGINAL À LA CORBEILLE APRÈS"
        }
    }

    /// Avance (ou recule) dans la liste fermée, sans boucler
    fn changer(&mut self, pas: isize) {
        if let Some(r) = self.sortie.reglage() {
            self.choix = self.choix.saturating_add_signed(pas).min(r.valeurs.len() - 1);
        }
    }

    /// Espace ou clic sur un élément (le clic y met aussi le focus)
    pub fn activer(&mut self, e: Element) -> Effet {
        if !self.elements().contains(&e) {
            return Effet::Rien;
        }
        self.focus = e;
        match e {
            // La valeur suivante, puis retour à la première : tout se parcourt avec la seule barre d'espace
            Element::Reglage => {
                if let Some(r) = self.sortie.reglage() {
                    self.choix = (self.choix + 1) % r.valeurs.len();
                }
                Effet::Rien
            }
            Element::Corbeille => {
                self.jeter = !self.jeter;
                Effet::Rien
            }
            Element::Convertir => Effet::Lancer,
            Element::Annuler => Effet::Fermer,
        }
    }

    fn deplacer(&mut self, pas: isize) {
        let e = self.elements();
        let k = e.iter().position(|&x| x == self.focus).unwrap_or(0) as isize;
        self.focus = e[(k + pas).rem_euclid(e.len() as isize) as usize];
    }

    /// Entrée lance (sauf sur ANNULER), Échap annule, Tab et flèches haut / bas déplacent le focus, gauche / droite changent
    /// la valeur ou passent d'un bouton à l'autre, Espace actionne
    pub fn touche(&mut self, vk: u16, maj: bool) -> Effet {
        if vk == VK_ESCAPE.0 {
            return Effet::Fermer;
        }
        if vk == VK_RETURN.0 {
            return if self.focus == Element::Annuler { Effet::Fermer } else { Effet::Lancer };
        }
        if vk == VK_SPACE.0 {
            return self.activer(self.focus);
        }
        if vk == VK_TAB.0 {
            self.deplacer(if maj { -1 } else { 1 });
        } else if vk == VK_UP.0 {
            self.deplacer(-1);
        } else if vk == VK_DOWN.0 {
            self.deplacer(1);
        } else if vk == VK_LEFT.0 || vk == VK_RIGHT.0 {
            let pas = if vk == VK_LEFT.0 { -1 } else { 1 };
            match self.focus {
                Element::Reglage => self.changer(pas),
                Element::Convertir if pas > 0 => self.focus = Element::Annuler,
                Element::Annuler if pas < 0 => self.focus = Element::Convertir,
                _ => {}
            }
        }
        Effet::Rien
    }
}

/// Le fichier créé est-il là et non vide ? Condition pour toucher à l'original.
fn sortie_verifiee(chemin: &str) -> bool {
    std::fs::metadata(chemin).is_ok_and(|m| m.is_file() && m.len() > 0)
}

/// Quels originaux envoyer à la Corbeille, parmi les (original, fichier créé) : case cochée, lot non annulé, sortie vérifiée,
/// support qui a une Corbeille. Le second nombre compte les originaux gardés faute de Corbeille (réseau, clé USB).
/// Un original à plusieurs images (`plusieurs`) ne part jamais : la sortie n'en a gardé qu'une.
fn a_jeter(jeter: bool, annulee: bool, faits: &[(String, String)], plusieurs: &[String], verifiee: impl Fn(&str) -> bool, sans_corbeille: impl Fn(&str) -> bool) -> (Vec<(String, String)>, usize) {
    let mut partent = Vec::new();
    let mut gardes = 0;
    if jeter && !annulee {
        for (source, cree) in faits {
            if source.eq_ignore_ascii_case(cree) || plusieurs.contains(source) || !verifiee(cree) {
                continue;
            }
            if sans_corbeille(source) {
                gardes += 1;
            } else {
                partent.push((source.clone(), cree.clone()));
            }
        }
    }
    (partent, gardes)
}

/// Au moment de jeter : seuls partent les originaux dont le fichier créé est toujours là (retiré ou déplacé depuis, on garde)
pub fn encore_remplaces(paires: &[(String, String)]) -> Vec<String> {
    paires.iter().filter(|(_, cree)| sortie_verifiee(cree)).map(|(source, _)| source.clone()).collect()
}

/// « 1 FICHIER CRÉÉ », « 2 FICHIERS CRÉÉS »
fn crees_en_clair(n: usize) -> String {
    format!("{} CRÉÉ{}", crate::app::App::pluriel(n, "FICHIER"), if n > 1 { "S" } else { "" })
}

/// Fin d'un lot de documents : ce qui a été créé, puis la première erreur. Aucun original ne part à la Corbeille
fn fin_document(bilan: crate::documents::Bilan) -> FinConversion {
    let mut cree = bilan.detail.unwrap_or_else(|| crees_en_clair(bilan.crees.len()));
    if bilan.ignorees > 0 {
        cree = format!("{cree} · {}", crate::documents::ressources_ignorees(bilan.ignorees));
    }
    let (message, erreur) = match bilan.erreur {
        None => (cree, false),
        Some(e) if bilan.crees.is_empty() => (e, true),
        Some(e) => (format!("{cree} · {e}"), true),
    };
    FinConversion { crees: bilan.crees, a_jeter: Vec::new(), message, erreur }
}

/// Résultat d'un lot, prêt à être dit et appliqué par le fil d'interface
#[derive(Debug)]
pub struct FinConversion {
    /// Fichiers créés (chemins complets), à sélectionner dans la liste
    pub crees: Vec<String>,
    /// (original à envoyer à la Corbeille, fichier créé qui le remplace : revérifié au moment de jeter)
    pub a_jeter: Vec<(String, String)>,
    pub message: String,
    pub erreur: bool,
}

/// Convertit le lot de la carte (bloquant : à appeler hors du fil d'interface). `annule` arrête le lot ; pour l'audio et
/// ffmpeg, c'est le
/// drapeau de `audio::drapeau_annuler`, que `audio::traiter_tout` lit lui-même. `progres` reçoit (rang à partir de 1, pourcentage
/// du fichier quand on le connaît).
pub fn executer(carte: &Carte, annule: &AtomicBool, progres: &mut dyn FnMut(usize, Option<u32>)) -> FinConversion {
    let valeur = carte.valeur();
    // Originaux de ffmpeg à garder : vidéos dont on a tiré le son, sources aux pistes non recopiées
    let (mut videos, mut pistes, mut incompletes, mut gifs) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    if let Sortie::Document(d) = carte.sortie {
        return fin_document(crate::documents::executer(d, &carte.chemins, annule, progres));
    }
    let (faits, premiere_erreur, fonds, plusieurs) = match carte.sortie {
        Sortie::Image(t) => {
            let lot = crate::images::traiter_tout(&carte.chemins, t, valeur, annule, &mut |i| progres(i, None));
            (lot.faits, lot.erreur, lot.fonds, lot.plusieurs)
        }
        Sortie::Audio(k) => {
            let (faits, erreur) = crate::audio::traiter_tout(&carte.chemins, k, valeur, &mut |i, p| progres(i, Some(p)));
            (faits, erreur, 0, Vec::new())
        }
        Sortie::Media(k) => {
            let lot = media::traiter_tout(&carte.chemins, k, valeur.unwrap_or(1), annule, progres);
            (videos, pistes, incompletes, gifs) = (lot.videos, lot.pistes, lot.incompletes, lot.gifs);
            (lot.faits, lot.erreur, 0, Vec::new())
        }
        // La carte de ffmpeg ne passe pas par ici (`fenetre::clavier::agir_carte`) : rien à convertir
        Sortie::Ffmpeg(_) | Sortie::Document(_) => (Vec::new(), None, 0, Vec::new()),
    };
    let annulee = annule.load(Ordering::SeqCst);
    let exclus: Vec<String> = plusieurs.iter().chain(&videos).chain(&pistes).chain(&incompletes).chain(&gifs).cloned().collect();
    let (a_jeter, gardes) = a_jeter(carte.jeter, annulee, &faits, &exclus, sortie_verifiee, crate::operations::support_externe);
    let (n, total) = (faits.len(), carte.chemins.len());
    let erreur = premiere_erreur.is_some();
    let mut message = match premiere_erreur {
        None => crees_en_clair(n),
        Some(e) if n == 0 => e,
        Some(e) => format!("{} SUR {total} · {e}", crees_en_clair(n)),
    };
    if fonds > 0 {
        message.push_str(" · TRANSPARENCE REMPLACÉE PAR UN FOND BLANC");
    }
    match plusieurs.len() {
        0 => {}
        1 => message.push_str(" · ORIGINAL CONSERVÉ : SEULE LA PREMIÈRE IMAGE A ÉTÉ CONVERTIE"),
        _ => message.push_str(" · ORIGINAUX CONSERVÉS : SEULE LA PREMIÈRE IMAGE DE CHACUN A ÉTÉ CONVERTIE"),
    }
    if carte.jeter && !annulee {
        match videos.len() {
            0 => {}
            1 => message.push_str(" · VIDÉO D'ORIGINE CONSERVÉE"),
            _ => message.push_str(" · VIDÉOS D'ORIGINE CONSERVÉES"),
        }
        match pistes.len() {
            0 => {}
            1 => message.push_str(" · ORIGINAL CONSERVÉ : PISTES, POCHETTE OU HDR NON RECOPIÉS"),
            _ => message.push_str(" · ORIGINAUX CONSERVÉS : PISTES, POCHETTE OU HDR NON RECOPIÉS"),
        }
    }
    // Dits même sans la case Corbeille : la sortie n'a pas tout, il ne faut pas jeter l'original à la main
    if !annulee && !incompletes.is_empty() {
        message.push_str(" · SORTIE PEUT-ÊTRE INCOMPLÈTE : GARDEZ L'ORIGINAL");
    }
    if !annulee && !gifs.is_empty() {
        message.push_str(" · GIF LIMITÉ À 60 S : GARDEZ L'ORIGINAL");
    }
    if carte.jeter && annulee {
        message.push_str(if total > 1 { " · ORIGINAUX CONSERVÉS" } else { " · ORIGINAL CONSERVÉ" });
    }
    if gardes > 0 {
        message.push_str(if gardes > 1 { " · ORIGINAUX CONSERVÉS : PAS DE CORBEILLE SUR CE SUPPORT" } else { " · ORIGINAL CONSERVÉ : PAS DE CORBEILLE SUR CE SUPPORT" });
    }
    FinConversion { crees: faits.into_iter().map(|(_, c)| c).collect(), a_jeter, message, erreur }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::UI::Input::KeyboardAndMouse::VIRTUAL_KEY;

    fn image(t: Traitement) -> Carte {
        Carte::nouvelle(Sortie::Image(t), vec![r"C:\a\photo.png".into()])
    }

    fn audio(rang: usize) -> Carte {
        Carte::nouvelle(Sortie::Audio(rang), vec![r"C:\a\son.wav".into(), r"C:\a\bruit.wav".into()])
    }

    fn t(c: &mut Carte, k: VIRTUAL_KEY) -> Effet {
        c.touche(k.0, false)
    }

    /// Qualité ou débit seulement quand l'encodeur le prend, liste fermée, défaut dans la liste
    /// Documents : ni réglage ni case Corbeille, et le lot ne demande jamais à jeter l'original, même case forcée
    #[test]
    fn carte_des_documents_garde_toujours_l_original() {
        use crate::documents::{Doc, TOUS};
        for d in TOUS {
            let mut c = Carte::nouvelle(Sortie::Document(d), vec![r"C:\x\a.csv".into()]);
            assert_eq!(c.elements(), [Element::Convertir, Element::Annuler], "{d:?}");
            assert_eq!(c.focus, Element::Convertir);
            assert_eq!(c.activer(Element::Corbeille), Effet::Rien);
            assert!(!c.jeter && !c.notes().is_empty());
            assert_eq!(c.titre(), format!("CONVERTIR EN {}", d.nom()));
        }
        let dossier = std::env::temp_dir().join(format!("ne-carte-doc-{}", std::process::id()));
        std::fs::create_dir_all(&dossier).unwrap();
        let source = dossier.join("a.csv");
        std::fs::write(&source, "a\n1\n").unwrap();
        let mut carte = Carte::nouvelle(Sortie::Document(Doc::CsvJson), vec![source.to_string_lossy().into_owned()]);
        carte.jeter = true;
        let fin = executer(&carte, &AtomicBool::new(false), &mut |_, _| {});
        assert_eq!((fin.message.as_str(), fin.erreur, fin.crees.len()), ("1 FICHIER CRÉÉ", false, 1));
        assert!(fin.a_jeter.is_empty() && source.exists());
        let _ = std::fs::remove_dir_all(&dossier);
    }

    #[test]
    fn valeurs_par_defaut_et_listes_fermees() {
        let rang_image = |nom: &str| crate::images::CANDIDATS.iter().position(|c| c.nom == nom).unwrap();
        for c in [image(Traitement::Jpg), image(Traitement::Vers(rang_image("HEIF"))), image(Traitement::Vers(rang_image("JXR")))] {
            assert_eq!(c.valeur(), Some(90), "{}", c.titre());
            assert_eq!(c.focus, Element::Reglage);
        }
        for nom in ["BMP", "GIF", "TIFF", "WEBP", "AVIF"] {
            assert_eq!(image(Traitement::Vers(rang_image(nom))).valeur(), None, "{nom}");
        }
        assert_eq!(image(Traitement::Png).valeur(), None);
        let rang_audio = |nom: &str| crate::audio::CANDIDATS.iter().position(|c| c.nom == nom).unwrap();
        for nom in ["MP3", "M4A (AAC)", "WMA"] {
            let c = audio(rang_audio(nom));
            assert_eq!(c.valeur(), Some(192), "{nom}");
            assert_eq!(c.texte_valeur(), "192 kb/s");
        }
        for nom in ["WAV", "FLAC"] {
            let c = audio(rang_audio(nom));
            assert_eq!(c.valeur(), None, "{nom} est sans perte");
            assert_eq!(c.focus, Element::Convertir);
            assert_eq!(c.elements(), [Element::Corbeille, Element::Convertir, Element::Annuler]);
        }
        for c in [image(Traitement::Jpg), audio(rang_audio("MP3")), audio(0)] {
            assert!(!c.jeter, "la case Corbeille doit être décochée");
            if let Some(r) = c.sortie.reglage() {
                assert!(r.valeurs.contains(&r.defaut) && r.valeurs.windows(2).all(|p| p[0] < p[1]));
            }
        }
        assert_eq!(audio(0).titre(), "CONVERTIR EN WAV");
        assert_eq!(audio(0).texte_fichiers(), "2 FICHIERS");
        assert_eq!(image(Traitement::Png).texte_fichiers(), "photo.png");
        assert!(audio(0).texte_corbeille().contains("LES ORIGINAUX"));
    }

    #[test]
    fn clavier_de_la_carte() {
        let mut c = image(Traitement::Jpg);
        // Gauche / droite restent dans la liste
        t(&mut c, VK_RIGHT);
        assert_eq!(c.valeur(), Some(95));
        t(&mut c, VK_RIGHT);
        assert_eq!(c.valeur(), Some(95), "borne haute");
        for _ in 0..9 {
            t(&mut c, VK_LEFT);
        }
        assert_eq!(c.valeur(), Some(40), "borne basse");
        // Espace parcourt la liste puis revient au début
        for _ in 0..QUALITES.len() {
            assert_eq!(t(&mut c, VK_SPACE), Effet::Rien);
        }
        assert_eq!(c.valeur(), Some(40));
        // Tab fait le tour, Maj+Tab remonte
        t(&mut c, VK_TAB);
        assert_eq!(c.focus, Element::Corbeille);
        t(&mut c, VK_SPACE);
        assert!(c.jeter);
        assert_eq!(t(&mut c, VK_RETURN), Effet::Lancer, "Entrée lance depuis la case");
        t(&mut c, VK_SPACE);
        assert!(!c.jeter);
        t(&mut c, VK_DOWN);
        assert_eq!(c.focus, Element::Convertir);
        assert_eq!(t(&mut c, VK_SPACE), Effet::Lancer);
        t(&mut c, VK_RIGHT);
        assert_eq!(c.focus, Element::Annuler);
        assert_eq!(t(&mut c, VK_RETURN), Effet::Fermer, "Entrée sur ANNULER annule");
        assert_eq!(t(&mut c, VK_SPACE), Effet::Fermer);
        t(&mut c, VK_LEFT);
        assert_eq!(c.focus, Element::Convertir);
        t(&mut c, VK_UP);
        t(&mut c, VK_UP);
        assert_eq!(c.focus, Element::Reglage);
        assert_eq!(c.touche(VK_TAB.0, true), Effet::Rien);
        assert_eq!(c.focus, Element::Annuler);
        assert_eq!(t(&mut c, VK_ESCAPE), Effet::Fermer);
        // Sans réglage, l'élément absent ne s'actionne pas
        let mut png = image(Traitement::Png);
        assert_eq!(png.activer(Element::Reglage), Effet::Rien);
        assert_eq!(png.focus, Element::Convertir);
    }

    #[test]
    fn corbeille_seulement_apres_succes_verifie() {
        let faits = vec![("a.png".to_string(), "a.jpg".to_string()), ("b.png".to_string(), "b.jpg".to_string())];
        let tout = |_: &str| true;
        let aucun = |_: &str| false;
        assert_eq!(a_jeter(false, false, &faits, &[], tout, aucun), (vec![], 0), "case décochée");
        assert_eq!(a_jeter(true, true, &faits, &[], tout, aucun), (vec![], 0), "lot annulé");
        assert_eq!(a_jeter(true, false, &faits, &[], aucun, aucun), (vec![], 0), "sortie absente ou vide");
        assert_eq!(a_jeter(true, false, &faits, &[], |c| c == "b.jpg", aucun).0, [("b.png".to_string(), "b.jpg".to_string())]);
        assert_eq!(a_jeter(true, false, &faits, &["a.png".to_string()], tout, aucun).0, [("b.png".to_string(), "b.jpg".to_string())], "plusieurs images");
        assert_eq!(a_jeter(true, false, &faits, &[], tout, tout), (vec![], 2), "pas de Corbeille sur ce support");
        assert_eq!(a_jeter(true, false, &[("a.jpg".into(), "A.JPG".into())], &[], tout, aucun), (vec![], 0), "jamais le fichier créé");
    }

    #[test]
    fn sortie_vide_ou_absente_refusee() {
        let d = std::env::temp_dir().join(format!("ne-carte-verif-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let (vide, plein) = (d.join("vide.jpg"), d.join("plein.jpg"));
        std::fs::write(&vide, b"").unwrap();
        std::fs::write(&plein, b"x").unwrap();
        assert!(!sortie_verifiee(vide.to_str().unwrap()));
        assert!(!sortie_verifiee(d.join("absent.jpg").to_str().unwrap()));
        assert!(!sortie_verifiee(d.to_str().unwrap()));
        assert!(sortie_verifiee(plein.to_str().unwrap()));
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Consentement de ffmpeg : ANNULER choisi d'avance, Entrée ou Espace sans rien toucher n'acceptent pas, et la carte
    /// dit le nom, la source, la taille, la licence et le dossier
    #[test]
    fn carte_ffmpeg_annuler_par_defaut() {
        for action in [crate::ffmpeg::Action::Telecharger, crate::ffmpeg::Action::Supprimer] {
            let mut c = Carte::nouvelle(Sortie::Ffmpeg(action), Vec::new());
            assert_eq!(c.focus, Element::Annuler);
            assert_eq!(c.elements(), [Element::Convertir, Element::Annuler]);
            assert_eq!(t(&mut c, VK_RETURN), Effet::Fermer);
            assert_eq!(t(&mut c, VK_SPACE), Effet::Fermer);
            assert_eq!(t(&mut c, VK_ESCAPE), Effet::Fermer);
            assert_eq!(c.activer(Element::Corbeille), Effet::Rien);
            // Il faut aller sur le bouton qui agit
            t(&mut c, VK_LEFT);
            assert_eq!(c.focus, Element::Convertir);
            assert_eq!(t(&mut c, VK_ESCAPE), Effet::Fermer, "Échap annule de partout");
            assert_eq!(t(&mut c, VK_RETURN), Effet::Lancer);
        }
        let c = Carte::nouvelle(Sortie::Ffmpeg(crate::ffmpeg::Action::Telecharger), Vec::new());
        assert_eq!((c.titre().as_str(), c.libelle_action()), ("TÉLÉCHARGER FFMPEG", "TÉLÉCHARGER"));
        let texte = c.lignes_consentement().join("\n");
        for attendu in ["ffmpeg 9.1 essentials", "github.com/GyanD", "gyan.dev", "114 Mo", "GPLv3", "outils"] {
            assert!(texte.contains(attendu), "{attendu} absent de :\n{texte}");
        }
        assert!(image(Traitement::Png).lignes_consentement().is_empty());
    }

    /// Cartes de ffmpeg : trois qualités nommées, pas de réglage sans perte, pas de case quand on tire le son d'une vidéo
    #[test]
    fn cartes_ffmpeg_de_conversion() {
        let carte = |rang, noms: &[&str]| Carte::nouvelle(Sortie::Media(rang), noms.iter().map(|n| format!(r"C:\a\{n}")).collect());
        let mut c = carte(media::MP4, &["f.mov"]);
        assert_eq!((c.titre().as_str(), c.texte_valeur().as_str(), c.focus), ("CONVERTIR EN MP4", "NORMALE", Element::Reglage));
        t(&mut c, VK_RIGHT);
        t(&mut c, VK_RIGHT);
        assert_eq!(c.texte_valeur(), "HAUTE");
        t(&mut c, VK_LEFT);
        t(&mut c, VK_LEFT);
        assert_eq!(c.texte_valeur(), "LÉGÈRE");
        assert!(!c.jeter && c.elements().contains(&Element::Corbeille));
        assert!(carte(media::GIF, &["f.mp4"]).notes().iter().any(|n| n.contains("60 PREMIÈRES SECONDES")));
        assert_eq!(c.notes().len(), 2);
        for rang in [media::FLAC, media::WAV] {
            assert_eq!(carte(rang, &["a.opus"]).valeur(), None);
        }
        let mut son = carte(media::MP3, &["f.mp4", "g.mkv"]);
        assert_eq!(son.titre(), "EXTRAIRE LE SON EN MP3");
        assert_eq!(son.elements(), [Element::Reglage, Element::Convertir, Element::Annuler]);
        assert_eq!(son.activer(Element::Corbeille), Effet::Rien);
        assert!(!son.jeter);
        assert_eq!(son.notes(), ["LA VIDÉO D'ORIGINE EST TOUJOURS GARDÉE"]);
        // Lot mêlé : la case reste, pour les fichiers audio seulement
        let mele = carte(media::MP3, &["f.mp4", "a.opus"]);
        assert_eq!(mele.titre(), "CONVERTIR EN MP3");
        assert!(mele.elements().contains(&Element::Corbeille) && mele.notes().len() == 2);
    }

    /// GIF de 1 × 1 pixel à `images` images
    fn gif(images: usize) -> Vec<u8> {
        let mut v = b"GIF89a\x01\x00\x01\x00\x80\x00\x00\x00\x00\x00\xff\xff\xff".to_vec();
        for _ in 0..images {
            v.extend_from_slice(&[0x2C, 0, 0, 0, 0, 1, 0, 1, 0, 0, 2, 2, 0x44, 1, 0]);
        }
        v.push(0x3B);
        v
    }

    /// Un GIF à deux images, case cochée : la conversion n'en garde qu'une, l'original ne part pas
    #[test]
    fn original_a_plusieurs_images_jamais_jete() {
        let d = std::env::temp_dir().join(format!("ne-carte-gif-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        for (images, nom) in [(1, "fixe.gif"), (2, "anime.gif")] {
            let source = d.join(nom);
            std::fs::write(&source, gif(images)).unwrap();
            let mut c = Carte::nouvelle(Sortie::Image(Traitement::Png), vec![source.to_str().unwrap().to_string()]);
            c.jeter = true;
            let fin = executer(&c, &AtomicBool::new(false), &mut |_, _| {});
            assert!(!fin.erreur && fin.crees.len() == 1, "{fin:?}");
            if images == 1 {
                assert_eq!(fin.a_jeter.len(), 1, "{fin:?}");
                assert_eq!(fin.message, "1 FICHIER CRÉÉ");
                // Sortie retirée entre la fin du lot et la mise à la Corbeille : l'original reste
                assert_eq!(encore_remplaces(&fin.a_jeter), [source.to_str().unwrap()]);
                std::fs::remove_file(&fin.crees[0]).unwrap();
                assert!(encore_remplaces(&fin.a_jeter).is_empty());
            } else {
                assert!(fin.a_jeter.is_empty(), "{fin:?}");
                assert_eq!(fin.message, "1 FICHIER CRÉÉ · ORIGINAL CONSERVÉ : SEULE LA PREMIÈRE IMAGE A ÉTÉ CONVERTIE");
            }
            assert!(source.exists());
        }
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Une conversion qui échoue, case cochée : rien à la Corbeille, l'original reste, message français
    #[test]
    fn echec_de_conversion_ne_jette_rien() {
        let d = std::env::temp_dir().join(format!("ne-carte-echec-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let faux = d.join("faux.png");
        std::fs::write(&faux, b"ceci n'est pas une image").unwrap();
        let mut c = Carte::nouvelle(Sortie::Image(Traitement::Jpg), vec![faux.to_str().unwrap().to_string()]);
        c.jeter = true;
        let mut rangs = Vec::new();
        let fin = executer(&c, &AtomicBool::new(false), &mut |i, p| rangs.push((i, p)));
        assert!(fin.erreur && fin.a_jeter.is_empty() && fin.crees.is_empty(), "{fin:?}");
        assert_eq!(fin.message, "FAUX.PNG : FORMAT NON PRIS EN CHARGE");
        assert_eq!(rangs, [(1, None)]);
        assert!(faux.exists());
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 1, "aucun fichier à moitié créé");
        // Annulé d'emblée : rien n'est commencé, les originaux restent
        let fin = executer(&c, &AtomicBool::new(true), &mut |_, _| {});
        assert!(fin.erreur && fin.a_jeter.is_empty() && fin.crees.is_empty());
        assert_eq!(fin.message, "ANNULÉE · ORIGINAL CONSERVÉ");
        let _ = std::fs::remove_dir_all(&d);
    }
}
