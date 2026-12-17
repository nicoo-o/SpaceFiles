// Conversions de documents (étape 17, C6) : PDF vers images (lecteur PDF de Windows), images vers PDF (petit écrivain
// PDF interne, JPEG produit par WIC), zip ou sélection vers 7z (`tar.exe` de Windows), CSV vers JSON, et texte, Markdown ou
// HTML vers PDF (impression par WebView2, dans `impression_pdf.rs`). Tout se fait hors du
// fil d'interface, à côté de l'original, qui est toujours gardé : jamais d'écrasement (« nom 2.ext »), et rien de partiel
// après un échec ou une annulation. La carte et les messages sont dans `carte_conversion.rs`.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use windows::core::{HSTRING, PCSTR, PCWSTR};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Doc {
    PdfPng,
    PdfJpg,
    ImagesPdf,
    SeptZ,
    CsvJson,
    /// Texte, Markdown ou HTML vers PDF
    TextePdf,
}

/// Pages d'un PDF converties au plus : au-delà on refuse, plutôt qu'un dossier incomplet
const PAGES_MAX: u32 = 500;
/// Résolution des images tirées d'un PDF, et des pages d'un PDF fait d'images
const PPP: f64 = 150.0;
/// Bornes d'une page rendue : une page géante ne doit pas épuiser la mémoire (`panic = "abort"`)
const COTE_MAX: f64 = 10_000.0;
const SURFACE_MAX: f64 = 40_000_000.0;
/// Images réunies au plus dans un PDF (limite des objets gardés, pas de la mémoire : le PDF est écrit image par image)
const IMAGES_MAX: usize = 2_000;
const CSV_MAX: u64 = 50 << 20;
const COLONNES_MAX: usize = 1_000;
const JSON_MAX: u64 = 500 << 20;
/// Texte ou Markdown imprimé au plus (5 Mo font déjà plus de mille pages)
const TEXTE_MAX: u64 = 5 << 20;
const HTML_MAX: u64 = 20 << 20;
/// Sous la limite de 32 767 caractères d'une ligne de commande Windows, chemin de tar compris
const LIGNE_MAX: usize = 30_000;
/// Un zip n'est extrait que s'il reste ensuite au moins cette place sur le disque
const MARGE_DISQUE: u64 = 1 << 30;
/// Plus grand décalage qu'une ligne `xref` de dix chiffres sait noter
const DECALAGE_MAX: u64 = 9_999_999_999;
/// Plus petit côté d'une page PDF, en points (limite des lecteurs)
const PAGE_MIN: f64 = 3.0;

pub(crate) const ANNULEE: &str = "ANNULÉE";

impl Doc {
    /// Nom du format produit
    pub fn nom(self) -> &'static str {
        match self {
            Doc::PdfPng => "PNG",
            Doc::PdfJpg => "JPG",
            Doc::ImagesPdf | Doc::TextePdf => "PDF",
            Doc::SeptZ => "7Z",
            Doc::CsvJson => "JSON",
        }
    }

    /// Cet élément choisi entre-t-il dans cette conversion ? `ext` sans point, casse indifférente
    pub fn accepte(self, ext: &str, dossier: bool) -> bool {
        match self {
            Doc::PdfPng | Doc::PdfJpg => !dossier && ext.eq_ignore_ascii_case("pdf"),
            Doc::ImagesPdf => !dossier && crate::images::est_image(ext),
            Doc::SeptZ => true,
            Doc::CsvJson => !dossier && ext.eq_ignore_ascii_case("csv"),
            Doc::TextePdf => !dossier && ["txt", "md", "html", "htm"].iter().any(|e| ext.eq_ignore_ascii_case(e)),
        }
    }

    /// La conversion a-t-elle un sens pour cette sélection (extension, dossier ?) ?
    pub fn possible(self, choix: &[(&str, bool)]) -> bool {
        match self {
            // Un seul 7z : il est déjà au format
            Doc::SeptZ => !choix.is_empty() && !matches!(choix, [(e, false)] if e.eq_ignore_ascii_case("7z")),
            _ => choix.iter().any(|(e, d)| self.accepte(e, *d)),
        }
    }

    /// Ce qu'il faut savoir avant de lancer (lignes de la carte)
    pub fn notes(self) -> Vec<&'static str> {
        match self {
            Doc::PdfPng | Doc::PdfJpg => vec!["150 PPP · TEXTE ET LIENS DEVIENNENT UNE IMAGE", "PLUSIEURS PAGES : UN DOSSIER (500 PAGES AU PLUS)"],
            Doc::ImagesPdf => vec!["UNE PAGE PAR IMAGE, DANS L'ORDRE AFFICHÉ", crate::carte_conversion::SANS_METADONNEES],
            Doc::SeptZ => vec!["LES ORIGINAUX SONT GARDÉS"],
            Doc::CsvJson => vec!["TOUTES LES VALEURS RESTENT DU TEXTE"],
            Doc::TextePdf => vec!["PAGES A4 · TEXTE ET MARKDOWN EN UTF-8", "HTML : SCRIPTS ET RÉSEAU COUPÉS"],
        }
    }
}

/// Toutes les conversions de documents, dans l'ordre du menu
pub const TOUS: [Doc; 6] = [Doc::PdfPng, Doc::PdfJpg, Doc::ImagesPdf, Doc::SeptZ, Doc::CsvJson, Doc::TextePdf];

/// Résultat d'un lot
#[derive(Debug, Default)]
pub struct Bilan {
    /// Fichiers ou dossiers créés (chemins complets)
    pub crees: Vec<String>,
    /// Première erreur, ou annulation
    pub erreur: Option<String>,
    /// Ce qu'il faut dire à la place du simple compte (nombre de pages…)
    pub detail: Option<String>,
    /// Ressources refusées aux pages HTML imprimées (hors de leur dossier, réseau, cadres…)
    pub ignorees: usize,
}

/// « 3 RESSOURCES IGNORÉES », à ajouter au compte rendu
pub fn ressources_ignorees(n: usize) -> String {
    format!("{n} {}", if n > 1 { "RESSOURCES IGNORÉES" } else { "RESSOURCE IGNORÉE" })
}

/// Convertit les éléments choisis. `progres` reçoit le rang (à partir de 1) de l'élément en cours et, s'il est connu, le
/// pourcentage de cet élément.
pub fn executer(doc: Doc, chemins: &[String], annule: &AtomicBool, progres: &mut dyn FnMut(usize, Option<u32>)) -> Bilan {
    let _com = crate::systeme::GardeCom::multifil();
    let mut bilan = Bilan::default();
    match doc {
        // Un résultat pour plusieurs sources : l'erreur nomme elle-même le fichier en cause
        Doc::ImagesPdf => un(&mut bilan, None, images_en_pdf(chemins, annule, progres)),
        Doc::SeptZ if !chemins.iter().all(|c| est_zip(c)) => {
            progres(1, None);
            un(&mut bilan, None, selection_en_7z(chemins, annule));
        }
        _ => {
            for (i, c) in chemins.iter().enumerate() {
                if annule.load(Ordering::SeqCst) {
                    bilan.erreur.get_or_insert_with(|| ANNULEE.to_string());
                    break;
                }
                progres(i + 1, None);
                let r = match doc {
                    Doc::PdfPng | Doc::PdfJpg => pdf_en_images(c, doc == Doc::PdfJpg, annule, &mut |p| progres(i + 1, Some(p))),
                    Doc::CsvJson => csv_en_json(c, annule).map(|cree| (cree, None::<String>)),
                    Doc::TextePdf => document_en_pdf(c, annule, &|| {}).map(|(cree, ignorees)| {
                        bilan.ignorees += ignorees;
                        let detail = format!("{} CRÉÉ", nom_de(&cree).to_uppercase());
                        (cree, Some(detail))
                    }),
                    _ => zip_en_7z(c, annule),
                };
                un(&mut bilan, Some(c), r);
            }
        }
    }
    // « X CRÉÉ » ou le nombre de pages ne décrit qu'un seul élément créé
    if bilan.crees.len() > 1 {
        bilan.detail = None;
    }
    bilan
}

/// Range le résultat d'une conversion ; l'erreur est journalisée et nomme le fichier
fn un(bilan: &mut Bilan, source: Option<&String>, r: Result<(String, Option<String>), String>) {
    match r {
        Ok((cree, detail)) => {
            bilan.crees.push(cree);
            bilan.detail = detail;
        }
        Err(e) if e == ANNULEE => {
            bilan.erreur = Some(e);
        }
        Err(e) => {
            let message = match source {
                Some(c) => format!("{} : {e}", nom_de(c).to_uppercase()),
                None => e,
            };
            crate::journal::ecrire(crate::journal::Niveau::Avert, "documents", &message);
            bilan.erreur.get_or_insert(message);
        }
    }
}

// ───────────────────────── Noms et fichiers ─────────────────────────

fn nom_de(chemin: &str) -> &str {
    chemin.rsplit('\\').next().unwrap_or(chemin)
}

/// (dossier, nom) ; la racine d'un disque garde sa barre (« C:\ »)
fn decouper(chemin: &str) -> Result<(String, &str), String> {
    let (d, n) = chemin.rsplit_once('\\').ok_or("CHEMIN INVALIDE")?;
    let d = if d.ends_with(':') { format!("{d}\\") } else { d.to_string() };
    Ok((d, n))
}

/// Base d'un nom de sortie : sans extension, sans point ni espace final (Windows les retirerait), jamais vide
fn base(nom: &str, dossier: bool) -> String {
    let tige = if dossier { nom } else { nom.rsplit_once('.').map_or(nom, |(t, _)| t) };
    let tige = tige.trim_end_matches([' ', '.']);
    if tige.is_empty() { "document".to_string() } else { tige.to_string() }
}

fn erreur_io(e: &std::io::Error) -> String {
    crate::operations::message_io(e)
}

fn large(p: &Path) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    p.as_os_str().encode_wide().chain([0]).collect()
}

/// Donne à `source` (fichier ou dossier complet) le nom « base.ext » ou « base 2.ext » de `dossier`, sans jamais remplacer.
/// `MoveFileExW` sans drapeau et non `fs::rename`, qui peut prendre la place d'un fichier ou d'un dossier vide existant.
fn renommer_sans_ecraser(source: &Path, dossier: &str, base: &str, ext: &str) -> Result<String, String> {
    use windows::Win32::Storage::FileSystem::{MoveFileExW, MOVE_FILE_FLAGS};
    let mut k = 1u32;
    let mut essais = 0;
    loop {
        let numero = if k == 1 { String::new() } else { format!(" {k}") };
        let point = if ext.is_empty() { "" } else { "." };
        let cible = crate::dossier::joindre(dossier, &format!("{base}{numero}{point}{ext}"));
        let (de, vers) = (large(source), large(Path::new(&cible)));
        // SAFETY: deux chaînes terminées par zéro, vivantes pendant l'appel
        match unsafe { MoveFileExW(PCWSTR(de.as_ptr()), PCWSTR(vers.as_ptr()), MOVE_FILE_FLAGS(0)) } {
            Ok(()) => return Ok(cible),
            // `symlink_metadata` : un lien cassé occupe aussi le nom
            Err(_) if std::fs::symlink_metadata(&cible).is_ok() && k < 10_000 => k += 1,
            // Un antivirus ou l'indexation tient parfois un fichier tout juste écrit : le dossier ne se renomme pas aussitôt
            Err(_) if essais < 5 => {
                essais += 1;
                std::thread::sleep(std::time::Duration::from_millis(200));
            }
            Err(_) => return Err("ÉCRITURE IMPOSSIBLE · VÉRIFIEZ LES DROITS DU DOSSIER ET RÉESSAYEZ".to_string()),
        }
    }
}

/// Dossier de travail neuf à côté de la sortie, retiré avec son contenu quelle que soit la fin
struct Temporaire(PathBuf);

impl Temporaire {
    fn creer(dossier: &str) -> Result<Temporaire, String> {
        let p = Path::new(dossier).join(crate::media_ffmpeg::nom_partiel());
        std::fs::create_dir(&p).map_err(|e| erreur_io(&e))?;
        Ok(Temporaire(p))
    }
}

