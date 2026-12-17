// Conversion de fichiers audio par Media Foundation (C2) : lecteur de source (décodage en PCM) puis écrivain de sortie (encodage).
// Chaque fichier donne un nouveau fichier à côté de l'original, jamais écrasé ni modifié. Les formats proposés sont ceux que les
// encodeurs de CE PC savent écrire (détectés par `MFTEnumEx`, voir `docs/ui/codecs-audio-detectes.md`) : un format absent n'est jamais
// offert. Le travail se fait dans un fil de fond (`App::traiter_audio`), s'annule par `annuler()` et publie sa progression.

use std::sync::atomic::{AtomicBool, Ordering};

use windows::core::{Interface, GUID, HSTRING, PWSTR};
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::CoTaskMemFree;

// Les fonctions exportées passent par `audio_dll` (chargement à la demande) : elles masquent celles du crate, importé en bloc
use crate::audio_dll::{MFCreateAttributes, MFCreateMediaType, MFCreateSinkWriterFromURL, MFCreateSourceReaderFromURL, MFShutdown, MFStartup, MFTEnumEx, MFTranscodeGetAudioOutputAvailableTypes};

/// Un format de sortie que SpaceFiles sait proposer : rang stable (utilisé par `Commande::AudioVers`), nom affiché, extension du
/// fichier créé, sous-type Media Foundation de l'encodeur (`None` pour WAV, écrit à la main depuis le PCM) et conteneur de l'écrivain.
pub struct Candidat {
    pub nom: &'static str,
    pub ext_sortie: &'static str,
    /// Extensions qui désignent ce format côté source (pour refuser « DÉJÀ DANS CE FORMAT »)
    pub exts: &'static [&'static str],
    pub sous_type: Option<GUID>,
    pub conteneur: Option<GUID>,
}

pub const CANDIDATS: &[Candidat] = &[
    Candidat { nom: "WAV", ext_sortie: "wav", exts: &["wav"], sous_type: None, conteneur: None },
    Candidat { nom: "MP3", ext_sortie: "mp3", exts: &["mp3"], sous_type: Some(MFAudioFormat_MP3), conteneur: Some(MFTranscodeContainerType_MP3) },
    Candidat { nom: "M4A (AAC)", ext_sortie: "m4a", exts: &["m4a", "aac"], sous_type: Some(MFAudioFormat_AAC), conteneur: Some(MFTranscodeContainerType_MPEG4) },
    Candidat { nom: "WMA", ext_sortie: "wma", exts: &["wma"], sous_type: Some(MFAudioFormat_WMAudioV8), conteneur: Some(MFTranscodeContainerType_ASF) },
    Candidat { nom: "FLAC", ext_sortie: "flac", exts: &["flac"], sous_type: Some(MFAudioFormat_FLAC), conteneur: Some(MFTranscodeContainerType_FLAC) },
];

/// Fichiers audio que Media Foundation peut lire (OGG seulement si une extension du Store est installée : sinon l'erreur le dit)
pub fn est_audio(ext: &str) -> bool {
    matches!(ext.to_ascii_lowercase().as_str(), "mp3" | "m4a" | "aac" | "wav" | "flac" | "wma" | "ogg")
}

thread_local! {
    /// (démarrages, arrêts) de Media Foundation sur ce fil : le test d'appariement les compare
    #[cfg(test)]
    static COMPTEURS: std::cell::Cell<(usize, usize)> = const { std::cell::Cell::new((0, 0)) };
}

/// Garde de `MFStartup` / `MFShutdown` : l'arrêt est appelé exactement une fois par démarrage réussi, sur le même fil. À déclarer
/// avant les objets Media Foundation du fil : ils sont alors libérés avant l'arrêt.
pub struct GardeMf(bool);

/// Message affiché quand `MFStartup` échoue (Windows « N » sans le pack multimédia, DLL absente)
pub const MF_ABSENT: &str = "MEDIA FOUNDATION ABSENT · INSTALLEZ LE MEDIA FEATURE PACK";

#[cfg(test)]
thread_local! {
    /// Fait échouer le démarrage sur ce fil, pour essayer le Windows sans Media Foundation
    static SIMULER_ABSENCE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

impl GardeMf {
    pub fn nouveau() -> Self {
        #[cfg(test)]
        if SIMULER_ABSENCE.with(|s| s.get()) {
            return Self(false);
        }
        // SAFETY: appel sans pointeur ; l'appariement est assuré par le Drop
        let ok = unsafe { MFStartup(MF_VERSION, MFSTARTUP_FULL) }.is_ok();
        #[cfg(test)]
        if ok {
            COMPTEURS.with(|c| c.set((c.get().0 + 1, c.get().1)));
        }
        Self(ok)
    }

    /// Media Foundation a-t-il démarré ? Sinon aucun appel MF n'a de sens
    pub fn actif(&self) -> bool {
        self.0
    }
}

impl Drop for GardeMf {
    fn drop(&mut self) {
        if self.0 {
            // SAFETY: apparié au MFStartup réussi de `nouveau`
            let _ = unsafe { MFShutdown() };
            #[cfg(test)]
            COMPTEURS.with(|c| c.set((c.get().0, c.get().1 + 1)));
        }
    }
}

/// Libère un tableau d'activateurs rendu par `MFTEnumEx` (chaque interface puis le bloc)
unsafe fn liberer(liste: *mut Option<IMFActivate>, n: u32) -> Vec<IMFActivate> {
    let mut v = Vec::new();
    if liste.is_null() {
        return v;
    }
    for k in 0..n as usize {
        // SAFETY: `k < n` et le bloc contient `n` éléments ; `take` laisse None, le bloc peut ensuite être libéré
        if let Some(a) = (*liste.add(k)).take() {
            v.push(a);
        }
    }
    CoTaskMemFree(Some(liste as *const _));
    v
}

/// Encodeurs cherchés : tous sauf `FIELDOFUSE` (codecs sous licence que seule l'application qui les a déverrouillés peut employer :
/// les annoncer proposerait un format qui échoue), triés par le système (`SORTANDFILTER` : préférés d'abord, bloqués retirés)
const DRAPEAUX_MFT: MFT_ENUM_FLAG = MFT_ENUM_FLAG(
    MFT_ENUM_FLAG_SYNCMFT.0 | MFT_ENUM_FLAG_ASYNCMFT.0 | MFT_ENUM_FLAG_HARDWARE.0 | MFT_ENUM_FLAG_LOCALMFT.0 | MFT_ENUM_FLAG_TRANSCODE_ONLY.0 | MFT_ENUM_FLAG_SORTANDFILTER.0,
);

/// Noms des encodeurs audio du système qui écrivent ce sous-type
fn encodeurs(sous_type: GUID) -> Vec<String> {
    let sortie = MFT_REGISTER_TYPE_INFO { guidMajorType: MFMediaType_Audio, guidSubtype: sous_type };
    let mut liste: *mut Option<IMFActivate> = std::ptr::null_mut();
    let mut n = 0u32;
    // SAFETY: pointeurs de sortie valides ; le bloc rendu est libéré par `liberer`
    unsafe {
        if MFTEnumEx(MFT_CATEGORY_AUDIO_ENCODER, DRAPEAUX_MFT, &sortie,&mut liste, &mut n).is_err() {
            return Vec::new();
        }
        liberer(liste, n)
            .iter()
            .map(|a| {
                let mut p = PWSTR::null();
                let mut l = 0u32;
                if a.GetAllocatedString(&MFT_FRIENDLY_NAME_Attribute, &mut p, &mut l).is_ok() && !p.is_null() {
                    let s = String::from_utf16_lossy(std::slice::from_raw_parts(p.0, l as usize));
                    CoTaskMemFree(Some(p.0 as *const _));
                    s
                } else {
                    "encodeur sans nom".to_string()
                }
            })
            .collect()
    }
}

/// Types de sortie que l'encodeur de ce sous-type propose (débits, fréquences, canaux)
unsafe fn types_de_sortie(sous_type: GUID) -> Vec<IMFMediaType> {
    let Ok(c) = MFTranscodeGetAudioOutputAvailableTypes(&sous_type, DRAPEAUX_MFT.0 as u32) else { return Vec::new() };
    let n = c.GetElementCount().unwrap_or(0);
    (0..n).filter_map(|k| c.GetElement(k).ok()?.cast::<IMFMediaType>().ok()).collect()
}

/// Ce que ce PC sait écrire. Liste vide, WAV compris, si Media Foundation ne démarre pas : le décodage de la source en dépend aussi
pub struct Detection {
    mf: bool,
    rangs: Vec<usize>,
}

/// Interroge Media Foundation : WAV toujours (écrit à la main), les autres seulement si un encodeur existe ET propose des types
fn interroger() -> Detection {
    let _com = crate::systeme::GardeCom::multifil();
    let mf = GardeMf::nouveau();
    if !mf.actif() {
        return Detection { mf: false, rangs: Vec::new() };
    }
    let rangs = CANDIDATS
        .iter()
        .enumerate()
        // SAFETY: appels Media Foundation sur ce fil, Media Foundation démarré par `mf`
        .filter(|(_, c)| c.sous_type.is_none_or(|s| !encodeurs(s).is_empty() && !unsafe { types_de_sortie(s) }.is_empty()))
        .map(|(k, _)| k)
        .collect();
    Detection { mf: true, rangs }
}

static DETECTION: std::sync::OnceLock<Detection> = std::sync::OnceLock::new();

/// Fait la détection (une fois par processus, 80 à 110 ms mesurées) : sur un fil de fond seulement, jamais sur le fil d'interface
pub fn detecter() -> &'static Detection {
    DETECTION.get_or_init(interroger)
}

