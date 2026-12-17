// ffmpeg à la demande (étape 17, C4) : jamais embarqué dans l'exe ; téléchargé seulement après la carte de consentement
// (« TÉLÉCHARGER FFMPEG »), depuis une archive épinglée (version, taille, SHA-256), puis lancé par chemin absolu. Ici : la source,
// l'état de l'installation (fichier témoin), le téléchargement (WinHTTP, HTTPS seulement), la vérification, l'extraction du seul
// `ffmpeg.exe` par le tar.exe de Windows et la suppression. Procédure de changement de version : `docs/ui/ffmpeg.md`.

use crate::journal::{self, Niveau};
use crate::winhttp_dll as http;
use std::ffi::c_void;
use std::io::{Read, Write};
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;
use windows::core::{Error, HSTRING};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::Networking::WinHttp::{
    INTERNET_DEFAULT_HTTPS_PORT, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_FLAG_SECURE, WINHTTP_OPTION_REDIRECT_POLICY, WINHTTP_OPTION_REDIRECT_POLICY_DISALLOW_HTTPS_TO_HTTP,
    WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_STATUS_CODE,
};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};

pub const VERSION: &str = "9.1";
pub const NOM: &str = "ffmpeg 9.1 essentials";
pub const URL: &str = "https://github.com/GyanD/codexffmpeg/releases/download/9.1/ffmpeg-9.1-essentials_build.zip";
/// Taille exacte de l'archive, en octets
pub const TAILLE: u64 = 119_467_219;
/// SHA-256 de l'archive (identique sur gyan.dev et dans le digest de GitHub, lu le 12/12/2026)
pub const SOMME: &str = "b9bbbb3acece000cbeec994f856649354e52c773807841e78908374b24d658fd";
/// La seule entrée de l'archive qui est extraite
const ENTREE: &str = "ffmpeg-9.1-essentials_build/bin/ffmpeg.exe";

const EXE: &str = "ffmpeg.exe";
const TEMOIN: &str = "ffmpeg.temoin";
/// Fichiers de travail, dans le même dossier : noms relatifs passés à tar (aucun souci d'accents dans le chemin du profil)
const ZIP: &str = "ffmpeg.zip.part";
const EXTRACTION: &str = "ffmpeg.extraction";
/// `FILE_SHARE_READ` seul : personne n'écrit ni ne supprime l'archive tant qu'on la tient
const PARTAGE_LECTURE: u32 = 1;

/// Avancement (`LPARAM` nul, `WPARAM` = pourcentage) puis fin (`LPARAM` = `Box<Fin>`) du téléchargement
pub const WM_FFMPEG: u32 = WM_APP + 76;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Etat {
    Absent,
    Present,
}

/// Ce que la carte de consentement propose
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Action {
    Telecharger,
    Supprimer,
}

/// Résultat d'un téléchargement, dit par le fil d'interface
pub struct Fin {
    pub message: String,
    pub erreur: bool,
}

#[derive(Debug, PartialEq)]
enum Echec {
    Annule,
    Reseau(String),
    TailleFausse,
    SommeFausse,
    Disque(String),
    Extraction(String),
}

impl Echec {
    /// Message de la barre d'état ; le détail (texte du système) ne va qu'au journal
    fn message(&self) -> &'static str {
        match self {
            Echec::Annule => "TÉLÉCHARGEMENT DE FFMPEG ANNULÉ",
            Echec::Reseau(_) => "FFMPEG : TÉLÉCHARGEMENT IMPOSSIBLE · VÉRIFIEZ LA CONNEXION ET RÉESSAYEZ",
            Echec::TailleFausse => "FFMPEG : TAILLE DE L'ARCHIVE INATTENDUE, FICHIER SUPPRIMÉ · METTEZ SPACEFILES À JOUR",
            Echec::SommeFausse => "FFMPEG : SOMME SHA-256 DIFFÉRENTE, FICHIER SUPPRIMÉ · METTEZ SPACEFILES À JOUR",
            Echec::Disque(_) => "FFMPEG : ÉCRITURE IMPOSSIBLE · VÉRIFIEZ L'ESPACE LIBRE ET LES DROITS",
            Echec::Extraction(_) => "FFMPEG : EXTRACTION IMPOSSIBLE · RÉESSAYEZ OU OUVREZ LE JOURNAL",
        }
    }
}

fn disque(e: std::io::Error) -> Echec {
    Echec::Disque(e.to_string())
}

/// `%LOCALAPPDATA%\SpaceFiles\outils` (ou le dossier du mode portable, ou celui du faux profil des essais)
pub fn dossier() -> Option<PathBuf> {
    dossier_sur(crate::reglages::dossier_donnees(true))
}

