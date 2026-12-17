// Actions en lot sur les images, par WIC (le décodeur de Windows : HEIC et WebP s'ils sont installés).
// Chaque image donne un nouveau fichier à côté de l'original, jamais écrasé ; aucune métadonnée n'est
// recopiée (lieu, appareil…), l'orientation EXIF est appliquée aux pixels pour que l'image reste droite.

use std::sync::atomic::{AtomicBool, Ordering};
use windows::core::{Interface, GUID, HSTRING, PWSTR, VARIANT};
use windows::Win32::Foundation::{BOOLEAN, E_OUTOFMEMORY, GENERIC_READ, GENERIC_WRITE, HANDLE, HGLOBAL};
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::Storage::FileSystem::{FileDispositionInfo, SetFileInformationByHandle, DELETE, FILE_DISPOSITION_INFO};
use windows::Win32::System::Com::StructuredStorage::{CreateStreamOnHGlobal, IPropertyBag2, PROPBAG2};
use windows::Win32::System::Com::*;
use windows::core::PROPVARIANT;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Traitement {
    Jpg,
    Png,
    /// Plus grand côté ramené à ce nombre de pixels (jamais agrandi)
    Reduire(u32),
    /// Même format, sans métadonnées
    SansMeta,
    /// Conversion vers le format de rang `k` de `CANDIDATS` (seulement s'il est détecté sur ce PC, voir `format_propose`)
    Vers(usize),
}

impl Traitement {
    pub fn libelle(self) -> String {
        match self {
            Traitement::Jpg => "CONVERSION EN JPG".into(),
            Traitement::Png => "CONVERSION EN PNG".into(),
            Traitement::Reduire(n) => format!("RÉDUCTION À {n} PX"),
            Traitement::SansMeta => "RETRAIT DES MÉTADONNÉES".into(),
            Traitement::Vers(k) => format!("CONVERSION EN {}", CANDIDATS.get(k).map_or("?", |c| c.nom)),
        }
    }
}

/// Formats d'écriture que SpaceFiles sait proposer en plus de JPG et PNG : rang stable (utilisé par `Commande::ImageVers` et
/// `Traitement::Vers`), nom affiché, extensions qui identifient l'encodeur WIC, extension du fichier créé.
/// On reconnaît l'encodeur par ses extensions (WebP et AVIF n'ont pas de constante de conteneur dans le crate `windows`).
pub struct Candidat {
    pub nom: &'static str,
    pub exts: &'static [&'static str],
    pub ext_sortie: &'static str,
}

pub const CANDIDATS: &[Candidat] = &[
    Candidat { nom: "BMP", exts: &["bmp", "dib"], ext_sortie: "bmp" },
    Candidat { nom: "GIF", exts: &["gif"], ext_sortie: "gif" },
    Candidat { nom: "TIFF", exts: &["tif", "tiff"], ext_sortie: "tif" },
    Candidat { nom: "WEBP", exts: &["webp"], ext_sortie: "webp" },
    Candidat { nom: "HEIF", exts: &["heic", "heif"], ext_sortie: "heic" },
    Candidat { nom: "AVIF", exts: &["avif"], ext_sortie: "avif" },
    Candidat { nom: "JXR", exts: &["jxr", "wdp", "hdp"], ext_sortie: "jxr" },
];

/// Un encodeur d'images que WIC annonce sur ce PC (`nom` et `lisible` ne servent qu'au document `docs/ui/codecs-detectes.md`, écrit par un test)
#[allow(dead_code)]
#[derive(Clone, Debug)]
pub struct FormatEcriture {
    /// Nom donné par le codec (« Codec d'encodeur JPEG »…)
    pub nom: String,
    /// Extensions sans point, en minuscules
    pub extensions: Vec<String>,
    pub conteneur: GUID,
    /// Un décodeur du même conteneur existe aussi (on peut relire ce qu'on écrit)
    pub lisible: bool,
}

/// Texte renvoyé par un getter WIC : un tampon large d'emblée (un appel à vide pour la taille a donné 0 sur ce PC)
unsafe fn texte_wic(f: impl Fn(&mut [u16], *mut u32) -> windows::core::Result<()>) -> String {
    let mut tampon = vec![0u16; 1024];
    let mut ecrit = 0u32;
    if f(&mut tampon, &mut ecrit).is_err() {
        return String::new();
    }
    let fin = tampon.iter().position(|&c| c == 0).unwrap_or(tampon.len());
    String::from_utf16_lossy(&tampon[..fin])
}

/// Interroge WIC : tous les codecs d'un type (`WICEncoder` ou `WICDecoder`) avec nom, extensions et conteneur
fn recenser(type_codec: WICComponentType) -> Vec<(String, Vec<String>, GUID)> {
    let mut v = Vec::new();
    unsafe {
        let Ok(usine) = CoCreateInstance::<_, IWICImagingFactory>(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER) else { return v };
        let Ok(liste) = usine.CreateComponentEnumerator(type_codec.0 as u32, WICComponentEnumerateDefault.0 as u32) else { return v };
        loop {
            let mut un = [None];
            let mut recu = 0u32;
            if liste.Next(&mut un, Some(&mut recu)).is_err() || recu == 0 {
                break;
            }
            let Some(inconnu) = un[0].take() else { break };
            let Ok(info) = windows::core::Interface::cast::<IWICBitmapCodecInfo>(&inconnu) else { continue };
            let Ok(conteneur) = info.GetContainerFormat() else { continue };
            let nom = texte_wic(|t, a| info.GetFriendlyName(t, a));
            let exts = texte_wic(|t, a| info.GetFileExtensions(t, a));
            let exts: Vec<String> = exts.split([',', ';', ' ']).map(|e| e.trim().trim_start_matches('.').to_ascii_lowercase()).filter(|e| !e.is_empty()).collect();
            v.push((nom, exts, conteneur));
        }
    }
    v
}

/// Formats d'écriture réellement présents sur ce PC (calculé une fois : l'installation d'un codec demande de relancer)
pub fn formats_ecriture() -> &'static [FormatEcriture] {
    static LISTE: std::sync::OnceLock<Vec<FormatEcriture>> = std::sync::OnceLock::new();
    LISTE.get_or_init(|| {
        let _com = crate::systeme::GardeCom::multifil();
        let lecteurs: Vec<GUID> = recenser(WICDecoder).into_iter().map(|d| d.2).collect();
        recenser(WICEncoder).into_iter().map(|(nom, extensions, conteneur)| FormatEcriture { nom, extensions, conteneur, lisible: lecteurs.contains(&conteneur) }).collect()
    })
}

/// Pour chaque candidat, l'encodeur de `detectes` qui le sait écrire : un format absent n'y figure jamais
pub fn proposes_parmi(detectes: &[FormatEcriture]) -> Vec<(usize, &FormatEcriture)> {
    CANDIDATS.iter().enumerate().filter_map(|(k, c)| detectes.iter().find(|d| d.extensions.iter().any(|e| c.exts.contains(&e.as_str()))).map(|d| (k, d))).collect()
}