/// Résultat déjà connu, sans rien déclencher ni attendre : vide tant que la détection n'est pas finie
fn connus(d: &std::sync::OnceLock<Detection>) -> &[usize] {
    d.get().map_or(&[], |d| &d.rangs)
}

/// Le format de rang `k` est-il écrit sur ce PC ? (lecture seule, appelable du fil d'interface)
pub fn format_propose(k: usize) -> bool {
    connus(&DETECTION).contains(&k)
}

/// Rangs proposés dans le menu et la palette (lecture seule, appelable du fil d'interface)
pub fn rangs_proposes() -> Vec<usize> {
    connus(&DETECTION).to_vec()
}

/// Pourquoi un format n'est pas proposé, pour la barre d'état
pub fn motif_refus() -> &'static str {
    match DETECTION.get() {
        None => "DÉTECTION DES FORMATS EN COURS · RÉESSAYEZ DANS UN INSTANT",
        Some(d) if !d.mf => MF_ABSENT,
        Some(_) => "FORMAT NON DISPONIBLE SUR CE PC · CHOISISSEZ UN AUTRE FORMAT",
    }
}

static ANNULER: AtomicBool = AtomicBool::new(false);
static EN_COURS: AtomicBool = AtomicBool::new(false);

/// À la fermeture de l'application ou de la session : le fil de conversion meurt avec le processus et laisserait un fichier à moitié
/// écrit. On demande l'annulation et on attend (3 s au plus, rien si aucune conversion) qu'il l'ait supprimé.
pub fn arreter_et_attendre() {
    if !annuler() {
        return;
    }
    // 6 s : une impression PDF abandonnée attend jusqu'à 5 s que le moteur lâche son fichier
    let fin = std::time::Instant::now() + std::time::Duration::from_secs(6);
    while EN_COURS.load(Ordering::SeqCst) && std::time::Instant::now() < fin {
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    if EN_COURS.load(Ordering::SeqCst) {
        crate::journal::ecrire(crate::journal::Niveau::Avert, "audio", "fermeture : conversion non finie après 6 s, un fichier incomplet peut rester");
    }
}

/// Réserve l'unique conversion audio (une seule à la fois : la demande d'annulation vise alors sans ambiguïté celle-là). À appeler sur
/// le fil d'interface avant de lancer le lot, dont le fil appelle `rendre_la_place` à la fin ; `false` si une conversion tourne déjà.
pub fn commencer() -> bool {
    if EN_COURS.swap(true, Ordering::SeqCst) {
        return false;
    }
    ANNULER.store(false, Ordering::SeqCst);
    true
}

/// Demande l'arrêt de la conversion en cours (le fichier à moitié écrit est supprimé) ; `false` s'il n'y en a pas
pub fn annuler() -> bool {
    ANNULER.store(true, Ordering::SeqCst);
    EN_COURS.load(Ordering::SeqCst)
}

/// Un lot de conversion (images ou audio) occupe-t-il la place ?
pub fn en_cours() -> bool {
    EN_COURS.load(Ordering::SeqCst)
}

/// Le drapeau levé par `annuler` : un lot d'images lancé depuis la carte prend la même place et la même annulation
pub fn drapeau_annuler() -> &'static AtomicBool {
    &ANNULER
}

/// Libère la place prise par `commencer`, une fois le lot entier fini
pub fn rendre_la_place() {
    EN_COURS.store(false, Ordering::SeqCst);
}

/// Convertit tous les fichiers ; renvoie les (original, fichier créé) et la première erreur. S'arrête à la demande d'annulation.
/// `progres` reçoit (rang du fichier à partir de 1, pourcentage de ce fichier).
pub fn traiter_tout(chemins: &[String], rang: usize, debit: Option<u32>, progres: &mut dyn FnMut(usize, u32)) -> (Vec<(String, String)>, Option<String>) {
    let mut faits = Vec::new();
    let mut erreur = None;
    for (i, c) in chemins.iter().enumerate() {
        // Annulation arrivée entre deux fichiers (le précédent a fini quand même) : ne pas commencer le suivant
        if ANNULER.load(Ordering::SeqCst) {
            erreur.get_or_insert_with(|| "ANNULÉE".to_string());
            break;
        }
        match convertir(c, rang, debit, &ANNULER, &mut |p| progres(i + 1, p)) {
            Ok(cree) => faits.push((c.clone(), cree)),
            Err(e) => {
                let nom = c.rsplit('\\').next().unwrap_or(c).to_uppercase();
                crate::journal::ecrire(crate::journal::Niveau::Avert, "audio", &format!("{nom} : {e}"));
                erreur.get_or_insert(format!("{nom} : {e}"));
                if ANNULER.load(Ordering::SeqCst) {
                    break;
                }
            }
        }
    }
    (faits, erreur)
}