impl Drop for Temporaire {
    fn drop(&mut self) {
        // Renommé : il n'y a plus rien à retirer
        if !self.0.exists() {
            return;
        }
        if std::fs::remove_dir_all(&self.0).is_ok() {
            return;
        }
        // Un zip peut donner des fichiers en lecture seule
        lever_lecture_seule(&self.0, 0);
        // Le moteur d'impression lâche parfois son fichier un instant après sa fermeture
        for essai in 0..10 {
            match std::fs::remove_dir_all(&self.0) {
                Ok(()) => return,
                Err(e) if essai == 9 => crate::journal::ecrire(crate::journal::Niveau::Avert, "documents", &format!("dossier temporaire non retiré : {}", erreur_io(&e))),
                Err(_) => std::thread::sleep(std::time::Duration::from_millis(100)),
            }
        }
    }
}

/// Un fichier à plusieurs noms partage ses droits avec eux ; dans le doute (illisible), oui
fn plusieurs_liens(chemin: &Path) -> bool {
    use std::os::windows::io::AsRawHandle;
    use windows::Win32::Storage::FileSystem::{GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION};
    let Ok(f) = std::fs::File::open(chemin) else { return true };
    let mut infos = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: handle ouvert tant que `f` vit ; `infos` est un tampon local de la bonne taille
    unsafe { GetFileInformationByHandle(windows::Win32::Foundation::HANDLE(f.as_raw_handle()), &mut infos) }.is_err() || infos.nNumberOfLinks > 1
}

/// Seulement dans notre dossier temporaire ; les liens ne sont pas suivis, la profondeur est bornée comme à l'inventaire
fn lever_lecture_seule(dossier: &Path, profondeur: u32) {
    if profondeur > 100 {
        return;
    }
    let Ok(liste) = std::fs::read_dir(dossier) else { return };
    for e in liste.flatten() {
        let Ok(m) = e.metadata() else { continue };
        if m.file_type().is_symlink() {
            continue;
        }
        let mut droits = m.permissions();
        if droits.readonly() && (m.is_dir() || !plusieurs_liens(&e.path())) {
            #[allow(clippy::permissions_set_readonly_false)]
            droits.set_readonly(false);
            let _ = std::fs::set_permissions(e.path(), droits);
        }
        if m.is_dir() {
            lever_lecture_seule(&e.path(), profondeur + 1);
        }
    }
}

// ───────────────────────── PDF vers images ─────────────────────────

/// Taille en pixels d'une page de `l`×`h` DIP (96 ppp) rendue à 150 ppp, réduite si elle dépasse les bornes
fn taille_rendue(l: f64, h: f64) -> Option<(u32, u32)> {
    if !(l.is_finite() && h.is_finite() && l > 0.0 && h > 0.0) {
        return None;
    }
    let (l, h) = (l * PPP / 96.0, h * PPP / 96.0);
    let k = 1f64.min(COTE_MAX / l.max(h)).min((SURFACE_MAX / (l * h)).sqrt());
    Some((((l * k).round() as u32).max(1), ((h * k).round() as u32).max(1)))
}

fn erreur_pdf(e: &windows::core::Error) -> String {
    // ERROR_WRONG_PASSWORD : le lecteur de Windows refuse d'ouvrir un PDF chiffré sans son mot de passe
    if e.code().0 as u32 == 0x8007_052B {
        "PDF PROTÉGÉ PAR MOT DE PASSE · RETIREZ LA PROTECTION PUIS RÉESSAYEZ".to_string()
    } else {
        "PDF ILLISIBLE · VÉRIFIEZ LE FICHIER".to_string()
    }
}

fn ouvrir_pdf(chemin: &str) -> Result<windows::Data::Pdf::PdfDocument, String> {
    use windows::Data::Pdf::PdfDocument;
    use windows::Storage::StorageFile;
    let ouvrir = || -> windows::core::Result<PdfDocument> {
        let fichier = StorageFile::GetFileFromPathAsync(&HSTRING::from(chemin))?.get()?;
        PdfDocument::LoadFromFileAsync(&fichier)?.get()
    };
    ouvrir().map_err(|e| erreur_pdf(&e))
}

/// Le lecteur PDF de Windows multiplie la taille demandée par l'échelle d'affichage (1,4 à 140 %, essai du 12/12) : on la
/// mesure sur un rendu PNG de 1 000 pixels demandés, pour obtenir 150 ppp quel que soit l'écran
fn echelle(doc: &windows::Data::Pdf::PdfDocument) -> windows::core::Result<f64> {
    let png = rendre_en(doc, 0, (1000, 1000), false)?;
    // Largeur dans l'en-tête IHDR
    let largeur = png.get(16..20).and_then(|o| o.try_into().ok()).map(u32::from_be_bytes).filter(|&l| l > 0).ok_or_else(windows::core::Error::empty)?;
    Ok(f64::from(largeur) / 1000.0)
}

/// La page `n` (à partir de 0) à 150 ppp, en PNG ou en JPEG
fn rendre(doc: &windows::Data::Pdf::PdfDocument, n: u32, echelle: f64, jpg: bool) -> windows::core::Result<Vec<u8>> {
    let taille = doc.GetPage(n)?.Size()?;
    let (l, h) = taille_rendue(f64::from(taille.Width), f64::from(taille.Height)).ok_or_else(windows::core::Error::empty)?;
    let demande = |x: u32| ((f64::from(x) / echelle).round() as u32).max(1);
    rendre_en(doc, n, (demande(l), demande(h)), jpg)
}

/// La page `n` à la taille demandée au lecteur de Windows
fn rendre_en(doc: &windows::Data::Pdf::PdfDocument, n: u32, (l, h): (u32, u32), jpg: bool) -> windows::core::Result<Vec<u8>> {
    use windows::Data::Pdf::PdfPageRenderOptions;
    use windows::Graphics::Imaging::BitmapEncoder;
    use windows::Storage::Streams::{DataReader, InMemoryRandomAccessStream};
    let page = doc.GetPage(n)?;
    let options = PdfPageRenderOptions::new()?;
    options.SetDestinationWidth(l)?;
    options.SetDestinationHeight(h)?;
    if jpg {
        options.SetBitmapEncoderId(BitmapEncoder::JpegEncoderId()?)?;
    }
    let flux = InMemoryRandomAccessStream::new()?;
    page.RenderWithOptionsToStreamAsync(&flux, &options)?.get()?;
    let octets = u32::try_from(flux.Size()?).map_err(|_| windows::core::Error::empty())?;
    let lecteur = DataReader::CreateDataReader(&flux.GetInputStreamAt(0)?)?;
    if lecteur.LoadAsync(octets)?.get()? != octets {
        return Err(windows::core::Error::empty());
    }
    let mut v = vec![0u8; octets as usize];
    lecteur.ReadBytes(&mut v)?;
    Ok(v)
}

/// « nom.png » pour une page, sinon le dossier « nom » avec « page 001.png »…
fn pdf_en_images(chemin: &str, jpg: bool, annule: &AtomicBool, progres: &mut dyn FnMut(u32)) -> Result<(String, Option<String>), String> {
    let (dossier, nom) = decouper(chemin)?;
    let doc = ouvrir_pdf(chemin)?;
    if doc.IsPasswordProtected().unwrap_or(false) {
        return Err("PDF PROTÉGÉ PAR MOT DE PASSE · RETIREZ LA PROTECTION PUIS RÉESSAYEZ".to_string());
    }
    let pages = doc.PageCount().map_err(|e| erreur_pdf(&e))?;
    if pages == 0 {
        return Err("PDF SANS PAGE · VÉRIFIEZ LE FICHIER".to_string());
    }
    if pages > PAGES_MAX {
        return Err(format!("PDF DE {pages} PAGES · {PAGES_MAX} AU PLUS · DÉCOUPEZ-LE D'ABORD"));
    }
    let ext = if jpg { "jpg" } else { "png" };
    let base = base(nom, false);
    let echelle = echelle(&doc).map_err(|_| "PAGE 1 ILLISIBLE · VÉRIFIEZ LE FICHIER".to_string())?;
    let une_page = |n: u32| rendre(&doc, n, echelle, jpg).map_err(|_| format!("PAGE {} ILLISIBLE · VÉRIFIEZ LE FICHIER", n + 1));
    if pages == 1 {
        let octets = une_page(0)?;
        if annule.load(Ordering::SeqCst) {
            return Err(ANNULEE.to_string());
        }
        return crate::images::ecrire_nouveau(&dossier, &base, ext, &octets).map(|c| (c, None)).map_err(|e| erreur_io(&e));
    }
    // Les pages vont dans un dossier provisoire : il ne prend son nom que complet
    let temporaire = Temporaire::creer(&dossier)?;
    let dans = temporaire.0.to_string_lossy().into_owned();
    for n in 0..pages {
        if annule.load(Ordering::SeqCst) {
            return Err(ANNULEE.to_string());
        }
        progres(n * 100 / pages);
        let octets = une_page(n)?;
        crate::images::ecrire_nouveau(&dans, &format!("page {:03}", n + 1), ext, &octets).map_err(|e| erreur_io(&e))?;
    }
    let cree = renommer_sans_ecraser(&temporaire.0, &dossier, &base, "")?;
    let detail = format!("{pages} PAGES DANS LE DOSSIER {}", nom_de(&cree).to_uppercase());
    Ok((cree, Some(detail)))
}

// ───────────────────────── Images vers PDF ─────────────────────────

/// Écrivain PDF minimal : objets numérotés d'avance, position de chacun notée pour la table `xref`
struct Pdf<W: Write> {
    sortie: W,
    ecrits: u64,
    /// Position de l'objet de rang `i + 1`
    positions: Vec<u64>,
}