/// L'encodeur du candidat `k` sur ce PC, s'il existe
pub fn format_propose(k: usize) -> Option<&'static FormatEcriture> {
    proposes_parmi(formats_ecriture()).into_iter().find(|(r, _)| *r == k).map(|(_, d)| d)
}

/// Rangs des candidats proposés sur ce PC (menu, palette)
pub fn rangs_proposes() -> Vec<usize> {
    proposes_parmi(formats_ecriture()).into_iter().map(|(k, _)| k).collect()
}

/// Images que WIC sait lire
pub fn est_image(ext: &str) -> bool {
    matches!(ext.to_ascii_lowercase().as_str(), "jpg" | "jpeg" | "jfif" | "png" | "bmp" | "gif" | "tif" | "tiff" | "heic" | "heif" | "webp")
}

/// Bilan d'un lot d'images
#[derive(Default, Debug)]
pub struct LotImages {
    /// (original, fichier créé)
    pub faits: Vec<(String, String)>,
    /// Première erreur
    pub erreur: Option<String>,
    /// Nombre d'images dont la transparence est passée sur fond blanc
    pub fonds: usize,
    /// Originaux à plusieurs images (GIF animé, TIFF multipage…) : la sortie n'en a qu'une, ils ne doivent jamais partir
    pub plusieurs: Vec<String>,
}

/// Traite toutes les images. `annule` arrête le lot entre deux images, `progres` reçoit le rang (à partir de 1) de celle qui
/// commence.
pub fn traiter_tout(chemins: &[String], t: Traitement, qualite: Option<u32>, annule: &AtomicBool, progres: &mut dyn FnMut(usize)) -> LotImages {
    let _com = crate::systeme::GardeCom::multifil();
    let mut lot = LotImages::default();
    for (i, c) in chemins.iter().enumerate() {
        if annule.load(Ordering::SeqCst) {
            lot.erreur.get_or_insert_with(|| "ANNULÉE".to_string());
            break;
        }
        progres(i + 1);
        match traiter_detail(c, t, qualite) {
            Ok(image) => {
                if image.plusieurs {
                    lot.plusieurs.push(c.clone());
                }
                lot.faits.push((c.clone(), image.cree));
                lot.fonds += usize::from(image.fond_blanc);
            }
            Err(e) => {
                let nom = c.rsplit('\\').next().unwrap_or(c).to_uppercase();
                crate::journal::ecrire(crate::journal::Niveau::Avert, "images", &format!("{nom} : {e}"));
                lot.erreur.get_or_insert(format!("{nom} : {e}"));
            }
        }
    }
    lot
}

/// L'en-tête annonce-t-il une animation ou une suite d'images ? Complète `GetFrameCount` : le décodeur PNG de WIC ne voit qu'une
/// image dans un APNG, et ce que rendent les décodeurs WebP et HEIF (des extensions du Store) n'est pas garanti
fn annonce_une_animation(chemin: &str) -> bool {
    use std::io::{Read, Seek, SeekFrom};
    let Ok(mut f) = std::fs::File::open(chemin) else { return false };
    let mut t = [0u8; 21];
    let mut lus = 0;
    while lus < t.len() {
        match f.read(&mut t[lus..]) {
            Ok(0) | Err(_) => break,
            Ok(n) => lus += n,
        }
    }
    // WebP étendu : bit « animation » des drapeaux VP8X
    if &t[0..4] == b"RIFF" && &t[8..16] == b"WEBPVP8X" {
        return t[20] & 0x02 != 0;
    }
    // Suite d'images HEIF ou AVIF (marque principale)
    if &t[4..8] == b"ftyp" {
        return matches!(&t[8..12], b"msf1" | b"hevc" | b"hevx" | b"avis");
    }
    // APNG : un morceau `acTL` avant le premier `IDAT`
    if t.starts_with(b"\x89PNG\r\n\x1a\n") {
        let mut place = 8u64;
        let mut morceau = [0u8; 8];
        while f.seek(SeekFrom::Start(place)).is_ok() && f.read_exact(&mut morceau).is_ok() {
            match &morceau[4..] {
                b"acTL" => return true,
                b"IDAT" => return false,
                _ => place += 12 + u64::from(u32::from_be_bytes([morceau[0], morceau[1], morceau[2], morceau[3]])),
            }
        }
    }
    false
}

/// Marque (ou démarque) le fichier « à supprimer quand son dernier handle se ferme » : Windows ferme les handles d'un processus
/// qui meurt, donc un fichier en cours d'écriture ne reste pas tronqué
fn supprimer_a_la_fermeture(f: &std::fs::File, oui: bool) -> windows::core::Result<()> {
    use std::os::windows::io::AsRawHandle;
    let info = FILE_DISPOSITION_INFO { DeleteFile: BOOLEAN(u8::from(oui)) };
    // SAFETY: le handle vient de `f`, ouvert avec le droit DELETE et vivant pendant l'appel ; `info` a la taille annoncée
    unsafe { SetFileInformationByHandle(HANDLE(f.as_raw_handle()), FileDispositionInfo, std::ptr::from_ref(&info).cast(), std::mem::size_of::<FILE_DISPOSITION_INFO>() as u32) }
}

/// Fichier neuf « base.ext » (ou « base 2.ext »…) de `dossier`, jamais écrasé (R18). Il reste « à supprimer » tant que
/// `garder` n'a pas été appelé : erreur, annulation ou fermeture de l'application ne laissent aucun fichier partiel.
pub(crate) struct NouveauFichier {
    f: Option<std::fs::File>,
    cible: String,
    marque: bool,
}

impl NouveauFichier {
    pub(crate) fn creer(dossier: &str, base: &str, ext: &str) -> std::io::Result<Self> {
        use std::os::windows::fs::OpenOptionsExt;
        let mut depart = 1;
        loop {
            let (k, cible) = nom_libre(dossier, base, ext, depart).ok_or(std::io::ErrorKind::AlreadyExists)?;
            let f = match std::fs::OpenOptions::new().write(true).create_new(true).access_mode(GENERIC_WRITE.0 | DELETE.0).open(&cible) {
                Ok(f) => f,
                // Le numéro avance : un nom que rien ne montre libre ne doit pas faire boucler sans fin
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                    depart = k + 1;
                    continue;
                }
                Err(e) => return Err(e),
            };
            // Un système de fichiers qui refuse la marque : on écrit quand même, `drop` retire toujours le fichier inachevé
            let marque = supprimer_a_la_fermeture(&f, true).is_ok();
            return Ok(NouveauFichier { f: Some(f), cible, marque });
        }
    }

    /// Le contenu est complet : le fichier reste. Rend son chemin
    pub(crate) fn garder(mut self) -> std::io::Result<String> {
        if let Some(f) = &self.f {
            if self.marque {
                supprimer_a_la_fermeture(f, false).map_err(|e| std::io::Error::from_raw_os_error(e.code().0 & 0xFFFF))?;
            }
        }
        self.f = None;
        Ok(std::mem::take(&mut self.cible))
    }
}