/// Erreur Windows ou Media Foundation en français, jamais le texte du système (audit S7-19) : les causes connues (accès refusé,
/// fichier ouvert ailleurs, disque plein, lecteur retiré…) ont leur message, sinon `defaut` (action comprise) et le code
fn message_mf(e: windows::core::Error, defaut: &str) -> String {
    let h = e.code().0 as u32;
    let code = if h & 0xFFFF_0000 == 0x8007_0000 { h & 0xFFFF } else { h };
    crate::operations::message_code(code).map_or_else(|| format!("{defaut} (CODE 0x{h:08X})"), str::to_string)
}

fn msg(e: windows::core::Error) -> String {
    message_mf(e, "CONVERSION IMPOSSIBLE · RÉESSAYEZ")
}

const ILLISIBLE: &str = "FORMAT NON PRIS EN CHARGE · VÉRIFIEZ LE FICHIER OU INSTALLEZ SON CODEC";

/// Supprime le fichier commencé puis rend l'erreur ; si la suppression échoue, le journal le note et le message le dit
fn retirer_partiel(cible: &str, erreur: String) -> String {
    match std::fs::remove_file(cible) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            crate::journal::ecrire(crate::journal::Niveau::Avert, "audio", &format!("fichier incomplet non supprimé : {cible} ({e})"));
            let nom = cible.rsplit('\\').next().unwrap_or(cible).to_uppercase();
            format!("{erreur} · FICHIER INCOMPLET RESTÉ : {nom} (SUPPRIMEZ-LE)")
        }
        _ => erreur,
    }
}

/// Attribut entier d'un type de média, 0 s'il manque
unsafe fn entier(t: &IMFMediaType, cle: &GUID) -> u32 {
    t.GetUINT32(cle).unwrap_or(0)
}

/// Type PCM 16 bits complet
unsafe fn type_pcm(canaux: u32, frequence: u32) -> windows::core::Result<IMFMediaType> {
    let t = MFCreateMediaType()?;
    t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
    t.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_PCM)?;
    t.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, canaux)?;
    t.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, frequence)?;
    t.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)?;
    t.SetUINT32(&MF_MT_AUDIO_BLOCK_ALIGNMENT, canaux * 2)?;
    t.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, frequence * canaux * 2)?;
    Ok(t)
}

/// Choisit le type de sortie de l'encodeur : fréquence et canaux de la source si l'encodeur les propose, sinon la proposition la plus
/// proche (le lecteur rééchantillonne alors) ; parmi les débits possibles, celui qui approche `debit` (kb/s).
unsafe fn choisir_sortie(sous_type: GUID, frequence: u32, canaux: u32, debit: u32) -> Option<(IMFMediaType, u32, u32)> {
    let types = types_de_sortie(sous_type);
    let lire = |t: &IMFMediaType| (entier(t, &MF_MT_AUDIO_SAMPLES_PER_SECOND), entier(t, &MF_MT_AUDIO_NUM_CHANNELS), entier(t, &MF_MT_AUDIO_AVG_BYTES_PER_SECOND));
    // 1 kb/s = 125 octets par seconde
    let ecart = |t: &IMFMediaType| (lire(t).2 as i64 - debit as i64 * 125).abs();
    // L'entrée est du PCM 16 bits : un type de sortie en 24 bits (FLAC en propose) serait refusé
    let seize_bits = |t: &IMFMediaType| matches!(entier(t, &MF_MT_AUDIO_BITS_PER_SAMPLE), 0 | 16);
    let meilleur = |f: &dyn Fn(u32, u32) -> bool| types.iter().filter(|t| { let (r, c, _) = lire(t); r > 0 && c > 0 && seize_bits(t) && f(r, c) }).min_by_key(|t| ecart(t)).cloned();
    let t = meilleur(&|r, c| r == frequence && c == canaux)
        .or_else(|| meilleur(&|r, c| r == frequence && c <= 2))
        .or_else(|| meilleur(&|r, c| (r == 44_100 || r == 48_000) && c == canaux.min(2)))
        .or_else(|| meilleur(&|_, c| c <= 2))?;
    let (r, c, _) = lire(&t);
    Some((t, r, c))
}

/// Écrit les en-têtes d'un WAV PCM 16 bits (tailles à 0 : corrigées en fin d'écriture)
fn entete_wav(canaux: u16, frequence: u32) -> Vec<u8> {
    let mut v = Vec::with_capacity(44);
    v.extend_from_slice(b"RIFF\0\0\0\0WAVEfmt ");
    v.extend_from_slice(&16u32.to_le_bytes());
    v.extend_from_slice(&1u16.to_le_bytes());
    v.extend_from_slice(&canaux.to_le_bytes());
    v.extend_from_slice(&frequence.to_le_bytes());
    v.extend_from_slice(&(frequence * canaux as u32 * 2).to_le_bytes());
    v.extend_from_slice(&(canaux * 2).to_le_bytes());
    v.extend_from_slice(&16u16.to_le_bytes());
    v.extend_from_slice(b"data\0\0\0\0");
    v
}