/// Un dossier relatif (variable d'environnement vide ou fabriquée) ferait installer et lancer un exe depuis le dossier courant
fn dossier_sur(donnees: Option<PathBuf>) -> Option<PathBuf> {
    donnees.filter(|d| d.is_absolute()).map(|d| d.join("outils"))
}

// ───────────────────────── État ─────────────────────────

/// (somme, taille) de l'exe notées à l'installation ; `None` : pas de témoin, ou d'une autre version, ou illisible
fn lire_temoin(dossier: &Path) -> Option<(String, u64)> {
    let texte = std::fs::read_to_string(dossier.join(TEMOIN)).ok()?;
    let champ = |cle: &str| texte.lines().find_map(|l| l.strip_prefix(cle)).map(str::trim);
    if champ("version=")? != VERSION {
        return None;
    }
    let somme = champ("somme=")?;
    if somme.len() != 64 || !somme.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    Some((somme.to_string(), champ("taille=")?.parse().ok()?))
}

/// Présent seulement si l'exe a été installé par ce code : témoin de la bonne version, et exe de la taille notée. La somme,
/// elle, est revérifiée par `verifier` avant le premier lancement (ici, ce serait 90 Mo relus à chaque frappe dans la palette)
pub fn etat_dans(dossier: &Path) -> Etat {
    match lire_temoin(dossier) {
        Some((_, taille)) if std::fs::symlink_metadata(dossier.join(EXE)).is_ok_and(|m| m.is_file() && m.len() == taille) => Etat::Present,
        _ => Etat::Absent,
    }
}

/// Dernière vérification de la somme dans cette session : (dossier, conforme)
static VERIFICATION: Mutex<Option<(PathBuf, bool)>> = Mutex::new(None);
/// Change à chaque installation ou suppression : un hachage commencé avant ne doit pas remettre son vieux verdict
static GENERATION: AtomicU64 = AtomicU64::new(0);

fn verification() -> std::sync::MutexGuard<'static, Option<(PathBuf, bool)>> {
    VERIFICATION.lock().unwrap_or_else(|e| e.into_inner())
}

fn oublier_verification() {
    let mut vu = verification();
    GENERATION.fetch_add(1, Ordering::SeqCst);
    *vu = None;
}

/// L'exe à lancer, somme comparée au témoin une fois par session ; `None` : absent ou modifié depuis l'installation
pub fn verifier(dossier: &Path) -> Option<PathBuf> {
    if etat_dans(dossier) != Etat::Present {
        return None;
    }
    let exe = dossier.join(EXE);
    // Le verrou n'est tenu que le temps de lire puis d'écrire le verdict, jamais pendant le hachage (90 Mo) : `situation`, appelé
    // par le fil d'interface à chaque frappe dans la palette, ne doit pas l'attendre
    let generation = GENERATION.load(Ordering::SeqCst);
    let connu = verification().as_ref().filter(|(d, _)| d == dossier).map(|(_, c)| *c);
    let conforme = connu.unwrap_or_else(|| {
        let c = lire_temoin(dossier).is_some_and(|(somme, _)| somme_fichier(&exe, &AtomicBool::new(false)).is_ok_and(|s| s.eq_ignore_ascii_case(&somme)));
        if !c {
            journal::ecrire(Niveau::Erreur, "ffmpeg", "ffmpeg.exe ne correspond plus à son témoin : considéré comme absent");
        }
        let mut vu = verification();
        if GENERATION.load(Ordering::SeqCst) == generation {
            *vu = Some((dossier.to_path_buf(), c));
        }
        c
    });
    conforme.then_some(exe)
}

#[cfg(test)]
thread_local! {
    /// (installé, téléchargement en cours) vus par la palette : jamais le vrai profil pendant les tests
    pub(crate) static SIMULER: std::cell::Cell<(bool, bool)> = const { std::cell::Cell::new((false, false)) };
}

/// (installé, téléchargement en cours) : ce qui décide des commandes proposées
pub fn situation() -> (bool, bool) {
    #[cfg(test)]
    return SIMULER.with(|s| s.get());
    #[cfg(not(test))]
    {
        let installe = dossier().is_some_and(|d| etat_dans(&d) == Etat::Present && !matches!(verification().as_ref(), Some((v, false)) if *v == d));
        (installe, EN_COURS.load(Ordering::SeqCst))
    }
}

// ───────────────────────── Vérification et extraction ─────────────────────────

fn somme_fichier(chemin: &Path, annule: &AtomicBool) -> Result<String, Echec> {
    let mut f = std::fs::File::open(chemin).map_err(disque)?;
    let mut somme = crate::outils::Sha256::new();
    let mut tampon = vec![0u8; 1 << 16];
    loop {
        if annule.load(Ordering::SeqCst) {
            return Err(Echec::Annule);
        }
        match f.read(&mut tampon).map_err(disque)? {
            0 => return Ok(somme.finir()),
            n => somme.ajouter(&tampon[..n]),
        }
    }
}