impl std::io::Write for NouveauFichier {
    fn write(&mut self, octets: &[u8]) -> std::io::Result<usize> {
        self.f.as_mut().map_or(Ok(0), |f| f.write(octets))
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.f.as_mut().map_or(Ok(()), std::io::Write::flush)
    }
}

impl Drop for NouveauFichier {
    fn drop(&mut self) {
        if let Some(f) = self.f.take() {
            drop(f);
            // Marqué : la fermeture l'a retiré, et le nom peut déjà être celui d'un autre fichier
            if !self.marque {
                let _ = std::fs::remove_file(&self.cible);
            }
        }
    }
}

/// Crée « base.ext » (ou « base 2.ext »…) dans `dossier` et y écrit `octets` d'un bloc (voir `NouveauFichier`)
pub(crate) fn ecrire_nouveau(dossier: &str, base: &str, ext: &str, octets: &[u8]) -> std::io::Result<String> {
    use std::io::Write;
    let mut f = NouveauFichier::creer(dossier, base, ext)?;
    f.write_all(octets)?;
    f.garder()
}

/// Tout le contenu d'un flux en mémoire
unsafe fn lire_flux(flux: &IStream) -> windows::core::Result<Vec<u8>> {
    let mut taille = 0u64;
    flux.Seek(0, STREAM_SEEK_END, Some(&mut taille))?;
    flux.Seek(0, STREAM_SEEK_SET, None)?;
    let mut octets = vec![0u8; usize::try_from(taille).map_err(|_| windows::core::Error::empty())?];
    let mut lus = 0;
    while lus < octets.len() {
        let mut n = 0u32;
        let demande = (octets.len() - lus).min(1 << 24) as u32;
        // `demande` octets sont libres à partir de `lus`
        flux.Read(octets[lus..].as_mut_ptr().cast(), demande, Some(&mut n)).ok()?;
        if n == 0 {
            return Err(windows::core::Error::empty());
        }
        lus += n as usize;
    }
    Ok(octets)
}

/// Format de sortie : (conteneur WIC, format de pixels demandé, extension)
fn sortie(t: Traitement, ext: &str) -> Result<(GUID, GUID, String), String> {
    let jpg = (GUID_ContainerFormatJpeg, GUID_WICPixelFormat24bppBGR, "jpg".to_string());
    let png = (GUID_ContainerFormatPng, GUID_WICPixelFormat32bppBGRA, "png".to_string());
    Ok(match t {
        Traitement::Jpg => jpg,
        Traitement::Png => png,
        Traitement::Vers(k) => {
            let c = CANDIDATS.get(k).ok_or("FORMAT INCONNU")?;
            let d = format_propose(k).ok_or("FORMAT NON DISPONIBLE SUR CE PC")?;
            // BMP et GIF n'ont pas d'alpha utile : 24 bits et palette ; les autres gardent la transparence si l'encodeur la prend
            let pixels = match c.nom {
                "BMP" => GUID_WICPixelFormat24bppBGR,
                "GIF" => GUID_WICPixelFormat8bppIndexed,
                _ => GUID_WICPixelFormat32bppBGRA,
            };
            (d.conteneur, pixels, c.ext_sortie.to_string())
        }
        // Garder le format quand on sait l'écrire ; sinon JPG pour les photos (HEIC, WebP), PNG pour le reste
        _ => match ext.to_ascii_lowercase().as_str() {
            "jpg" | "jpeg" | "jfif" | "heic" | "heif" | "webp" => jpg,
            "bmp" => (GUID_ContainerFormatBmp, GUID_WICPixelFormat24bppBGR, "bmp".to_string()),
            "tif" | "tiff" => (GUID_ContainerFormatTiff, GUID_WICPixelFormat32bppBGRA, "tif".to_string()),
            _ => png,
        },
    })
}

/// Le format de pixels peut-il porter de la transparence ?
fn a_alpha(f: &GUID) -> bool {
    [GUID_WICPixelFormat32bppBGRA, GUID_WICPixelFormat32bppPBGRA, GUID_WICPixelFormat64bppRGBA, GUID_WICPixelFormat64bppPRGBA, GUID_WICPixelFormat128bppRGBAFloat, GUID_WICPixelFormat128bppPRGBAFloat].contains(f)
}

/// La source peut-elle avoir de la transparence (alpha, ou palette dont une entrée est transparente comme en GIF et PNG indexé) ?
fn peut_etre_transparente(f: &GUID) -> bool {
    a_alpha(f) || [GUID_WICPixelFormat8bppIndexed, GUID_WICPixelFormat4bppIndexed, GUID_WICPixelFormat2bppIndexed, GUID_WICPixelFormat1bppIndexed].contains(f)
}

/// Tampon de `taille` zéros ; une mémoire insuffisante rend une erreur au lieu de fermer l'application (`panic = "abort"`)
fn tampon_zero(taille: usize) -> windows::core::Result<Vec<u8>> {
    let mut v = Vec::new();
    v.try_reserve_exact(taille).map_err(|_| windows::core::Error::from(E_OUTOFMEMORY))?;
    v.resize(taille, 0);
    Ok(v)
}

/// Une erreur de WIC dite en français : jamais le texte du système
fn erreur_wic(e: &windows::core::Error) -> String {
    if e.code() == E_OUTOFMEMORY {
        "PAS ASSEZ DE MÉMOIRE · FERMEZ DES APPLICATIONS ET RÉESSAYEZ".to_string()
    } else {
        "IMAGE ILLISIBLE · VÉRIFIEZ LE FICHIER".to_string()
    }
}

/// Compose la source sur fond blanc (format sans alpha). Renvoie la nouvelle source et si un pixel était transparent.
unsafe fn sur_fond_blanc(usine: &IWICImagingFactory, source: &IWICBitmapSource, l: u32, h: u32) -> windows::core::Result<(IWICBitmapSource, bool)> {
    let conv = usine.CreateFormatConverter()?;
    conv.Initialize(source, &GUID_WICPixelFormat32bppBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)?;
    let mut tampon = tampon_zero(l as usize * h as usize * 4)?;
    conv.CopyPixels(std::ptr::null(), l * 4, &mut tampon)?;
    let mut transparent = false;
    for px in tampon.as_chunks_mut::<4>().0 {
        let a = px[3] as u32;
        if a < 255 {
            transparent = true;
            for c in &mut px[..3] {
                *c = ((*c as u32 * a + 255 * (255 - a)) / 255) as u8;
            }
            px[3] = 255;
        }
    }
    if !transparent {
        return Ok((conv.cast()?, false));
    }
    let image = usine.CreateBitmapFromMemory(l, h, &GUID_WICPixelFormat32bppBGRA, l * 4, &tampon)?;
    Ok((image.cast()?, true))
}

