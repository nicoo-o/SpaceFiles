// Conversion vidéo et audio par ffmpeg (étape 17, C5) : liste fermée des formats, arguments fixes par format (seuls les chemins
// viennent de l'utilisateur, préfixés par `file:`), lecture de l'avancement et des pistes, processus rattaché à un objet Job
// (tué avec l'application), sortie écrite dans un fichier partiel puis renommée, et règle qui dit si l'original peut partir à la
// Corbeille. ffmpeg lui-même est installé par `ffmpeg.rs` ; la carte et le lot sont dans `carte_conversion.rs`.

use crate::journal::{self, Niveau};
use std::collections::VecDeque;
use std::ffi::{c_void, OsString};
use std::io::{BufRead, BufReader};
use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{Builder, JoinHandle};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation, SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOB_OBJECT_LIMIT_PROCESS_MEMORY,
};

// ───────────────────────── Formats ─────────────────────────

pub const MP4: usize = 0;
pub const MKV: usize = 1;
pub const WEBM: usize = 2;
pub const GIF: usize = 3;
pub const MP3: usize = 4;
pub const OGG: usize = 5;
pub const FLAC: usize = 6;
pub const WAV: usize = 7;
pub const M4A: usize = 8;

/// `palettegen` garde toutes les images en mémoire jusqu'à la fin : un GIF ne reprend que le début de la source (en secondes)
const GIF_MAX_S: u64 = 60;
const GIF_MAX_US: u64 = GIF_MAX_S * 1_000_000;
/// Plafond de mémoire de ffmpeg : il échoue proprement au lieu de mettre le PC en pagination
const MEMOIRE_MAX: usize = 2 << 30;

/// Un format de sortie : nom affiché, extension du fichier créé, nom du multiplexeur ffmpeg
pub struct Format {
    pub nom: &'static str,
    pub ext: &'static str,
    conteneur: &'static str,
}

/// Liste fermée, rangs stables (utilisés par `Commande::MediaVers`)
pub const FORMATS: &[Format] = &[
    Format { nom: "MP4", ext: "mp4", conteneur: "mp4" },
    Format { nom: "MKV", ext: "mkv", conteneur: "matroska" },
    Format { nom: "WEBM", ext: "webm", conteneur: "webm" },
    Format { nom: "GIF", ext: "gif", conteneur: "gif" },
    Format { nom: "MP3", ext: "mp3", conteneur: "mp3" },
    Format { nom: "OGG", ext: "ogg", conteneur: "ogg" },
    Format { nom: "FLAC", ext: "flac", conteneur: "flac" },
    Format { nom: "WAV", ext: "wav", conteneur: "wav" },
    Format { nom: "M4A (AAC)", ext: "m4a", conteneur: "ipod" },
];

/// Ce qu'une extension désigne pour la conversion
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Nature {
    Video,
    /// Audio que Media Foundation ne lit pas (ou pas partout) : toujours par ffmpeg
    AudioFfmpeg,
    AudioMf,
    Autre,
}

pub fn nature(ext: &str) -> Nature {
    match ext.to_ascii_lowercase().as_str() {
        // Pas « ts » : c'est aussi du TypeScript
        "mp4" | "mkv" | "webm" | "mov" | "avi" | "wmv" | "m4v" | "mpg" | "mpeg" | "flv" | "m2ts" | "mts" | "3gp" | "ogv" => Nature::Video,
        "ogg" | "opus" => Nature::AudioFfmpeg,
        e if crate::audio::est_audio(e) => Nature::AudioMf,
        _ => Nature::Autre,
    }
}

fn sort_de_l_audio(rang: usize) -> bool {
    matches!(rang, MP3 | OGG | FLAC | WAV | M4A)
}

/// Le format `rang` se fait-il à partir d'un fichier de cette extension ? (jamais vers sa propre extension)
pub fn accepte(rang: usize, ext: &str) -> bool {
    let Some(f) = FORMATS.get(rang) else { return false };
    if ext.eq_ignore_ascii_case(f.ext) {
        return false;
    }
    match nature(ext) {
        // D'une vidéo : les formats vidéo, et l'extraction du son en MP3
        Nature::Video => !sort_de_l_audio(rang) || rang == MP3,
        Nature::AudioFfmpeg | Nature::AudioMf => sort_de_l_audio(rang),
        Nature::Autre => false,
    }
}

/// Formats ffmpeg du menu « CONVERTIR » pour une sélection ayant ces extensions ; `mf` : rangs que Media Foundation écrit déjà
/// (`audio::CANDIDATS`), pour ne pas proposer deux fois le même format
pub fn formats_du_menu(exts: &[&str], mf: &[usize]) -> Vec<usize> {
    let a = |n: Nature| exts.iter().any(|e| nature(e) == n);
    if a(Nature::Video) {
        vec![MP4, MKV, WEBM, GIF, MP3]
    } else if a(Nature::AudioFfmpeg) {
        vec![WAV, MP3, M4A, FLAC, OGG]
    } else if a(Nature::AudioMf) {
        // FLAC est le rang 4 de Media Foundation
        if mf.contains(&4) { vec![OGG] } else { vec![OGG, FLAC] }
    } else {
        Vec::new()
    }
}

/// Le format ffmpeg qui répond à la même demande qu'un format Media Foundation (rang de `audio::CANDIDATS`) ; WMA n'en a pas
pub fn equivalent_audio(rang_mf: usize) -> Option<usize> {
    match rang_mf {
        0 => Some(WAV),
        1 => Some(MP3),
        2 => Some(M4A),
        4 => Some(FLAC),
        _ => None,
    }
}

// ───────────────────────── Arguments ─────────────────────────

/// `file:` devant le chemin absolu : un nom qui commence par `-` n'est pas lu comme une option, ni « a:b » comme un protocole
fn chemin_file(chemin: &Path) -> OsString {
    let mut s = OsString::from("file:");
    s.push(chemin);
    s
}