/// Recopie `lire` (0 = fin) dans `sortie`, bornée à la taille attendue (un octet de trop arrête tout) ; rend le SHA-256 de ce qui
/// a été écrit, calculé au passage
fn copier_borne(
    lire: &mut dyn FnMut(&mut [u8]) -> Result<usize, Echec>,
    sortie: &mut dyn Write,
    attendu: u64,
    annule: &AtomicBool,
    progres: &mut dyn FnMut(u32),
) -> Result<String, Echec> {
    let mut tampon = vec![0u8; 1 << 16];
    let mut somme = crate::outils::Sha256::new();
    let (mut recu, mut dernier) = (0u64, 0u32);
    loop {
        if annule.load(Ordering::SeqCst) {
            return Err(Echec::Annule);
        }
        let n = lire(&mut tampon)?;
        if n == 0 {
            break;
        }
        recu += n as u64;
        if recu > attendu {
            return Err(Echec::TailleFausse);
        }
        sortie.write_all(&tampon[..n]).map_err(disque)?;
        somme.ajouter(&tampon[..n]);
        // 99 au plus : 100 annonce la vérification
        let pourcentage = (recu * 100 / attendu.max(1)).min(99) as u32;
        if pourcentage != dernier {
            dernier = pourcentage;
            progres(pourcentage);
        }
    }
    if recu == attendu {
        Ok(somme.finir())
    } else {
        Err(Echec::Reseau(format!("{recu} octets reçus sur {attendu}")))
    }
}

/// L'archive reçue : sa somme, et le fichier toujours ouvert en partage « lecture seule » — ce qui a été haché est ce que tar lit
struct Archive {
    _fichier: std::fs::File,
    somme: String,
}

/// Écrit `ZIP` depuis `lire`. En cas d'échec le fichier est refermé ; `nettoyer` le retire
fn recevoir(dossier: &Path, lire: &mut dyn FnMut(&mut [u8]) -> Result<usize, Echec>, taille: u64, annule: &AtomicBool, progres: &mut dyn FnMut(u32)) -> Result<Archive, Echec> {
    let mut fichier = std::fs::OpenOptions::new().write(true).create(true).truncate(true).share_mode(PARTAGE_LECTURE).open(dossier.join(ZIP)).map_err(disque)?;
    let somme = copier_borne(lire, &mut fichier, taille, annule, progres)?;
    fichier.sync_all().map_err(disque)?;
    Ok(Archive { _fichier: fichier, somme })
}

/// `tar.exe` du dossier système donné par Windows : ni le PATH, ni une variable d'environnement
fn tar() -> PathBuf {
    use windows::Win32::System::SystemInformation::GetSystemDirectoryW;
    let mut tampon = [0u16; 260];
    // SAFETY: tampon local valide pour sa longueur ; l'appel rend le nombre de caractères écrits (0 = échec)
    let n = unsafe { GetSystemDirectoryW(Some(&mut tampon)) } as usize;
    let systeme = if n == 0 || n >= tampon.len() { r"C:\Windows\System32".to_string() } else { String::from_utf16_lossy(&tampon[..n]) };
    PathBuf::from(systeme).join("tar.exe")
}

/// Sort la seule entrée `ENTREE` de `ZIP` dans `EXTRACTION`, sans fenêtre, arguments fixes
fn extraire(dossier: &Path, annule: &AtomicBool) -> Result<PathBuf, Echec> {
    let cible = dossier.join(EXTRACTION);
    std::fs::create_dir_all(&cible).map_err(disque)?;
    let mut enfant = std::process::Command::new(tar())
        .current_dir(dossier)
        .args(["-xf", ZIP, "-C", EXTRACTION, "--", ENTREE])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .creation_flags(crate::outils::SANS_CONSOLE)
        .spawn()
        .map_err(|e| Echec::Extraction(format!("tar.exe ne se lance pas : {e}")))?;
    let statut = loop {
        if annule.load(Ordering::SeqCst) {
            let _ = enfant.kill();
            let _ = enfant.wait();
            return Err(Echec::Annule);
        }
        match enfant.try_wait() {
            Ok(Some(s)) => break s,
            Ok(None) => std::thread::sleep(std::time::Duration::from_millis(20)),
            Err(e) => return Err(Echec::Extraction(e.to_string())),
        }
    };
    let sorti = cible.join(ENTREE.replace('/', "\\"));
    if !statut.success() || !std::fs::symlink_metadata(&sorti).is_ok_and(|m| m.is_file() && m.len() > 0) {
        return Err(Echec::Extraction(format!("tar.exe : {statut}, entrée {} absente ou vide", ENTREE)));
    }
    Ok(sorti)
}