/// Nom libre à côté de l'original : « photo (1920px).jpg », « photo (1920px) 2.jpg »…
/// Premier nom libre, réservé par un fichier vide créé en exclusif : `InitializeFromFilename` écraserait
/// un fichier apparu entre le choix du nom et l'écriture (R18)
pub(crate) fn reserver(dossier: &str, base: &str, ext: &str) -> std::io::Result<String> {
    let mut depart = 1;
    loop {
        let (k, c) = nom_libre(dossier, base, ext, depart).ok_or(std::io::ErrorKind::AlreadyExists)?;
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&c) {
            Ok(_) => return Ok(c),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => depart = k + 1,
            Err(e) => return Err(e),
        }
    }
}

/// Premier nom libre à partir du numéro `depart`, avec son numéro. `symlink_metadata` : un lien cassé occupe aussi le nom
fn nom_libre(dossier: &str, base: &str, ext: &str, depart: u32) -> Option<(u32, String)> {
    (depart..=10_000).find_map(|k| {
        let nom = if k == 1 { format!("{base}.{ext}") } else { format!("{base} {k}.{ext}") };
        let c = crate::dossier::joindre(dossier, &nom);
        std::fs::symlink_metadata(&c).is_err().then_some((k, c))
    })
}

/// Orientation EXIF (1 à 8) de l'image, 1 si absente
unsafe fn orientation(cadre: &IWICBitmapFrameDecode) -> u16 {
    let Ok(lecteur) = cadre.GetMetadataQueryReader() else { return 1 };
    for nom in ["/app1/ifd/{ushort=274}", "/ifd/{ushort=274}"] {
        let mut v = PROPVARIANT::default();
        if lecteur.GetMetadataByName(&HSTRING::from(nom), &mut v).is_ok() {
            if let Ok(o) = u16::try_from(&v) {
                return o;
            }
        }
    }
    1
}

/// Traite une image ; renvoie le chemin du fichier créé
#[cfg(test)]
pub fn traiter(chemin: &str, t: Traitement) -> Result<String, String> {
    traiter_detail(chemin, t, None).map(|i| i.cree)
}

/// Une image traitée
#[derive(Debug)]
pub struct ImageTraitee {
    /// Fichier créé (chemin complet)
    pub cree: String,
    /// La transparence a été remplacée par du blanc (format de sortie sans alpha)
    pub fond_blanc: bool,
    /// La source a plusieurs images : seule la première est dans le fichier créé
    pub plusieurs: bool,
}

/// Écrit la qualité (1 à 100) dans les options de l'encodeur (JPEG, HEIF, JXR), avant `Initialize` de l'image
unsafe fn regler_qualite(options: &IPropertyBag2, qualite: u32) -> windows::core::Result<()> {
    let mut nom: Vec<u16> = "ImageQuality\0".encode_utf16().collect();
    // `nom` vit jusqu'au retour de `Write`, qui ne garde pas le pointeur
    let option = PROPBAG2 { pstrName: PWSTR(nom.as_mut_ptr()), ..Default::default() };
    let valeur = VARIANT::from(qualite.clamp(1, 100) as f32 / 100.0);
    options.Write(1, &option, &valeur)
}

/// Première image du fichier, orientation EXIF appliquée aux pixels (les métadonnées ne suivent pas) ; le booléen dit que le
/// fichier en contient d'autres
unsafe fn decoder_droit(usine: &IWICImagingFactory, chemin: &str) -> Result<(IWICBitmapSource, bool), String> {
    let decodeur = usine
        .CreateDecoderFromFilename(&HSTRING::from(chemin), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand)
        .map_err(|_| "FORMAT NON PRIS EN CHARGE".to_string())?;
    // Nombre illisible : on suppose plusieurs images, l'original est alors gardé
    let plusieurs = decodeur.GetFrameCount().map_or(true, |n| n > 1) || annonce_une_animation(chemin);
    let cadre = decodeur.GetFrame(0).map_err(|e| erreur_wic(&e))?;
    let mut source: IWICBitmapSource = windows::core::Interface::cast(&cadre).map_err(|e: windows::core::Error| erreur_wic(&e))?;
    let transfo = match orientation(&cadre) {
        2 => Some(WICBitmapTransformFlipHorizontal),
        3 => Some(WICBitmapTransformRotate180),
        4 => Some(WICBitmapTransformFlipVertical),
        5 => Some(WICBitmapTransformOptions(WICBitmapTransformRotate90.0 | WICBitmapTransformFlipHorizontal.0)),
        6 => Some(WICBitmapTransformRotate90),
        7 => Some(WICBitmapTransformOptions(WICBitmapTransformRotate270.0 | WICBitmapTransformFlipHorizontal.0)),
        8 => Some(WICBitmapTransformRotate270),
        _ => None,
    };
    if let Some(o) = transfo {
        let r = usine.CreateBitmapFlipRotator().map_err(|e| erreur_wic(&e))?;
        r.Initialize(&source, o).map_err(|e| erreur_wic(&e))?;
        source = windows::core::Interface::cast(&r).map_err(|e: windows::core::Error| erreur_wic(&e))?;
    }
    Ok((source, plusieurs))
}

/// Encode `source` (`l`×`h`) en mémoire ; le booléen dit que de la transparence a été remplacée par du blanc
unsafe fn encoder(usine: &IWICImagingFactory, source: &IWICBitmapSource, (l, h): (u32, u32), conteneur: &GUID, pixels: GUID, qualite: Option<u32>) -> windows::core::Result<(Vec<u8>, bool)> {
    let flux = CreateStreamOnHGlobal(HGLOBAL::default(), true)?;
    let source_alpha = peut_etre_transparente(&source.GetPixelFormat().unwrap_or_default());
    let mut fond_blanc = false;
    let encodeur = usine.CreateEncoder(conteneur, std::ptr::null())?;
    encodeur.Initialize(&flux, WICBitmapEncoderNoCache)?;
    let mut sortie = None;
    let mut options = None;
    encodeur.CreateNewFrame(&mut sortie, &mut options)?;
    let sortie = sortie.ok_or_else(windows::core::Error::empty)?;
    if let (Some(q), Some(o)) = (qualite, options.as_ref()) {
        regler_qualite(o, q)?;
    }
    sortie.Initialize(options.as_ref())?;
    sortie.SetSize(l, h)?;
    // L'encodeur peut refuser le format demandé et en proposer un autre : on convertit vers celui qu'il garde
    let mut p = pixels;
    sortie.SetPixelFormat(&mut p)?;
    let mut a_ecrire = source.clone();
    if source_alpha && !a_alpha(&p) {
        let (s, transparent) = sur_fond_blanc(usine, &a_ecrire, l, h)?;
        a_ecrire = s;
        fond_blanc = transparent;
    }
    let conv = usine.CreateFormatConverter()?;
    if p == GUID_WICPixelFormat8bppIndexed {
        let palette = usine.CreatePalette()?;
        palette.InitializeFromBitmap(&a_ecrire, 256, false)?;
        conv.Initialize(&a_ecrire, &p, WICBitmapDitherTypeNone, &palette, 0.0, WICBitmapPaletteTypeCustom)?;
        sortie.SetPalette(&palette)?;
    } else {
        conv.Initialize(&a_ecrire, &p, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeMedianCut)?;
    }
    sortie.WriteSource(&conv, std::ptr::null())?;
    sortie.Commit()?;
    encodeur.Commit()?;
    Ok((lire_flux(&flux)?, fond_blanc))
}