/// Arguments de ffmpeg, sans le nom du programme. `qualite` : 0 (légère), 1 (normale) ou 2 (haute). Rien ne vient de
/// l'utilisateur hors des deux chemins.
pub fn arguments(rang: usize, qualite: u32, entree: &Path, sortie: &Path) -> Vec<OsString> {
    let q = qualite.min(2) as usize;
    // `-protocol_whitelist file` : un fichier qui est en fait une liste de lecture ne peut rien aller chercher sur le réseau
    let debut = ["-hide_banner", "-nostdin", "-nostats", "-n", "-progress", "pipe:1", "-protocol_whitelist", "file"];
    let mut v: Vec<OsString> = debut.iter().map(OsString::from).collect();
    // Avant `-i` : ffmpeg ne lit même pas la suite
    if rang == GIF {
        v.extend(["-t".into(), GIF_MAX_S.to_string().into()]);
    }
    v.push("-i".into());
    v.push(chemin_file(entree));
    let mut a = |args: &[&str]| v.extend(args.iter().map(OsString::from));
    let aac = ["128k", "160k", "192k"][q];
    match rang {
        MP4 | MKV => {
            // `0:V:0` : la première vraie piste vidéo (pas une pochette) ; dimensions paires exigées par H.264 en 4:2:0
            a(&["-map", "0:V:0", "-map", "0:a:0?", "-sn", "-dn", "-c:v", "libx264", "-preset", "medium", "-crf", ["28", "23", "18"][q]]);
            a(&["-pix_fmt", "yuv420p", "-vf", "scale=trunc(iw/2)*2:trunc(ih/2)*2", "-c:a", "aac", "-b:a", aac]);
            if rang == MP4 {
                a(&["-movflags", "+faststart"]);
            }
        }
        WEBM => {
            a(&["-map", "0:V:0", "-map", "0:a:0?", "-sn", "-dn", "-c:v", "libvpx-vp9", "-crf", ["40", "32", "24"][q], "-b:v", "0", "-row-mt", "1"]);
            // libopus refuse certaines dispositions (5.1 « side ») : on les ramène à celles qu'il connaît
            a(&["-pix_fmt", "yuv420p", "-c:a", "libopus", "-b:a", ["96k", "128k", "160k"][q], "-af", "aformat=channel_layouts=7.1|5.1|stereo|mono"]);
        }
        GIF => {
            let filtre = [
                "fps=8,scale=w='min(320,iw)':h=-1:flags=lanczos,split[a][b];[a]palettegen[p];[b][p]paletteuse",
                "fps=12,scale=w='min(480,iw)':h=-1:flags=lanczos,split[a][b];[a]palettegen[p];[b][p]paletteuse",
                "fps=15,scale=w='min(720,iw)':h=-1:flags=lanczos,split[a][b];[a]palettegen[p];[b][p]paletteuse",
            ][q];
            a(&["-map", "0:V:0", "-an", "-sn", "-dn", "-vf", filtre, "-loop", "0"]);
        }
        _ => {
            a(&["-map", "0:a:0", "-vn", "-sn", "-dn"]);
            // Les étiquettes d'un OGG ou d'un OPUS sont sur la piste : sans ceci, titre et artiste sont perdus
            if entree.extension().and_then(|e| e.to_str()).is_some_and(|e| nature(e) == Nature::AudioFfmpeg) {
                a(&["-map_metadata", "0:s:a:0"]);
            }
            match rang {
                MP3 => a(&["-c:a", "libmp3lame", "-b:a", ["128k", "192k", "320k"][q]]),
                OGG => a(&["-c:a", "libvorbis", "-q:a", ["3", "5", "7"][q]]),
                FLAC => a(&["-c:a", "flac"]),
                // `-rf64 auto` : au-delà de 4 Go, un WAV ordinaire serait tronqué
                WAV => a(&["-c:a", "pcm_s16le", "-rf64", "auto"]),
                _ => a(&["-c:a", "aac", "-b:a", ["128k", "192k", "256k"][q]]),
            }
        }
    }
    a(&["-f", FORMATS.get(rang).map_or("null", |f| f.conteneur)]);
    v.push(chemin_file(sortie));
    v
}

// ───────────────────────── Lecture de ffmpeg ─────────────────────────

/// Pistes de la source, lues dans ce que ffmpeg en dit avant de convertir (une pochette ne compte pas comme vidéo)
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct Pistes {
    pub video: u32,
    pub audio: u32,
    pub sous_titres: u32,
    /// Ce que la sortie ne reprend pas : données, pièces jointes, pochette, couleurs HDR, genre ou ligne non reconnus
    pub autres: u32,
}

/// Durée et pistes, ligne après ligne depuis la sortie d'erreur
#[derive(Default)]
struct Analyse {
    duree_us: Option<u64>,
    pistes: Pistes,
    entree_vue: bool,
    entree_finie: bool,
}

/// « 01:02:03.45 » en microsecondes ; `None` pour « N/A » ou autre chose
fn microsecondes(texte: &str) -> Option<u64> {
    let mut parties = texte.split(':');
    let (h, m, s) = (parties.next()?.parse::<u64>().ok()?, parties.next()?.parse::<u64>().ok()?, parties.next()?.parse::<f64>().ok()?);
    if parties.next().is_some() || !(0.0..61.0).contains(&s) {
        return None;
    }
    Some(h.saturating_mul(3600).saturating_add(m.saturating_mul(60)).saturating_mul(1_000_000).saturating_add((s * 1_000_000.0) as u64))
}

impl Analyse {
    fn lire(&mut self, ligne: &str) {
        if self.entree_finie {
            return;
        }
        // Indentation exacte : une clé de métadonnée, décalée, ne doit ni clore la lecture ni passer pour une piste
        if ligne.starts_with("Input #0") {
            self.entree_vue = true;
        } else if ligne.starts_with("Output #0") || ligne.starts_with("Stream mapping:") {
            self.entree_finie = true;
        } else if let Some(reste) = ligne.strip_prefix("  Duration:") {
            self.duree_us = reste.split(',').next().and_then(|d| microsecondes(d.trim())).filter(|&d| d > 0);
        } else if let Some(reste) = ligne.strip_prefix("  Stream #0:") {
            // Le premier genre écrit sur la ligne est celui de la piste
            let genre = [": Video:", ": Audio:", ": Subtitle:", ": Data:", ": Attachment:"].iter().enumerate().filter_map(|(k, m)| reste.find(m).map(|p| (p, k))).min();
            let p = &mut self.pistes;
            match genre {
                Some((_, 0)) if reste.contains("(attached pic)") => p.autres += 1,
                Some((_, 0)) => {
                    p.video += 1;
                    // HDR : la sortie en 8 bits, sans conversion des couleurs, serait délavée
                    p.autres += u32::from(reste.contains("bt2020") || reste.contains("smpte2084"));
                }
                Some((_, 1)) => p.audio += 1,
                Some((_, 2)) => p.sous_titres += 1,
                _ => p.autres += 1,
            }
        } else if ligne.trim_start().starts_with("Stream #0:") {
            // Une piste écrite autrement qu'attendu : dans le doute, l'original reste
            self.pistes.autres += 1;
        }
    }

    /// `None` : on n'a pas pu savoir ce que la source contient
    fn pistes_connues(&self) -> Option<Pistes> {
        (self.entree_vue && self.pistes != Pistes::default()).then_some(self.pistes)
    }
}