/// Retire les fichiers de travail (les nôtres seulement), restes d'une fermeture brutale compris
fn nettoyer(dossier: &Path) {
    let _ = std::fs::remove_file(dossier.join(ZIP));
    let _ = std::fs::remove_dir_all(dossier.join(EXTRACTION));
}

/// De l'archive reçue à l'exe installé : somme de tout le zip (la taille exacte est déjà tenue par `copier_borne`), extraction,
/// témoin écrit en dernier. Quelle que soit l'issue, l'archive et les temporaires disparaissent.
fn installer(dossier: &Path, archive: Archive, somme: &str, annule: &AtomicBool) -> Result<(), Echec> {
    let r = (|| {
        if !archive.somme.eq_ignore_ascii_case(somme) {
            return Err(Echec::SommeFausse);
        }
        let sorti = extraire(dossier, annule)?;
        let somme_exe = somme_fichier(&sorti, annule)?;
        let taille_exe = std::fs::metadata(&sorti).map_err(disque)?.len();
        // Le témoin part avant que l'exe change : un arrêt entre les deux laisse « absent », jamais « présent » à tort
        let temoin = dossier.join(TEMOIN);
        if temoin.exists() {
            std::fs::remove_file(&temoin).map_err(disque)?;
        }
        std::fs::rename(&sorti, dossier.join(EXE)).map_err(disque)?;
        crate::atomique::ecrire(&temoin, format!("version={VERSION}\nsomme={somme_exe}\ntaille={taille_exe}\n").as_bytes()).map_err(disque)?;
        oublier_verification();
        Ok(())
    })();
    // Refermée d'abord : tant qu'elle est tenue, elle ne peut pas être supprimée
    drop(archive);
    nettoyer(dossier);
    r
}

// ───────────────────────── Téléchargement (WinHTTP) ─────────────────────────

/// (hôte, chemin) d'une adresse `https://` ; `None` pour tout le reste
fn decouper_https(url: &str) -> Option<(&str, &str)> {
    let reste = url.strip_prefix("https://")?;
    let (hote, chemin) = reste.split_at(reste.find('/')?);
    (!hote.is_empty() && !hote.contains(['@', ':'])).then_some((hote, chemin))
}

/// Poignée WinHTTP, fermée à la sortie par le seul fil qui s'en sert : Microsoft interdit de fermer depuis un autre fil une
/// requête synchrone (course sur la valeur de la poignée). L'annulation passe donc par le drapeau `ANNULER`, lu entre deux
/// lectures ; réseau figé, elle attend au pire le délai de réception
struct Poignee(*mut c_void);

impl Drop for Poignee {
    fn drop(&mut self) {
        // SAFETY: poignée non nulle rendue par WinHTTP, fermée une seule fois
        let _ = unsafe { http::WinHttpCloseHandle(self.0) };
    }
}

fn reseau(e: Error) -> Echec {
    Echec::Reseau(format!("{e}"))
}

/// Télécharge `URL` dans `ZIP`. Les redirections de GitHub sont suivies, mais jamais de HTTPS vers HTTP
fn telecharger(dossier: &Path, annule: &AtomicBool, progres: &mut dyn FnMut(u32)) -> Result<Archive, Echec> {
    let (hote, chemin) = decouper_https(URL).ok_or_else(|| Echec::Reseau("adresse non HTTPS".into()))?;
    // SAFETY: chaque poignée est vérifiée non nulle par `winhttp_dll` et gardée tant que ses enfants servent (ordre de
    // destruction inverse de la déclaration), et fermée par ce fil seulement
    unsafe {
        let session = Poignee(http::WinHttpOpen(&HSTRING::from("SpaceFiles"), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY.0).map_err(reseau)?);
        http::WinHttpSetTimeouts(session.0, 15_000, 15_000, 30_000, 30_000).map_err(reseau)?;
        let connexion = Poignee(http::WinHttpConnect(session.0, &HSTRING::from(hote), INTERNET_DEFAULT_HTTPS_PORT).map_err(reseau)?);
        let requete = Poignee(http::WinHttpOpenRequest(connexion.0, &HSTRING::from("GET"), &HSTRING::from(chemin), WINHTTP_FLAG_SECURE.0).map_err(reseau)?);
        let h = requete.0;
        if annule.load(Ordering::SeqCst) {
            return Err(Echec::Annule);
        }
        http::WinHttpSetOption(h, WINHTTP_OPTION_REDIRECT_POLICY, &WINHTTP_OPTION_REDIRECT_POLICY_DISALLOW_HTTPS_TO_HTTP.to_le_bytes()).map_err(reseau)?;
        http::WinHttpSendRequest(h).map_err(reseau)?;
        http::WinHttpReceiveResponse(h).map_err(reseau)?;
        let statut = http::WinHttpQueryNombre(h, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER).map_err(reseau)?;
        if statut != 200 {
            return Err(Echec::Reseau(format!("réponse HTTP {statut}")));
        }
        let mut lire = |tampon: &mut [u8]| http::WinHttpReadData(h, tampon).map_err(reseau);
        recevoir(dossier, &mut lire, TAILLE, annule, progres)
    }
}