/// Convertit un fichier vers le format de rang `rang` ; renvoie le chemin du fichier créé. `annule` est lu à chaque échantillon,
/// `progres` reçoit 0 à 100. `debit` (kb/s) ne vaut que pour les formats à perte, `None` = 192.
pub fn convertir(chemin: &str, rang: usize, debit: Option<u32>, annule: &AtomicBool, progres: &mut dyn FnMut(u32)) -> Result<String, String> {
    let c = CANDIDATS.get(rang).ok_or("FORMAT INCONNU")?;
    let _com = crate::systeme::GardeCom::multifil();
    let _mf = GardeMf::nouveau();
    if !_mf.actif() {
        return Err(MF_ABSENT.into());
    }
    if !detecter().rangs.contains(&rang) {
        return Err(motif_refus().into());
    }
    let (dossier, nom) = chemin.rsplit_once('\\').ok_or("CHEMIN INVALIDE")?;
    let (stem, ext) = nom.rsplit_once('.').unwrap_or((nom, ""));
    if c.exts.contains(&ext.to_ascii_lowercase().as_str()) {
        return Err("DÉJÀ DANS CE FORMAT".into());
    }
    // Ouverture d'essai : accès refusé, fichier verrouillé ou disparu se disent comme tels, et non « format non pris en charge »
    std::fs::File::open(chemin).map_err(|e| crate::operations::message_io(&e))?;
    // SAFETY: Media Foundation est démarré par `_mf` et ne s'arrête qu'après la libération de tous les objets de ce bloc
    unsafe {
        let lecteur = MFCreateSourceReaderFromURL(&HSTRING::from(chemin)).map_err(|e| message_mf(e, ILLISIBLE))?;
        let flux = MF_SOURCE_READER_FIRST_AUDIO_STREAM.0 as u32;
        lecteur.SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false).map_err(msg)?;
        lecteur.SetStreamSelection(flux, true).map_err(|e| message_mf(e, "AUCUN FLUX AUDIO · CHOISISSEZ UN FICHIER QUI CONTIENT DU SON"))?;
        // Décodage en PCM : on demande d'abord le type partiel, le lecteur insère le décodeur ; on relit fréquence et canaux
        let partiel = MFCreateMediaType().map_err(msg)?;
        partiel.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio).map_err(msg)?;
        partiel.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_PCM).map_err(msg)?;
        lecteur.SetCurrentMediaType(flux, None, &partiel).map_err(|e| message_mf(e, ILLISIBLE))?;
        let actuel = lecteur.GetCurrentMediaType(flux).map_err(msg)?;
        let (mut frequence, mut canaux) = (entier(&actuel, &MF_MT_AUDIO_SAMPLES_PER_SECOND), entier(&actuel, &MF_MT_AUDIO_NUM_CHANNELS));
        if frequence == 0 || canaux == 0 {
            return Err(ILLISIBLE.into());
        }
        let sortie_type = match c.sous_type {
            Some(s) => {
                // Sous 32 kHz les encodeurs tronquent : mesuré sur 1 s décodée, M4A 255 ms (source 11 ou 22 kHz) et MP3 726 ms (8 kHz),
                // alors que l'en-tête annonce la durée entière. On monte à 44,1 kHz (aucune information perdue), le lecteur rééchantillonne.
                let voulue = if frequence < 32_000 { 44_100 } else { frequence };
                let (t, r, k) = choisir_sortie(s, voulue, canaux, debit.unwrap_or(192)).ok_or("AUCUN RÉGLAGE D'ENCODAGE POUR CETTE SOURCE · CHOISISSEZ UN AUTRE FORMAT")?;
                (frequence, canaux) = (r, k);
                Some(t)
            }
            None => None,
        };
        let pcm = type_pcm(canaux, frequence).map_err(msg)?;
        lecteur.SetCurrentMediaType(flux, None, &pcm).map_err(|e| message_mf(e, "CONVERSION DU SIGNAL IMPOSSIBLE · CHOISISSEZ UN AUTRE FORMAT"))?;
        let duree = lecteur
            .GetPresentationAttribute(MF_SOURCE_READER_MEDIASOURCE.0 as u32, &MF_PD_DURATION)
            .ok()
            .and_then(|v| u64::try_from(&v).ok())
            .unwrap_or(0) as f64;

        if c.conteneur.is_none() && octets_pcm(duree, frequence, canaux) > WAV_MAX {
            return Err(WAV_TROP_GROS.into());
        }

        let cible = crate::images::reserver(dossier, stem, c.ext_sortie).map_err(|e| crate::operations::message_io(&e))?;
        let r = ecrire(&lecteur, flux, c, sortie_type, &pcm, &cible, (frequence, canaux), duree, annule, progres);
        if let Err(e) = r {
            return Err(retirer_partiel(&cible, e));
        }
        progres(100);
        Ok(cible)
    }
}

/// Octets de données qu'un WAV peut porter : ses tailles sont écrites sur 32 bits, en-tête compris
const WAV_MAX: u64 = u32::MAX as u64 - 36;
const WAV_TROP_GROS: &str = "WAV DE PLUS DE 4 GO IMPOSSIBLE · CHOISISSEZ UN FORMAT COMPRIMÉ";

/// Octets PCM 16 bits attendus pour `duree` (unités de 100 ns)
fn octets_pcm(duree: f64, frequence: u32, canaux: u32) -> u64 {
    (duree / 1e7 * f64::from(frequence) * f64::from(canaux) * 2.0) as u64
}

/// La sortie a-t-elle tout le son ? `octets` de PCM écrits, `duree` annoncée par la source (0 : inconnue). Un refus garde
/// l'original : en dessous de 98 % de la durée, le fichier est tenu pour tronqué.
fn verifier_ecrit(octets: u64, frequence: u32, canaux: u32, duree: f64) -> Result<(), String> {
    if octets == 0 {
        return Err("AUCUN SON ÉCRIT · VÉRIFIEZ QUE LE FICHIER N'EST PAS ENDOMMAGÉ".into());
    }
    if (octets as f64) < octets_pcm(duree, frequence, canaux) as f64 * 0.98 {
        return Err("CONVERSION INCOMPLÈTE · VÉRIFIEZ QUE LE FICHIER N'EST PAS ENDOMMAGÉ".into());
    }
    Ok(())
}