/// Au-delà (100 mégapixels), une image ne tient plus raisonnablement en mémoire
const PIXELS_MAX: u64 = 100_000_000;

/// L'image redressée, en JPEG 24 bits sur fond blanc (page d'un PDF) : octets, largeur, hauteur. COM doit être initialisé
pub(crate) fn jpeg_en_memoire(chemin: &str) -> Result<(Vec<u8>, u32, u32), String> {
    // SAFETY: interfaces WIC créées et utilisées sur ce seul fil, COM initialisé par l'appelant
    unsafe {
        let usine: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).map_err(|e| erreur_wic(&e))?;
        let (source, _) = decoder_droit(&usine, chemin)?;
        let (mut l, mut h) = (0u32, 0u32);
        source.GetSize(&mut l, &mut h).map_err(|e| erreur_wic(&e))?;
        // Limite du format JPEG
        if l > 65_535 || h > 65_535 {
            return Err("IMAGE DE PLUS DE 65 535 PX DE CÔTÉ · RÉDUISEZ-LA D'ABORD".into());
        }
        if l == 0 || h == 0 || u64::from(l) * u64::from(h) > PIXELS_MAX {
            return Err("IMAGE TROP GRANDE · RÉDUISEZ-LA D'ABORD".into());
        }
        let (octets, _) = encoder(&usine, &source, (l, h), &GUID_ContainerFormatJpeg, GUID_WICPixelFormat24bppBGR, Some(90)).map_err(|e| erreur_wic(&e))?;
        Ok((octets, l, h))
    }
}