// ───────────────────────── Fil de travail et suppression ─────────────────────────

static ANNULER: AtomicBool = AtomicBool::new(false);
static EN_COURS: AtomicBool = AtomicBool::new(false);
/// Tenu par le fil qui touche aux fichiers de travail : le téléchargement et le ménage du démarrage ne se croisent pas
static CHANTIER: Mutex<()> = Mutex::new(());
static FERMETURE_REFUSEE: AtomicBool = AtomicBool::new(false);
/// Instant du dernier refus de fermeture (`mouvement::maintenant_ms`)
static REFUS_MS: AtomicU64 = AtomicU64::new(0);
/// Temps pendant lequel l'avancement ne recouvre pas la question de fermeture
const DUREE_QUESTION_MS: u64 = 5_000;

pub fn en_cours() -> bool {
    EN_COURS.load(Ordering::SeqCst)
}

/// Premier `WM_CLOSE` pendant un téléchargement : faux (refusé, on le dit) ; les suivants : vrai. Réarmé à chaque téléchargement
pub fn fermeture_deja_refusee() -> bool {
    let deja = FERMETURE_REFUSEE.swap(true, Ordering::SeqCst);
    if !deja {
        REFUS_MS.store(crate::mouvement::maintenant_ms() as u64, Ordering::SeqCst);
    }
    deja
}

/// La question « fermez encore » est à l'écran : un pourcentage ne doit pas l'effacer aussitôt
pub fn question_de_fermeture_affichee() -> bool {
    FERMETURE_REFUSEE.load(Ordering::SeqCst) && (crate::mouvement::maintenant_ms() as u64).saturating_sub(REFUS_MS.load(Ordering::SeqCst)) < DUREE_QUESTION_MS
}

/// Demande l'arrêt du téléchargement (rien de partiel ne reste) ; `false` s'il n'y en a pas
pub fn annuler() -> bool {
    ANNULER.store(true, Ordering::SeqCst);
    en_cours()
}