impl<W: Write> Pdf<W> {
    fn nouveau(sortie: W, objets: usize) -> std::io::Result<Self> {
        let mut p = Pdf { sortie, ecrits: 0, positions: vec![0; objets] };
        // La ligne d'octets hauts signale un fichier binaire aux outils de transfert
        p.ecrire(b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n")?;
        Ok(p)
    }

    fn ecrire(&mut self, octets: &[u8]) -> std::io::Result<()> {
        self.sortie.write_all(octets)?;
        self.ecrits += octets.len() as u64;
        Ok(())
    }

    /// Objet `rang` : un dictionnaire et, pour un flux, ses octets
    fn objet(&mut self, rang: usize, dictionnaire: &str, flux: Option<&[u8]>) -> std::io::Result<()> {
        self.positions[rang - 1] = self.ecrits;
        self.ecrire(format!("{rang} 0 obj\n{dictionnaire}\n").as_bytes())?;
        if let Some(f) = flux {
            self.ecrire(b"stream\n")?;
            self.ecrire(f)?;
            self.ecrire(b"\nendstream\n")?;
        }
        self.ecrire(b"endobj\n")
    }

    /// Au-delà, la table `xref` ne saurait plus noter les positions
    fn trop_gros(&self) -> bool {
        self.ecrits > DECALAGE_MAX
    }

    /// Table des positions (20 octets par ligne) et fin de fichier ; l'objet 1 est le catalogue
    fn terminer(mut self) -> std::io::Result<W> {
        let xref = self.ecrits;
        let n = self.positions.len() + 1;
        self.ecrire(format!("xref\n0 {n}\n0000000000 65535 f \n").as_bytes())?;
        for p in std::mem::take(&mut self.positions) {
            self.ecrire(format!("{p:010} 00000 n \n").as_bytes())?;
        }
        self.ecrire(format!("trailer\n<< /Size {n} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n").as_bytes())?;
        self.sortie.flush()?;
        Ok(self.sortie)
    }
}

/// Une page par image, à sa taille à 150 ppp (14 400 points au plus, limite des lecteurs PDF). Nom : la première image.
fn images_en_pdf(chemins: &[String], annule: &AtomicBool, progres: &mut dyn FnMut(usize, Option<u32>)) -> Result<(String, Option<String>), String> {
    let premier = chemins.first().ok_or("AUCUNE IMAGE")?;
    let (dossier, nom) = decouper(premier)?;
    let n = chemins.len();
    if n > IMAGES_MAX {
        return Err(format!("{n} IMAGES · {IMAGES_MAX} AU PLUS PAR PDF · CHOISISSEZ-EN MOINS"));
    }
    let fichier = crate::images::NouveauFichier::creer(&dossier, &base(nom, false), "pdf").map_err(|e| erreur_io(&e))?;
    // Objets : 1 catalogue, 2 liste des pages, puis pour chaque image la page, son dessin et l'image
    let mut pdf = Pdf::nouveau(std::io::BufWriter::new(fichier), 2 + 3 * n).map_err(|e| erreur_io(&e))?;
    let pages: Vec<String> = (0..n).map(|i| format!("{} 0 R", 3 + 3 * i)).collect();
    pdf.objet(1, "<< /Type /Catalog /Pages 2 0 R >>", None).map_err(|e| erreur_io(&e))?;
    pdf.objet(2, &format!("<< /Type /Pages /Kids [{}] /Count {n} >>", pages.join(" ")), None).map_err(|e| erreur_io(&e))?;
    for (i, c) in chemins.iter().enumerate() {
        if annule.load(Ordering::SeqCst) {
            return Err(ANNULEE.to_string());
        }
        progres(i + 1, None);
        let (jpeg, l, h) = crate::images::jpeg_en_memoire(c).map_err(|e| format!("{} : {e}", nom_de(c).to_uppercase()))?;
        let points = 72.0 / PPP;
        let (mut lp, mut hp) = (f64::from(l) * points, f64::from(h) * points);
        let k = 1f64.min(14_400.0 / lp.max(hp));
        (lp, hp) = ((lp * k).max(PAGE_MIN), (hp * k).max(PAGE_MIN));
        let (page, dessin, image) = (3 + 3 * i, 4 + 3 * i, 5 + 3 * i);
        let commandes = format!("q {lp:.2} 0 0 {hp:.2} 0 0 cm /Im Do Q");
        let ecrire = |pdf: &mut Pdf<_>| -> std::io::Result<()> {
            pdf.objet(page, &format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {lp:.2} {hp:.2}] /Resources << /XObject << /Im {image} 0 R >> >> /Contents {dessin} 0 R >>"), None)?;
            pdf.objet(dessin, &format!("<< /Length {} >>", commandes.len()), Some(commandes.as_bytes()))?;
            let dictionnaire = format!("<< /Type /XObject /Subtype /Image /Width {l} /Height {h} /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /DCTDecode /Length {} >>", jpeg.len());
            pdf.objet(image, &dictionnaire, Some(&jpeg))
        };
        ecrire(&mut pdf).map_err(|e| erreur_io(&e))?;
        if pdf.trop_gros() {
            return Err("PDF TROP GROS · CHOISISSEZ MOINS D'IMAGES".to_string());
        }
    }
    let tampon = pdf.terminer().map_err(|e| erreur_io(&e))?;
    let fichier = tampon.into_inner().map_err(|e| erreur_io(e.error()))?;
    let cree = fichier.garder().map_err(|e| erreur_io(&e))?;
    let detail = format!("{} CRÉÉ · {n} PAGE{}", nom_de(&cree).to_uppercase(), if n > 1 { "S" } else { "" });
    Ok((cree, Some(detail)))
}

// ───────────────────────── Texte, Markdown, HTML vers PDF ─────────────────────────

/// Texte d'un fichier en UTF-8 (BOM retiré), borné : tout autre encodage est refusé avec un message
fn lire_utf8(chemin: &str) -> Result<String, String> {
    const PAS_UTF8: &str = "TEXTE PAS EN UTF-8 · RÉENREGISTREZ-LE EN UTF-8 PUIS RÉESSAYEZ";
    let mut octets = Vec::new();
    std::fs::File::open(chemin).map_err(|e| erreur_io(&e))?.take(TEXTE_MAX + 1).read_to_end(&mut octets).map_err(|e| erreur_io(&e))?;
    if octets.len() as u64 > TEXTE_MAX {
        return Err(format!("TEXTE DE PLUS DE {} Mo · DÉCOUPEZ-LE D'ABORD", TEXTE_MAX >> 20));
    }
    let mut texte = String::from_utf8(octets).map_err(|_| PAS_UTF8.to_string())?;
    if texte.starts_with('\u{feff}') {
        texte.drain(..3);
    }
    // De l'UTF-16 sans marque passe pour de l'UTF-8, plein de zéros
    if texte.contains('\0') {
        return Err(PAS_UTF8.to_string());
    }
    Ok(texte)
}

/// « nom.pdf » à côté de l'original. `PrintToPdf` écrase : il imprime dans un dossier provisoire neuf, puis le PDF complet
/// prend un nom libre. La page fabriquée pour le texte et le Markdown vit dans le dossier temporaire de Windows (un dossier
/// d'origine sur le réseau serait refusé au moteur). Rend aussi le nombre de ressources refusées ; `lancee` : voir
/// `impression_pdf::imprimer`.
fn document_en_pdf(chemin: &str, annule: &AtomicBool, lancee: &(dyn Fn() + Sync)) -> Result<(String, usize), String> {
    let (dossier, nom) = decouper(chemin)?;
    let ext = nom.rsplit_once('.').map_or(String::new(), |(_, e)| e.to_ascii_lowercase());
    let page;
    let source = if ext == "txt" || ext == "md" {
        let texte = lire_utf8(chemin)?;
        let html = if ext == "md" { crate::impression_pdf::page_markdown(nom, &texte) } else { crate::impression_pdf::page_texte(nom, &texte) };
        page = Temporaire::creer(&std::env::temp_dir().to_string_lossy())?;
        let fichier = page.0.join("page.html");
        std::fs::write(&fichier, html).map_err(|e| erreur_io(&e))?;
        fichier
    } else {
        if crate::webvue::chemin_reseau(chemin) {
            return Err("PAGE SUR LE RÉSEAU · COPIEZ-LA SUR CE PC PUIS RÉESSAYEZ".to_string());
        }
        if std::fs::metadata(chemin).map_err(|e| erreur_io(&e))?.len() > HTML_MAX {
            return Err(format!("PAGE HTML DE PLUS DE {} Mo · ALLÉGEZ-LA D'ABORD", HTML_MAX >> 20));
        }
        PathBuf::from(chemin)
    };
    let temporaire = Temporaire::creer(&dossier)?;
    let sortie = temporaire.0.join("sortie.pdf");
    let refusees = crate::impression_pdf::imprimer(&source, &sortie, annule, crate::impression_pdf::DELAI, lancee)?;
    if annule.load(Ordering::SeqCst) {
        return Err(ANNULEE.to_string());
    }
    let cree = renommer_sans_ecraser(&sortie, &dossier, &base(nom, false), "pdf")?;
    Ok((cree, refusees.len()))
}

// ───────────────────────── 7z ─────────────────────────

fn est_zip(chemin: &str) -> bool {
    nom_de(chemin).rsplit_once('.').is_some_and(|(_, e)| e.eq_ignore_ascii_case("zip")) && Path::new(chemin).is_file()
}

/// `tar.exe` lit ses arguments et écrit ses listes dans la page de codes ANSI du système : hors d'elle, il perd le fichier ou
/// s'arrête brutalement (essai du 12/12 sur bsdtar 3.8.9, noms japonais)
fn lisible_par_tar(nom: &str) -> bool {
    use windows::Win32::Foundation::BOOL;
    use windows::Win32::Globalization::{GetACP, WideCharToMultiByte, CP_ACP, WC_NO_BEST_FIT_CHARS};
    // SAFETY: lecture d'un réglage du système
    if nom.is_ascii() || unsafe { GetACP() } == 65001 {
        return true;
    }
    let w: Vec<u16> = nom.encode_utf16().collect();
    let mut remplace = BOOL(0);
    // SAFETY: sans tampon de sortie, l'appel ne fait que compter ; `remplace` vit pendant l'appel
    let n = unsafe { WideCharToMultiByte(CP_ACP, WC_NO_BEST_FIT_CHARS, &w, None, PCSTR::null(), Some(&mut remplace)) };
    n > 0 && !remplace.as_bool()
}

/// Parcourt `chemin` (sans suivre les liens) : refuse ce que `tar` ne saurait pas reprendre, compte les fichiers
fn inventorier(chemin: &Path, profondeur: u32, fichiers: &mut usize, annule: &AtomicBool) -> Result<(), String> {
    if annule.load(Ordering::SeqCst) {
        return Err(ANNULEE.to_string());
    }
    let nom = chemin.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    if !lisible_par_tar(&nom) {
        return Err(format!("NOM NON PRIS EN CHARGE PAR 7Z · RENOMMEZ « {} »", nom.to_uppercase()));
    }
    let m = std::fs::symlink_metadata(chemin).map_err(|e| erreur_io(&e))?;
    if m.file_type().is_symlink() {
        return Err(format!("LIEN OU JONCTION NON PRIS EN CHARGE · RETIREZ « {} »", nom.to_uppercase()));
    }
    if !m.is_dir() {
        *fichiers += 1;
        return Ok(());
    }
    if profondeur > 100 {
        return Err("DOSSIERS TROP PROFONDS · COMPRESSEZ UN SOUS-DOSSIER".to_string());
    }
    for e in std::fs::read_dir(chemin).map_err(|e| erreur_io(&e))? {
        inventorier(&e.map_err(|e| erreur_io(&e))?.path(), profondeur + 1, fichiers, annule)?;
    }
    Ok(())
}

/// Lance `tar.exe` (chemin absolu, jamais le PATH) dans `ou`, sans fenêtre ; l'annulation l'arrête, la mort de l'application
/// aussi (objet Job)
fn tar(ou: &Path, args: &[&str], annule: &AtomicBool) -> Result<std::process::Output, String> {
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};
    const IMPOSSIBLE: &str = "TAR.EXE DE WINDOWS NE DÉMARRE PAS · RÉESSAYEZ";
    let racine = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".to_string());
    let mut enfant = Command::new(format!(r"{racine}\System32\tar.exe"))
        .creation_flags(crate::outils::SANS_CONSOLE)
        .current_dir(ou)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|_| IMPOSSIBLE.to_string())?;
    let _job = crate::media_ffmpeg::Job::rattacher(&enfant).ok();
    // Les deux sorties sont vidées pendant l'attente : un tube plein bloquerait tar
    let lire = |flux: Option<Box<dyn Read + Send>>| {
        std::thread::Builder::new().spawn(move || {
            let mut v = Vec::new();
            if let Some(mut f) = flux {
                let _ = f.read_to_end(&mut v);
            }
            v
        })
    };
    let sortie = lire(enfant.stdout.take().map(|f| Box::new(f) as Box<dyn Read + Send>));
    let erreurs = lire(enfant.stderr.take().map(|f| Box::new(f) as Box<dyn Read + Send>));
    let arreter = |enfant: &mut std::process::Child| {
        let _ = enfant.kill();
        let _ = enfant.wait();
    };
    let (Ok(sortie), Ok(erreurs)) = (sortie, erreurs) else {
        arreter(&mut enfant);
        return Err(IMPOSSIBLE.to_string());
    };
    let status = loop {
        if annule.load(Ordering::SeqCst) {
            arreter(&mut enfant);
            return Err(ANNULEE.to_string());
        }
        match enfant.try_wait() {
            Ok(Some(s)) => break s,
            Ok(None) => std::thread::sleep(std::time::Duration::from_millis(50)),
            Err(_) => {
                arreter(&mut enfant);
                return Err(IMPOSSIBLE.to_string());
            }
        }
    };
    Ok(std::process::Output { status, stdout: sortie.join().unwrap_or_default(), stderr: erreurs.join().unwrap_or_default() })
}