/// Temps atteint d'après une ligne de `-progress` (`out_time_ms` est, malgré son nom, aussi en microsecondes)
pub fn temps_progres(ligne: &str) -> Option<u64> {
    let l = ligne.trim();
    l.strip_prefix("out_time_us=").or_else(|| l.strip_prefix("out_time_ms=")).and_then(|v| v.parse().ok())
}

/// Plafonné à 99 : « 100 % » n'est dit qu'après la vérification de la sortie
pub fn pourcentage(atteint_us: u64, duree_us: Option<u64>) -> Option<u32> {
    duree_us.filter(|&d| d > 0).map(|d| (atteint_us.saturating_mul(100) / d).min(99) as u32)
}

/// Cause reconnue dans les dernières lignes de ffmpeg, en français ; jamais le texte brut
fn message_echec(fin: &str) -> &'static str {
    if fin.contains("Cannot allocate memory") {
        "MÉMOIRE INSUFFISANTE · CHOISISSEZ LA QUALITÉ LÉGÈRE"
    } else if fin.contains("No space left") {
        "DISQUE PLEIN · LIBÉREZ DE LA PLACE ET RÉESSAYEZ"
    } else if fin.contains("Permission denied") {
        "ACCÈS REFUSÉ · VÉRIFIEZ LES DROITS DU FICHIER ET DU DOSSIER"
    } else if fin.contains("'0:a:0' matches no streams") {
        "PAS DE PISTE AUDIO DANS CE FICHIER · CHOISISSEZ-EN UN AUTRE"
    } else if fin.contains("'0:V:0' matches no streams") {
        "PAS DE PISTE VIDÉO DANS CE FICHIER · CHOISISSEZ-EN UN AUTRE"
    } else {
        "CONVERSION IMPOSSIBLE · VÉRIFIEZ LE FICHIER OU OUVREZ LE JOURNAL"
    }
}

// ───────────────────────── Processus ─────────────────────────

/// Objet Job dont la fermeture (par `Drop`, ou par la mort de l'application, même brutale) tue ffmpeg
pub(crate) struct Job(HANDLE);