/// À la fermeture de l'application ou de la session, comme pour les conversions : annulé et attendu, 3 s au plus. Un reste (arrêt
/// brutal) n'est pas pris pour une installation et part au démarrage suivant
pub fn arreter_et_attendre() {
    if !annuler() {
        return;
    }
    let fin = std::time::Instant::now() + std::time::Duration::from_secs(3);
    while en_cours() && std::time::Instant::now() < fin {
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

/// Retire ce qu'un arrêt brutal a pu laisser : archive partielle, extraction, et un `ffmpeg.exe` sans témoin (jamais présenté
/// comme installé). Un exe accompagné d'un témoin, même d'une autre version, reste
fn nettoyer_restes(dossier: &Path) {
    nettoyer(dossier);
    if matches!(dossier.join(TEMOIN).try_exists(), Ok(false)) {
        let _ = std::fs::remove_file(dossier.join(EXE));
    }
}

/// Au démarrage, sur un fil de fond, et seulement si aucun téléchargement n'est en cours
pub fn nettoyer_restes_en_fond() {
    let r = std::thread::Builder::new().name("ffmpeg-restes".into()).spawn(|| {
        let Ok(_chantier) = CHANTIER.try_lock() else { return };
        if let Some(d) = dossier().filter(|_| !en_cours()) {
            nettoyer_restes(&d);
        }
    });
    if let Err(e) = r {
        journal::ecrire(Niveau::Erreur, "ffmpeg", &format!("ménage du démarrage non lancé : {e}"));
    }
}

fn telecharger_et_installer(annule: &AtomicBool, progres: &mut dyn FnMut(u32)) -> Result<(), Echec> {
    let d = dossier().ok_or_else(|| Echec::Disque("dossier de données introuvable ou non absolu".into()))?;
    std::fs::create_dir_all(&d).map_err(disque)?;
    nettoyer(&d);
    let archive = match telecharger(&d, annule, progres) {
        Ok(a) => a,
        Err(e) => {
            nettoyer(&d);
            // La requête fermée par `annuler` remonte comme une erreur réseau : c'est une annulation
            return Err(if annule.load(Ordering::SeqCst) { Echec::Annule } else { e });
        }
    };
    progres(100);
    installer(&d, archive, SOMME, annule)
}

/// Lance le téléchargement dans un fil de travail (après le consentement seulement). `Err` : message à annoncer
pub fn demarrer(hwnd: HWND) -> Result<(), &'static str> {
    if EN_COURS.swap(true, Ordering::SeqCst) {
        return Err("UN TÉLÉCHARGEMENT DE FFMPEG EST DÉJÀ EN COURS");
    }
    ANNULER.store(false, Ordering::SeqCst);
    FERMETURE_REFUSEE.store(false, Ordering::SeqCst);
    let fenetre = hwnd.0 as isize;
    let lance = std::thread::Builder::new().name("ffmpeg".into()).spawn(move || {
        let chantier = CHANTIER.lock().unwrap_or_else(|e| e.into_inner());
        let r = telecharger_et_installer(&ANNULER, &mut |p| {
            // SAFETY: aucun pointeur dans le message ; fenêtre détruite : l'envoi échoue sans effet
            let _ = unsafe { PostMessageW(HWND(fenetre as *mut _), WM_FFMPEG, WPARAM(p as usize), LPARAM(0)) };
        });
        drop(chantier);
        let fin = match r {
            Ok(()) => {
                journal::ecrire(Niveau::Info, "ffmpeg", &format!("{NOM} installé"));
                Fin { message: "FFMPEG INSTALLÉ".into(), erreur: false }
            }
            Err(e) => {
                journal::ecrire(Niveau::Erreur, "ffmpeg", &format!("{e:?}"));
                Fin { message: e.message().into(), erreur: e != Echec::Annule }
            }
        };
        EN_COURS.store(false, Ordering::SeqCst);
        let p = Box::into_raw(Box::new(fin));
        // SAFETY: la boîte est reprise par le fil d'interface (`bras_ffmpeg` ou `liberer_charge`), ou ici si l'envoi échoue
        unsafe {
            if PostMessageW(HWND(fenetre as *mut _), WM_FFMPEG, WPARAM(0), LPARAM(p as isize)).is_err() {
                drop(Box::from_raw(p));
            }
        }
    });
    lance.map(drop).map_err(|e| {
        EN_COURS.store(false, Ordering::SeqCst);
        journal::ecrire(Niveau::Erreur, "ffmpeg", &format!("fil de téléchargement non lancé : {e}"));
        "FFMPEG : TÉLÉCHARGEMENT NON LANCÉ · FERMEZ DES APPLICATIONS ET RÉESSAYEZ"
    })
}

/// Supprime les noms réservés de ce module dans `outils`, quelle que soit leur origine : `ffmpeg.exe` (même posé à la main), le
/// témoin, l'archive partielle et le dossier d'extraction avec tout son contenu ; puis `outils` s'il est vide. Tout autre nom reste
pub fn supprimer_dans(dossier: &Path) -> std::io::Result<()> {
    let exe = dossier.join(EXE);
    // L'exe d'abord : s'il est utilisé, rien n'a changé
    if exe.exists() {
        std::fs::remove_file(&exe)?;
    }
    let _ = std::fs::remove_file(dossier.join(TEMOIN));
    nettoyer(dossier);
    let _ = std::fs::remove_dir(dossier);
    oublier_verification();
    Ok(())
}

/// Pendant une conversion, l'exe supprimé entre deux fichiers ferait échouer la suite du lot
fn refus_de_supprimer(telechargement: bool, conversion: bool) -> Option<&'static str> {
    if telechargement {
        Some("ANNULEZ D'ABORD LE TÉLÉCHARGEMENT DE FFMPEG")
    } else if conversion {
        Some("CONVERSION EN COURS · ATTENDEZ SA FIN OU ANNULEZ-LA")
    } else {
        None
    }
}