/// Cause reconnue dans ce que dit `tar`, en français ; jamais le texte brut (il va au journal)
fn echec_tar(erreurs: &[u8], sinon: &str) -> String {
    let e = crate::archive::depuis_ansi(erreurs);
    crate::journal::ecrire(crate::journal::Niveau::Avert, "documents", &format!("tar : {}", e.lines().next().unwrap_or("")));
    if e.contains("passphrase") {
        "ZIP PROTÉGÉ PAR MOT DE PASSE · EXTRAYEZ-LE D'ABORD".to_string()
    } else if e.contains("No space") || e.contains("Write failed") {
        "DISQUE PLEIN OU ÉCRITURE REFUSÉE · LIBÉREZ DE LA PLACE ET RÉESSAYEZ".to_string()
    } else if e.contains("Permission denied") {
        "ACCÈS REFUSÉ · VÉRIFIEZ LES DROITS ET FERMEZ LES FICHIERS OUVERTS".to_string()
    } else {
        sinon.to_string()
    }
}

/// Arguments de création : un nom en « - » est protégé par « -- », un nom en « @ » (que tar lirait comme une archive à
/// reprendre) par « ./ »
fn arguments_7z(sortie: &str, noms: &[String]) -> Vec<String> {
    let mut v: Vec<String> = ["--format=7zip", "-cf", sortie, "--"].map(String::from).to_vec();
    v.extend(noms.iter().map(|n| if n.starts_with('@') { format!("./{n}") } else { n.clone() }));
    v
}

fn trop_long(args: &[String]) -> bool {
    args.iter().map(|a| a.encode_utf16().count() + 3).sum::<usize>() > LIGNE_MAX
}

fn creer_7z(ou: &Path, args: &[String], annule: &AtomicBool) -> Result<(), String> {
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let r = tar(ou, &args, annule)?;
    if r.status.success() {
        Ok(())
    } else {
        Err(echec_tar(&r.stderr, "COMPRESSION 7Z IMPOSSIBLE · VÉRIFIEZ LES FICHIERS OU OUVREZ LE JOURNAL"))
    }
}

/// Fichier provisoire retiré à la fin, sauf s'il a changé de nom
struct Partiel(PathBuf);

impl Drop for Partiel {
    fn drop(&mut self) {
        if self.0.exists() {
            let _ = std::fs::remove_file(&self.0);
        }
    }
}

fn selection_en_7z(chemins: &[String], annule: &AtomicBool) -> Result<(String, Option<String>), String> {
    let premier = chemins.first().ok_or("RIEN N'EST CHOISI")?;
    let (dossier, nom) = decouper(premier)?;
    let mut noms = Vec::with_capacity(chemins.len());
    let mut fichiers = 0;
    for c in chemins {
        let (d, n) = decouper(c)?;
        if !d.eq_ignore_ascii_case(&dossier) {
            return Err("CHOISISSEZ DES ÉLÉMENTS D'UN SEUL DOSSIER".to_string());
        }
        inventorier(Path::new(c), 0, &mut fichiers, annule)?;
        noms.push(n.to_string());
    }
    let base_sortie = if chemins.len() == 1 {
        base(nom, Path::new(premier).is_dir())
    } else {
        // La racine d'un disque n'a pas de nom utilisable
        let d = nom_de(dossier.trim_end_matches('\\'));
        if d.ends_with(':') { "archive".to_string() } else { d.to_string() }
    };
    let provisoire = crate::media_ffmpeg::nom_partiel();
    let args = arguments_7z(&provisoire, &noms);
    if trop_long(&args) {
        return Err("TROP D'ÉLÉMENTS CHOISIS · METTEZ-LES DANS UN DOSSIER ET RÉESSAYEZ".to_string());
    }
    let partiel = Partiel(Path::new(&dossier).join(&provisoire));
    creer_7z(Path::new(&dossier), &args, annule)?;
    let cree = renommer_sans_ecraser(&partiel.0, &dossier, &base_sortie, "7z")?;
    let detail = format!("{} CRÉÉ", nom_de(&cree).to_uppercase());
    Ok((cree, Some(detail)))
}

/// Une entrée de zip qui sortirait du dossier d'extraction, ou que Windows prendrait pour autre chose qu'un fichier
fn entree_refusee(entree: &str) -> bool {
    let e = entree.replace('\\', "/");
    e.starts_with('/') || e.split('/').any(|p| p == "..") || e.contains('?') || crate::archive::nom_dangereux(&e)
}

/// Somme des tailles annoncées par `tar -tvf` (cinquième colonne) ; `None` si une ligne ne se lit pas
fn taille_extraite(liste: &[u8]) -> Option<u64> {
    liste.split(|&o| o == b'\n').filter(|l| !l.trim_ascii().is_empty()).try_fold(0u64, |total, l| {
        let colonne = l.split(u8::is_ascii_whitespace).filter(|c| !c.is_empty()).nth(4)?;
        Some(total.saturating_add(std::str::from_utf8(colonne).ok()?.parse().ok()?))
    })
}

/// L'extraction laisse-t-elle la marge sur le disque ?
fn tient(taille: u64, libre: u64) -> bool {
    taille <= libre.saturating_sub(MARGE_DISQUE)
}

/// Second nom du zip, que `tar` sait lire : lien physique, sinon copie. Jamais de lien vers un zip en lecture seule : ses
/// droits sont partagés, et les lever pour retirer le lien modifierait l'original
fn relier(zip: &Path, relais: &Path) -> std::io::Result<()> {
    if !std::fs::metadata(zip)?.permissions().readonly() && std::fs::hard_link(zip, relais).is_ok() {
        return Ok(());
    }
    std::fs::copy(zip, relais)?;
    let mut droits = std::fs::metadata(relais)?.permissions();
    if droits.readonly() {
        #[allow(clippy::permissions_set_readonly_false)]
        droits.set_readonly(false);
        std::fs::set_permissions(relais, droits)?;
    }
    Ok(())
}

/// Extrait le zip dans un dossier temporaire à côté de la sortie, puis le recompresse. Le temporaire part dans tous les cas.
fn zip_en_7z(chemin: &str, annule: &AtomicBool) -> Result<(String, Option<String>), String> {
    const ILLISIBLE: &str = "ZIP ILLISIBLE OU NOMS NON PRIS EN CHARGE · EXTRAYEZ-LE D'ABORD";
    let (dossier, nom) = decouper(chemin)?;
    let temporaire = Temporaire::creer(&dossier)?;
    let provisoire = temporaire.0.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    // Un nom hors de la page ANSI : tar lit une seconde entrée au nom simple, retirée dès qu'il n'en a plus besoin
    let mut relais = None;
    let source = if lisible_par_tar(nom) {
        format!("./{nom}")
    } else {
        let second = temporaire.0.join("entree.zip");
        relier(Path::new(chemin), &second).map_err(|e| erreur_io(&e))?;
        relais = Some(Partiel(second));
        format!("{provisoire}/entree.zip")
    };
    let ou = Path::new(&dossier);

    // Tout est vérifié avant d'extraire quoi que ce soit
    let liste = tar(ou, &["-tf", &source], annule)?;
    if !liste.status.success() {
        return Err(echec_tar(&liste.stderr, ILLISIBLE));
    }
    let liste = crate::archive::depuis_ansi(&liste.stdout);
    if liste.lines().any(entree_refusee) {
        return Err("ZIP REFUSÉ · IL CONTIENT UN CHEMIN ABSOLU, « .. » OU UN NOM INTERDIT".to_string());
    }
    let attendus = liste.lines().filter(|l| !l.ends_with('/')).count();
    let details = tar(ou, &["-tvf", &source], annule)?;
    if !details.status.success() {
        return Err(echec_tar(&details.stderr, ILLISIBLE));
    }
    if details.stdout.split(|&o| o == b'\n').any(|l| matches!(l.first(), Some(b'l' | b'h'))) {
        return Err("ZIP REFUSÉ · IL CONTIENT DES LIENS".to_string());
    }
    let taille = taille_extraite(&details.stdout).ok_or(ILLISIBLE)?;
    let (libre, _) = crate::sante::disque::espace_libre(&dossier).ok_or("ESPACE LIBRE INCONNU · VÉRIFIEZ LE DISQUE ET RÉESSAYEZ")?;
    if !tient(taille, libre) {
        return Err("ZIP TROP GROS UNE FOIS EXTRAIT · LIBÉREZ DE LA PLACE ET RÉESSAYEZ".to_string());
    }

    let contenu = temporaire.0.join("contenu");
    std::fs::create_dir(&contenu).map_err(|e| erreur_io(&e))?;
    // Le mot de passe factice empêche tar d'en demander un (personne ne pourrait le taper) : un zip chiffré échoue
    let vers = format!("{provisoire}/contenu");
    let r = tar(ou, &["--passphrase", "spacefiles-sans-mot-de-passe", "-xf", &source, "-C", &vers], annule);
    drop(relais);
    let r = r?;
    if !r.status.success() {
        return Err(echec_tar(&r.stderr, ILLISIBLE));
    }
    let mut obtenus = 0;
    let mut noms = Vec::new();
    for e in std::fs::read_dir(&contenu).map_err(|e| erreur_io(&e))? {
        let e = e.map_err(|e| erreur_io(&e))?;
        inventorier(&e.path(), 0, &mut obtenus, annule)?;
        noms.push(e.file_name().to_string_lossy().into_owned());
    }
    // Deux entrées de même nom (ou ne différant que par la casse) s'écraseraient sans bruit
    if obtenus != attendus {
        return Err("ZIP REFUSÉ · DES NOMS SONT EN DOUBLE, UN FICHIER SERAIT PERDU".to_string());
    }
    if noms.is_empty() {
        return Err("ZIP VIDE · RIEN À CONVERTIR".to_string());
    }
    let mut args = arguments_7z("../sortie.7z", &noms);
    if trop_long(&args) {
        args = arguments_7z("../sortie.7z", &[".".to_string()]);
    }
    creer_7z(&contenu, &args, annule)?;
    let cree = renommer_sans_ecraser(&temporaire.0.join("sortie.7z"), &dossier, &base(nom, false), "7z")?;
    let detail = format!("{} CRÉÉ", nom_de(&cree).to_uppercase());
    Ok((cree, Some(detail)))
}

// ───────────────────────── CSV vers JSON ─────────────────────────

/// Séparateur de la première ligne : « ; » s'il y est plus souvent que « , » (hors guillemets)
fn separateur(texte: &str) -> char {
    let (mut virgules, mut points, mut dans) = (0, 0, false);
    for c in texte.chars() {
        match c {
            '"' => dans = !dans,
            ',' if !dans => virgules += 1,
            ';' if !dans => points += 1,
            '\r' | '\n' if !dans => break,
            _ => {}
        }
    }
    if points > virgules { ';' } else { ',' }
}

/// Enregistrements RFC 4180, un à un (un gros fichier ne devient pas des millions de chaînes en mémoire)
struct Csv<'a> {
    car: std::iter::Peekable<std::str::Chars<'a>>,
    sep: char,
    ligne: usize,
}

impl Csv<'_> {
    /// `Ok(None)` : fin du fichier. Les lignes entièrement vides sont sautées.
    fn suivant(&mut self) -> Result<Option<Vec<String>>, String> {
        while matches!(self.car.peek(), Some('\r' | '\n')) {
            self.fin_de_ligne();
        }
        if self.car.peek().is_none() {
            return Ok(None);
        }
        let mut champs = Vec::new();
        loop {
            let mut champ = String::new();
            if self.car.next_if_eq(&'"').is_some() {
                let debut = self.ligne;
                loop {
                    match self.car.next() {
                        None => return Err(format!("CSV MAL FORMÉ · GUILLEMET NON FERMÉ À LA LIGNE {debut}")),
                        // Guillemet doublé : un guillemet ; seul : fin du champ
                        Some('"') => {
                            if self.car.next_if_eq(&'"').is_none() {
                                break;
                            }
                            champ.push('"');
                        }
                        Some(c) => {
                            self.ligne += usize::from(c == '\n');
                            champ.push(c);
                        }
                    }
                }
                if !matches!(self.car.peek(), None | Some('\r' | '\n')) && self.car.peek() != Some(&self.sep) {
                    return Err(format!("CSV MAL FORMÉ · GUILLEMET MAL PLACÉ À LA LIGNE {}", self.ligne));
                }
            } else {
                while let Some(c) = self.car.next_if(|&c| c != self.sep && c != '\r' && c != '\n') {
                    champ.push(c);
                }
            }
            champs.push(champ);
            if champs.len() > COLONNES_MAX {
                return Err(format!("CSV DE PLUS DE {COLONNES_MAX} COLONNES · VÉRIFIEZ LE SÉPARATEUR"));
            }
            if self.car.next_if_eq(&self.sep).is_none() {
                self.fin_de_ligne();
                return Ok(Some(champs));
            }
        }
    }

    /// CR LF, LF ou CR seul
    fn fin_de_ligne(&mut self) {
        let cr = self.car.next_if_eq(&'\r').is_some();
        if self.car.next_if_eq(&'\n').is_some() || cr {
            self.ligne += 1;
        }
    }
}