impl Job {
    pub(crate) fn rattacher(enfant: &Child) -> windows::core::Result<Job> {
        // SAFETY: création sans nom ni attributs ; la poignée appartient à `Job`, qui la ferme une seule fois
        let job = Job(unsafe { CreateJobObjectW(None, PCWSTR::null()) }?);
        let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE | JOB_OBJECT_LIMIT_PROCESS_MEMORY;
        info.ProcessMemoryLimit = MEMOIRE_MAX;
        // SAFETY: `info` vit pendant l'appel et la taille donnée est la sienne ; la poignée de `enfant` reste ouverte tant qu'il existe
        unsafe {
            SetInformationJobObject(job.0, JobObjectExtendedLimitInformation, &info as *const _ as *const c_void, std::mem::size_of_val(&info) as u32)?;
            AssignProcessToJobObject(job.0, HANDLE(enfant.as_raw_handle()))?;
        }
        Ok(job)
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        // SAFETY: poignée ouverte par `rattacher`, jamais partagée
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// Lit un flux ligne à ligne jusqu'à sa fermeture ; les octets qui ne sont pas de l'UTF-8 (métadonnées) sont remplacés
fn lignes(flux: impl std::io::Read, mut f: impl FnMut(&str)) {
    let mut lecteur = BufReader::new(flux);
    let mut octets = Vec::new();
    loop {
        octets.clear();
        match lecteur.read_until(b'\n', &mut octets) {
            Ok(0) | Err(_) => return,
            Ok(_) => f(String::from_utf8_lossy(&octets).trim_end()),
        }
    }
}

/// `std::thread::spawn` panique si le fil ne peut pas être créé, ce qui fermerait l'application (`panic = "abort"`)
fn fil(constructeur: Builder, f: impl FnOnce() + Send + 'static) -> std::io::Result<JoinHandle<()>> {
    constructeur.spawn(f)
}

/// Ce que ffmpeg a dit de la source et jusqu'où il est allé (0 : inconnu)
struct Source {
    pistes: Option<Pistes>,
    duree_us: Option<u64>,
    atteint_us: u64,
}

/// Lance la commande et attend sa fin : avancement (sur `limite_us` au plus), annulation (le processus est tué), lecture de la source.
/// `Err` : message français, prêt à être affiché.
fn lancer(mut commande: Command, limite_us: u64, annule: &AtomicBool, progres: &mut dyn FnMut(Option<u32>)) -> Result<Source, String> {
    const INDEMARRABLE: &str = "FFMPEG NE DÉMARRE PAS · SUPPRIMEZ-LE PUIS TÉLÉCHARGEZ-LE À NOUVEAU";
    commande.creation_flags(crate::outils::SANS_CONSOLE).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut enfant = commande.spawn().map_err(|e| {
        journal::ecrire(Niveau::Erreur, "ffmpeg", &format!("lancement impossible : {e}"));
        INDEMARRABLE.to_string()
    })?;
    // Sans le Job, une fermeture de l'application laisserait ffmpeg écrire seul : on ne continue pas
    let _job = match Job::rattacher(&enfant) {
        Ok(j) => j,
        Err(e) => {
            let _ = enfant.kill();
            let _ = enfant.wait();
            journal::ecrire(Niveau::Erreur, "ffmpeg", &format!("objet Job impossible : {e}"));
            return Err("CONVERSION IMPOSSIBLE · RÉESSAYEZ".into());
        }
    };
    let analyse = Arc::new(Mutex::new(Analyse::default()));
    let fin = Arc::new(Mutex::new(VecDeque::<String>::new()));
    let atteint = Arc::new(AtomicU64::new(0));
    let (flux_erreurs, flux_sortie) = (enfant.stderr.take(), enfant.stdout.take());
    let erreurs = {
        let (analyse, fin) = (analyse.clone(), fin.clone());
        fil(Builder::new(), move || {
            let Some(flux) = flux_erreurs else { return };
            lignes(flux, |l| {
                analyse.lock().unwrap_or_else(|e| e.into_inner()).lire(l);
                if !l.is_empty() {
                    let mut f = fin.lock().unwrap_or_else(|e| e.into_inner());
                    if f.len() == 6 {
                        f.pop_front();
                    }
                    f.push_back(l.to_string());
                }
            })
        })
    };
    let demarres = erreurs.and_then(|erreurs| {
        let atteint = atteint.clone();
        let sortie = fil(Builder::new(), move || {
            let Some(flux) = flux_sortie else { return };
            lignes(flux, |l| {
                if let Some(t) = temps_progres(l) {
                    atteint.store(t, Ordering::SeqCst);
                }
            })
        })?;
        Ok([erreurs, sortie])
    });
    let lecteurs = match demarres {
        Ok(l) => l,
        Err(e) => {
            let _ = enfant.kill();
            let _ = enfant.wait();
            journal::ecrire(Niveau::Erreur, "ffmpeg", &format!("fil de lecture impossible : {e}"));
            return Err("CONVERSION IMPOSSIBLE · RÉESSAYEZ".into());
        }
    };
    let mut dernier = None;
    let code = loop {
        if annule.load(Ordering::SeqCst) {
            let _ = enfant.kill();
            let _ = enfant.wait();
            break None;
        }
        match enfant.try_wait() {
            Ok(Some(c)) => break Some(c),
            Ok(None) => {}
            Err(e) => {
                journal::ecrire(Niveau::Erreur, "ffmpeg", &format!("attente impossible : {e}"));
                let _ = enfant.kill();
                let _ = enfant.wait();
                break None;
            }
        }
        let duree = analyse.lock().unwrap_or_else(|e| e.into_inner()).duree_us;
        let p = pourcentage(atteint.load(Ordering::SeqCst), duree.map(|d| d.min(limite_us)));
        if p != dernier {
            dernier = p;
            progres(p);
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    };
    // Le processus est mort : ses tubes sont fermés, les lecteurs finissent
    for lecteur in lecteurs {
        let _ = lecteur.join();
    }
    match code {
        _ if annule.load(Ordering::SeqCst) => Err("ANNULÉE".into()),
        Some(c) if c.success() => {
            let a = analyse.lock().unwrap_or_else(|e| e.into_inner());
            Ok(Source { pistes: a.pistes_connues(), duree_us: a.duree_us, atteint_us: atteint.load(Ordering::SeqCst) })
        }
        code => {
            let texte = Vec::from(std::mem::take(&mut *fin.lock().unwrap_or_else(|e| e.into_inner()))).join(" | ");
            journal::ecrire(Niveau::Avert, "ffmpeg", &format!("échec (code {:?}) : {texte}", code.and_then(|c| c.code())));
            Err(message_echec(&texte).into())
        }
    }
}

// ───────────────────────── Un fichier, puis le lot ─────────────────────────

/// Nom de travail court (un nom long plus un suffixe dépasserait la limite d'un composant), qui n'existe pas encore : `-n`
/// ferait échouer ffmpeg sur un fichier présent
fn partiel(dossier: &Path) -> PathBuf {
    loop {
        let p = dossier.join(nom_partiel());
        if std::fs::symlink_metadata(&p).is_err() {
            return p;
        }
    }
}

/// « spacefiles-<processus>-<rang>.partiel », en ASCII (`tar.exe` le lit). Un seul compteur, partagé avec `documents.rs`
pub(crate) fn nom_partiel() -> String {
    static RANG: AtomicU64 = AtomicU64::new(0);
    format!("spacefiles-{}-{}.partiel", std::process::id(), RANG.fetch_add(1, Ordering::Relaxed))
}

/// Supprime le fichier commencé puis rend l'erreur ; si la suppression échoue, le message le dit
fn retirer(chemin: &Path, erreur: String) -> String {
    match std::fs::remove_file(chemin) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            journal::ecrire(Niveau::Avert, "ffmpeg", &format!("fichier incomplet non supprimé : {} ({e})", chemin.display()));
            let nom = chemin.file_name().map(|n| n.to_string_lossy().to_uppercase()).unwrap_or_default();
            format!("{erreur} · FICHIER INCOMPLET RESTÉ : {nom} (SUPPRIMEZ-LE)")
        }
        _ => erreur,
    }
}

/// Convertit `source` à côté d'elle. La sortie s'écrit dans un fichier partiel ; le nom final (« nom.ext », « nom 2.ext ») n'est
/// réservé qu'après un code de sortie nul et un contenu non vide. `fabrique` construit la commande à partir des arguments.
fn convertir(
    fabrique: &dyn Fn(Vec<OsString>) -> Command,
    source: &str,
    rang: usize,
    qualite: u32,
    annule: &AtomicBool,
    progres: &mut dyn FnMut(Option<u32>),
) -> Result<(String, Source), String> {
    let chemin = Path::new(source);
    let (Some(dossier), Some(tige), Some(format)) = (chemin.parent(), chemin.file_stem().and_then(|s| s.to_str()), FORMATS.get(rang)) else {
        return Err("CHEMIN NON PRIS EN CHARGE · COPIEZ LE FICHIER DANS UN DOSSIER DU PC".into());
    };
    if !chemin.is_absolute() {
        return Err("CHEMIN NON PRIS EN CHARGE · COPIEZ LE FICHIER DANS UN DOSSIER DU PC".into());
    }
    if !chemin.is_file() {
        return Err("FICHIER INTROUVABLE · ACTUALISEZ LE DOSSIER".into());
    }
    let travail = partiel(dossier);
    let limite = if rang == GIF { GIF_MAX_US } else { u64::MAX };
    let lu = lancer(fabrique(arguments(rang, qualite, chemin, &travail)), limite, annule, progres).map_err(|e| retirer(&travail, e))?;
    if !std::fs::metadata(&travail).is_ok_and(|m| m.is_file() && m.len() > 0) {
        return Err(retirer(&travail, "FFMPEG N'A RIEN ÉCRIT · VÉRIFIEZ LE FICHIER".into()));
    }
    let ecriture = |e: std::io::Error| crate::operations::message_io(&e);
    let cible = crate::images::reserver(&dossier.to_string_lossy(), tige, format.ext).map_err(|e| retirer(&travail, ecriture(e)))?;
    // Remplace notre propre réservation, vide
    if let Err(e) = std::fs::rename(&travail, &cible) {
        let _ = std::fs::remove_file(&cible);
        return Err(retirer(&travail, ecriture(e)));
    }
    progres(Some(100));
    Ok((cible, lu))
}

/// Ce que l'original devient si la case Corbeille est cochée
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Original {
    Remplacable,
    /// Vidéo dont on n'a extrait que le son
    VideoGardee,
    /// Des pistes ne sont pas recopiées, ou on n'a pas pu le savoir
    PistesGardees,
    /// La sortie s'arrête avant la fin de la source, ou on n'a pas pu le vérifier
    Incomplete,
    /// GIF d'une source plus longue que la limite
    GifLimite,
}

/// La sortie ne garde que la première piste vidéo et la première piste audio (aucune de sous-titres) : l'original ne part que
/// si elle n'a rien laissé derrière elle
pub fn original(rang: usize, ext_source: &str, pistes: Option<Pistes>) -> Original {
    if sort_de_l_audio(rang) && nature(ext_source) == Nature::Video {
        return Original::VideoGardee;
    }
    let complet = pistes.is_some_and(|p| {
        let rien_d_autre = p.sous_titres == 0 && p.autres == 0;
        rien_d_autre
            && match rang {
                MP4 | MKV | WEBM => p.video == 1 && p.audio <= 1,
                GIF => p.video == 1 && p.audio == 0,
                _ => p.video == 0 && p.audio == 1,
            }
    });
    if complet { Original::Remplacable } else { Original::PistesGardees }
}

/// La sortie va-t-elle jusqu'au bout ? ffmpeg sort avec le code 0 même quand une source abîmée l'arrête à la moitié.
/// Marge : le plus grand de 2 % et 2 s
fn couverture(rang: usize, duree_us: Option<u64>, atteint_us: u64) -> Original {
    let Some(d) = duree_us.filter(|_| atteint_us > 0) else { return Original::Incomplete };
    let attendu = if rang == GIF { d.min(GIF_MAX_US) } else { d };
    if atteint_us.saturating_add((attendu / 50).max(2_000_000)) < attendu {
        Original::Incomplete
    } else if attendu < d {
        Original::GifLimite
    } else {
        Original::Remplacable
    }
}

/// Résultat d'un lot
#[derive(Debug, Default)]
pub struct Lot {
    /// (original, fichier créé)
    pub faits: Vec<(String, String)>,
    /// Première erreur, « NOM.EXT : message »
    pub erreur: Option<String>,
    /// Originaux qui ne doivent pas partir : un groupe par raison (`Original`)
    pub videos: Vec<String>,
    pub pistes: Vec<String>,
    pub incompletes: Vec<String>,
    pub gifs: Vec<String>,
}

fn traiter(fabrique: &dyn Fn(Vec<OsString>) -> Command, chemins: &[String], rang: usize, qualite: u32, annule: &AtomicBool, progres: &mut dyn FnMut(usize, Option<u32>)) -> Lot {
    let mut lot = Lot::default();
    for (i, c) in chemins.iter().enumerate() {
        if annule.load(Ordering::SeqCst) {
            lot.erreur.get_or_insert_with(|| "ANNULÉE".to_string());
            break;
        }
        progres(i + 1, None);
        match convertir(fabrique, c, rang, qualite, annule, &mut |p| progres(i + 1, p)) {
            Ok((cree, lu)) => {
                let ext = Path::new(c).extension().and_then(|e| e.to_str()).unwrap_or("");
                // Une sortie incomplète se dit avant toute autre raison de garder l'original
                let sort = match (couverture(rang, lu.duree_us, lu.atteint_us), original(rang, ext, lu.pistes)) {
                    (Original::Incomplete, _) => Original::Incomplete,
                    (duree, Original::Remplacable) => duree,
                    (_, autre) => autre,
                };
                match sort {
                    Original::Remplacable => {}
                    Original::Incomplete => lot.incompletes.push(c.clone()),
                    Original::GifLimite => lot.gifs.push(c.clone()),
                    Original::VideoGardee => lot.videos.push(c.clone()),
                    Original::PistesGardees => lot.pistes.push(c.clone()),
                }
                lot.faits.push((c.clone(), cree));
            }
            Err(e) => {
                let nom = c.rsplit('\\').next().unwrap_or(c).to_uppercase();
                lot.erreur.get_or_insert(format!("{nom} : {e}"));
            }
        }
    }
    lot
}

/// Convertit le lot avec le ffmpeg installé. Bloquant (vérification de la somme, puis les conversions) : hors du fil d'interface.
/// Le seul programme lancé est le chemin rendu par `ffmpeg::verifier`.
pub fn traiter_tout(chemins: &[String], rang: usize, qualite: u32, annule: &AtomicBool, progres: &mut dyn FnMut(usize, Option<u32>)) -> Lot {
    let Some(exe) = crate::ffmpeg::dossier().and_then(|d| crate::ffmpeg::verifier(&d)) else {
        return Lot { erreur: Some("FFMPEG ABSENT OU MODIFIÉ · TÉLÉCHARGEZ-LE À NOUVEAU".into()), ..Lot::default() };
    };
    let fabrique = |args: Vec<OsString>| {
        let mut c = Command::new(&exe);
        c.args(args);
        c
    };
    traiter(&fabrique, chemins, rang, qualite, annule, progres)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn textes(v: &[OsString]) -> Vec<String> {
        v.iter().map(|a| a.to_string_lossy().into_owned()).collect()
    }

    fn apres<'a>(v: &'a [String], option: &str) -> &'a str {
        &v[v.iter().position(|a| a == option).unwrap_or_else(|| panic!("{option} absent de {v:?}")) + 1]
    }

    /// Un nom hostile reste UN argument, préfixé par `file:`, et rien ne vient de lui ailleurs
    #[test]
    fn arguments_noms_hostiles() {
        for nom in [r"C:\a\-x.mp4", r"C:\a b\mon film.mp4", r"C:\a\a:b.mp4", r"C:\a\-i nul -y.mp4", r"\\serveur\partage\é & |.mp4"] {
            for rang in 0..FORMATS.len() {
                let v = textes(&arguments(rang, 1, Path::new(nom), Path::new(r"C:\a\-sortie.partiel")));
                assert_eq!(apres(&v, "-i"), format!("file:{nom}"));
                assert_eq!(v.last().unwrap(), r"file:C:\a\-sortie.partiel");
                assert_eq!(v.iter().filter(|a| a.contains(nom)).count(), 1);
                for fixe in ["-nostdin", "-hide_banner", "-n"] {
                    assert!(v.iter().any(|a| a == fixe), "{fixe} absent");
                }
                assert!(!v.iter().any(|a| a == "-y"), "jamais écraser");
                assert_eq!(apres(&v, "-progress"), "pipe:1");
                assert_eq!(apres(&v, "-protocol_whitelist"), "file");
                assert_eq!(apres(&v, "-f"), FORMATS[rang].conteneur);
            }
        }
    }

    #[test]
    fn arguments_par_format_et_qualite() {
        let v = |rang, q| textes(&arguments(rang, q, Path::new(r"C:\a\f.mov"), Path::new(r"C:\a\s")));
        assert_eq!((apres(&v(MP4, 1), "-c:v"), apres(&v(MP4, 1), "-c:a")), ("libx264", "aac"));
        assert_eq!((apres(&v(MP4, 0), "-crf"), apres(&v(MP4, 1), "-crf"), apres(&v(MP4, 2), "-crf")), ("28", "23", "18"));
        assert_eq!(apres(&v(MP4, 9), "-crf"), "18", "qualité bornée");
        assert!(v(MP4, 1).contains(&"+faststart".to_string()) && !v(MKV, 1).contains(&"+faststart".to_string()));
        assert_eq!((apres(&v(WEBM, 1), "-c:v"), apres(&v(WEBM, 1), "-c:a")), ("libvpx-vp9", "libopus"));
        assert!(apres(&v(GIF, 0), "-vf").contains("min(320,iw)") && v(GIF, 0).contains(&"-an".to_string()));
        for (rang, codec) in [(MP3, "libmp3lame"), (OGG, "libvorbis"), (FLAC, "flac"), (WAV, "pcm_s16le"), (M4A, "aac")] {
            let a = v(rang, 1);
            assert_eq!((apres(&a, "-c:a"), apres(&a, "-map")), (codec, "0:a:0"));
            assert!(a.contains(&"-vn".to_string()), "{a:?}");
        }
    }

    #[test]
    fn progression_lue() {
        assert_eq!(temps_progres("out_time_us=1500000"), Some(1_500_000));
        assert_eq!(temps_progres("out_time_ms=1500000\r"), Some(1_500_000));
        for l in ["out_time_us=N/A", "out_time=00:00:01.50", "out_time_us=-5", "progress=end", "frame=3", ""] {
            assert_eq!(temps_progres(l), None, "{l}");
        }
        assert_eq!(pourcentage(1_500_000, Some(6_000_000)), Some(25));
        assert_eq!(pourcentage(9_000_000, Some(6_000_000)), Some(99), "100 % seulement après vérification");
        assert_eq!(pourcentage(1, None), None);
        assert_eq!(microsecondes("01:02:03.45"), Some(3_723_450_000));
        assert_eq!(microsecondes("N/A"), None);
    }

    fn analyser(texte: &str) -> Analyse {
        let mut a = Analyse::default();
        texte.lines().for_each(|l| a.lire(l));
        a
    }

    #[test]
    fn duree_et_pistes_lues() {
        let a = analyser(concat!(
            "Input #0, matroska,webm, from 'file:C:\\a\\Stream #0:9: Audio: piege.mkv':\n",
            "  Metadata:\n",
            "    title           : Duration: 99:00:00.00\n",
            "                    : Stream #0:7: Audio: faux\n",
            "  Duration: 00:01:00.50, start: 0.000000, bitrate: 1205 kb/s\n",
            "  Stream #0:0: Video: h264 (High), yuv420p, 640x480\n",
            "  Stream #0:1(fre): Audio: aac (LC), 48000 Hz, stereo\n",
            "  Stream #0:2(eng): Audio: aac (LC), 48000 Hz, stereo\n",
            "  Stream #0:3(fre): Subtitle: subrip\n",
            "  Stream #0:4: Video: mjpeg, 600x600 (attached pic)\n",
            "  Stream #0:5: Attachment: ttf\n",
            "Stream mapping:\n",
            "  Stream #0:0 -> #0:0 (h264 (native) -> h264 (libx264))\n",
            "Output #0, mp4, to 'file:s':\n",
            "  Stream #0:0: Video: h264, yuv420p\n",
        ));
        assert_eq!(a.duree_us, Some(60_500_000));
        assert_eq!(a.pistes_connues(), Some(Pistes { video: 1, audio: 2, sous_titres: 1, autres: 2 }));
        assert_eq!(analyser("Input #0, x\n  Duration: N/A, bitrate: N/A\n").duree_us, None);
        assert_eq!(analyser("Input #0, x\n").pistes_connues(), None);
        assert_eq!(analyser("n'importe quoi\n").pistes_connues(), None);
    }

    #[test]
    fn choix_des_formats() {
        assert_eq!((nature("MP4"), nature("opus"), nature("Ogg"), nature("mp3"), nature("ts"), nature("png")), (Nature::Video, Nature::AudioFfmpeg, Nature::AudioFfmpeg, Nature::AudioMf, Nature::Autre, Nature::Autre));
        let acceptes = |ext: &str| (0..FORMATS.len()).filter(|&r| accepte(r, ext)).collect::<Vec<_>>();
        assert_eq!(acceptes("mov"), [MP4, MKV, WEBM, GIF, MP3]);
        assert_eq!(acceptes("mp4"), [MKV, WEBM, GIF, MP3]);
        assert_eq!(acceptes("opus"), [MP3, OGG, FLAC, WAV, M4A]);
        assert_eq!(acceptes("ogg"), [MP3, FLAC, WAV, M4A]);
        assert_eq!(acceptes("mp3"), [OGG, FLAC, WAV, M4A]);
        assert!(acceptes("txt").is_empty() && !accepte(99, "mp4"));
        assert_eq!(formats_du_menu(&["mp4", "mp3"], &[0, 1]), [MP4, MKV, WEBM, GIF, MP3]);
        assert_eq!(formats_du_menu(&["opus"], &[]), [WAV, MP3, M4A, FLAC, OGG]);
        assert_eq!(formats_du_menu(&["mp3"], &[0, 1, 4]), [OGG]);
        assert_eq!(formats_du_menu(&["wav"], &[0, 1]), [OGG, FLAC]);
        assert!(formats_du_menu(&["txt", ""], &[]).is_empty());
        assert_eq!((equivalent_audio(1), equivalent_audio(3)), (Some(MP3), None));
        // Les équivalents visent le même nom de format
        for (k, c) in crate::audio::CANDIDATS.iter().enumerate() {
            if let Some(r) = equivalent_audio(k) {
                assert_eq!(FORMATS[r].nom, c.nom);
            }
        }
    }

    #[test]
    fn regle_de_la_corbeille() {
        let p = |video, audio, sous_titres, autres| Some(Pistes { video, audio, sous_titres, autres });
        use Original::*;
        assert_eq!(original(MP4, "mov", p(1, 1, 0, 0)), Remplacable);
        assert_eq!(original(MKV, "mp4", p(1, 0, 0, 0)), Remplacable);
        for pistes in [p(1, 2, 0, 0), p(2, 1, 0, 0), p(1, 1, 1, 0), p(1, 1, 0, 1), p(0, 1, 0, 0), None] {
            assert_eq!(original(WEBM, "mkv", pistes), PistesGardees, "{pistes:?}");
        }
        assert_eq!(original(GIF, "mp4", p(1, 0, 0, 0)), Remplacable);
        assert_eq!(original(GIF, "mp4", p(1, 1, 0, 0)), PistesGardees, "le son n'est pas recopié");
        // Extraction audio : jamais la vidéo, même si on ne sait rien d'elle
        assert_eq!(original(MP3, "mp4", p(1, 1, 0, 0)), VideoGardee);
        assert_eq!(original(MP3, "MKV", None), VideoGardee);
        assert_eq!(original(FLAC, "opus", p(0, 1, 0, 0)), Remplacable);
        assert_eq!(original(FLAC, "ogg", p(0, 2, 0, 0)), PistesGardees);
        assert_eq!(original(MP3, "ogg", p(1, 1, 0, 0)), PistesGardees, "un .ogg qui porte une vidéo");
        assert_eq!(original(MP3, "ogg", None), PistesGardees);
    }

    /// Ce programme de test se joue lui-même en faux ffmpeg quand la variable est posée ; sinon il ne fait rien
    #[test]
    fn faux_ffmpeg() {
        let Ok(mode) = std::env::var("SPACEFILES_FAUX_FFMPEG") else { return };
        let sortie = std::env::var("SPACEFILES_FAUX_SORTIE").unwrap_or_default();
        eprintln!("Input #0, mov, from 'x':\n  Duration: 00:00:10.00, start: 0.0\n  Stream #0:0: Video: h264\n  Stream #0:1: Audio: aac");
        if mode != "vide" {
            std::fs::write(&sortie, b"contenu").unwrap();
        }
        println!("\nout_time_us=5000000\nprogress=continue");
        if mode == "attend" {
            std::thread::sleep(std::time::Duration::from_secs(30));
        }
        // Laisse le temps de lire l'avancement avant la fin
        std::thread::sleep(std::time::Duration::from_millis(400));
        if mode == "echec" {
            eprintln!("Error writing: No space left on device");
            std::process::exit(1);
        }
        if mode != "tronque" {
            println!("out_time_us=10000000\nprogress=end");
        }
        std::process::exit(0);
    }

    fn faux(mode: &'static str) -> impl Fn(Vec<OsString>) -> Command {
        move |args| {
            let sortie = args.last().unwrap().to_string_lossy().trim_start_matches("file:").to_string();
            let module = module_path!().split_once("::").unwrap().1;
            let mut c = Command::new(std::env::current_exe().unwrap());
            c.args(["--exact", &format!("{module}::faux_ffmpeg"), "--nocapture", "--test-threads=1"]).env("SPACEFILES_FAUX_FFMPEG", mode).env("SPACEFILES_FAUX_SORTIE", sortie);
            c
        }
    }

    fn atelier(nom: &str) -> (PathBuf, String) {
        let d = std::env::temp_dir().join(format!("ne-media-{nom}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let source = d.join("-mon film.mov");
        std::fs::write(&source, b"source").unwrap();
        (d, source.to_str().unwrap().to_string())
    }

    fn contenu(d: &Path) -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(d).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        v.sort();
        v
    }

    /// Succès : avancement, nom réservé sans écraser (« nom 2.ext »), aucun fichier partiel
    #[test]
    fn conversion_reussie_sans_ecraser() {
        let (d, source) = atelier("succes");
        std::fs::write(d.join("-mon film.mp4"), b"deja la").unwrap();
        let mut vu = Vec::new();
        let lot = traiter(&faux("bon"), std::slice::from_ref(&source), MP4, 1, &AtomicBool::new(false), &mut |i, p| vu.push((i, p)));
        assert_eq!(lot.erreur, None, "{lot:?}");
        assert_eq!(lot.faits[0].1, d.join("-mon film 2.mp4").to_str().unwrap());
        assert!(lot.pistes.is_empty() && lot.videos.is_empty() && lot.incompletes.is_empty(), "{lot:?}");
        assert_eq!(contenu(&d), ["-mon film 2.mp4", "-mon film.mov", "-mon film.mp4"]);
        assert_eq!(std::fs::read(d.join("-mon film.mp4")).unwrap(), b"deja la");
        assert!(vu.contains(&(1, Some(50))) && vu.last() == Some(&(1, Some(100))), "{vu:?}");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn echec_et_sortie_vide_ne_laissent_rien() {
        let (d, source) = atelier("echec");
        for (mode, message) in [("echec", "-MON FILM.MOV : DISQUE PLEIN · LIBÉREZ DE LA PLACE ET RÉESSAYEZ"), ("vide", "-MON FILM.MOV : FFMPEG N'A RIEN ÉCRIT · VÉRIFIEZ LE FICHIER")] {
            let lot = traiter(&faux(mode), std::slice::from_ref(&source), MP4, 1, &AtomicBool::new(false), &mut |_, _| {});
            assert_eq!(lot.erreur.as_deref(), Some(message));
            assert!(lot.faits.is_empty());
            assert_eq!(contenu(&d), ["-mon film.mov"], "{mode}");
        }
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Annulation en cours de route : ffmpeg tué (il dormirait 30 s), fichier partiel supprimé, le suivant pas commencé
    #[test]
    fn annulation_tue_le_processus() {
        let (d, source) = atelier("annule");
        let annule = AtomicBool::new(false);
        let debut = std::time::Instant::now();
        let mut rangs = Vec::new();
        let lot = traiter(&faux("attend"), &[source.clone(), source.clone()], MP4, 1, &annule, &mut |i, p| {
            rangs.push(i);
            if p.is_some() {
                annule.store(true, Ordering::SeqCst);
            }
        });
        assert!(debut.elapsed() < std::time::Duration::from_secs(20));
        assert_eq!(lot.erreur.as_deref(), Some("-MON FILM.MOV : ANNULÉE"));
        assert!(lot.faits.is_empty() && !rangs.contains(&2));
        assert_eq!(contenu(&d), ["-mon film.mov"]);
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Ce qui arrive à la fermeture de l'application : la poignée du Job se ferme, le processus meurt
    #[test]
    fn fermer_le_job_tue_le_processus() {
        let (d, _) = atelier("job");
        let mut c = faux("attend")(vec![OsString::from(d.join("s"))]);
        let mut enfant = c.creation_flags(crate::outils::SANS_CONSOLE).stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
        let job = Job::rattacher(&enfant).unwrap();
        assert!(enfant.try_wait().unwrap().is_none());
        let debut = std::time::Instant::now();
        drop(job);
        enfant.wait().unwrap();
        assert!(debut.elapsed() < std::time::Duration::from_secs(10));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn chemin_relatif_ou_absent_refuse() {
        let interdit = |_: Vec<OsString>| -> Command { panic!("rien ne doit être lancé") };
        let lot = traiter(&interdit, &["film.mov".into(), r"C:\absent\film.mov".into()], MP4, 1, &AtomicBool::new(false), &mut |_, _| {});
        assert!(lot.faits.is_empty());
        assert!(lot.erreur.unwrap().starts_with("FILM.MOV : CHEMIN NON PRIS EN CHARGE"));
    }

    #[test]
    fn pochette_garde_l_original() {
        let a = analyser("Input #0, mp3, from 'x':\n  Stream #0:0: Audio: mp3\n  Stream #0:1: Video: mjpeg, 600x600 (attached pic)\n");
        assert_eq!(original(FLAC, "mp3", a.pistes_connues()), Original::PistesGardees);
    }

    #[test]
    fn etiquettes_de_piste_reprises_des_ogg_et_opus() {
        for (nom, attendu) in [(r"C:\a\f.opus", true), (r"C:\a\f.OGG", true), (r"C:\a\f.mp3", false), (r"C:\a\f.mp4", false)] {
            let v = textes(&arguments(MP3, 1, Path::new(nom), Path::new(r"C:\a\s")));
            assert_eq!(v.windows(2).any(|w| w == ["-map_metadata", "0:s:a:0"]), attendu, "{nom}");
        }
    }

    #[test]
    fn sortie_tronquee_garde_l_original() {
        use Original::*;
        let s = |x: u64| Some(x * 1_000_000);
        assert_eq!(couverture(MP4, s(1000), 980_000_000), Remplacable, "2 %");
        assert_eq!(couverture(MP4, s(1000), 979_000_000), Incomplete);
        assert_eq!(couverture(MP4, s(10), 8_000_000), Remplacable, "2 s");
        assert_eq!(couverture(MP4, s(10), 7_900_000), Incomplete);
        assert_eq!((couverture(MP4, None, 5), couverture(MP4, s(1), 0)), (Incomplete, Incomplete));
        // De bout en bout : ffmpeg sort avec 0 à la moitié
        let (d, source) = atelier("tronque");
        let lot = traiter(&faux("tronque"), std::slice::from_ref(&source), MP4, 1, &AtomicBool::new(false), &mut |_, _| {});
        assert_eq!((lot.erreur.as_deref(), &lot.incompletes), (None, &vec![source.clone()]));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn gif_limite_en_duree_et_en_memoire() {
        let v = textes(&arguments(GIF, 2, Path::new(r"C:\a\f.mp4"), Path::new(r"C:\a\s")));
        assert_eq!(apres(&v, "-t"), "60");
        assert!(v.iter().position(|a| a == "-t") < v.iter().position(|a| a == "-i"), "limite de lecture, avant -i");
        assert!(!textes(&arguments(MP4, 1, Path::new(r"C:\a\f.mov"), Path::new(r"C:\a\s"))).contains(&"-t".to_string()));
        assert_eq!(couverture(GIF, Some(600_000_000), 59_900_000), Original::GifLimite);
        assert_eq!(couverture(GIF, Some(30_000_000), 29_900_000), Original::Remplacable);
        let (d, _) = atelier("memoire");
        let mut enfant = faux("attend")(vec![OsString::from(d.join("s"))]).creation_flags(crate::outils::SANS_CONSOLE).stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
        let job = Job::rattacher(&enfant).unwrap();
        let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        // SAFETY: `info` vit pendant l'appel, la taille est la sienne, la poignée du Job est ouverte
        unsafe { windows::Win32::System::JobObjects::QueryInformationJobObject(job.0, JobObjectExtendedLimitInformation, &mut info as *mut _ as *mut c_void, std::mem::size_of_val(&info) as u32, None) }.unwrap();
        assert!(info.BasicLimitInformation.LimitFlags.contains(JOB_OBJECT_LIMIT_PROCESS_MEMORY));
        assert_eq!(info.ProcessMemoryLimit, 2 * 1024 * 1024 * 1024);
        drop(job);
        enfant.wait().unwrap();
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Une pile impossible à réserver fait échouer la création : une erreur, pas une panique
    #[test]
    fn fil_impossible_rend_une_erreur() {
        assert!(fil(Builder::new().stack_size(1 << 50), || {}).is_err());
    }

    #[test]
    fn indentation_exacte_des_lignes_de_ffmpeg() {
        let a = analyser(concat!(
            "Input #0, matroska, from 'x':\n",
            "    Stream mapping: : faux\n",
            "    Output #0       : faux\n",
            "  Stream #0:0: Video: h264\n",
            "  Stream #0:1: Subtitle: subrip\n",
        ));
        assert_eq!(a.pistes_connues(), Some(Pistes { video: 1, audio: 0, sous_titres: 1, autres: 0 }));
        let decale = analyser("Input #0, x\n  Stream #0:0: Video: h264\n    Stream #0:1: Subtitle: subrip\n");
        assert_eq!(original(MP4, "mov", decale.pistes_connues()), Original::PistesGardees, "dans le doute");
    }

    #[test]
    fn source_hdr_garde_l_original() {
        for couleurs in ["yuv420p10le(tv, bt2020nc/bt2020/smpte2084)", "yuv420p10le(bt2020nc)", "yuv420p10le(tv, unknown/unknown/smpte2084)"] {
            let a = analyser(&format!("Input #0, x\n  Stream #0:0: Video: hevc, {couleurs}\n"));
            assert_eq!(original(MP4, "mkv", a.pistes_connues()), Original::PistesGardees, "{couleurs}");
        }
    }

    /// Conversions réelles : `cargo test -- --ignored ffmpeg_reel` avec ffmpeg installé (sinon le test ne fait rien et le dit)
    #[test]
    #[ignore = "demande ffmpeg installé"]
    fn ffmpeg_reel() {
        let Some(exe) = crate::ffmpeg::dossier().and_then(|d| crate::ffmpeg::verifier(&d)) else {
            println!("ffmpeg absent : rien à essayer");
            return;
        };
        let (d, _) = atelier("reel");
        let source = d.join("-mire a b.mov");
        let ok = Command::new(&exe)
            .args(["-hide_banner", "-nostdin", "-f", "lavfi", "-i", "testsrc=size=321x241:rate=10", "-f", "lavfi", "-i", "sine=frequency=440", "-t", "2", "-c:v", "mpeg4", "-c:a", "aac", "-f", "mov"])
            .arg(chemin_file(&source))
            .creation_flags(crate::outils::SANS_CONSOLE)
            .status()
            .unwrap()
            .success();
        assert!(ok, "mire non créée");
        let source = source.to_str().unwrap().to_string();
        let annule = AtomicBool::new(false);
        for rang in [MP4, MKV, WEBM, GIF, MP3] {
            let lot = traiter_tout(std::slice::from_ref(&source), rang, 1, &annule, &mut |_, _| {});
            assert_eq!(lot.erreur, None, "{}", FORMATS[rang].nom);
        }
        let son = d.join("-mire a b.mp3").to_str().unwrap().to_string();
        for rang in [OGG, FLAC, WAV, M4A] {
            let lot = traiter_tout(std::slice::from_ref(&son), rang, 1, &annule, &mut |_, _| {});
            assert_eq!(lot.erreur, None, "{}", FORMATS[rang].nom);
            assert!(lot.pistes.is_empty() && lot.incompletes.is_empty(), "{lot:?}");
        }
        let _ = std::fs::remove_dir_all(&d);
    }
}