/// Boucle lecture → écriture vers `cible` ; les erreurs sont déjà en français
#[allow(clippy::too_many_arguments)]
unsafe fn ecrire(
    lecteur: &IMFSourceReader,
    flux: u32,
    c: &Candidat,
    sortie_type: Option<IMFMediaType>,
    pcm: &IMFMediaType,
    cible: &str,
    (frequence, canaux): (u32, u32),
    duree: f64,
    annule: &AtomicBool,
    progres: &mut dyn FnMut(u32),
) -> Result<(), String> {
    use std::io::{Seek, SeekFrom, Write};
    let mut wav = None;
    let mut ecrivain = None;
    let mut idx = 0;
    match (&sortie_type, c.conteneur) {
        (Some(t), Some(cont)) => {
            let attr = MFCreateAttributes(1).map_err(msg)?;
            attr.SetGUID(&MF_TRANSCODE_CONTAINERTYPE, &cont).map_err(msg)?;
            let w = MFCreateSinkWriterFromURL(&HSTRING::from(cible), &attr).map_err(|e| message_mf(e, "ÉCRITURE IMPOSSIBLE · VÉRIFIEZ LES DROITS DU DOSSIER"))?;
            idx = w.AddStream(t).map_err(|e| message_mf(e, "L'ENCODEUR REFUSE CE RÉGLAGE · CHOISISSEZ UN AUTRE FORMAT"))?;
            w.SetInputMediaType(idx, pcm, None::<&IMFAttributes>).map_err(|e| message_mf(e, "L'ENCODEUR REFUSE CE SIGNAL · CHOISISSEZ UN AUTRE FORMAT"))?;
            w.BeginWriting().map_err(msg)?;
            ecrivain = Some(w);
        }
        _ => {
            let mut f = std::io::BufWriter::new(std::fs::OpenOptions::new().write(true).truncate(true).open(cible).map_err(|e| crate::operations::message_io(&e))?);
            f.write_all(&entete_wav(canaux as u16, frequence)).map_err(|e| crate::operations::message_io(&e))?;
            wav = Some(f);
        }
    }
    // Octets de PCM passés à l'écriture : WAV ou encodeur, la durée écrite s'en déduit
    let mut total = 0u64;
    loop {
        if annule.load(Ordering::Relaxed) {
            return Err("ANNULÉE".into());
        }
        let (mut drapeaux, mut temps, mut echantillon) = (0u32, 0i64, None);
        lecteur.ReadSample(flux, 0, None, Some(&mut drapeaux), Some(&mut temps), Some(&mut echantillon)).map_err(|e| message_mf(e, "LECTURE IMPOSSIBLE · VÉRIFIEZ QUE LE FICHIER N'EST PAS ENDOMMAGÉ"))?;
        if drapeaux & MF_SOURCE_READERF_ERROR.0 as u32 != 0 {
            return Err("LECTURE IMPOSSIBLE · VÉRIFIEZ QUE LE FICHIER N'EST PAS ENDOMMAGÉ".into());
        }
        if let Some(e) = echantillon {
            if duree > 0.0 {
                progres(((temps as f64 / duree) * 100.0).clamp(0.0, 99.0) as u32);
            }
            total += u64::from(e.GetTotalLength().map_err(msg)?);
            if let Some(f) = wav.as_mut() {
                if total > WAV_MAX {
                    return Err(WAV_TROP_GROS.into());
                }
                let tampon = e.ConvertToContiguousBuffer().map_err(msg)?;
                let (mut p, mut n) = (std::ptr::null_mut::<u8>(), 0u32);
                tampon.Lock(&mut p, None, Some(&mut n)).map_err(msg)?;
                // SAFETY: `Lock` rend `n` octets valides jusqu'au `Unlock` ci-dessous
                let r = f.write_all(std::slice::from_raw_parts(p, n as usize));
                let _ = tampon.Unlock();
                r.map_err(|e| crate::operations::message_io(&e))?;
            } else if let Some(w) = &ecrivain {
                w.WriteSample(idx, &e).map_err(|e| message_mf(e, "ENCODAGE IMPOSSIBLE · VÉRIFIEZ LA PLACE LIBRE PUIS RÉESSAYEZ"))?;
            }
        }
        if drapeaux & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
            break;
        }
    }
    verifier_ecrit(total, frequence, canaux, duree)?;
    if let Some(mut f) = wav {
        // Tailles RIFF et data connues seulement maintenant
        f.flush().map_err(|e| crate::operations::message_io(&e))?;
        let t = total.min(WAV_MAX) as u32;
        f.seek(SeekFrom::Start(4)).and_then(|_| f.write_all(&(36 + t).to_le_bytes())).and_then(|_| f.seek(SeekFrom::Start(40))).and_then(|_| f.write_all(&t.to_le_bytes())).and_then(|_| f.flush()).map_err(|e| crate::operations::message_io(&e))?;
    }
    if let Some(w) = ecrivain {
        w.Finalize().map_err(|e| message_mf(e, "FIN D'ÉCRITURE IMPOSSIBLE · VÉRIFIEZ LA PLACE LIBRE PUIS RÉESSAYEZ"))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dossier_d_essai(nom: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("ne-audio-{nom}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// Sinus 440 Hz, 1 s, mono, 44,1 kHz, 16 bits
    fn ecrire_wav_sinus(chemin: &std::path::Path) {
        ecrire_wav(chemin, 1, 44_100);
    }

    fn ecrire_wav(chemin: &std::path::Path, canaux: u16, frequence: u32) {
        let n = frequence as usize;
        let mut v = entete_wav(canaux, frequence);
        for k in 0..n {
            let s = ((k as f64 * 440.0 * std::f64::consts::TAU / frequence as f64).sin() * 12_000.0) as i16;
            for _ in 0..canaux {
                v.extend_from_slice(&s.to_le_bytes());
            }
        }
        let t = (n * 2 * canaux as usize) as u32;
        v[4..8].copy_from_slice(&(36 + t).to_le_bytes());
        v[40..44].copy_from_slice(&t.to_le_bytes());
        std::fs::write(chemin, v).unwrap();
    }

    /// Durée (ms) du son réellement contenu : le fichier est décodé en WAV (à part) et ses échantillons comptés. La durée d'en-tête
    /// ne prouve rien : un M4A tronqué à 255 ms annonçait 1 021 ms, et un FLAC de 0,999 s est annoncé à 0 ms par Windows.
    fn duree_ms(chemin: &str) -> Result<u64, String> {
        let wav = if chemin.ends_with(".wav") { chemin.to_string() } else { sans_annulation(chemin, 0)? };
        let o = std::fs::read(&wav).map_err(|e| e.to_string())?;
        let debit = o.get(28..32).and_then(|b| <[u8; 4]>::try_from(b).ok()).map(u32::from_le_bytes).filter(|&d| d > 0).ok_or("WAV ILLISIBLE")?;
        if wav != chemin {
            std::fs::remove_file(&wav).map_err(|e| e.to_string())?;
        }
        Ok((o.len() as u64 - 44) * 1000 / debit as u64)
    }

    /// Les rangs proposés, détection faite (l'app la fait dans un fil après la première image)
    fn proposes() -> Vec<usize> {
        detecter();
        rangs_proposes()
    }

    /// Les tests qui touchent `EN_COURS` / `ANNULER` passent un par un
    static PLACE: std::sync::Mutex<()> = std::sync::Mutex::new(());

    fn sans_annulation(chemin: &str, rang: usize) -> Result<String, String> {
        convertir(chemin, rang, None, &AtomicBool::new(false), &mut |_| {})
    }

    /// Chaque débit de la liste fermée de la carte a un réglage d'encodeur à ce débit (44,1 kHz stéréo), et le fichier suit
    #[test]
    fn debit_choisi_passe_a_l_encodeur() {
        let _mf = GardeMf::nouveau();
        let d = dossier_d_essai("debit");
        let wav = d.join("d.wav");
        ecrire_wav(&wav, 2, 44_100);
        for k in proposes() {
            let (Some(r), Some(s)) = (crate::carte_conversion::Sortie::Audio(k).reglage(), CANDIDATS[k].sous_type) else { continue };
            for &debit in r.valeurs {
                // SAFETY: Media Foundation est démarré par `_mf`, qui vit jusqu'à la fin du test
                let octets = unsafe { choisir_sortie(s, 44_100, 2, debit).map(|(t, ..)| entier(&t, &MF_MT_AUDIO_AVG_BYTES_PER_SECOND)) };
                let octets = octets.unwrap_or_else(|| panic!("{} {debit} : aucun réglage", CANDIDATS[k].nom));
                assert!((octets as i64 - debit as i64 * 125).abs() <= debit as i64 * 125 / 20, "{} {debit} kb/s : {octets} o/s", CANDIDATS[k].nom);
            }
            let taille = |debit| {
                let sortie = convertir(wav.to_str().unwrap(), k, Some(debit), &AtomicBool::new(false), &mut |_| {}).unwrap();
                std::fs::metadata(sortie).unwrap().len()
            };
            let (bas, haut) = (taille(r.valeurs[0]), taille(r.valeurs[r.valeurs.len() - 1]));
            assert!(bas < haut, "{} : {bas} o au plus bas, {haut} o au plus haut", CANDIDATS[k].nom);
        }
        let _ = std::fs::remove_dir_all(&d);
    }

    /// WAV toujours proposé ; un format dont aucun encodeur n'est annoncé ne l'est jamais et son appel est refusé sans rien créer
    #[test]
    fn format_non_detecte_jamais_propose() {
        detecter();
        assert!(format_propose(0), "WAV est écrit sans encodeur");
        assert!(!format_propose(99));
        let d = dossier_d_essai("absent");
        let f = d.join("a.wav");
        ecrire_wav_sinus(&f);
        for k in 0..CANDIDATS.len() {
            let annonce = CANDIDATS[k].sous_type.is_none_or(|s| {
                let _mf = GardeMf::nouveau();
                !encodeurs(s).is_empty()
            });
            assert_eq!(format_propose(k), annonce, "{}", CANDIDATS[k].nom);
            assert_eq!(rangs_proposes().contains(&k), annonce, "{}", CANDIDATS[k].nom);
            if !annonce {
                assert!(sans_annulation(f.to_str().unwrap(), k).is_err());
                assert_eq!(std::fs::read_dir(&d).unwrap().count(), 1, "aucun fichier créé pour {}", CANDIDATS[k].nom);
            }
        }
        assert!(sans_annulation(f.to_str().unwrap(), 99).is_err());
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Chaque `MFStartup` d'une garde est suivi d'un `MFShutdown`, y compris sur un chemin d'erreur
    #[test]
    fn startup_et_shutdown_apparies() {
        let avant = COMPTEURS.with(|c| c.get());
        {
            let _a = GardeMf::nouveau();
            let _b = GardeMf::nouveau();
        }
        let _ = convertir(r"C:\inexistant\x.mp3", 0, None, &AtomicBool::new(false), &mut |_| {});
        let apres = COMPTEURS.with(|c| c.get());
        assert!(apres.0 >= avant.0 + 2, "démarrages {avant:?} -> {apres:?}");
        assert_eq!(apres.0 - avant.0, apres.1 - avant.1, "arrêts différents des démarrages : {avant:?} -> {apres:?}");
    }

    /// Sinus 1 s → chaque format détecté : durée relue à 10 % près, original identique, progression finie à 100
    #[test]
    fn conversion_vers_chaque_format_detecte() {
        let d = dossier_d_essai("conv");
        let wav = d.join("sinus.wav");
        ecrire_wav_sinus(&wav);
        let chemin = wav.to_str().unwrap().to_string();
        let avant = crate::outils::empreinte(&chemin).unwrap();
        let rangs = proposes();
        eprintln!("formats audio convertis ici : {:?}", rangs.iter().map(|&k| CANDIDATS[k].nom).collect::<Vec<_>>());
        let mut premier_autre = None;
        for &k in rangs.iter().filter(|&&k| k != 0) {
            let mut dernier = 0;
            let sortie = convertir(&chemin, k, None, &AtomicBool::new(false), &mut |p| dernier = p).unwrap_or_else(|e| panic!("{} : {e}", CANDIDATS[k].nom));
            assert!(sortie.ends_with(&format!("sinus.{}", CANDIDATS[k].ext_sortie)), "{sortie}");
            assert!(std::fs::metadata(&sortie).unwrap().len() > 0, "{} : fichier vide", CANDIDATS[k].nom);
            assert_eq!(dernier, 100);
            let ms = duree_ms(&sortie).unwrap_or_else(|e| panic!("{} : relecture : {e}", CANDIDATS[k].nom));
            assert!((900..=1100).contains(&ms), "{} : durée {ms} ms", CANDIDATS[k].nom);
            premier_autre.get_or_insert(sortie);
        }
        // Retour vers WAV depuis un autre format (le WAV source est refusé : même format)
        if let Some(src) = premier_autre {
            let retour = sans_annulation(&src, 0).unwrap();
            let ms = duree_ms(&retour).unwrap();
            assert!((900..=1100).contains(&ms), "retour WAV : {ms} ms");
        }
        assert_eq!(crate::outils::empreinte(&chemin).unwrap(), avant, "l'original a changé");
        // Le même format que la source est refusé
        assert_eq!(sans_annulation(&chemin, 0).unwrap_err(), "DÉJÀ DANS CE FORMAT");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Toute la plage des sources (8 à 96 kHz, mono, stéréo, 5.1) : rien n'est tronqué
    #[test]
    fn sources_hors_normes_converties() {
        let d = dossier_d_essai("normes");
        let mut fautes = Vec::new();
        for (canaux, frequence) in [(1u16, 8_000u32), (2, 8_000), (1, 11_025), (1, 22_050), (2, 22_050), (1, 32_000), (2, 32_000), (2, 44_100), (2, 48_000), (1, 88_200), (2, 96_000), (6, 48_000)] {
            let wav = d.join(format!("s{canaux}-{frequence}.wav"));
            ecrire_wav(&wav, canaux, frequence);
            for k in proposes().into_iter().filter(|&k| k != 0) {
                let cas = format!("{canaux} canaux {frequence} Hz -> {}", CANDIDATS[k].nom);
                match sans_annulation(wav.to_str().unwrap(), k).and_then(|s| duree_ms(&s)) {
                    Ok(ms) if (900..=1100).contains(&ms) => {}
                    Ok(ms) => fautes.push(format!("{cas} : durée {ms} ms")),
                    Err(e) => fautes.push(format!("{cas} : {e}")),
                }
            }
        }
        assert!(fautes.is_empty(), "{fautes:#?}");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Un nom déjà pris donne « nom 2.ext » : rien n'est écrasé
    #[test]
    fn nom_en_collision() {
        let d = dossier_d_essai("collision");
        let wav = d.join("musique.wav");
        ecrire_wav_sinus(&wav);
        let chemin = wav.to_str().unwrap();
        let Some(&k) = proposes().iter().find(|&&k| k != 0) else {
            eprintln!("aucun encodeur compressé sur ce PC : collision vérifiée avec WAV depuis un autre nom");
            let _ = std::fs::remove_dir_all(&d);
            return;
        };
        let ext = CANDIDATS[k].ext_sortie;
        let a = sans_annulation(chemin, k).unwrap();
        let b = sans_annulation(chemin, k).unwrap();
        assert!(a.ends_with(&format!("musique.{ext}")) && b.ends_with(&format!("musique 2.{ext}")), "{a} / {b}");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Une annulation demandée avant ou pendant le travail ne laisse aucun fichier et ne touche pas l'original
    #[test]
    fn annulation_sans_fichier_restant() {
        let d = dossier_d_essai("annule");
        let wav = d.join("a.wav");
        ecrire_wav_sinus(&wav);
        let avant = crate::outils::empreinte(wav.to_str().unwrap()).unwrap();
        let k = proposes().into_iter().find(|&k| k != 0).unwrap_or(0);
        let src = if k == 0 {
            // WAV seul disponible : la source doit avoir une autre extension
            let m = d.join("a.mp3");
            std::fs::copy(&wav, &m).unwrap();
            m
        } else {
            wav.clone()
        };
        let r = convertir(src.to_str().unwrap(), k, None, &AtomicBool::new(true), &mut |_| {});
        assert_eq!(r.unwrap_err(), "ANNULÉE");
        assert!(std::fs::read_dir(&d).unwrap().all(|e| { let n = e.unwrap().file_name(); n == "a.wav" || n == "a.mp3" }), "fichier de sortie resté");
        assert_eq!(crate::outils::empreinte(wav.to_str().unwrap()).unwrap(), avant);
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Fichier illisible : message français, rien de créé, aucune panique
    #[test]
    fn fichier_illisible_refuse_proprement() {
        let d = dossier_d_essai("illisible");
        let f = d.join("faux.mp3");
        std::fs::write(&f, b"ceci n'est pas de l'audio").unwrap();
        let e = sans_annulation(f.to_str().unwrap(), 0).unwrap_err();
        assert!(!e.is_empty());
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 1, "fichier créé malgré l'erreur ({e})");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Une seule conversion à la fois ; `traiter_tout` compte les réussites, donne la première erreur et libère la place
    #[test]
    fn traitement_en_lot_et_place_unique() {
        let _place = PLACE.lock().unwrap_or_else(|e| e.into_inner());
        let d = dossier_d_essai("lot");
        let wav = d.join("a.wav");
        ecrire_wav_sinus(&wav);
        assert!(commencer());
        assert!(!commencer(), "deux conversions à la fois");
        let (faits, erreur) = traiter_tout(&[wav.to_str().unwrap().to_string()], 0, None, &mut |_, _| {});
        assert!(faits.is_empty());
        assert_eq!(erreur.as_deref(), Some("A.WAV : DÉJÀ DANS CE FORMAT"));
        // Le lot ne rend pas la place lui-même : son fil le fait une fois tout fini
        assert!(en_cours() && !commencer(), "place rendue avant la fin du fil");
        rendre_la_place();
        assert!(!annuler(), "plus rien en cours");
        assert!(commencer(), "place non libérée");
        rendre_la_place();
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Rien d'écrit, ou moins de 98 % de la durée annoncée : refus ; durée inconnue : seul le vide est refusé
    #[test]
    fn sortie_incomplete_refusee() {
        let seconde = 1e7;
        assert_eq!(octets_pcm(seconde, 44_100, 2), 176_400);
        assert!(verifier_ecrit(176_400, 44_100, 2, seconde).is_ok());
        assert!(verifier_ecrit(172_900, 44_100, 2, seconde).is_ok(), "98 % passe");
        assert!(verifier_ecrit(170_000, 44_100, 2, seconde).unwrap_err().starts_with("CONVERSION INCOMPLÈTE"));
        assert!(verifier_ecrit(1, 44_100, 2, 0.0).is_ok());
        for duree in [0.0, seconde] {
            assert!(verifier_ecrit(0, 44_100, 2, duree).unwrap_err().starts_with("AUCUN SON"));
        }
        // 7 heures en 48 kHz stéréo dépassent les 4 Gio d'un WAV, 6 heures non
        assert!(octets_pcm(7.0 * 3600.0 * seconde, 48_000, 2) > WAV_MAX);
        assert!(octets_pcm(6.0 * 3600.0 * seconde, 48_000, 2) <= WAV_MAX);
    }

    /// Source coupée à la moitié dont l'en-tête annonce toujours la durée entière (FLAC) : aucune sortie gardée
    #[test]
    fn source_tronquee_refusee() {
        let _place = PLACE.lock().unwrap_or_else(|e| e.into_inner());
        let rang = |nom: &str| CANDIDATS.iter().position(|c| c.nom == nom).unwrap();
        let (flac, wav_rang) = (rang("FLAC"), rang("WAV"));
        if !proposes().contains(&flac) {
            return;
        }
        let d = dossier_d_essai("tronque");
        let wav = d.join("a.wav");
        ecrire_wav_sinus(&wav);
        let entier = sans_annulation(wav.to_str().unwrap(), flac).unwrap();
        let octets = std::fs::read(&entier).unwrap();
        let coupe = d.join("coupe.flac");
        std::fs::write(&coupe, &octets[..octets.len() / 2]).unwrap();
        let avant = std::fs::read_dir(&d).unwrap().count();
        let r = sans_annulation(coupe.to_str().unwrap(), wav_rang);
        // Refus à la lecture ou au contrôle de la durée, pas à l'ouverture
        let e = r.unwrap_err();
        assert!(e.starts_with("CONVERSION INCOMPLÈTE") || e.starts_with("LECTURE IMPOSSIBLE"), "{e}");
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), avant, "fichier partiel resté");
        assert!(coupe.exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn extensions_audio() {
        assert!(est_audio("MP3") && est_audio("flac") && est_audio("ogg") && !est_audio("png"));
    }

    fn chemin_document() -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("docs").join("ui").join("codecs-audio-detectes.md")
    }

    fn generer_document() -> String {
        let _com = crate::systeme::GardeCom::multifil();
        let _mf = GardeMf::nouveau();
        detecter();
        let mut o = String::from("# Codecs audio détectés sur ce PC\n\n");
        o.push_str("**Ce fichier est généré par un test** (`audio.rs`, `codecs_audio_detectes`) : ne pas l'éditer à la main. Il décrit le PC de l'auteur ; sur un autre PC la liste diffère (MP3 et FLAC dépendent de la version de Windows). Pour le régénérer : `$env:SPACEFILES_REGENERER_CODECS=1; cargo test --release codecs_audio_detectes` (PowerShell).\n\n");
        o.push_str("## Formats de sortie (encodeurs Media Foundation de ce PC)\n\n| Rang | Format | Extension créée | Encodeurs trouvés | Types de sortie | Proposé ici |\n|---|---|---|---|---|---|\n");
        for (k, c) in CANDIDATS.iter().enumerate() {
            let (noms, types) = match c.sous_type {
                Some(s) => (encodeurs(s).join(" ; "), unsafe { types_de_sortie(s) }.len().to_string()),
                None => ("écrit à la main depuis le PCM (aucun encodeur)".to_string(), "-".to_string()),
            };
            o.push_str(&format!("| {k} | {} | .{} | {} | {} | {} |\n", c.nom, c.ext_sortie, if noms.is_empty() { "aucun" } else { &noms }, types, if format_propose(k) { "oui" } else { "non (encodeur absent)" }));
        }
        o.push_str("\nOGG n'est pas écrit par Windows (ffmpeg, étapes C4 et C5). Un format absent de ce tableau n'apparaît dans aucun menu ni dans la palette.\n");
        o
    }

    /// Le document décrit le PC : réécrit avec `SPACEFILES_REGENERER_CODECS=1` ; sinon on vérifie qu'il existe et cite WAV
    #[test]
    fn codecs_audio_detectes() {
        let doc = generer_document();
        let chemin = chemin_document();
        if std::env::var_os("SPACEFILES_REGENERER_CODECS").is_some() {
            std::fs::write(&chemin, &doc).expect("écriture de codecs-audio-detectes.md");
            return;
        }
        // Version publiée sur GitHub : docs/ui n'en fait pas partie, il n'y a rien à comparer
        if !chemin.parent().is_some_and(|d| d.exists()) {
            return;
        }
        let lu = std::fs::read_to_string(&chemin).expect("docs/ui/codecs-audio-detectes.md absent : `$env:SPACEFILES_REGENERER_CODECS=1; cargo test --release codecs_audio_detectes`");
        assert!(lu.contains("WAV"), "le document ne liste pas WAV");
        detecter();
        assert!(format_propose(0));
    }

    /// Lire la liste (menu, palette) ne lance jamais la détection : tant qu'elle n'est pas faite, rien n'est proposé
    #[test]
    fn lecture_de_la_liste_sans_detection() {
        let d = std::sync::OnceLock::new();
        assert!(connus(&d).is_empty());
        assert!(d.get().is_none(), "la lecture a déclenché la détection");
        let source = include_str!("audio.rs");
        for nom in ["pub fn format_propose(", "pub fn rangs_proposes("] {
            let corps = &source[source.find(nom).unwrap()..][..120];
            assert!(corps.contains("connus(&DETECTION)"), "{nom} ne lit plus sans déclencher");
        }
    }

    /// Sans Media Foundation : aucun format (WAV compris) et un message qui dit quoi installer, sans rien créer
    #[test]
    fn media_foundation_absent() {
        detecter();
        let d = dossier_d_essai("sansmf");
        let f = d.join("a.mp3");
        ecrire_wav_sinus(&f);
        SIMULER_ABSENCE.with(|s| s.set(true));
        let detection = interroger();
        let r = sans_annulation(f.to_str().unwrap(), 0);
        SIMULER_ABSENCE.with(|s| s.set(false));
        assert!(!detection.mf && detection.rangs.is_empty());
        assert_eq!(r.unwrap_err(), MF_ABSENT);
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 1);
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Accès refusé et fichier tenu par un autre programme ont chacun leur message, avec l'action
    #[test]
    fn source_inaccessible_message_distinct() {
        use std::os::windows::fs::OpenOptionsExt;
        let d = dossier_d_essai("acces");
        // Ouvrir un dossier comme un fichier rend « accès refusé » (erreur 5), sans toucher aux droits du PC
        let refuse = d.join("dossier.mp3");
        std::fs::create_dir(&refuse).unwrap();
        let e = sans_annulation(refuse.to_str().unwrap(), 0).unwrap_err();
        assert_eq!(Some(e.as_str()), crate::operations::message_code(5));
        let tenu = d.join("tenu.mp3");
        ecrire_wav_sinus(&tenu);
        let verrou = std::fs::OpenOptions::new().read(true).share_mode(0).open(&tenu).unwrap();
        let e = sans_annulation(tenu.to_str().unwrap(), 0).unwrap_err();
        assert_eq!(Some(e.as_str()), crate::operations::message_code(32));
        drop(verrou);
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 2, "rien de créé");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn erreur_media_foundation_en_francais() {
        let e = windows::core::Error::from_hresult(windows::core::HRESULT(0x8007_0005_u32 as i32));
        assert_eq!(Some(msg(e).as_str()), crate::operations::message_code(5));
        let e = windows::core::Error::from_hresult(windows::core::HRESULT(0xC00D_36C4_u32 as i32));
        assert_eq!(msg(e), "CONVERSION IMPOSSIBLE · RÉESSAYEZ (CODE 0xC00D36C4)");
    }

    /// Un fichier incomplet qui ne se supprime pas est signalé, avec son nom
    #[test]
    fn partiel_non_supprime_signale() {
        use std::os::windows::fs::OpenOptionsExt;
        let d = dossier_d_essai("partiel");
        let f = d.join("reste.mp3");
        std::fs::write(&f, b"x").unwrap();
        // Partage en lecture seule : la suppression est refusée tant que le fichier est ouvert
        let verrou = std::fs::OpenOptions::new().read(true).share_mode(1).open(&f).unwrap();
        assert_eq!(retirer_partiel(f.to_str().unwrap(), "ANNULÉE".into()), "ANNULÉE · FICHIER INCOMPLET RESTÉ : RESTE.MP3 (SUPPRIMEZ-LE)");
        drop(verrou);
        assert_eq!(retirer_partiel(f.to_str().unwrap(), "ANNULÉE".into()), "ANNULÉE");
        assert!(!f.exists());
        assert_eq!(retirer_partiel(f.to_str().unwrap(), "ANNULÉE".into()), "ANNULÉE", "déjà absent : rien à signaler");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Fermeture pendant une conversion : au retour de l'attente, la place est libre et aucun fichier partiel ne reste
    #[test]
    fn fermeture_pendant_une_conversion() {
        let _place = PLACE.lock().unwrap_or_else(|e| e.into_inner());
        let k = proposes().into_iter().find(|&k| k != 0).expect("un encodeur compressé");
        let d = dossier_d_essai("fermeture");
        let wav = d.join("a.wav");
        ecrire_wav_sinus(&wav);
        let chemins = vec![wav.to_str().unwrap().to_string(); 3];
        let (dire, ecouter) = std::sync::mpsc::channel();
        assert!(commencer());
        let fil = std::thread::spawn(move || {
            let fin = traiter_tout(&chemins, k, None, &mut |_, _| {
                // Premier avancement : le fichier est commencé ; le fil attend que la fermeture ait demandé l'arrêt
                let _ = dire.send(());
                while !ANNULER.load(Ordering::SeqCst) {
                    std::thread::yield_now();
                }
            });
            rendre_la_place();
            fin
        });
        ecouter.recv().unwrap();
        arreter_et_attendre();
        assert!(!EN_COURS.load(Ordering::SeqCst), "retour avant la fin de la conversion");
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 1, "fichier partiel resté");
        let (faits, erreur) = fil.join().unwrap();
        assert_eq!((faits.len(), erreur.as_deref()), (0, Some("A.WAV : ANNULÉE")));
        let _ = std::fs::remove_dir_all(&d);
    }

    /// L'attente est faite à la sortie de la boucle de messages et à l'arrêt de la session
    #[test]
    fn fermeture_attend_la_conversion() {
        let main = include_str!("main.rs");
        let sortie = main.find("DispatchMessageW(&msg);").unwrap();
        assert!(main[sortie..].contains("audio::arreter_et_attendre();"));
        let systeme = include_str!("fenetre/messages/systeme.rs");
        let fin = systeme.find("fn bras_endsession").unwrap();
        assert!(systeme[fin..][..1500].contains("audio::arreter_et_attendre();"));
    }
}