fn chaine_json(s: &str, o: &mut String) {
    o.push('"');
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            '\t' => o.push_str("\\t"),
            c if c < ' ' => o.push_str(&format!("\\u{:04x}", c as u32)),
            c => o.push(c),
        }
    }
    o.push('"');
}

/// Nom de colonne unique : vide devient « colonne N », répété devient « nom 2 »
fn nom_colonne(brut: &str, rang: usize, pris: &mut std::collections::HashSet<String>) -> String {
    let souche = if brut.is_empty() { format!("colonne {}", rang + 1) } else { brut.to_string() };
    let mut nom = souche.clone();
    let mut k = 2;
    while !pris.insert(nom.clone()) {
        nom = format!("{souche} {k}");
        k += 1;
    }
    nom
}

/// N27 : les `max` premiers enregistrements (aperçu en tableau) ; vrai si la lecture s'est arrêtée sur une faute
pub(crate) fn enregistrements(texte: &str, max: usize) -> (Vec<Vec<String>>, bool) {
    let mut csv = Csv { car: texte.chars().peekable(), sep: separateur(texte), ligne: 1 };
    let mut v = Vec::new();
    while v.len() < max {
        match csv.suivant() {
            Ok(Some(l)) => v.push(l),
            Ok(None) => break,
            Err(_) => return (v, true),
        }
    }
    (v, false)
}

/// Écrit un tableau d'objets (la première ligne donne les clés) ; toutes les valeurs restent des chaînes
fn ecrire_json(texte: &str, sortie: &mut dyn Write, annule: &AtomicBool) -> Result<usize, String> {
    let mut csv = Csv { car: texte.chars().peekable(), sep: separateur(texte), ligne: 1 };
    let entetes = csv.suivant()?.ok_or("CSV VIDE · RIEN À CONVERTIR")?;
    let mut pris = std::collections::HashSet::new();
    let mut cles: Vec<String> = entetes.iter().enumerate().map(|(i, e)| nom_colonne(e, i, &mut pris)).collect();
    let (mut n, mut ecrits, mut objet) = (0usize, 0u64, String::new());
    sortie.write_all(b"[").map_err(|e| erreur_io(&e))?;
    while let Some(champs) = csv.suivant()? {
        if annule.load(Ordering::SeqCst) {
            return Err(ANNULEE.to_string());
        }
        // Une ligne plus longue que l'en-tête : ses valeurs sont gardées sous de nouvelles clés
        while cles.len() < champs.len() {
            let rang = cles.len();
            cles.push(nom_colonne("", rang, &mut pris));
        }
        objet.clear();
        objet.push_str(if n == 0 { "\n  {" } else { ",\n  {" });
        for (i, cle) in cles.iter().enumerate().take(entetes.len().max(champs.len())) {
            if i > 0 {
                objet.push_str(", ");
            }
            chaine_json(cle, &mut objet);
            objet.push_str(": ");
            chaine_json(champs.get(i).map_or("", String::as_str), &mut objet);
        }
        objet.push('}');
        ecrits += objet.len() as u64;
        if ecrits > JSON_MAX {
            return Err("JSON TROP GROS · DÉCOUPEZ LE CSV".to_string());
        }
        sortie.write_all(objet.as_bytes()).map_err(|e| erreur_io(&e))?;
        n += 1;
    }
    sortie.write_all(if n == 0 { b"]\n" } else { b"\n]\n" }).map_err(|e| erreur_io(&e))?;
    Ok(n)
}