/// Après la carte de confirmation : message de la barre d'état (`Err` : échec)
pub fn supprimer() -> Result<&'static str, &'static str> {
    if let Some(m) = refus_de_supprimer(en_cours(), crate::audio::en_cours()) {
        return Err(m);
    }
    let echec = "FFMPEG : SUPPRESSION IMPOSSIBLE · FERMEZ CE QUI L'UTILISE ET RÉESSAYEZ";
    let d = dossier().ok_or(echec)?;
    supprimer_dans(&d).map(|()| "FFMPEG SUPPRIMÉ").map_err(|e| {
        journal::ecrire(Niveau::Erreur, "ffmpeg", &format!("suppression : {e}"));
        echec
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// La règle seule : appeler `supprimer` toucherait le vrai dossier de l'auteur
    #[test]
    fn suppression_refusee_pendant_une_conversion() {
        assert_eq!(refus_de_supprimer(false, true), Some("CONVERSION EN COURS · ATTENDEZ SA FIN OU ANNULEZ-LA"));
        assert!(refus_de_supprimer(true, false).is_some() && refus_de_supprimer(false, false).is_none());
    }

    fn bac(nom: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("ne-ffmpeg-{nom}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn somme(octets: &[u8]) -> String {
        let mut h = crate::outils::Sha256::new();
        h.ajouter(octets);
        h.finir()
    }

    /// Un petit zip fabriqué par tar.exe, avec l'arborescence de l'archive et un faux `ffmpeg.exe`
    fn faux_zip(d: &Path, contenu: &[u8]) -> Vec<u8> {
        let source = d.join("source");
        let bin = source.join("ffmpeg-9.1-essentials_build").join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::write(bin.join("ffmpeg.exe"), contenu).unwrap();
        std::fs::write(bin.join("ffprobe.exe"), b"pas extrait").unwrap();
        let zip = d.join("faux.zip");
        crate::archive::creer(&zip.to_string_lossy(), &source.to_string_lossy(), &["ffmpeg-9.1-essentials_build".to_string()]).expect("tar.exe crée le zip");
        std::fs::remove_dir_all(&source).unwrap();
        let octets = std::fs::read(&zip).unwrap();
        std::fs::remove_file(&zip).unwrap();
        octets
    }

    /// Le même chemin que le téléchargement : écriture, somme au passage, fichier gardé ouvert
    fn recue(d: &Path, mut octets: &[u8]) -> Archive {
        let taille = octets.len() as u64;
        recevoir(d, &mut |t| octets.read(t).map_err(disque), taille, &AtomicBool::new(false), &mut |_| {}).expect("réception")
    }

    fn noms(d: &Path) -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(d).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        v.sort();
        v
    }

    #[test]
    fn source_en_https_sur_l_hote_attendu() {
        let (hote, chemin) = decouper_https(URL).expect("https");
        assert_eq!(hote, "github.com");
        assert!(chemin.starts_with("/GyanD/codexffmpeg/releases/download/9.1/"), "{chemin}");
        assert!(URL.ends_with(&ENTREE.split('/').next().map(|r| format!("{r}.zip")).unwrap()));
        assert_eq!(SOMME.len(), 64);
        for refuse in ["http://github.com/a", "ftp://github.com/a", "https://github.com", "https://x@github.com/a", "https:///a"] {
            assert_eq!(decouper_https(refuse), None, "{refuse}");
        }
    }

    #[test]
    fn copie_bornee_a_la_taille_attendue() {
        let essai = |donnees: &[u8], attendu: u64, annule: bool| {
            let mut reste = donnees;
            let mut sortie = Vec::new();
            let r = copier_borne(&mut |t| reste.read(t).map_err(disque), &mut sortie, attendu, &AtomicBool::new(annule), &mut |_| {});
            (r, sortie.len() as u64)
        };
        assert_eq!(essai(&[1; 100], 100, false), (Ok(somme(&[1; 100])), 100), "somme calculée pendant l'écriture");
        let (r, ecrits) = essai(&[1; 200_000], 100_000, false);
        assert_eq!(r, Err(Echec::TailleFausse), "fichier trop grand refusé");
        assert!(ecrits <= 100_000, "rien au-delà de la taille attendue : {ecrits}");
        assert!(matches!(essai(&[1; 50], 100, false).0, Err(Echec::Reseau(_))), "incomplet");
        assert_eq!(essai(&[1; 100], 100, true), (Err(Echec::Annule), 0));
    }

    #[test]
    fn installe_le_seul_ffmpeg_puis_le_supprime() {
        let d = bac("installe");
        let zip = faux_zip(&d, b"MZ faux ffmpeg");
        assert_eq!(etat_dans(&d), Etat::Absent);
        let archive = recue(&d, &zip);
        // Tant que l'archive est tenue : ni réécrite ni supprimée par un autre
        assert!(std::fs::OpenOptions::new().write(true).open(d.join(ZIP)).is_err());
        assert!(std::fs::remove_file(d.join(ZIP)).is_err());
        assert_eq!(installer(&d, archive, &somme(&zip), &AtomicBool::new(false)), Ok(()), "tar lit l'archive tenue");
        assert_eq!(noms(&d), [EXE, TEMOIN], "zip et temporaires supprimés");
        assert_eq!(std::fs::read(d.join(EXE)).unwrap(), b"MZ faux ffmpeg");
        assert_eq!(etat_dans(&d), Etat::Present);
        assert_eq!(verifier(&d), Some(d.join(EXE)));
        // Un fichier d'un autre nom reste, et son dossier avec
        std::fs::write(d.join("a-moi.txt"), b"x").unwrap();
        supprimer_dans(&d).unwrap();
        assert_eq!(noms(&d), ["a-moi.txt"]);
        assert_eq!(etat_dans(&d), Etat::Absent);
        std::fs::remove_file(d.join("a-moi.txt")).unwrap();
        supprimer_dans(&d).unwrap();
        assert!(!d.exists(), "dossier vide retiré");
    }

    #[test]
    fn somme_fausse_supprime_le_zip_sans_rien_installer() {
        let d = bac("somme");
        let zip = faux_zip(&d, b"MZ");
        assert_eq!(installer(&d, recue(&d, &zip), &"0".repeat(64), &AtomicBool::new(false)), Err(Echec::SommeFausse));
        assert!(noms(&d).is_empty(), "{:?}", noms(&d));
        // Annulé : rien de partiel
        assert_eq!(installer(&d, recue(&d, &zip), &somme(&zip), &AtomicBool::new(true)), Err(Echec::Annule));
        assert!(noms(&d).is_empty());
        // Archive illisible par tar
        assert!(matches!(installer(&d, recue(&d, b"pas un zip"), &somme(b"pas un zip"), &AtomicBool::new(false)), Err(Echec::Extraction(_))));
        assert!(noms(&d).is_empty());
        // Somme ou taille fausse : la version épinglée ne correspond plus, réessayer n'y changera rien
        for e in [Echec::SommeFausse, Echec::TailleFausse] {
            assert!(e.message().ends_with("METTEZ SPACEFILES À JOUR"), "{}", e.message());
        }
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn menage_du_demarrage_et_dossier_non_absolu() {
        let d = bac("restes");
        for f in [EXE, ZIP, "a-moi.txt"] {
            std::fs::write(d.join(f), b"x").unwrap();
        }
        std::fs::create_dir_all(d.join(EXTRACTION).join("a")).unwrap();
        nettoyer_restes(&d);
        assert_eq!(noms(&d), ["a-moi.txt"], "exe sans témoin, .part et extraction retirés");
        std::fs::write(d.join(EXE), b"x").unwrap();
        std::fs::write(d.join(TEMOIN), b"version=0").unwrap();
        nettoyer_restes(&d);
        assert_eq!(noms(&d), ["a-moi.txt", EXE, TEMOIN], "un exe avec témoin reste");
        let _ = std::fs::remove_dir_all(&d);

        for relatif in ["", "SpaceFiles", r"..\SpaceFiles", r"\SpaceFiles", "C:SpaceFiles"] {
            assert_eq!(dossier_sur(Some(PathBuf::from(relatif))), None, "{relatif}");
        }
        assert_eq!(dossier_sur(Some(PathBuf::from(r"C:\a\SpaceFiles"))), Some(PathBuf::from(r"C:\a\SpaceFiles\outils")));
    }

    /// Les fonctions chargées à la demande répondent. Aucun octet sur le réseau : rien n'est envoyé
    #[test]
    fn winhttp_charge_a_la_demande_sans_reseau() {
        // SAFETY: poignées vérifiées non nulles, fermées une fois chacune par leur `Poignee`
        unsafe {
            let session = Poignee(http::WinHttpOpen(&HSTRING::from("SpaceFiles"), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY.0).expect("session"));
            http::WinHttpSetTimeouts(session.0, 1000, 1000, 1000, 1000).expect("délais");
            let connexion = Poignee(http::WinHttpConnect(session.0, &HSTRING::from("github.com"), INTERNET_DEFAULT_HTTPS_PORT).expect("connexion"));
            let requete = Poignee(http::WinHttpOpenRequest(connexion.0, &HSTRING::from("GET"), &HSTRING::from("/"), WINHTTP_FLAG_SECURE.0).expect("requête"));
            http::WinHttpSetOption(requete.0, WINHTTP_OPTION_REDIRECT_POLICY, &WINHTTP_OPTION_REDIRECT_POLICY_DISALLOW_HTTPS_TO_HTTP.to_le_bytes()).expect("option");
        }
    }

    #[test]
    fn temoin_absent_ou_faux_vaut_absent() {
        let d = bac("temoin");
        std::fs::write(d.join(EXE), b"abc").unwrap();
        assert_eq!(etat_dans(&d), Etat::Absent, "exe posé sans témoin");
        let bon = somme(b"abc");
        for faux in [format!("version=8.0\nsomme={bon}\ntaille=3\n"), format!("version={VERSION}\nsomme=zz\ntaille=3\n"), format!("version={VERSION}\nsomme={bon}\ntaille=4\n"), String::new()] {
            std::fs::write(d.join(TEMOIN), &faux).unwrap();
            assert_eq!(etat_dans(&d), Etat::Absent, "{faux}");
        }
        // Même taille, contenu changé : la somme le voit avant le premier lancement
        std::fs::write(d.join(TEMOIN), format!("version={VERSION}\nsomme={bon}\ntaille=3\n")).unwrap();
        std::fs::write(d.join(EXE), b"abd").unwrap();
        oublier_verification();
        assert_eq!(etat_dans(&d), Etat::Present);
        assert_eq!(verifier(&d), None);
        let _ = std::fs::remove_dir_all(&d);
    }
}