/// Écrit une nouvelle image à côté de l'original. `qualite` ne vaut que pour les formats à perte dont l'encodeur la prend
/// (`carte_conversion::Sortie::reglage`), `None` = réglage de l'encodeur.
pub fn traiter_detail(chemin: &str, t: Traitement, qualite: Option<u32>) -> Result<ImageTraitee, String> {
    let (dossier, nom) = chemin.rsplit_once('\\').ok_or("CHEMIN INVALIDE")?;
    let (stem, ext) = nom.rsplit_once('.').unwrap_or((nom, ""));
    let (conteneur, pixels, ext_sortie) = sortie(t, ext)?;
    let meme_format = match t {
        Traitement::Jpg => matches!(ext.to_ascii_lowercase().as_str(), "jpg" | "jpeg"),
        Traitement::Png => ext.eq_ignore_ascii_case("png"),
        Traitement::Vers(k) => CANDIDATS.get(k).is_some_and(|c| c.exts.contains(&ext.to_ascii_lowercase().as_str())),
        _ => false,
    };
    if meme_format {
        return Err("DÉJÀ DANS CE FORMAT".into());
    }
    unsafe {
        let usine: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).map_err(|e| erreur_wic(&e))?;
        let (mut source, plusieurs) = decoder_droit(&usine, chemin)?;

        let (mut l, mut h) = (0u32, 0u32);
        source.GetSize(&mut l, &mut h).map_err(|e| erreur_wic(&e))?;
        let mut suffixe = String::new();
        if let Traitement::Reduire(max) = t {
            if l.max(h) <= max {
                return Err("DÉJÀ ASSEZ PETITE".into());
            }
            let k = max as f64 / l.max(h) as f64;
            let (nl, nh) = (((l as f64 * k).round() as u32).max(1), ((h as f64 * k).round() as u32).max(1));
            let s = usine.CreateBitmapScaler().map_err(|e| erreur_wic(&e))?;
            s.Initialize(&source, nl, nh, WICBitmapInterpolationModeHighQualityCubic).map_err(|e| erreur_wic(&e))?;
            source = windows::core::Interface::cast(&s).map_err(|e: windows::core::Error| erreur_wic(&e))?;
            (l, h) = (nl, nh);
            suffixe = format!(" ({max}px)");
        } else if t == Traitement::SansMeta {
            suffixe = " (sans metadonnees)".into();
        }

        // Encodage en mémoire : aucun fichier n'existe tant que l'image n'est pas complète
        let (octets, fond_blanc) = encoder(&usine, &source, (l, h), &conteneur, pixels, qualite).map_err(|e| erreur_wic(&e))?;
        let cree = ecrire_nouveau(dossier, &format!("{stem}{suffixe}"), &ext_sortie, &octets).map_err(|e| crate::operations::message_io(&e))?;
        Ok(ImageTraitee { cree, fond_blanc, plusieurs })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Un fichier marqué puis abandonné (processus tué en pleine écriture) disparaît à la fermeture de son handle ; écrit en
    /// entier, il reste
    /// Un lien cassé occupe son nom : on passe au numéro suivant au lieu de boucler
    #[test]
    fn lien_casse_occupe_son_nom() {
        let d = dossier_d_essai("lien-casse");
        let vise = d.join("vise");
        std::fs::create_dir_all(&vise).unwrap();
        // Une jonction ne demande aucun droit particulier, contrairement à un lien symbolique
        let fait = std::process::Command::new("cmd").args(["/C", "mklink", "/J"]).arg(d.join("photo.jpg")).arg(&vise).output().unwrap();
        assert!(fait.status.success());
        std::fs::remove_dir(&vise).unwrap();
        assert!(!d.join("photo.jpg").exists(), "le lien doit être cassé");
        let dossier = d.to_str().unwrap();
        let ecrit = ecrire_nouveau(dossier, "photo", "jpg", b"x").unwrap();
        assert!(ecrit.ends_with("photo 2.jpg"), "{ecrit}");
        assert!(reserver(dossier, "photo", "jpg").unwrap().ends_with("photo 3.jpg"));
        std::fs::remove_dir(d.join("photo.jpg")).unwrap();
    }

    #[test]
    fn memoire_insuffisante_dite_sans_fermer() {
        let e = tampon_zero(usize::MAX).unwrap_err();
        assert!(erreur_wic(&e).starts_with("PAS ASSEZ DE MÉMOIRE"));
        assert_eq!(tampon_zero(4).unwrap(), [0; 4]);
    }

    #[test]
    fn ecriture_interrompue_ne_laisse_rien() {
        use std::os::windows::fs::OpenOptionsExt;
        let d = dossier_d_essai("coupe");
        let cible = d.join("coupe.jpg");
        let f = std::fs::OpenOptions::new().write(true).create_new(true).access_mode(GENERIC_WRITE.0 | DELETE.0).open(&cible).unwrap();
        supprimer_a_la_fermeture(&f, true).unwrap();
        drop(f);
        assert!(!cible.exists(), "fichier partiel resté");
        let ecrit = ecrire_nouveau(d.to_str().unwrap(), "photo", "jpg", b"complet").unwrap();
        assert_eq!(std::fs::read(&ecrit).unwrap(), b"complet");
        let autre = ecrire_nouveau(d.to_str().unwrap(), "photo", "jpg", b"autre").unwrap();
        assert!(autre.ends_with("photo 2.jpg"), "{autre}");
        assert_eq!(std::fs::read(&ecrit).unwrap(), b"complet", "rien n'est écrasé");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn animations_reconnues_par_l_en_tete() {
        let d = dossier_d_essai("animation");
        let essai = |nom: &str, octets: &[u8]| {
            let f = d.join(nom);
            std::fs::write(&f, octets).unwrap();
            annonce_une_animation(f.to_str().unwrap())
        };
        let png = |morceaux: &[&[u8; 4]]| {
            let mut v = b"\x89PNG\r\n\x1a\n".to_vec();
            for m in morceaux {
                v.extend_from_slice(&[0, 0, 0, 1]);
                v.extend_from_slice(*m);
                v.extend_from_slice(&[0; 5]);
            }
            v
        };
        assert!(essai("a.png", &png(&[b"IHDR", b"acTL", b"IDAT"])));
        assert!(!essai("b.png", &png(&[b"IHDR", b"IDAT", b"acTL"])));
        assert!(essai("a.webp", b"RIFF\0\0\0\0WEBPVP8X\x0a\0\0\0\x02"));
        assert!(!essai("b.webp", b"RIFF\0\0\0\0WEBPVP8X\x0a\0\0\0\x10"));
        assert!(essai("a.heic", b"\0\0\0\x18ftypmsf1\0\0\0\0"));
        assert!(!essai("b.heic", b"\0\0\0\x18ftypheic\0\0\0\0"));
        assert!(!essai("court.gif", b"GIF"));
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Huit fils réservent « photo.png » en même temps : huit noms différents, aucun fichier écrasé
    #[test]
    fn reservation_concurrente() {
        let d = std::env::temp_dir().join(format!("ne-reserver-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let dossier = d.to_str().unwrap().to_string();
        let fils: Vec<_> = (0..8).map(|_| { let dossier = dossier.clone(); std::thread::spawn(move || reserver(&dossier, "photo", "png").unwrap()) }).collect();
        let mut noms: Vec<String> = fils.into_iter().map(|f| f.join().unwrap()).collect();
        noms.sort();
        noms.dedup();
        assert_eq!(noms.len(), 8);
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 8);
        let _ = std::fs::remove_dir_all(&d);
    }

    // ── C0 : codecs détectés ──

    fn fmt(exts: &[&str]) -> FormatEcriture {
        FormatEcriture { nom: "test".into(), extensions: exts.iter().map(|e| e.to_string()).collect(), conteneur: GUID::zeroed(), lisible: true }
    }

    /// PNG et JPEG sont toujours dans WIC sous Windows 11
    #[test]
    fn la_liste_contient_png_et_jpeg() {
        let v = formats_ecriture();
        assert!(v.iter().any(|f| f.conteneur == GUID_ContainerFormatPng && f.extensions.iter().any(|e| e == "png")), "PNG absent : {v:?}");
        assert!(v.iter().any(|f| f.conteneur == GUID_ContainerFormatJpeg && f.extensions.iter().any(|e| e == "jpg" || e == "jpeg")), "JPEG absent : {v:?}");
    }

    /// Un format que WIC n'annonce pas n'est jamais proposé ; un format annoncé l'est
    #[test]
    fn format_non_detecte_jamais_propose() {
        let _com = crate::systeme::GardeCom::multifil();
        assert!(proposes_parmi(&[]).is_empty());
        assert!(proposes_parmi(&[fmt(&["png"]), fmt(&["jpg", "jpeg"])]).is_empty(), "PNG et JPEG ne sont pas des candidats de C1");
        let r: Vec<usize> = proposes_parmi(&[fmt(&["png"]), fmt(&["webp"]), fmt(&["tif", "tiff"])]).into_iter().map(|(k, _)| k).collect();
        assert_eq!(r, vec![2, 3]);
        // Sur ce PC : chaque rang proposé a bien un encodeur annoncé, et les autres sont refusés
        for k in 0..CANDIDATS.len() {
            let annonce = formats_ecriture().iter().any(|d| d.extensions.iter().any(|e| CANDIDATS[k].exts.contains(&e.as_str())));
            assert_eq!(format_propose(k).is_some(), annonce, "{}", CANDIDATS[k].nom);
            if !annonce {
                let d = std::env::temp_dir().join(format!("ne-absent-{}-{k}", std::process::id()));
                std::fs::create_dir_all(&d).unwrap();
                let f = d.join("a.png");
                ecrire_png_synthetique(&f, 8, 8, false);
                assert!(traiter(f.to_str().unwrap(), Traitement::Vers(k)).is_err());
                assert_eq!(std::fs::read_dir(&d).unwrap().count(), 1, "aucun fichier créé");
                let _ = std::fs::remove_dir_all(&d);
            }
        }
    }

    fn chemin_document() -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("docs").join("ui").join("codecs-detectes.md")
    }

    fn generer_document() -> String {
        let mut o = String::from("# Codecs d'images détectés sur ce PC\n\n");
        o.push_str("**Ce fichier est généré par un test** (`images.rs`, `codecs_detectes`) : ne pas l'éditer à la main. Il décrit le PC de l'auteur ; sur un autre PC la liste diffère (WebP, HEIF, AVIF viennent d'extensions du Microsoft Store). Pour le régénérer : `$env:SPACEFILES_REGENERER_CODECS=1; cargo test --release codecs_detectes` (PowerShell).\n\n");
        o.push_str("## Encodeurs WIC (formats que WIC sait ÉCRIRE ici)\n\n| Extensions | Nom du codec | Conteneur (GUID) | Relisible |\n|---|---|---|---|\n");
        let mut v: Vec<&FormatEcriture> = formats_ecriture().iter().collect();
        v.sort_by(|a, b| a.extensions.cmp(&b.extensions));
        for f in &v {
            o.push_str(&format!("| {} | {} | `{:?}` | {} |\n", f.extensions.join(", "), f.nom, f.conteneur, if f.lisible { "oui" } else { "non" }));
        }
        o.push_str("\n## Entrées « CONVERTIR EN … » proposées (menu IMAGES et palette)\n\n| Rang | Format | Extension créée | Proposé ici |\n|---|---|---|---|\n");
        for (k, c) in CANDIDATS.iter().enumerate() {
            o.push_str(&format!("| {k} | {} | .{} | {} |\n", c.nom, c.ext_sortie, if format_propose(k).is_some() { "oui" } else { "non (encodeur absent)" }));
        }
        o.push_str("\nJPG et PNG sont toujours proposés (Windows les fournit). Un format absent de ce tableau n'apparaît dans aucun menu.\n");
        o
    }

    /// Le document décrit le PC : il est réécrit avec `SPACEFILES_REGENERER_CODECS=1` ; sinon on vérifie qu'il existe et
    /// qu'il liste PNG et JPEG (une comparaison exacte échouerait sur un autre PC).
    #[test]
    fn codecs_detectes() {
        let doc = generer_document();
        let chemin = chemin_document();
        if std::env::var_os("SPACEFILES_REGENERER_CODECS").is_some() {
            std::fs::write(&chemin, &doc).expect("écriture de codecs-detectes.md");
            return;
        }
        // Version publiée sur GitHub : docs/ui n'en fait pas partie, il n'y a rien à comparer
        if !chemin.parent().is_some_and(|d| d.exists()) {
            return;
        }
        let lu = std::fs::read_to_string(&chemin).expect("docs/ui/codecs-detectes.md absent : `$env:SPACEFILES_REGENERER_CODECS=1; cargo test --release codecs_detectes`");
        assert!(lu.contains("png") && lu.contains("jpg"), "le document ne liste ni PNG ni JPEG");
    }

    // ── C1 : conversions ──

    /// PNG synthétique l×h : dégradé, avec un quart gauche transparent si `alpha`
    fn ecrire_png_synthetique(chemin: &std::path::Path, l: u32, h: u32, alpha: bool) {
        let _com = crate::systeme::GardeCom::multifil();
        let mut px = Vec::with_capacity((l * h * 4) as usize);
        for y in 0..h {
            for x in 0..l {
                let a = if alpha && x < l / 4 { 0 } else { 255 };
                px.extend_from_slice(&[(x * 255 / l) as u8, (y * 255 / h) as u8, 90, a]);
            }
        }
        unsafe {
            let usine: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).unwrap();
            let image = usine.CreateBitmapFromMemory(l, h, &GUID_WICPixelFormat32bppBGRA, l * 4, &px).unwrap();
            let flux = usine.CreateStream().unwrap();
            flux.InitializeFromFilename(&HSTRING::from(chemin.to_str().unwrap()), windows::Win32::Foundation::GENERIC_WRITE.0).unwrap();
            let enc = usine.CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null()).unwrap();
            enc.Initialize(&flux, WICBitmapEncoderNoCache).unwrap();
            let (mut cadre, mut opt) = (None, None);
            enc.CreateNewFrame(&mut cadre, &mut opt).unwrap();
            let cadre = cadre.unwrap();
            cadre.Initialize(opt.as_ref()).unwrap();
            cadre.SetSize(l, h).unwrap();
            let mut f = GUID_WICPixelFormat32bppBGRA;
            cadre.SetPixelFormat(&mut f).unwrap();
            cadre.WriteSource(&image, std::ptr::null()).unwrap();
            cadre.Commit().unwrap();
            enc.Commit().unwrap();
        }
    }

    /// Dimensions lues par WIC
    fn dimensions(chemin: &str) -> Result<(u32, u32), String> {
        let _com = crate::systeme::GardeCom::multifil();
        unsafe {
            let usine: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).map_err(|e| e.message())?;
            let d = usine.CreateDecoderFromFilename(&HSTRING::from(chemin), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand).map_err(|e| e.message())?;
            let c = d.GetFrame(0).map_err(|e| e.message())?;
            let (mut l, mut h) = (0, 0);
            c.GetSize(&mut l, &mut h).map_err(|e| e.message())?;
            Ok((l, h))
        }
    }

    /// La métadonnée `nom` se lit-elle dans la première image ?
    fn a_la_metadonnee(chemin: &str, nom: &str) -> bool {
        let _com = crate::systeme::GardeCom::multifil();
        // SAFETY: interfaces WIC créées et lâchées sur ce fil
        unsafe {
            let usine: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).unwrap();
            let d = usine.CreateDecoderFromFilename(&HSTRING::from(chemin), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand).unwrap();
            let Ok(lecteur) = d.GetFrame(0).unwrap().GetMetadataQueryReader() else { return false };
            let mut v = PROPVARIANT::default();
            lecteur.GetMetadataByName(&HSTRING::from(nom), &mut v).is_ok()
        }
    }

    /// N3 : une photo avec position GPS et orientation 6 → la copie n'a plus ni EXIF, ni GPS, ni XMP ; elle reste droite ;
    /// l'original ne change pas d'un octet
    #[test]
    fn copie_sans_exif_ni_gps() {
        let _com = crate::systeme::GardeCom::multifil();
        let d = dossier_d_essai("gps");
        let png = d.join("source.png");
        ecrire_png_synthetique(&png, 40, 20, false);
        let jpeg = jpeg_en_memoire(png.to_str().unwrap()).unwrap().0;
        // TIFF petit-boutiste : IFD0 (orientation, renvoi vers GPS), IFD GPS à l'octet 38, latitude à l'octet 68
        let mut tiff = b"II*\0\x08\0\0\0".to_vec();
        let entree = |t: &mut Vec<u8>, id: u16, genre: u16, n: u32, v: u32| {
            t.extend(id.to_le_bytes());
            t.extend(genre.to_le_bytes());
            t.extend(n.to_le_bytes());
            t.extend(v.to_le_bytes());
        };
        tiff.extend(2u16.to_le_bytes());
        entree(&mut tiff, 0x0112, 3, 1, 6);
        entree(&mut tiff, 0x8825, 4, 1, 38);
        tiff.extend(0u32.to_le_bytes());
        tiff.extend(2u16.to_le_bytes());
        entree(&mut tiff, 1, 2, 2, u32::from(b'N'));
        entree(&mut tiff, 2, 5, 3, 68);
        tiff.extend(0u32.to_le_bytes());
        for v in [48u32, 1, 51, 1, 30, 1] {
            tiff.extend(v.to_le_bytes());
        }
        let app1 = |charge: &[u8]| {
            let mut s = vec![0xFF, 0xE1];
            s.extend((charge.len() as u16 + 2).to_be_bytes());
            s.extend_from_slice(charge);
            s
        };
        let mut photo = jpeg[..2].to_vec();
        photo.extend(app1(&[b"Exif\0\0".as_slice(), &tiff].concat()));
        photo.extend(app1(b"http://ns.adobe.com/xap/1.0/\0<x:xmpmeta xmlns:x=\"adobe:ns:meta/\">GPSLatitude</x:xmpmeta>"));
        photo.extend_from_slice(&jpeg[2..]);
        let source = d.join("photo.jpg");
        std::fs::write(&source, &photo).unwrap();
        let chemin = source.to_str().unwrap();
        const GPS: &str = "/app1/ifd/gps/{ushort=2}";
        assert!(a_la_metadonnee(chemin, GPS), "l'image d'essai porte bien une position");

        let copie = traiter(chemin, Traitement::SansMeta).unwrap();
        assert_ne!(copie, chemin);
        assert_eq!(std::fs::read(&source).unwrap(), photo, "original intact");
        assert!(!a_la_metadonnee(&copie, GPS) && !a_la_metadonnee(&copie, "/app1/ifd/{ushort=274}"));
        let octets = std::fs::read(&copie).unwrap();
        for trace in [b"Exif\0\0".as_slice(), b"ns.adobe.com/xap", b"GPS"] {
            assert!(!octets.windows(trace.len()).any(|w| w == trace), "{trace:?} resté dans la copie");
        }
        // Orientation 6 appliquée aux pixels : la copie est debout sans avoir besoin du réglage
        assert_eq!(dimensions(&copie).unwrap(), (20, 40));
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Les machines de GitHub (Windows Server) déclarent l'encodeur HEIF sans avoir le moteur HEVC : l'encodage y échoue.
    /// Toléré là seulement ; sur un PC ordinaire l'échec reste une faute.
    fn heif_sans_moteur(t: Traitement) -> bool {
        std::env::var_os("GITHUB_ACTIONS").is_some() && matches!(t, Traitement::Vers(k) if CANDIDATS[k].nom == "HEIF")
    }

    fn dossier_d_essai(nom: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("ne-{nom}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// PNG → chaque format détecté (avec et sans transparence) : la sortie se relit aux mêmes dimensions, l'original ne bouge pas
    #[test]
    fn conversion_vers_chaque_format_detecte() {
        let _com = crate::systeme::GardeCom::multifil();
        let d = dossier_d_essai("conv");
        let png = d.join("test.png");
        ecrire_png_synthetique(&png, 64, 48, true);
        let chemin = png.to_str().unwrap().to_string();
        let avant = crate::outils::empreinte(&chemin).unwrap();
        let rangs = rangs_proposes();
        eprintln!("formats convertis ici : {:?}", rangs.iter().map(|&k| CANDIDATS[k].nom).collect::<Vec<_>>());
        let mut tous = rangs.iter().map(|&k| (Traitement::Vers(k), CANDIDATS[k].ext_sortie)).collect::<Vec<_>>();
        tous.push((Traitement::Jpg, "jpg"));
        for (t, ext) in tous {
            let ImageTraitee { cree: sortie, fond_blanc: fond, .. } = match traiter_detail(&chemin, t, None) {
                Ok(r) => r,
                Err(e) if heif_sans_moteur(t) => {
                    eprintln!("HEIF non vérifié sur cette machine : {e}");
                    continue;
                }
                Err(e) => panic!("{t:?} : {e}"),
            };
            assert!(sortie.ends_with(&format!("test.{ext}")), "{sortie}");
            assert_ne!(sortie, chemin);
            assert!(std::fs::metadata(&sortie).unwrap().len() > 0, "{t:?} : fichier vide");
            let lisible = match t {
                Traitement::Vers(k) => format_propose(k).unwrap().lisible,
                _ => true,
            };
            if lisible {
                assert_eq!(dimensions(&sortie).unwrap_or_else(|e| panic!("{t:?} : relecture : {e}")), (64, 48), "{t:?}");
            }
            // Un format sans alpha remplace la transparence par du blanc et le dit
            let sans_alpha = matches!(t, Traitement::Jpg) || matches!(t, Traitement::Vers(k) if CANDIDATS[k].nom == "BMP" || CANDIDATS[k].nom == "GIF");
            if sans_alpha {
                assert!(fond, "{t:?} : fond blanc non signalé");
            }
        }
        assert_eq!(crate::outils::empreinte(&chemin).unwrap(), avant, "l'original a changé");
        assert!(png.exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    /// La transparence devient du blanc dans un JPEG (pixel du quart gauche)
    #[test]
    fn transparence_sur_fond_blanc() {
        let _com = crate::systeme::GardeCom::multifil();
        let d = dossier_d_essai("blanc");
        let png = d.join("t.png");
        ecrire_png_synthetique(&png, 32, 32, true);
        let ImageTraitee { cree: jpg, fond_blanc: fond, .. } = traiter_detail(png.to_str().unwrap(), Traitement::Jpg, None).unwrap();
        assert!(fond);
        let _com = crate::systeme::GardeCom::multifil();
        unsafe {
            let usine: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).unwrap();
            let dec = usine.CreateDecoderFromFilename(&HSTRING::from(jpg.as_str()), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand).unwrap();
            let conv = usine.CreateFormatConverter().unwrap();
            conv.Initialize(&dec.GetFrame(0).unwrap(), &GUID_WICPixelFormat32bppBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom).unwrap();
            let mut px = vec![0u8; 32 * 32 * 4];
            conv.CopyPixels(std::ptr::null(), 32 * 4, &mut px).unwrap();
            assert!(px[..3].iter().all(|&c| c > 240), "pixel transparent devenu {:?}", &px[..3]);
        }
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Une image sans transparence ne déclenche pas le message de fond blanc
    #[test]
    fn image_opaque_sans_message_de_fond_blanc() {
        let _com = crate::systeme::GardeCom::multifil();
        let d = dossier_d_essai("opaque");
        let png = d.join("o.png");
        ecrire_png_synthetique(&png, 16, 16, false);
        let ImageTraitee { fond_blanc: fond, .. } = traiter_detail(png.to_str().unwrap(), Traitement::Jpg, None).unwrap();
        assert!(!fond);
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Un nom déjà pris donne « nom 2.ext » : rien n'est écrasé, même format refusé proprement
    #[test]
    fn nom_en_collision_et_meme_format() {
        let _com = crate::systeme::GardeCom::multifil();
        let d = dossier_d_essai("collision");
        let png = d.join("photo.png");
        ecrire_png_synthetique(&png, 16, 16, false);
        let chemin = png.to_str().unwrap();
        let a = traiter_detail(chemin, Traitement::Jpg, None).unwrap().cree;
        let b = traiter_detail(chemin, Traitement::Jpg, None).unwrap().cree;
        assert!(a.ends_with("photo.jpg") && b.ends_with("photo 2.jpg"), "{a} / {b}");
        assert_eq!(traiter_detail(chemin, Traitement::Png, None).unwrap_err(), "DÉJÀ DANS CE FORMAT");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// La qualité choisie arrive à l'encodeur : à 40 le JPEG est plus petit qu'à 95
    #[test]
    fn qualite_passee_a_l_encodeur() {
        let _com = crate::systeme::GardeCom::multifil();
        let d = dossier_d_essai("qualite");
        let png = d.join("q.png");
        ecrire_png_synthetique(&png, 256, 192, false);
        let taille = |q| std::fs::metadata(traiter_detail(png.to_str().unwrap(), Traitement::Jpg, Some(q)).unwrap().cree).unwrap().len();
        let (basse, haute) = (taille(40), taille(95));
        assert!(basse < haute, "qualité 40 : {basse} o, qualité 95 : {haute} o");
        // HEIF et JXR acceptent la même option quand ce PC les écrit
        for k in rangs_proposes().into_iter().filter(|&k| matches!(CANDIDATS[k].nom, "HEIF" | "JXR")) {
            match traiter_detail(png.to_str().unwrap(), Traitement::Vers(k), Some(40)) {
                Ok(_) => {}
                Err(e) if heif_sans_moteur(Traitement::Vers(k)) => eprintln!("HEIF non vérifié sur cette machine : {e}"),
                Err(e) => panic!("{} : {e}", CANDIDATS[k].nom),
            }
        }
        let _ = std::fs::remove_dir_all(&d);
    }
}