fn csv_en_json(chemin: &str, annule: &AtomicBool) -> Result<String, String> {
    const PAS_UTF8: &str = "CSV PAS EN UTF-8 · RÉENREGISTREZ-LE EN UTF-8 PUIS RÉESSAYEZ";
    let (dossier, nom) = decouper(chemin)?;
    let mut octets = Vec::new();
    std::fs::File::open(chemin).map_err(|e| erreur_io(&e))?.take(CSV_MAX + 1).read_to_end(&mut octets).map_err(|e| erreur_io(&e))?;
    if octets.len() as u64 > CSV_MAX {
        return Err(format!("CSV DE PLUS DE {} Mo · DÉCOUPEZ-LE D'ABORD", CSV_MAX >> 20));
    }
    let texte = String::from_utf8(octets).map_err(|_| PAS_UTF8.to_string())?;
    let texte = texte.strip_prefix('\u{feff}').unwrap_or(&texte);
    // De l'UTF-16 sans marque passe pour de l'UTF-8, plein de zéros
    if texte.contains('\0') {
        return Err(PAS_UTF8.to_string());
    }
    let fichier = crate::images::NouveauFichier::creer(&dossier, &base(nom, false), "json").map_err(|e| erreur_io(&e))?;
    let mut tampon = std::io::BufWriter::new(fichier);
    ecrire_json(texte, &mut tampon, annule)?;
    tampon.into_inner().map_err(|e| erreur_io(e.error()))?.garder().map_err(|e| erreur_io(&e))
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::Graphics::Imaging::*;
    use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};

    /// Dossier d'essai neuf, retiré à la fin ; son nom a un espace et un accent
    struct Essai(PathBuf);
    impl Essai {
        fn nouveau(nom: &str) -> Essai {
            let p = std::env::temp_dir().join(format!("ne-doc é {}-{nom}", std::process::id()));
            let _ = std::fs::remove_dir_all(&p);
            std::fs::create_dir_all(&p).unwrap();
            Essai(p)
        }
        fn chemin(&self, nom: &str) -> String {
            self.0.join(nom).to_string_lossy().into_owned()
        }
        fn fichier(&self, nom: &str, contenu: &[u8]) -> String {
            let p = self.0.join(nom);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(&p, contenu).unwrap();
            self.chemin(nom)
        }
        /// Noms présents, triés
        fn noms(&self) -> Vec<String> {
            let mut v: Vec<String> = std::fs::read_dir(&self.0).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
            v.sort();
            v
        }
    }
    impl Drop for Essai {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn lancer(doc: Doc, chemins: &[String]) -> Bilan {
        executer(doc, chemins, &AtomicBool::new(false), &mut |_, _| {})
    }

    /// BMP 24 bits uni de `l`×`h` (tout décodeur WIC le lit), couleur bleu, vert, rouge
    fn bmp(l: u32, h: u32, bvr: [u8; 3]) -> Vec<u8> {
        let ligne = (l as usize * 3).div_ceil(4) * 4;
        let mut v = b"BM".to_vec();
        for x in [54 + (ligne * h as usize) as u32, 0, 54, 40, l, h] {
            v.extend_from_slice(&x.to_le_bytes());
        }
        v.extend_from_slice(&[1, 0, 24, 0]);
        v.extend_from_slice(&[0; 24]);
        for _ in 0..h {
            let mut r: Vec<u8> = (0..l).flat_map(|_| bvr).collect();
            r.resize(ligne, 0);
            v.extend(r);
        }
        v
    }

    /// (largeur, hauteur) et pixel central (bleu, vert, rouge) d'une image, lue par WIC
    fn relire(chemin: &str) -> (u32, u32, [u8; 3]) {
        let _com = crate::systeme::GardeCom::multifil();
        // SAFETY: interfaces WIC locales à ce fil, COM initialisé ; `px` fait exactement `l * h * 4` octets
        unsafe {
            let usine: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).unwrap();
            let d = usine.CreateDecoderFromFilename(&HSTRING::from(chemin), None, windows::Win32::Foundation::GENERIC_READ, WICDecodeMetadataCacheOnDemand).unwrap();
            let c = usine.CreateFormatConverter().unwrap();
            c.Initialize(&d.GetFrame(0).unwrap(), &GUID_WICPixelFormat32bppBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom).unwrap();
            let (mut l, mut h) = (0, 0);
            c.GetSize(&mut l, &mut h).unwrap();
            let mut px = vec![0u8; (l * h * 4) as usize];
            c.CopyPixels(std::ptr::null(), l * 4, &mut px).unwrap();
            let i = ((h / 2 * l + l / 2) * 4) as usize;
            (l, h, [px[i], px[i + 1], px[i + 2]])
        }
    }

    fn proche(a: [u8; 3], b: [u8; 3]) -> bool {
        a.iter().zip(b).all(|(&x, y)| x.abs_diff(y) <= 6)
    }

    /// Deux images réunies en PDF : relu par le lecteur de Windows, table `xref` exacte, ordre gardé
    #[test]
    fn images_en_pdf_relu_par_windows() {
        let d = Essai::nouveau("pdf");
        let rouge = d.fichier("-rouge @.bmp", &bmp(300, 150, [0, 0, 200]));
        let bleu = d.fichier("bleu.bmp", &bmp(150, 300, [200, 0, 0]));
        let deja = d.fichier("-rouge @.pdf", b"a garder");
        let b = lancer(Doc::ImagesPdf, &[rouge.clone(), bleu]);
        assert_eq!(b.erreur, None);
        let cree = d.chemin("-rouge @ 2.pdf");
        assert_eq!(b.crees, std::slice::from_ref(&cree));
        assert_eq!(std::fs::read(deja).unwrap(), b"a garder", "rien n'est écrasé");

        let octets = std::fs::read(&cree).unwrap();
        let texte = String::from_utf8_lossy(&octets);
        let fin: usize = texte.rsplit("startxref\n").next().unwrap().split('\n').next().unwrap().parse().unwrap();
        assert!(octets[fin..].starts_with(b"xref\n0 9\n"), "startxref");
        let lignes = &octets[fin + b"xref\n0 9\n".len()..];
        for rang in 1..9usize {
            let position: usize = std::str::from_utf8(&lignes[rang * 20..rang * 20 + 10]).unwrap().parse().unwrap();
            assert!(octets[position..].starts_with(format!("{rang} 0 obj\n").as_bytes()), "objet {rang}");
        }
        {
            let _com = crate::systeme::GardeCom::multifil();
            assert_eq!(ouvrir_pdf(&cree).unwrap().PageCount().unwrap(), 2);
        }

        // PDF vers PNG sur ce même fichier : deux pages, donc un dossier ; 150 ppp redonnent la taille des images
        let b = lancer(Doc::PdfPng, std::slice::from_ref(&cree));
        assert_eq!(b.erreur, None);
        let dossier = d.chemin("-rouge @ 2");
        assert_eq!(b.crees, std::slice::from_ref(&dossier));
        assert_eq!(b.detail.as_deref(), Some("2 PAGES DANS LE DOSSIER -ROUGE @ 2"));
        let (l, h, c) = relire(&format!("{dossier}\\page 001.png"));
        assert!((l, h) == (300, 150) && proche(c, [0, 0, 200]), "{l}x{h} {c:?}");
        let (l, h, c) = relire(&format!("{dossier}\\page 002.png"));
        assert!((l, h) == (150, 300) && proche(c, [200, 0, 0]), "{l}x{h} {c:?}");
        // Une seconde fois : « nom 2 », et la première reste
        let b = lancer(Doc::PdfJpg, std::slice::from_ref(&cree));
        assert_eq!(b.crees, [d.chemin("-rouge @ 2 2")]);
        assert!(std::fs::read(d.chemin("-rouge @ 2 2\\page 001.jpg")).unwrap().starts_with(&[0xFF, 0xD8]));
        assert!(!d.noms().iter().any(|n| n.ends_with(".partiel")), "{:?}", d.noms());
    }

    #[test]
    fn pdf_d_une_page_puis_illisible_protege_et_annule() {
        let d = Essai::nouveau("pdf1");
        let image = d.fichier("seule.bmp", &bmp(96, 96, [10, 120, 10]));
        lancer(Doc::ImagesPdf, std::slice::from_ref(&image));
        let pdf = d.chemin("seule.pdf");
        let b = lancer(Doc::PdfJpg, std::slice::from_ref(&pdf));
        assert_eq!((b.erreur, b.crees), (None, vec![d.chemin("seule.jpg")]));
        // À un pixel près : la taille demandée au lecteur est entière avant d'être multipliée par l'échelle d'affichage
        let largeur = relire(&d.chemin("seule.jpg")).0;
        assert!(largeur.abs_diff(96) <= 1, "{largeur}");

        let casse = d.fichier("casse.pdf", b"%PDF-1.4\nrien");
        // Dictionnaire de chiffrement aux clés quelconques : aucun mot de passe vide ne l'ouvre
        let zeros = "00".repeat(32);
        let chiffre = String::from_utf8_lossy(&std::fs::read(&pdf).unwrap()).replace("/Root 1 0 R", &format!("/Root 1 0 R /ID [<{zeros}><{zeros}>] /Encrypt << /Filter /Standard /V 1 /R 2 /P -4 /O <{zeros}> /U <{zeros}> >>"));
        let chiffre = d.fichier("secret.pdf", chiffre.as_bytes());
        let avant = d.noms();
        for f in [casse, chiffre] {
            let b = lancer(Doc::PdfPng, std::slice::from_ref(&f));
            let e = b.erreur.unwrap();
            assert!(b.crees.is_empty() && e.contains("PDF "), "{e}");
        }
        // Annulation avant de commencer, puis au milieu d'un PDF de plusieurs pages : rien ne reste
        let b = executer(Doc::PdfPng, std::slice::from_ref(&pdf), &AtomicBool::new(true), &mut |_, _| {});
        assert_eq!((b.erreur.as_deref(), b.crees.len()), (Some(ANNULEE), 0));
        assert_eq!(d.noms(), avant);
        lancer(Doc::ImagesPdf, &[image.clone(), image.clone(), image.clone()]);
        let avant = d.noms();
        let annule = AtomicBool::new(false);
        let b = executer(Doc::PdfPng, &[d.chemin("seule 2.pdf")], &annule, &mut |_, p| annule.store(p.is_some_and(|p| p > 0), Ordering::SeqCst));
        assert_eq!((b.erreur.as_deref(), b.crees.len()), (Some(ANNULEE), 0));
        assert_eq!(d.noms(), avant);
    }

    #[test]
    fn images_en_pdf_rien_apres_echec_ou_annulation() {
        let d = Essai::nouveau("pdf2");
        let bonne = d.fichier("a.bmp", &bmp(20, 20, [1, 2, 3]));
        let fausse = d.fichier("b.png", b"pas une image");
        let b = lancer(Doc::ImagesPdf, &[bonne.clone(), fausse]);
        assert!(b.erreur.unwrap().contains("B.PNG"));
        assert_eq!(d.noms(), ["a.bmp", "b.png"]);
        let annule = AtomicBool::new(false);
        let b = executer(Doc::ImagesPdf, &[bonne.clone(), bonne], &annule, &mut |i, _| annule.store(i == 1, Ordering::SeqCst));
        assert_eq!(b.erreur.as_deref(), Some(ANNULEE));
        assert_eq!(d.noms(), ["a.bmp", "b.png"]);
    }

    #[test]
    fn pages_bornees() {
        assert_eq!(taille_rendue(96.0, 192.0), Some((150, 300)));
        let (l, h) = taille_rendue(1e7, 1e7).unwrap();
        assert!(u64::from(l) * u64::from(h) <= 40_100_000 && l <= 10_000);
        let (l, h) = taille_rendue(1e7, 10.0).unwrap();
        assert!(l <= 10_000 && h >= 1);
        assert_eq!(taille_rendue(0.0, 10.0), None);
        assert_eq!(taille_rendue(f64::NAN, 10.0), None);
    }

    /// Liste d'une archive par `tar -tf`, sans les dossiers
    fn contenu(archive: &str) -> Vec<String> {
        let (d, n) = decouper(archive).unwrap();
        // Nom relatif : le dossier d'essai porte un accent
        let r = tar(Path::new(&d), &["-tf", n], &AtomicBool::new(false)).unwrap();
        assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
        let mut v: Vec<String> = crate::archive::depuis_ansi(&r.stdout).lines().filter(|l| !l.ends_with('/')).map(str::to_string).collect();
        v.sort();
        v
    }

    #[test]
    fn selection_en_7z_noms_hostiles() {
        let d = Essai::nouveau("sel");
        let noms = ["-x.txt", "@liste.txt", "été [1] & co.txt", "--format=zip", "sous dossier"];
        let chemins: Vec<String> = noms
            .iter()
            .map(|n| if *n == "sous dossier" { d.fichier("sous dossier\\z.txt", b"z"); d.chemin(n) } else { d.fichier(n, n.as_bytes()) })
            .collect();
        let b = lancer(Doc::SeptZ, &chemins);
        assert_eq!(b.erreur, None);
        let cree = b.crees[0].clone();
        assert_eq!(cree, d.chemin(&format!("ne-doc é {}-sel.7z", std::process::id())), "nom du dossier");
        assert!(std::fs::read(&cree).unwrap().starts_with(&[0x37, 0x7A, 0xBC, 0xAF, 0x27, 0x1C]));
        assert_eq!(contenu(&cree), ["--format=zip", "-x.txt", "./@liste.txt", "sous dossier/z.txt", "été [1] & co.txt"]);
        // Un seul fichier : son nom ; existant : « nom 2 »
        let b = lancer(Doc::SeptZ, std::slice::from_ref(&chemins[0]));
        assert_eq!(b.crees, [d.chemin("-x.7z")]);
        let b = lancer(Doc::SeptZ, std::slice::from_ref(&chemins[0]));
        assert_eq!(b.crees, [d.chemin("-x 2.7z")]);
        assert!(!d.noms().iter().any(|n| n.ends_with(".partiel")), "{:?}", d.noms());
    }

    #[test]
    fn selection_en_7z_refus_et_annulation() {
        let d = Essai::nouveau("refus");
        let a = d.fichier("a.txt", &vec![7u8; 200_000]);
        let japonais = d.fichier("dossier\\\u{65E5}\u{672C}.txt", b"x");
        // Page ANSI occidentale : le nom japonais est refusé avant de lancer tar (en UTF-8 système, il passe)
        if !lisible_par_tar(nom_de(&japonais)) {
            let b = lancer(Doc::SeptZ, &[d.chemin("dossier")]);
            assert!(b.erreur.unwrap().contains("RENOMMEZ"));
            assert_eq!(d.noms(), ["a.txt", "dossier"]);
        }
        // Annulation pendant que tar tourne : ni archive ni fichier provisoire
        let annule = AtomicBool::new(false);
        let b = executer(Doc::SeptZ, &[a], &annule, &mut |_, _| annule.store(true, Ordering::SeqCst));
        assert_eq!(b.erreur.as_deref(), Some(ANNULEE));
        assert!(b.crees.is_empty());
        let r = tar(&d.0, &arguments_7z("y.7z", &["a.txt".into()]).iter().map(String::as_str).collect::<Vec<_>>(), &annule);
        assert_eq!(r.err().as_deref(), Some(ANNULEE));
        let _ = std::fs::remove_file(d.chemin("y.7z"));
        assert_eq!(d.noms(), ["a.txt", "dossier"]);
    }

    /// Zip « stocké » écrit à la main : permet des noms qu'aucun outil honnête n'écrirait
    fn zip(entrees: &[(&str, &[u8])]) -> Vec<u8> {
        fn crc(d: &[u8]) -> u32 {
            !d.iter().fold(!0u32, |mut c, &o| {
                c ^= u32::from(o);
                for _ in 0..8 {
                    c = (c >> 1) ^ (0xEDB8_8320 & 0u32.wrapping_sub(c & 1));
                }
                c
            })
        }
        let (mut corps, mut central) = (Vec::new(), Vec::new());
        for (nom, d) in entrees {
            let debut = corps.len() as u32;
            // Version 2.0, drapeau « noms en UTF-8 », aucune compression, date fixe
            let mut commun = vec![20, 0, 0, 8, 0, 0, 0, 0, 0x21, 0];
            for x in [crc(d), d.len() as u32, d.len() as u32] {
                commun.extend_from_slice(&x.to_le_bytes());
            }
            commun.extend_from_slice(&(nom.len() as u16).to_le_bytes());
            commun.extend_from_slice(&[0, 0]);
            corps.extend_from_slice(b"PK\x03\x04");
            corps.extend_from_slice(&commun);
            corps.extend_from_slice(nom.as_bytes());
            corps.extend_from_slice(d);
            central.extend_from_slice(b"PK\x01\x02\x14\x00");
            central.extend_from_slice(&commun);
            central.extend_from_slice(&[0; 10]);
            central.extend_from_slice(&debut.to_le_bytes());
            central.extend_from_slice(nom.as_bytes());
        }
        let debut = corps.len() as u32;
        let n = entrees.len() as u16;
        corps.extend_from_slice(&central);
        corps.extend_from_slice(b"PK\x05\x06\0\0\0\0");
        corps.extend_from_slice(&n.to_le_bytes());
        corps.extend_from_slice(&n.to_le_bytes());
        corps.extend_from_slice(&(central.len() as u32).to_le_bytes());
        corps.extend_from_slice(&debut.to_le_bytes());
        corps.extend_from_slice(&[0, 0]);
        corps
    }

    #[test]
    fn zip_en_7z_et_zips_refuses() {
        let d = Essai::nouveau("zip");
        let bon = d.fichier("-mon archive.zip", &zip(&[("-a.txt", b"a"), ("@b.txt", b"b"), ("s/c.txt", b"c")]));
        let b = lancer(Doc::SeptZ, std::slice::from_ref(&bon));
        assert_eq!(b.erreur, None);
        assert_eq!(b.crees, [d.chemin("-mon archive.7z")]);
        assert_eq!(contenu(&b.crees[0]), ["-a.txt", "./@b.txt", "s/c.txt"]);
        assert_eq!(d.noms(), ["-mon archive.7z", "-mon archive.zip"], "temporaire retiré, zip gardé");

        // Nom du zip hors de la page ANSI : lu par une seconde entrée au nom simple
        let japonais = d.fichier("\u{65E5}.zip", &zip(&[("a.txt", b"a")]));
        let b = lancer(Doc::SeptZ, std::slice::from_ref(&japonais));
        assert_eq!((b.erreur, b.crees), (None, vec![d.chemin("\u{65E5}.7z")]));

        for (nom, entrees) in [
            ("remonte.zip", vec![("ok.txt", &b"o"[..]), ("../evasion.txt", b"x")]),
            ("absolu.zip", vec![("/evasion.txt", b"x")]),
            ("lecteur.zip", vec![("C:/evasion.txt", b"x")]),
            ("reserve.zip", vec![("CON", b"x")]),
            ("double.zip", vec![("a.txt", b"1"), ("A.TXT", b"2")]),
            ("vide.zip", vec![]),
        ] {
            let f = d.fichier(nom, &zip(&entrees));
            let avant = d.noms();
            let b = lancer(Doc::SeptZ, std::slice::from_ref(&f));
            assert!(b.crees.is_empty() && b.erreur.is_some(), "{nom} : {:?}", b.crees);
            assert_eq!(d.noms(), avant, "{nom} : rien de créé");
        }
        assert!(!d.0.parent().unwrap().join("evasion.txt").exists());
        let casse = d.fichier("casse.zip", b"PK\x03\x04 pas un zip");
        let avant = d.noms();
        assert!(lancer(Doc::SeptZ, &[casse]).erreur.is_some());
        let annule = AtomicBool::new(false);
        let b = executer(Doc::SeptZ, &[bon], &annule, &mut |_, _| annule.store(true, Ordering::SeqCst));
        assert_eq!(b.erreur.as_deref(), Some(ANNULEE));
        assert_eq!(d.noms(), avant);
    }

    fn json(csv: &str) -> Result<String, String> {
        let mut v = Vec::new();
        ecrire_json(csv, &mut v, &AtomicBool::new(false))?;
        Ok(String::from_utf8(v).unwrap())
    }

    /// Page d'au moins 3 pt ; image de plus de 65 535 px refusée en clair ; `xref` borné à dix chiffres
    #[test]
    fn pdf_bornes_de_page_de_cote_et_de_position() {
        let d = Essai::nouveau("bornes");
        let point = d.fichier("point.bmp", &bmp(1, 1, [0, 0, 0]));
        assert_eq!(lancer(Doc::ImagesPdf, &[point]).erreur, None);
        let pdf = std::fs::read(d.chemin("point.pdf")).unwrap();
        assert!(String::from_utf8_lossy(&pdf).contains("/MediaBox [0 0 3.00 3.00]"));
        let long = d.fichier("long.bmp", &bmp(65_536, 1, [0, 0, 0]));
        let b = lancer(Doc::ImagesPdf, &[long]);
        assert_eq!((b.erreur.as_deref(), b.crees.len()), (Some("LONG.BMP : IMAGE DE PLUS DE 65 535 PX DE CÔTÉ · RÉDUISEZ-LA D'ABORD"), 0));
        let mut p = Pdf::nouveau(Vec::new(), 1).unwrap();
        p.ecrits = DECALAGE_MAX;
        assert!(!p.trop_gros());
        p.ecrits += 1;
        assert!(p.trop_gros());
    }

    #[test]
    fn taille_d_un_zip_et_place_sur_le_disque() {
        let liste = b"-rw-rw-r--  0 0      0           5 Jan 01  1980 a b.txt\r\ndrwxrwxr-x  0 0      0           0 Jan 01  1980 d/\r\n-rw-rw-r--  0 1000   1000 4294967296 janv. 1  1980 gros\n";
        assert_eq!(taille_extraite(liste), Some(4_294_967_301));
        assert_eq!(taille_extraite(b"ligne inattendue"), None);
        assert!(tient(1, MARGE_DISQUE + 1));
        assert!(!tient(2, MARGE_DISQUE + 1) && !tient(1, 0));
    }

    /// Zip en lecture seule au nom que `tar` ne lit pas : converti, ses droits intacts, et aucun second nom ne reste
    #[test]
    fn zip_en_lecture_seule_garde_ses_droits() {
        let d = Essai::nouveau("lecture-seule");
        let source = d.fichier("\u{65e5}\u{672c}.zip", &zip(&[("a.txt", b"bonjour")]));
        let mut droits = std::fs::metadata(&source).unwrap().permissions();
        droits.set_readonly(true);
        std::fs::set_permissions(&source, droits).unwrap();
        let b = lancer(Doc::SeptZ, std::slice::from_ref(&source));
        assert_eq!(b.erreur, None);
        let mut droits = std::fs::metadata(&source).unwrap().permissions();
        assert!(droits.readonly(), "l'original a perdu sa lecture seule");
        assert!(!d.noms().iter().any(|n| n.ends_with(".partiel")), "{:?}", d.noms());
        droits.set_readonly(false);
        std::fs::set_permissions(&source, droits).unwrap();
    }

    #[test]
    fn lecture_seule_levee_sauf_sur_un_fichier_a_plusieurs_liens() {
        let d = Essai::nouveau("liens");
        let original = d.fichier("original", b"x");
        d.fichier("dedans\\seul", b"y");
        std::fs::hard_link(&original, d.chemin("dedans\\lien")).unwrap();
        let seule = |p: &str, v: bool| {
            let mut droits = std::fs::metadata(p).unwrap().permissions();
            droits.set_readonly(v);
            std::fs::set_permissions(p, droits).unwrap();
        };
        seule(&original, true);
        seule(&d.chemin("dedans\\seul"), true);
        lever_lecture_seule(Path::new(&d.chemin("dedans")), 0);
        let lue = |p: &str| std::fs::metadata(p).unwrap().permissions().readonly();
        assert!(lue(&original) && !lue(&d.chemin("dedans\\seul")));
        seule(&original, false);
    }

    /// Un fichier du dossier de pages encore tenu (antivirus) : le renommage est retenté
    #[test]
    fn renommage_retente_tant_qu_un_fichier_est_tenu() {
        use std::os::windows::fs::OpenOptionsExt;
        let d = Essai::nouveau("tenu");
        let page = d.fichier("provisoire\\page", b"x");
        // Partage en lecture seulement : le dossier parent ne peut pas être renommé
        let tenu = std::fs::OpenOptions::new().read(true).share_mode(1).open(&page).unwrap();
        let lacher = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(350));
            drop(tenu);
        });
        let dossier = d.0.to_string_lossy().into_owned();
        let debut = std::time::Instant::now();
        let cree = renommer_sans_ecraser(&d.0.join("provisoire"), &dossier, "final", "");
        lacher.join().unwrap();
        assert_eq!(cree, Ok(d.chemin("final")));
        assert!(debut.elapsed().as_millis() >= 300, "le fichier tenu n'a pas bloqué : essai sans valeur");
    }

    /// Un seul créé sur deux sources : le message dit toujours lequel
    #[test]
    fn un_seul_cree_garde_son_nom() {
        let d = Essai::nouveau("un-cree");
        let bon = d.fichier("bon.zip", &zip(&[("a.txt", b"x")]));
        let casse = d.fichier("casse.zip", b"rien");
        let b = lancer(Doc::SeptZ, &[bon, casse]);
        assert_eq!((b.crees.len(), b.detail.as_deref()), (1, Some("BON.7Z CRÉÉ")));
        assert!(b.erreur.is_some_and(|e| e.starts_with("CASSE.ZIP : ")));
    }

    #[test]
    fn csv_rfc_4180() {
        assert_eq!(json("a,b\r\n1,\"x, \"\"y\"\"\r\nz\"\r\n").unwrap(), "[\n  {\"a\": \"1\", \"b\": \"x, \\\"y\\\"\\r\\nz\"}\n]\n");
        // « ; » détecté sur la première ligne ; une virgule reste dans la valeur ; 007 reste un texte
        assert_eq!(json("\"a,a\";b\n007;1,5\n").unwrap(), "[\n  {\"a,a\": \"007\", \"b\": \"1,5\"}\n]\n");
        // En-têtes vides ou répétés, lignes courtes ou longues : aucune valeur perdue
        assert_eq!(json("a,a,\n1\n1,2,3,4\n").unwrap(), "[\n  {\"a\": \"1\", \"a 2\": \"\", \"colonne 3\": \"\"},\n  {\"a\": \"1\", \"a 2\": \"2\", \"colonne 3\": \"3\", \"colonne 4\": \"4\"}\n]\n");
        assert_eq!(json("a\n\n\u{1}\\").unwrap(), "[\n  {\"a\": \"\\u0001\\\\\"}\n]\n");
        assert_eq!(json("a,b").unwrap(), "[]\n");
        assert!(json("").unwrap_err().contains("VIDE"));
        assert!(json("a\n\"ouvert\n").unwrap_err().contains("NON FERMÉ À LA LIGNE 2"));
        assert!(json("a\n\"x\"y\n").unwrap_err().contains("MAL PLACÉ"));
    }

    #[test]
    fn csv_en_fichier() {
        let d = Essai::nouveau("csv");
        let bon = d.fichier("-données.csv", "\u{feff}nom;ville\nRené;Orléans\n".as_bytes());
        let b = lancer(Doc::CsvJson, std::slice::from_ref(&bon));
        assert_eq!(b.erreur, None);
        assert_eq!(std::fs::read_to_string(d.chemin("-données.json")).unwrap(), "[\n  {\"nom\": \"René\", \"ville\": \"Orléans\"}\n]\n");
        let b = lancer(Doc::CsvJson, std::slice::from_ref(&bon));
        assert_eq!(b.crees, [d.chemin("-données 2.json")]);
        // Autre encodage, fichier mal formé, annulation : message et aucun fichier
        let ansi = d.fichier("ansi.csv", b"a\nRen\xe9\n");
        let utf16 = d.fichier("utf16.csv", b"a\0\n\x001\0");
        let casse = d.fichier("casse.csv", b"a\n1\n\"x");
        let avant = d.noms();
        for f in [ansi, utf16] {
            assert!(lancer(Doc::CsvJson, &[f]).erreur.unwrap().contains("UTF-8"));
        }
        assert!(lancer(Doc::CsvJson, &[casse]).erreur.unwrap().contains("NON FERMÉ"));
        let annule = AtomicBool::new(false);
        let b = executer(Doc::CsvJson, &[bon], &annule, &mut |_, _| annule.store(true, Ordering::SeqCst));
        assert_eq!(b.erreur.as_deref(), Some(ANNULEE));
        assert_eq!(d.noms(), avant);
    }

    /// Les essais qui impriment échouent sans le moteur : un essai sauté passerait pour réussi
    fn moteur_present() {
        assert!(crate::webvue::disponible(), "runtime WebView2 absent : impression impossible à essayer");
    }

    /// Pages du PDF, relu par le lecteur de Windows
    fn pages(pdf: &str) -> u32 {
        let _com = crate::systeme::GardeCom::multifil();
        ouvrir_pdf(pdf).unwrap().PageCount().unwrap()
    }

    /// Part des pixels qui ont à peu près cette couleur (bleu, vert, rouge), en millièmes : la page du PDF qui en a le plus
    fn part(pdf: &str, bvr: [u8; 3]) -> usize {
        let cree = lancer(Doc::PdfPng, &[pdf.to_string()]).crees.remove(0);
        // Plusieurs pages : un dossier d'images
        let images: Vec<PathBuf> = if Path::new(&cree).is_dir() { std::fs::read_dir(&cree).unwrap().map(|e| e.unwrap().path()).collect() } else { vec![PathBuf::from(&cree)] };
        assert!(!images.is_empty());
        let part = images.iter().map(|png| part_de_l_image(png, bvr)).max().unwrap();
        if Path::new(&cree).is_dir() {
            std::fs::remove_dir_all(cree).unwrap();
        } else {
            std::fs::remove_file(cree).unwrap();
        }
        part
    }

    fn part_de_l_image(png: &Path, bvr: [u8; 3]) -> usize {
        let _com = crate::systeme::GardeCom::multifil();
        // SAFETY: interfaces WIC locales à ce fil, COM initialisé ; `px` fait exactement `l * h * 4` octets
        unsafe {
            let usine: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).unwrap();
            let d = usine.CreateDecoderFromFilename(&HSTRING::from(png.as_os_str()), None, windows::Win32::Foundation::GENERIC_READ, WICDecodeMetadataCacheOnDemand).unwrap();
            let c = usine.CreateFormatConverter().unwrap();
            c.Initialize(&d.GetFrame(0).unwrap(), &GUID_WICPixelFormat32bppBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom).unwrap();
            let (mut l, mut h) = (0, 0);
            c.GetSize(&mut l, &mut h).unwrap();
            let mut px = vec![0u8; (l * h * 4) as usize];
            c.CopyPixels(std::ptr::null(), l * 4, &mut px).unwrap();
            px.chunks_exact(4).filter(|p| proche([p[0], p[1], p[2]], bvr)).count() * 1000 / (l * h) as usize
        }
    }

    #[test]
    fn texte_et_markdown_imprimes_en_pdf() {
        moteur_present();
        let d = Essai::nouveau("texte-pdf");
        let long: String = (0..200).map(|i| format!("ligne {i} <b> & été\n")).collect();
        let txt = d.fichier("-a #1 100% @é.txt", format!("\u{feff}{long}").as_bytes());
        let md = d.fichier("notes.md", "# Titre\n\n- **un**\n- [web](https://exemple.invalid/)\n\n```\n<script>\n```\n".as_bytes());
        let deja = d.fichier("notes.pdf", b"a garder");
        let b = lancer(Doc::TextePdf, &[txt.clone(), md.clone()]);
        assert_eq!((b.erreur, b.ignorees), (None, 0));
        let (a, n) = (d.chemin("-a #1 100% @é.pdf"), d.chemin("notes 2.pdf"));
        assert_eq!(b.crees, [a.clone(), n.clone()]);
        assert_eq!(std::fs::read(deja).unwrap(), b"a garder", "rien n'est écrasé");
        // 200 lignes ne tiennent pas sur une page ; A4 = 595 × 842 pt, soit 794 × 1123 DIP chez le lecteur de Windows
        assert!(pages(&a) >= 3, "{}", pages(&a));
        assert_eq!(pages(&n), 1);
        {
            let _com = crate::systeme::GardeCom::multifil();
            let taille = ouvrir_pdf(&n).unwrap().GetPage(0).unwrap().Size().unwrap();
            assert!((taille.Width - 794.0).abs() < 2.0 && (taille.Height - 1123.0).abs() < 2.0, "{} × {}", taille.Width, taille.Height);
        }
        assert!(std::fs::read(&txt).unwrap().starts_with(&[0xEF, 0xBB, 0xBF]), "original intact");
        assert_eq!(d.noms(), ["-a #1 100% @é.pdf", "-a #1 100% @é.txt", "notes 2.pdf", "notes.md", "notes.pdf"]);
    }

    /// Images voisines et d'un sous-dossier affichées ; ni script, ni requête réseau (un serveur local témoin ne reçoit aucune
    /// connexion), ni changement de document par `<meta refresh>`, et les ressources refusées sont comptées
    #[test]
    fn html_imprime_sans_script_ni_reseau() {
        moteur_present();
        let d = Essai::nouveau("html-pdf");
        let temoin = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        temoin.set_nonblocking(true).unwrap();
        let port = temoin.local_addr().unwrap().port();
        d.fichier("voisine é.bmp", &bmp(200, 200, [0, 0, 200]));
        std::fs::create_dir(d.0.join("Images")).unwrap();
        std::fs::write(d.0.join("Images").join("sous.bmp"), bmp(200, 200, [200, 200, 0])).unwrap();
        d.fichier("style.css", b"b{display:block;width:200px;height:200px;background:#c800c8;-webkit-print-color-adjust:exact}");
        d.fichier("autre.html", b"<body style=\"background:#c8c800;-webkit-print-color-adjust:exact\">");
        let web = format!("http://127.0.0.1:{port}");
        let html = format!(
            "<!doctype html><meta charset=utf-8><meta http-equiv=refresh content=\"0;url=autre.html\">\
<link rel=stylesheet href=style.css><link rel=stylesheet href=\"{web}/a.css\"><link rel=preconnect href=\"{web}\"><style>@import url({web}/b.css); div{{background-image:url({web}/c.png)}}</style>\
<body onload=\"document.body.style.background='#c8c800'\"><img src=\"voisine é.bmp\"><img src=\"images/SOUS.bmp\"><b></b><img src=\"{web}/d.png\">\
<img src=\"file://127.0.0.1/c$/x.png\"><img src=\"\\\\127.0.0.1\\c$\\y.png\">\
<iframe src=\"{web}/e.html\"></iframe><object data=\"{web}/f\"></object><video src=\"{web}/g\" poster=\"{web}/h\"></video><div>x</div>\
<script>document.body.innerHTML='';fetch('{web}/i')</script>"
        );
        let page = d.fichier("page #1.html", html.as_bytes());
        let b = lancer(Doc::TextePdf, std::slice::from_ref(&page));
        assert_eq!(b.erreur, None);
        let pdf = d.chemin("page #1.pdf");
        assert_eq!(b.crees, std::slice::from_ref(&pdf));
        assert!(part(&pdf, [0, 0, 200]) > 20, "l'image voisine manque");
        assert!(part(&pdf, [200, 200, 0]) > 20, "l'image du sous-dossier manque");
        assert!(part(&pdf, [200, 0, 200]) > 20, "la feuille de style voisine manque");
        assert_eq!(part(&pdf, [0, 200, 200]), 0, "un script ou un autre document a été imprimé");

        let brouillon = Temporaire::creer(&d.0.to_string_lossy()).unwrap();
        let refusees = crate::impression_pdf::imprimer(Path::new(&page), &brouillon.0.join("s.pdf"), &AtomicBool::new(false), crate::impression_pdf::DELAI, &|| {}).unwrap();
        for fin in ["/d.png", "/a.css", "file://127.0.0.1/c$/x.png", "/y.png"] {
            assert!(refusees.iter().any(|u| u.ends_with(fin)), "{fin} : {refusees:?}");
        }
        assert!(!refusees.iter().any(|u| u.ends_with("/autre.html")), "une navigation annulée n'est pas une ressource : {refusees:?}");
        assert_eq!(b.ignorees, refusees.len(), "{refusees:?}");
        assert!(temoin.accept().is_err_and(|e| e.kind() == std::io::ErrorKind::WouldBlock), "une requête est sortie");
    }

    /// Un HTML hostile ne fait imprimer aucun fichier hors de son dossier : ni image (chemin relatif, encodé, absolu), ni
    /// cadre, objet ou `embed`
    #[test]
    fn html_hostile_n_imprime_rien_hors_de_son_dossier() {
        moteur_present();
        let d = Essai::nouveau("html-hostile");
        d.fichier("secret.bmp", &bmp(300, 300, [0, 0, 200]));
        d.fichier("secret.html", b"<body style=\"background:#c80000;-webkit-print-color-adjust:exact\"><p>SECRET</p>");
        d.fichier("secret.css", b"body{background:#c80000;-webkit-print-color-adjust:exact}");
        let dedans = d.0.join("dossier");
        std::fs::create_dir(&dedans).unwrap();
        // Témoin du témoin : une image rouge dans le dossier, elle, se voit
        let absolu = |n: &str| crate::webvue::url_fichier(&d.chemin(n));
        let mut html = String::from("<!doctype html><meta charset=utf-8>");
        for n in ["secret.bmp", "secret.html", "secret.css"] {
            for a in [format!("../{n}"), format!("%2e%2e/{n}"), format!("..%2F{n}"), format!("..%5C{n}"), absolu(n), d.chemin(n)] {
                html += &format!("<img src=\"{a}\"><link rel=stylesheet href=\"{a}\"><iframe src=\"{a}\" width=300 height=300></iframe><object data=\"{a}\" width=300 height=300></object><embed src=\"{a}\" width=300 height=300>");
            }
        }
        html += &format!("<base href=\"{}\"><img src=\"secret.bmp\">", absolu(""));
        let page = dedans.join("page.html");
        std::fs::write(&page, &html).unwrap();
        let page = page.to_string_lossy().into_owned();
        let b = lancer(Doc::TextePdf, std::slice::from_ref(&page));
        assert_eq!(b.erreur, None);
        assert!(b.ignorees > 0);
        assert_eq!(part(&b.crees[0], [0, 0, 200]), 0, "un fichier hors du dossier a été imprimé");
        std::fs::write(dedans.join("secret.bmp"), bmp(300, 300, [0, 0, 200])).unwrap();
        std::fs::write(&page, "<img src=secret.bmp>").unwrap();
        let b = lancer(Doc::TextePdf, std::slice::from_ref(&page));
        assert!(part(&b.crees[0], [0, 0, 200]) > 20, "l'essai ne verrait pas l'image");
    }

    /// Annulation une fois l'impression demandée au moteur : rien ne reste, ni PDF ni dossier provisoire
    #[test]
    fn annuler_pendant_l_impression_ne_laisse_rien() {
        moteur_present();
        let d = Essai::nouveau("annule-pdf");
        let gros = d.fichier("gros.txt", "une ligne de texte à imprimer\n".repeat(60_000).as_bytes());
        let avant = d.noms();
        let annule = AtomicBool::new(false);
        let lancee = AtomicBool::new(false);
        let r = document_en_pdf(&gros, &annule, &|| {
            lancee.store(true, Ordering::SeqCst);
            annule.store(true, Ordering::SeqCst);
        });
        assert!(lancee.load(Ordering::SeqCst));
        assert_eq!(r, Err(ANNULEE.to_string()));
        assert_eq!(d.noms(), avant);
    }

    #[test]
    fn document_en_pdf_rien_apres_refus_annulation_ou_delai() {
        let d = Essai::nouveau("refus-pdf");
        let ansi = d.fichier("ansi.txt", b"Ren\xe9");
        let utf16 = d.fichier("utf16.md", b"a\0b\0");
        let gros = d.fichier("gros.txt", &vec![b'a'; TEXTE_MAX as usize + 1]);
        let bon = d.fichier("bon.txt", b"bonjour");
        let avant = d.noms();
        for (f, mot) in [(&ansi, "UTF-8"), (&utf16, "UTF-8"), (&gros, "PLUS DE 5 Mo"), (&d.chemin("absent.html"), "ABSENT.HTML")] {
            let b = lancer(Doc::TextePdf, std::slice::from_ref(f));
            assert!(b.crees.is_empty() && b.erreur.as_deref().is_some_and(|e| e.contains(mot)), "{:?}", b.erreur);
        }
        let b = lancer(Doc::TextePdf, &[r"\\hote-inexistant\p\a.html".to_string()]);
        assert!(b.erreur.unwrap().contains("SUR LE RÉSEAU"));
        let b = executer(Doc::TextePdf, std::slice::from_ref(&bon), &AtomicBool::new(true), &mut |_, _| {});
        assert_eq!((b.erreur.as_deref(), b.crees.len()), (Some(ANNULEE), 0));
        assert_eq!(d.noms(), avant);
        moteur_present();
        // Annulation pendant que le moteur travaille (ce que fait aussi la fermeture de l'application)
        for attente in [20, 400] {
            let annule = AtomicBool::new(false);
            let b = std::thread::scope(|s| {
                s.spawn(|| {
                    std::thread::sleep(std::time::Duration::from_millis(attente));
                    annule.store(true, Ordering::SeqCst);
                });
                executer(Doc::TextePdf, std::slice::from_ref(&bon), &annule, &mut |_, _| {})
            });
            // Une impression finie avant l'annulation garde son PDF complet ; sinon rien
            match b.erreur.as_deref() {
                Some(ANNULEE) => assert_eq!(d.noms(), avant),
                autre => {
                    assert_eq!((autre, pages(&b.crees[0])), (None, 1));
                    std::fs::remove_file(&b.crees[0]).unwrap();
                }
            }
        }
        let r = crate::impression_pdf::imprimer(Path::new(&bon), &d.0.join("s.pdf"), &AtomicBool::new(false), std::time::Duration::ZERO, &|| {});
        assert!(r.unwrap_err().contains("TROP LONGUE"));
        assert_eq!(d.noms(), avant);
    }

    #[test]
    fn conversions_possibles_selon_la_selection() {
        let v = |c: &[(&str, bool)]| TOUS.into_iter().filter(|d| d.possible(c)).collect::<Vec<_>>();
        assert_eq!(v(&[("PDF", false)]), [Doc::PdfPng, Doc::PdfJpg, Doc::SeptZ]);
        assert_eq!(v(&[("JPG", false), ("TXT", false)]), [Doc::ImagesPdf, Doc::SeptZ, Doc::TextePdf]);
        for e in ["MD", "html", "HTM"] {
            assert_eq!(v(&[(e, false)]), [Doc::SeptZ, Doc::TextePdf], "{e}");
        }
        assert_eq!(v(&[("notes.txt", true)]), [Doc::SeptZ]);
        assert_eq!(v(&[("CSV", false)]), [Doc::SeptZ, Doc::CsvJson]);
        assert_eq!(v(&[("", true)]), [Doc::SeptZ]);
        assert_eq!(v(&[("7Z", false)]), []);
        assert_eq!(v(&[]), []);
    }
}
