// Opérations sur les fichiers : presse-papiers, copie/déplacement/suppression (moteur de Windows),
// renommage, nouveau dossier

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use windows::core::{implement, w, Result, HRESULT, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::Memory::*;
use windows::Win32::System::Ole::{CF_HDROP, CF_UNICODETEXT};
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};

/// Progression d'une opération (WPARAM = avancement sur 1000)
pub const WM_PROGRES: u32 = WM_APP + 3;
/// Fin d'une opération (LPARAM = Box<Bilan>)
pub const WM_OPERATION_FINIE: u32 = WM_APP + 4;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Genre {
    Copier,
    Deplacer,
    Corbeille,
    SupprimerDefinitivement,
}

impl Genre {
    pub fn libelle(self) -> &'static str {
        match self {
            Genre::Copier => "COPIE",
            Genre::Deplacer => "DÉPLACEMENT",
            Genre::Corbeille => "CORBEILLE",
            Genre::SupprimerDefinitivement => "SUPPRESSION",
        }
    }
}

pub struct Bilan {
    /// Numéro de l'opération (le même que dans `App::Operation`)
    pub numero: u64,
    pub genre: Genre,
    pub nombre: usize,
    pub annule: bool,
    pub erreur: Option<String>,
    /// Pour chaque élément traité : chemin d'origine, et nouveau chemin (copie, destination, place dans la corbeille)
    pub resultats: Vec<(String, Option<String>)>,
    /// Éléments remplacés (conflits) : chemin, place dans la corbeille
    pub remplaces: Vec<(String, String)>,
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

// ───────────────────────── Presse-papiers ─────────────────────────

/// Bloc mémoire global rempli avec ces octets, pour le presse-papiers.
/// SAFETY (appelant) : aucune exigence de pointeur (`octets` est une tranche valide) ; le bloc rendu appartient à l'appelant
/// jusqu'à ce que `SetClipboardData` réussisse (le système le possède alors) ; sinon il doit le libérer (`GlobalFree`).
pub(crate) unsafe fn bloc_global(octets: &[u8]) -> Option<HANDLE> {
    let h = GlobalAlloc(GMEM_MOVEABLE, octets.len()).ok()?;
    let p = GlobalLock(h) as *mut u8;
    if p.is_null() {
        let _ = GlobalFree(h);
        return None;
    }
    std::ptr::copy_nonoverlapping(octets.as_ptr(), p, octets.len());
    let _ = GlobalUnlock(h);
    Some(HANDLE(h.0))
}

/// Met des fichiers dans le presse-papiers, au même format que l'Explorateur.
/// `couper` : le collage les déplacera au lieu de les copier.
pub fn copier_fichiers(hwnd: HWND, chemins: &[String], couper: bool) -> bool {
    // DROPFILES suivi des chemins UTF-16, chacun terminé par 0, puis un 0 final
    let entete = DROPFILES { pFiles: std::mem::size_of::<DROPFILES>() as u32, pt: POINT::default(), fNC: FALSE, fWide: TRUE };
    // SAFETY : `entete` est une variable locale vivante, `DROPFILES` est un type C plat sans remplissage lu de façon dangereuse ;
    // la tranche couvre exactement `size_of::<DROPFILES>()` octets et est copiée (`to_vec`) avant la fin de `entete`.
    let mut octets = unsafe {
        std::slice::from_raw_parts(&entete as *const _ as *const u8, std::mem::size_of::<DROPFILES>()).to_vec()
    };
    for c in chemins {
        for u in wide(c) {
            octets.extend_from_slice(&u.to_le_bytes());
        }
    }
    octets.extend_from_slice(&[0, 0]);
    let effet: u32 = if couper { 2 } else { 1 }; // DROPEFFECT_MOVE / DROPEFFECT_COPY
    // SAFETY : fil d'interface ; le presse-papiers est ouvert avant tout appel qui l'exige et fermé sur tous les chemins ;
    // chaque bloc global passé à `SetClipboardData` est libéré ici s'il est refusé, sinon il appartient au système.
    unsafe {
        if OpenClipboard(hwnd).is_err() {
            return false;
        }
        let _ = EmptyClipboard();
        let mut ok = false;
        if let Some(h) = bloc_global(&octets) {
            ok = SetClipboardData(CF_HDROP.0 as u32, h).is_ok();
            // Refusé : le bloc n'appartient pas au système, il fuirait
            if !ok {
                let _ = GlobalFree(HGLOBAL(h.0));
            }
        }
        let mut effet_ok = false;
        if let Some(h) = bloc_global(&effet.to_le_bytes()) {
            effet_ok = SetClipboardData(RegisterClipboardFormatW(w!("Preferred DropEffect")), h).is_ok();
            if !effet_ok {
                let _ = GlobalFree(HGLOBAL(h.0));
            }
        }
        // Couper sans effet préféré : on vide le presse-papiers, sinon le CF_HDROP déjà posé serait collé comme une copie
        if couper && ok && !effet_ok {
            let _ = EmptyClipboard();
        }
        let _ = CloseClipboard();
        if ok && !effet_ok {
            crate::journal::ecrire(crate::journal::Niveau::Erreur, "operations", "presse-papiers : « Preferred DropEffect » refusé");
        }
        presse_papiers_reussi(ok, effet_ok, couper)
    }
}

/// Le dépôt dans le presse-papiers a-t-il réussi ? Sans l'effet préféré, un « couper » serait collé comme une copie : les originaux
/// resteraient en place sans que l'utilisateur le sache ; on le refuse donc (S3-06). Une copie n'en a pas besoin : c'est le défaut.
fn presse_papiers_reussi(fichiers_ok: bool, effet_ok: bool, couper: bool) -> bool {
    fichiers_ok && (effet_ok || !couper)
}

/// Y a-t-il des fichiers à coller ? (sans ouvrir le presse-papiers)
pub fn fichiers_a_coller() -> bool {
    unsafe { IsClipboardFormatAvailable(CF_HDROP.0 as u32).is_ok() }
}

/// Fichiers présents dans le presse-papiers, et s'ils ont été coupés
pub fn lire_fichiers(hwnd: HWND) -> Option<(Vec<String>, bool)> {
    // SAFETY : le presse-papiers est ouvert avant la lecture et fermé juste après, sur tous les chemins.
    unsafe {
        if IsClipboardFormatAvailable(CF_HDROP.0 as u32).is_err() || OpenClipboard(hwnd).is_err() {
            return None;
        }
        let r = lire_fichiers_ouvert();
        let _ = CloseClipboard();
        r
    }
}

/// Lit les fichiers du presse-papiers DÉJÀ OUVERT par l'appelant (une seule session : rien ne peut changer entre la lecture et
/// une décision prise sur elle).
/// SAFETY (appelant) : `OpenClipboard` a réussi et `CloseClipboard` n'a pas encore été appelé, sur ce fil. Les blocs rendus par
/// `GetClipboardData` appartiennent au système : ils ne sont ni libérés ni gardés après la fermeture ; les tailles lues sont
/// bornées par `DragQueryFileW` et `GlobalSize`.
unsafe fn lire_fichiers_ouvert() -> Option<(Vec<String>, bool)> {
    {
        let mut chemins = Vec::new();
        if let Ok(h) = GetClipboardData(CF_HDROP.0 as u32) {
            let hdrop = HDROP(h.0);
            let n = DragQueryFileW(hdrop, u32::MAX, None);
            for i in 0..n {
                let len = DragQueryFileW(hdrop, i, None) as usize;
                let mut buf = vec![0u16; len + 1];
                DragQueryFileW(hdrop, i, Some(&mut buf));
                chemins.push(String::from_utf16_lossy(&buf[..len]));
            }
        }
        let mut couper = false;
        if let Ok(h) = GetClipboardData(RegisterClipboardFormatW(w!("Preferred DropEffect"))) {
            let g = HGLOBAL(h.0);
            let p = GlobalLock(g) as *const u32;
            if !p.is_null() {
                couper = GlobalSize(g) >= 4 && *p & 2 != 0;
                let _ = GlobalUnlock(g);
            }
        }
        if chemins.is_empty() {
            None
        } else {
            Some((chemins, couper))
        }
    }
}

/// Le presse-papiers contient-il encore, coupés, exactement ces fichiers (dans n'importe quel ordre) ? (N6)
pub fn contenu_est_la_coupe(lu: Option<(Vec<String>, bool)>, coupe: &[String]) -> bool {
    let Some((chemins, true)) = lu else { return false };
    let norm = |v: &[String]| {
        let mut n: Vec<String> = v.iter().map(|c| c.trim_end_matches('\\').to_lowercase()).collect();
        n.sort();
        n
    };
    !coupe.is_empty() && norm(&chemins) == norm(coupe)
}

/// Vide le presse-papiers seulement s'il contient encore ce qu'on a coupé : si l'utilisateur a copié autre chose pendant un
/// long déplacement (N6), son contenu est gardé. Presse-papiers illisible (occupé) : on ne le vide pas.
pub fn vider_si_coupe(hwnd: HWND, coupe: &[String]) {
    // UNE seule session OpenClipboard pour lire puis vider : avec deux sessions, une autre application pouvait copier autre
    // chose entre la lecture et le vidage, et son contenu aurait été effacé.
    // SAFETY : fermé sur tous les chemins après une ouverture réussie ; `lire_fichiers_ouvert` exige exactement cet état.
    unsafe {
        if IsClipboardFormatAvailable(CF_HDROP.0 as u32).is_err() || OpenClipboard(hwnd).is_err() {
            return;
        }
        if contenu_est_la_coupe(lire_fichiers_ouvert(), coupe) {
            let _ = EmptyClipboard();
        }
        let _ = CloseClipboard();
    }
}

pub fn copier_texte(hwnd: HWND, texte: &str) {
    let mut octets = Vec::new();
    for u in wide(texte) {
        octets.extend_from_slice(&u.to_le_bytes());
    }
    // SAFETY : ouvert avant `EmptyClipboard` / `SetClipboardData`, fermé sur tous les chemins ; un bloc refusé est libéré ici.
    unsafe {
        if OpenClipboard(hwnd).is_err() {
            return;
        }
        let _ = EmptyClipboard();
        if let Some(h) = bloc_global(&octets) {
            if SetClipboardData(CF_UNICODETEXT.0 as u32, h).is_err() {
                let _ = GlobalFree(HGLOBAL(h.0));
            }
        }
        let _ = CloseClipboard();
    }
}

pub fn lire_texte(hwnd: HWND) -> Option<String> {
    // SAFETY : ouvert avant `GetClipboardData` et fermé sur tous les chemins ; le bloc appartient au système (verrouillé puis
    // déverrouillé, jamais libéré ici) et la lecture est bornée par `GlobalSize` (une autre appli peut omettre le zéro final).
    unsafe {
        if IsClipboardFormatAvailable(CF_UNICODETEXT.0 as u32).is_err() || OpenClipboard(hwnd).is_err() {
            return None;
        }
        let mut r = None;
        if let Ok(h) = GetClipboardData(CF_UNICODETEXT.0 as u32) {
            let g = HGLOBAL(h.0);
            let p = GlobalLock(g) as *const u16;
            if !p.is_null() {
                // Borné par la taille du bloc : une autre appli peut poser un texte sans zéro final
                let max = GlobalSize(g) / 2;
                let mut n = 0;
                while n < max && *p.add(n) != 0 {
                    n += 1;
                }
                r = Some(String::from_utf16_lossy(std::slice::from_raw_parts(p, n)));
                let _ = GlobalUnlock(g);
            }
        }
        let _ = CloseClipboard();
        r
    }
}

// ───────────────────────── Moteur de copie de Windows ─────────────────────────

/// Reçoit la progression de Windows et la transmet à la fenêtre
#[implement(IFileOperationProgressSink)]
struct Suivi {
    fenetre: isize,
    /// Numéro de l'opération, repris dans WM_PROGRES pour que seul l'onglet concerné avance
    numero: u64,
    annule: Arc<AtomicBool>,
    /// Au moins un rappel a refusé un élément à cause de l'annulation : le moteur traite E_ABORT comme « élément
    /// ignoré » et ne lève pas `GetAnyOperationsAborted`, donc c'est `executer` qui doit le savoir (D1)
    refuse: Arc<AtomicBool>,
    /// Pause demandée : on retient Windows dans ses rappels, la copie s'arrête net
    pause: Arc<AtomicBool>,
    /// Éléments de premier niveau demandés (les rappels arrivent aussi pour leur contenu), avec leur `IShellItem` :
    /// c'est lui qui les identifie (B1), le Shell rendant des chemins abrégés au-delà de 260 caractères
    sources: Vec<(String, IShellItem)>,
    resultats: Arc<Mutex<Vec<(String, Option<String>)>>>,
    /// Éléments déjà présents mis à la corbeille avant d'être remplacés
    remplaces: Vec<(String, IShellItem)>,
    mis_de_cote: Arc<Mutex<Vec<(String, String)>>>,
    /// Copie réseau bridée (réglage) : octets par seconde, 0 = sans limite
    limite: u64,
    /// Octets à copier en tout (pour traduire la progression de Windows en octets)
    octets: u64,
    debut: std::time::Instant,
    /// Dernier avancement annoncé par le Shell (unités du Shell, en pratique des octets) : repris par l'événement `paused`
    /// envoyé à SpaceNotch (`eco::progression`)
    dernier_fait: AtomicU64,
    dernier_total: AtomicU64,
}

/// Chemin sur le réseau : `\\serveur\partage` ou lecteur réseau (Z:)
pub fn sur_le_reseau(chemin: &str) -> bool {
    if chemin.starts_with("\\\\") {
        return true;
    }
    type_de_lecteur(chemin) == Some(4)
}

/// Type `GetDriveTypeW` de la racine `X:\` ou `X:/` du chemin (la restauration du terminal peut rendre des `/`) ; `None` sans lettre
fn type_de_lecteur(chemin: &str) -> Option<u32> {
    let racine = chemin.get(..3).filter(|r| r.ends_with(":\\") || r.ends_with(":/"))?;
    let normalisee = format!("{}\\", &racine[..2]);
    let w: Vec<u16> = normalisee.encode_utf16().chain(std::iter::once(0)).collect();
    // SAFETY : `w` se termine par 0 et vit pendant l'appel
    Some(unsafe { windows::Win32::Storage::FileSystem::GetDriveTypeW(PCWSTR(w.as_ptr())) })
}

/// Destination où une copie peut mal tourner sans qu'on le voie : partage réseau, NAS, clé USB ou disque amovible
pub fn support_externe(chemin: &str) -> bool {
    sur_le_reseau(chemin) || amovible(chemin)
}

/// Lecteur amovible (clé USB, disque externe) : type 2 de `GetDriveTypeW`
pub fn amovible(chemin: &str) -> bool {
    type_de_lecteur(chemin) == Some(2)
}

/// Délai au-delà duquel un chemin réseau qui ne répond pas est tenu pour absent (QX2-a)
const DELAI_SONDE_RESEAU_MS: u64 = 2000;

/// Exécute `f` dans un fil et attend `ms` millisecondes au plus. Sur un lecteur mappé mort ou un NAS éteint, `metadata` ou
/// `read_dir` attendent un délai de Windows (jusqu'à environ 30 s) : appelés sur le fil d'interface, ils gèlent la fenêtre.
/// Le fil abandonné finit seul quand Windows rend la main.
pub fn avec_delai<T: Send + 'static>(ms: u64, f: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    let (tx, rx) = std::sync::mpsc::channel();
    // `Builder::spawn` : avec `panic = "abort"`, un fil impossible à créer fermerait l'application ; repli = « sans réponse »
    if std::thread::Builder::new().name("delai".into()).spawn(move || {
        let _ = tx.send(f());
    }).is_err() {
        return None;
    }
    rx.recv_timeout(std::time::Duration::from_millis(ms)).ok()
}

/// (est un dossier, est un fichier) pour ce chemin. Un chemin local est lu tout de suite ; un chemin réseau (`\`, lecteur
/// mappé) a un délai : sans réponse il n'est ni l'un ni l'autre.
pub fn nature(chemin: &str) -> (bool, bool) {
    fn lire(c: &str) -> (bool, bool) {
        // `chemin_sur` : sans lui, un chemin à espace ou point final serait normalisé et on lirait l'élément voisin (S3-12)
        std::fs::metadata(chemin_sur(c)).map(|m| (m.is_dir(), m.is_file())).unwrap_or((false, false))
    }
    if !sur_le_reseau(chemin) {
        return lire(chemin);
    }
    let c = chemin.to_string();
    avec_delai(DELAI_SONDE_RESEAU_MS, move || lire(&c)).unwrap_or((false, false))
}

/// Ce chemin est-il un dossier ? Voir `nature` pour les chemins réseau.
pub fn est_dossier(chemin: &str) -> bool {
    nature(chemin).0
}

/// Comme `est_dossier`, mais la durée totale d'une série d'appels est bornée par `limite` : un chemin réseau n'est sondé que pour
/// le temps qui reste (au plus `DELAI_SONDE_RESEAU_MS`), et une fois la limite passée il est tenu pour absent sans être sondé.
/// Sinon N onglets vers un partage mort feraient attendre N × 2 s le fil d'interface (S1-08). Un chemin local reste lu tout de
/// suite et sans limite (il ne bloque pas).
pub fn est_dossier_avant(chemin: &str, limite: std::time::Instant) -> bool {
    if !sur_le_reseau(chemin) {
        return est_dossier(chemin);
    }
    let reste = limite.saturating_duration_since(std::time::Instant::now()).as_millis() as u64;
    if reste == 0 {
        return false;
    }
    let c = chemin.to_string();
    avec_delai(reste.min(DELAI_SONDE_RESEAU_MS), move || std::fs::metadata(chemin_sur(&c)).map(|m| m.is_dir()).unwrap_or(false)).unwrap_or(false)
}

/// Durée totale que la restauration des onglets du terminal peut passer à sonder des chemins réseau au démarrage
pub const BUDGET_SONDES_RESEAU_MS: u64 = 2000;

/// Ce chemin est-il un fichier ? Voir `nature` pour les chemins réseau.
pub fn est_fichier(chemin: &str) -> bool {
    nature(chemin).1
}

/// Le chemin existe-t-il (dossier ou fichier) ? Version de `nature` pour le fil d'interface : un lecteur mappé mort rend « non »
/// au bout du délai au lieu de figer la fenêtre (ZR-04). Un lien pendant ou un périphérique n'y est pas vu : pour ceux-là, `existe`.
pub fn existe_vite(chemin: &str) -> bool {
    let (d, f) = nature(chemin);
    d || f
}

/// Taille totale d'éléments (dossiers parcourus), pour la limite de vitesse
fn taille_totale(chemins: &[String]) -> u64 {
    fn taille(p: &std::path::Path) -> u64 {
        match std::fs::symlink_metadata(p) {
            Ok(m) if m.is_dir() => std::fs::read_dir(p).map(|d| d.flatten().map(|e| taille(&e.path())).sum()).unwrap_or(0),
            Ok(m) => m.len(),
            Err(_) => 0,
        }
    }
    chemins.iter().map(|c| taille(std::path::Path::new(c))).sum()
}

/// Plus gros fichier qu'FAT32 accepte : 4 Go moins un octet
pub const LIMITE_FAT32: u64 = 4_294_967_295;
pub const MESSAGE_VOLUME_VERROUILLE: &str = "VOLUME BITLOCKER VERROUILLÉ · LE DÉVERROUILLER D'ABORD (EXPLORATEUR OU GESTION BITLOCKER)";
pub const MESSAGE_FAT32: &str = "FAT32 : FICHIER > 4 GO";

pub const MESSAGE_CORBEILLE_CHEMIN_LONG: &str = "CORBEILLE IMPOSSIBLE : CHEMIN DE 260 CARACTÈRES OU PLUS";

/// Longueur à partir de laquelle le Shell ne sait plus mettre un élément à la corbeille (MAX_PATH)
const LONGUEUR_MAX_CORBEILLE: usize = 260;

/// Un processus `longPathAware` qui met à la corbeille un chemin de 260 unités UTF-16 ou plus échoue : le Shell ne rend
/// plus de chemin et ne crée aucun `$I` (constaté par les tests de la matrice). On refuse donc avant de partir, fichier
/// intact. Comptage en unités UTF-16 comme Windows (un caractère hors BMP en vaut 2), pas en octets ni en caractères.
pub fn chemin_trop_long_pour_corbeille(chemin: &str) -> bool {
    chemin.encode_utf16().count() >= LONGUEUR_MAX_CORBEILLE
}

/// Nombre maximal d'entrées lues par `plus_longue_descendance` : au-delà, on laisse le Shell décider (un arbre énorme
/// ne doit pas retarder la mise à la corbeille de plusieurs secondes).
const ENTREES_MAX_DESCENDANCE: usize = 200_000;

/// Longueur (unités UTF-16) du plus long chemin de l'arbre sous `chemin`, lui compris ; liens non suivis. S'arrête dès que
/// `plafond` est atteint. Un dossier court qui contient un fichier de 260 caractères ou plus échoue aussi à la corbeille :
/// le Shell parcourt l'arbre (limite notée au lot S5).
pub fn plus_longue_descendance(chemin: &str, plafond: usize) -> usize {
    fn marcher(p: &std::path::Path, long: usize, max: &mut usize, vus: &mut usize, plafond: usize) {
        *max = (*max).max(long);
        if *max >= plafond || *vus >= ENTREES_MAX_DESCENDANCE {
            return;
        }
        if !std::fs::symlink_metadata(p).is_ok_and(|m| m.is_dir()) {
            return;
        }
        let Ok(d) = std::fs::read_dir(p) else { return };
        for e in d.flatten() {
            *vus += 1;
            let nom = std::os::windows::ffi::OsStrExt::encode_wide(e.file_name().as_os_str()).count();
            // + 1 pour l'antislash qui joint le nom au dossier parent
            marcher(&e.path(), long + 1 + nom, max, vus, plafond);
            if *max >= plafond || *vus >= ENTREES_MAX_DESCENDANCE {
                return;
            }
        }
    }
    let mut max = 0;
    let mut vus = 0;
    marcher(std::path::Path::new(chemin), chemin.encode_utf16().count(), &mut max, &mut vus, plafond);
    max
}

/// Le chemin lui-même ou un élément de son arbre atteint la limite de la corbeille
fn arbre_trop_long_pour_corbeille(chemin: &str) -> bool {
    chemin_trop_long_pour_corbeille(chemin) || plus_longue_descendance(chemin, LONGUEUR_MAX_CORBEILLE) >= LONGUEUR_MAX_CORBEILLE
}

/// Ce fichier ne peut pas être écrit sur ce système de fichiers (QFS2-a) : FAT32 s'arrête à 4 Go moins un octet. Sans ce
/// contrôle, la copie part, écrit plusieurs Go puis échoue avec une erreur générique.
pub fn fat32_refuse(taille: u64, systeme_de_fichiers: &str) -> bool {
    // `GetVolumeInformationW` nomme FAT12 et FAT16 « FAT » : même plafond de 4 Go moins un octet (QFS2-c)
    let fs = systeme_de_fichiers.trim();
    taille > LIMITE_FAT32 && (fs.eq_ignore_ascii_case("FAT32") || fs.eq_ignore_ascii_case("FAT"))
}

/// Taille du plus gros fichier sous ces chemins (dossiers parcourus, liens non suivis). S'arrête dès qu'un fichier dépasse
/// la limite de FAT32 : le parcours d'un gros dossier ne sert alors à rien de plus.
fn plus_gros_fichier(chemins: &[String]) -> u64 {
    fn plus_gros(p: &std::path::Path, max: &mut u64) {
        if *max > LIMITE_FAT32 {
            return;
        }
        match std::fs::symlink_metadata(p) {
            Ok(m) if m.is_dir() => {
                if let Ok(d) = std::fs::read_dir(p) {
                    for e in d.flatten() {
                        plus_gros(&e.path(), max);
                    }
                }
            }
            Ok(m) => *max = (*max).max(m.len()),
            Err(_) => {}
        }
    }
    let mut max = 0;
    for c in chemins {
        plus_gros(std::path::Path::new(c), &mut max);
    }
    max
}

/// Copie ou déplacement refusé avant de partir : un fichier de plus de 4 Go vers un volume FAT32 (QFS2-a). Un déplacement
/// dans le même volume ne peut pas tomber ici : un volume FAT32 ne contient pas de fichier de cette taille.
fn refus_avant(genre: Genre, elements: &[Element]) -> Option<&'static str> {
    refus_avant_avec(genre, elements, crate::dossier::nom_systeme_fichiers, plus_gros_fichier)
}

/// Cœur de `refus_avant`, avec la lecture du système de fichiers et le parcours de la source injectables (tests). Le
/// système de fichiers de la destination est lu **d'abord** : la source n'est énumérée que si c'est FAT32 (N5 : sinon un
/// déplacement dans un même volume, instantané, commençait par l'énumération de tout l'arbre). Lecture impossible : on ne
/// bloque pas et on n'énumère rien.
fn refus_avant_avec(
    genre: Genre,
    elements: &[Element],
    lire_fs: impl Fn(&str) -> Option<String>,
    gros_fichier: impl Fn(&[String]) -> u64,
) -> Option<&'static str> {
    if genre == Genre::Corbeille && elements.iter().any(|e| arbre_trop_long_pour_corbeille(&e.source)) {
        return Some(MESSAGE_CORBEILLE_CHEMIN_LONG);
    }
    if !matches!(genre, Genre::Copier | Genre::Deplacer) {
        return None;
    }
    let mut vus: Vec<String> = Vec::new();
    for e in elements {
        let Some(d) = e.dest.as_deref() else { continue };
        if vus.iter().any(|v| v.eq_ignore_ascii_case(d)) {
            continue;
        }
        vus.push(d.to_string());
        let Some(fs) = lire_fs(d) else { continue };
        if !fs.trim().eq_ignore_ascii_case("FAT32") {
            continue;
        }
        let sources: Vec<String> = elements.iter().filter(|x| x.dest.as_deref().is_some_and(|y| y.eq_ignore_ascii_case(d))).map(|x| x.source.clone()).collect();
        if fat32_refuse(gros_fichier(&sources), &fs) {
            return Some(MESSAGE_FAT32);
        }
    }
    None
}

/// Chemin de fichier d'un élément du Shell
fn chemin_de(item: Option<&IShellItem>) -> Option<String> {
    unsafe {
        let p = item?.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as *const _));
        s
    }
}

/// Le Shell abrège un chemin de plus de 260 caractères (`SPACEF~1\FICHIE~1.TXT`, de faux noms 8.3 que `GetLongPathNameW`
/// ne retrouve pas) : deux fichiers voisins ont des abrégés qui se confondent. Deux éléments sont donc comparés par
/// `IShellItem::Compare` (identité canonique du Shell). Si la comparaison échoue, repli sur l'égalité exacte des chemins.
fn meme_element(a: &IShellItem, b: &IShellItem, chemin_a: Option<&str>, chemin_b: &str) -> bool {
    // SAFETY: deux `IShellItem` vivants, appelés depuis le fil d'interface de l'opération
    match unsafe { a.Compare(b, SICHINT_CANONICAL.0 as u32) } {
        Ok(ordre) => ordre == 0,
        Err(_) => chemin_a.is_some_and(|c| c.trim_end_matches('\\').eq_ignore_ascii_case(chemin_b.trim_end_matches('\\'))),
    }
}

/// Chemin d'un élément créé par l'opération (copie, déplacement, corbeille) qui existe vraiment : un chemin abrégé est
/// relu en entier depuis l'identifiant du Shell (PIDL, tampon de 32 768 unités) ; s'il reste faux on ne rend rien (I1) :
/// pas d'entrée d'historique vaut mieux qu'une entrée qui pointe vers un chemin inexistant.
fn chemin_reel(item: Option<&IShellItem>) -> Option<String> {
    let s = chemin_de(item)?;
    if !s.contains('~') {
        return Some(s);
    }
    // Chemin abrégé qui existe (vrai nom 8.3) : on le développe ; sinon on relit le chemin du PIDL
    if std::path::Path::new(&s).exists() {
        return Some(developper(&s));
    }
    // SAFETY: le PIDL rendu par `SHGetIDListFromObject` est libéré par `CoTaskMemFree` ; le tampon a la taille annoncée
    unsafe {
        let pidl = SHGetIDListFromObject(item?).ok()?;
        let mut tampon = vec![0u16; 32768];
        let ok = SHGetPathFromIDListEx(pidl, &mut tampon, GPFIDL_DEFAULT).as_bool();
        CoTaskMemFree(Some(pidl as *const _));
        let fin = tampon.iter().position(|&u| u == 0).unwrap_or(tampon.len());
        let long = String::from_utf16_lossy(&tampon[..fin]);
        (ok && std::path::Path::new(&long).exists()).then(|| developper(&long))
    }
}

/// Chemin développé par `GetLongPathNameW` (`SPACEF~1` -> `spacefiles-matrice-…`), sans préfixe long ; inchangé s'il échoue.
/// L'élément doit exister : un élément supprimé n'a plus de nom court à développer.
pub(crate) fn developper(chemin: &str) -> String {
    let entree = wide(&avec_prefixe_long(chemin));
    // SAFETY: `entree` est terminé par 0 et vit pendant les deux appels ; le tampon a la taille annoncée par le premier
    unsafe {
        let taille = windows::Win32::Storage::FileSystem::GetLongPathNameW(PCWSTR(entree.as_ptr()), None);
        if taille == 0 {
            return chemin.to_string();
        }
        let mut tampon = vec![0u16; taille as usize];
        let n = windows::Win32::Storage::FileSystem::GetLongPathNameW(PCWSTR(entree.as_ptr()), Some(&mut tampon)) as usize;
        if n == 0 || n >= tampon.len() {
            return chemin.to_string();
        }
        let long = String::from_utf16_lossy(&tampon[..n]);
        if let Some(reste) = long.strip_prefix(r"\\?\UNC\") {
            format!(r"\\{reste}")
        } else {
            long.strip_prefix(r"\\?\").unwrap_or(&long).to_string()
        }
    }
}

/// Chemin au format long de Win32 (`\\?\C:\…`, `\\?\UNC\serveur\…`), seul à passer au-delà de 260 caractères.
/// Un chemin déjà préfixé, ou relatif, est rendu tel quel : les chemins courts ne changent pas de comportement.
pub fn avec_prefixe_long(chemin: &str) -> String {
    // Déjà préfixé, ou chemin de périphérique `\\.\` : rendu tel quel (`\\?\UNC\.\…` n'existe pas)
    if chemin.starts_with(r"\\?\") || chemin.starts_with(r"\\.\") {
        chemin.to_string()
    } else if chemin.starts_with(r"\\") || chemin.starts_with("//") {
        // `\\?\` désactive la conversion de `/` en `\` : on la fait ici, sinon `C:/a` deviendrait un nom invalide (S3-09)
        let reste = chemin[2..].replace('/', "\\");
        format!(r"\\?\UNC\{reste}")
    } else if matches!(chemin.get(1..3), Some(r":\") | Some(":/")) {
        format!(r"\\?\{}", chemin.replace('/', "\\"))
    } else {
        chemin.to_string()
    }
}

impl Suivi {
    fn noter(&self, item: Option<&IShellItem>, nouveau: Option<&IShellItem>, r: HRESULT) {
        if r.is_err() {
            if reseau(r) {
                COUPURE.with(|c| c.set(true));
            }
            return;
        }
        // L'élément est reconnu par son `IShellItem` (B1), jamais par son chemin : au-delà de 260 caractères le Shell rend un
        // chemin abrégé qui peut désigner plusieurs éléments voisins. Le chemin annoncé est celui de la demande.
        let Some(item) = item else { return };
        let vu = chemin_de(Some(item));
        let meme = |c: &&(String, IShellItem)| meme_element(item, &c.1, vu.as_deref(), &c.0);
        if let Some((origine, _)) = self.remplaces.iter().find(meme) {
            // Les appels COM se font avant de prendre le verrou (M1)
            let n = chemin_reel(nouveau);
            if let (Some(n), Ok(mut v)) = (n, self.mis_de_cote.lock()) {
                v.push((origine.clone(), n));
            }
            return;
        }
        if let Some((origine, _)) = self.sources.iter().find(meme) {
            let n = chemin_reel(nouveau);
            if let Ok(mut v) = self.resultats.lock() {
                v.push((origine.clone(), n));
            }
        }
    }

    /// Copie réseau bridée : en avance sur le débit permis, on retient Windows dans son rappel
    fn freiner(&self, total: u32, fait: u32) {
        if self.limite == 0 || total == 0 || self.octets == 0 {
            return;
        }
        let faits = self.octets as f64 * fait as f64 / total as f64;
        let permis = self.debut.elapsed().as_secs_f64() * self.limite as f64;
        if faits > permis {
            let attente = ((faits - permis) / self.limite as f64).min(0.5);
            std::thread::sleep(std::time::Duration::from_secs_f64(attente));
        }
    }

    fn verifier(&self) -> Result<()> {
        if self.pause.load(Ordering::Relaxed) && !self.annule.load(Ordering::Relaxed) {
            // Une annonce à l'entrée en pause ; la reprise est annoncée par la mise à jour suivante. Sans effet si SpaceNotch est absent.
            crate::eco::progression::annoncer(self.numero, crate::eco::progression::Etat::Paused, self.dernier_fait.load(Ordering::Relaxed), self.dernier_total.load(Ordering::Relaxed));
        }
        while self.pause.load(Ordering::Relaxed) && !self.annule.load(Ordering::Relaxed) {
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        if self.annule.load(Ordering::Relaxed) {
            self.refuse.store(true, Ordering::Relaxed);
            Err(E_ABORT.into())
        } else {
            Ok(())
        }
    }
}

#[allow(non_snake_case)]
impl IFileOperationProgressSink_Impl for Suivi_Impl {
    fn StartOperations(&self) -> Result<()> {
        Ok(())
    }
    fn FinishOperations(&self, _: HRESULT) -> Result<()> {
        Ok(())
    }
    fn PreRenameItem(&self, _: u32, _: Option<&IShellItem>, _: &PCWSTR) -> Result<()> {
        self.verifier()
    }
    fn PostRenameItem(&self, _: u32, _: Option<&IShellItem>, _: &PCWSTR, _: HRESULT, _: Option<&IShellItem>) -> Result<()> {
        Ok(())
    }
    fn PreMoveItem(&self, _: u32, _: Option<&IShellItem>, _: Option<&IShellItem>, _: &PCWSTR) -> Result<()> {
        self.verifier()
    }
    fn PostMoveItem(&self, _: u32, item: Option<&IShellItem>, _: Option<&IShellItem>, _: &PCWSTR, r: HRESULT, nouveau: Option<&IShellItem>) -> Result<()> {
        self.noter(item, nouveau, r);
        Ok(())
    }
    fn PreCopyItem(&self, _: u32, _: Option<&IShellItem>, _: Option<&IShellItem>, _: &PCWSTR) -> Result<()> {
        self.verifier()
    }
    fn PostCopyItem(&self, _: u32, item: Option<&IShellItem>, _: Option<&IShellItem>, _: &PCWSTR, r: HRESULT, nouveau: Option<&IShellItem>) -> Result<()> {
        self.noter(item, nouveau, r);
        Ok(())
    }
    fn PreDeleteItem(&self, _: u32, _: Option<&IShellItem>) -> Result<()> {
        self.verifier()
    }
    fn PostDeleteItem(&self, _: u32, item: Option<&IShellItem>, r: HRESULT, nouveau: Option<&IShellItem>) -> Result<()> {
        // Mis à la corbeille : `nouveau` est l'élément dans la corbeille (de quoi le restaurer)
        self.noter(item, nouveau, r);
        Ok(())
    }
    fn PreNewItem(&self, _: u32, _: Option<&IShellItem>, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn PostNewItem(&self, _: u32, _: Option<&IShellItem>, _: &PCWSTR, _: &PCWSTR, _: u32, _: HRESULT, _: Option<&IShellItem>) -> Result<()> {
        Ok(())
    }
    fn UpdateProgress(&self, total: u32, fait: u32) -> Result<()> {
        if total > 0 {
            let millieme = (fait as u64 * 1000 / total as u64).min(1000) as usize;
            unsafe {
                let _ = PostMessageW(HWND(self.fenetre as *mut _), WM_PROGRES, WPARAM(millieme), LPARAM(self.numero as isize));
            }
            // Pour SpaceNotch (`progress`) : coalescé et sans entrée-sortie ici, voir `eco::progression`
            self.dernier_fait.store(fait as u64, Ordering::Relaxed);
            self.dernier_total.store(total as u64, Ordering::Relaxed);
            crate::eco::progression::annoncer(self.numero, crate::eco::progression::Etat::Running, fait as u64, total as u64);
        }
        self.freiner(total, fait);
        self.verifier()
    }
    fn ResetTimer(&self) -> Result<()> {
        Ok(())
    }
    fn PauseTimer(&self) -> Result<()> {
        Ok(())
    }
    fn ResumeTimer(&self) -> Result<()> {
        Ok(())
    }
}

/// Tests seulement : dernier avancement (millièmes) annoncé par le Shell à la boîte de progression
#[cfg(test)]
static PROGRES_DIALOGUE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Boîte de progression « muette » donnée à `SetProgressDialog` (D2). Windows l'interroge pendant la copie d'un fichier
/// (`GetOperationStatus`) pour savoir si l'utilisateur a annulé : `PDOPS_CANCELLED` interrompt la copie dans le fichier,
/// là où `IFileOperationProgressSink` n'est rappelé qu'entre deux éléments. Aucune fenêtre : la progression est en points.
/// Le Shell peut appeler depuis un autre fil : un seul drapeau atomique, aucun verrou.
#[implement(IOperationsProgressDialog)]
struct Annulation {
    annule: Arc<AtomicBool>,
}

#[allow(non_snake_case)]
impl IOperationsProgressDialog_Impl for Annulation_Impl {
    fn StartProgressDialog(&self, _: HWND, _: u32) -> Result<()> {
        Ok(())
    }
    fn StopProgressDialog(&self) -> Result<()> {
        Ok(())
    }
    fn SetOperation(&self, _: SPACTION) -> Result<()> {
        Ok(())
    }
    fn SetMode(&self, _: u32) -> Result<()> {
        Ok(())
    }
    fn UpdateProgress(&self, fait: u64, total: u64, _: u64, _: u64, _: u64, _: u64) -> Result<()> {
        // Tests : l'avancement vu par le Shell pendant la copie d'un fichier, seul repère qui existe pendant le fichier
        // (la cible est verrouillée en lecture tant que la copie dure)
        #[cfg(test)]
        PROGRES_DIALOGUE.store(fait * 1000 / total.max(1), Ordering::Relaxed);
        #[cfg(not(test))]
        let _ = (fait, total);
        Ok(())
    }
    fn UpdateLocations(&self, _: Option<&IShellItem>, _: Option<&IShellItem>, _: Option<&IShellItem>) -> Result<()> {
        Ok(())
    }
    fn ResetTimer(&self) -> Result<()> {
        Ok(())
    }
    fn PauseTimer(&self) -> Result<()> {
        Ok(())
    }
    fn ResumeTimer(&self) -> Result<()> {
        Ok(())
    }
    fn GetMilliseconds(&self, courant: *mut u64, restant: *mut u64) -> Result<()> {
        // SAFETY: pointeurs fournis par le Shell pour cet appel ; ils peuvent être nuls
        unsafe {
            if !courant.is_null() {
                *courant = 0;
            }
            if !restant.is_null() {
                *restant = 0;
            }
        }
        Ok(())
    }
    fn GetOperationStatus(&self) -> Result<windows::Win32::UI::Shell::PropertiesSystem::PDOPSTATUS> {
        use windows::Win32::UI::Shell::PropertiesSystem::{PDOPS_CANCELLED, PDOPS_RUNNING};
        Ok(if self.annule.load(Ordering::Relaxed) { PDOPS_CANCELLED } else { PDOPS_RUNNING })
    }
}

/// Un composant du chemin finit par un espace ou un point : Win32 normalise alors le chemin (retire ce caractère) et
/// désigne le fichier voisin sans ce caractère ; seul le préfixe `\\?\` l'évite (QFIO2-a). `.` et `..` ne comptent pas.
/// HRESULT privé (facilité 0x8007, code 0xFFF0) pour un nom piégé refusé par `element` ; `message_code` le dit en français
const CODE_NOM_PIEGE: u32 = 0x8007_FFF0;

pub fn chemin_piege(chemin: &str) -> bool {
    chemin.split('\\').any(|c| c != "." && c != ".." && (c.ends_with(' ') || c.ends_with('.')))
}

/// Chemin à donner à une API Win32 qui normalise (`ShellExecuteW`, `FindFirstFileExW`) : préfixé `\\?\` seulement s'il finit
/// par un espace ou un point, sinon elle viserait l'élément voisin sans ce caractère (S3-03). Autrement rendu tel quel, pour ne
/// pas changer le comportement des chemins ordinaires (`\\?\` désactive aussi la résolution de `.` et `..`).
pub fn chemin_sur(chemin: &str) -> String {
    if chemin_piege(chemin) {
        avec_prefixe_long(chemin)
    } else {
        chemin.to_string()
    }
}

/// HRESULT privé (0x8007FFF1) : le chemin est celui d'un volume sans lettre ni point de montage, que le Shell ne sait pas ouvrir
const CODE_VOLUME_SANS_LETTRE: u32 = 0x8007_FFF1;
pub const MESSAGE_VOLUME_SANS_LETTRE: &str = "VOLUME SANS LETTRE : OPÉRATION NON PRISE EN CHARGE";

/// `\\?\Volume{GUID}\reste` → (`\\?\Volume{GUID}\`, `reste`) ; `None` pour tout autre chemin. Le préfixe se compare sans tenir
/// compte de la casse (Windows ne la distingue pas) ; la racine rendue garde le `\` final seulement s'il y était : voir
/// `racine_de_volume` pour la forme que l'API de volume exige.
fn decouper_volume(chemin: &str) -> Option<(&str, &str)> {
    const PREFIXE: &str = r"\\?\Volume{";
    // Préfixe ASCII : `get` évite une coupe au milieu d'un caractère multi-octets
    if !chemin.get(..PREFIXE.len())?.eq_ignore_ascii_case(PREFIXE) {
        return None;
    }
    let apres = &chemin[PREFIXE.len()..];
    let fin = apres.find('}')?;
    let mut n = PREFIXE.len() + fin + 1;
    if chemin[n..].starts_with('\\') {
        n += 1;
    }
    Some(chemin.split_at(n)).map(|(racine, reste)| (racine, reste.trim_start_matches('\\')))
}

/// La racine du volume avec un `\` final, que `GetVolumePathNamesForVolumeNameW` exige : sans lui, `\\?\Volume{GUID}` (accepté par
/// `decouper_volume`) donnait une liste vide, donc un faux « volume sans lettre » alors qu'il a un point de montage.
fn racine_de_volume(racine: &str) -> String {
    format!("{}\\", racine.trim_end_matches('\\'))
}

/// Le chemin réécrit par un point de montage du volume (lettre ou dossier), seul chemin que `SHCreateItemFromParsingName`
/// accepte (il rend E_INVALIDARG pour `\\?\…`, constaté par script le 26/11). `None` : chemin ordinaire, ou volume sans montage.
fn par_point_de_montage(chemin: &str, montages: &[String]) -> Option<String> {
    let (_, reste) = decouper_volume(chemin)?;
    let m = montages.first()?;
    let m = m.trim_end_matches('\\');
    Some(if reste.is_empty() { format!("{m}\\") } else { format!("{m}\\{reste}") })
}

/// Élément du Shell pour un chemin.
/// SAFETY (appelant) : à appeler sur un fil où COM est initialisé (celui de l'opération ou de l'interface) ; `chemin` est copié
/// dans un tampon UTF-16 terminé par 0 (`wide`) qui vit pendant l'appel, aucun pointeur de l'appelant n'est gardé.
unsafe fn element(chemin: &str) -> Result<IShellItem> {
    // Volume sans lettre (`\\?\Volume{GUID}\…`) : par son point de montage s'il en a un, sinon refus net (N2/N3, mesure du 26/11)
    let converti;
    let chemin = if decouper_volume(chemin).is_some() {
        let racine = racine_de_volume(decouper_volume(chemin).map(|(r, _)| r).unwrap_or_default());
        match par_point_de_montage(chemin, &crate::dossier::chemins_du_volume(&wide(&racine))) {
            Some(c) => {
                converti = c;
                converti.as_str()
            }
            None => return Err(windows::core::Error::new(HRESULT(CODE_VOLUME_SANS_LETTRE as i32), "volume sans lettre")),
        }
    } else {
        chemin
    };
    // Même piège que `deplacer_sans_ecraser`, mais ici sans issue : sans préfixe, Win32 retire l'espace ou le point final et
    // l'opération toucherait le voisin `piege` ; avec `\\?\`, SHCreateItemFromParsingName rend E_INVALIDARG (constaté par les
    // tests de la matrice). On refuse donc, avant de toucher à quoi que ce soit, en disant quoi faire (renommer, lui, marche).
    if chemin_piege(chemin) {
        return Err(windows::core::Error::new(HRESULT(CODE_NOM_PIEGE as i32), "nom finissant par un espace ou un point"));
    }
    let w = wide(chemin);
    SHCreateItemFromParsingName(PCWSTR(w.as_ptr()), None)
}

/// Un élément d'une opération : où il va, sous quel nom, et ce qu'il remplace
#[derive(Clone, Debug)]
pub struct Element {
    pub source: String,
    /// Dossier de destination (aucun pour une suppression)
    pub dest: Option<String>,
    /// Nouveau nom (conflit : « garder les deux »)
    pub nom: Option<String>,
    /// Élément déjà présent à mettre à la corbeille juste avant (conflit : « remplacer »)
    pub remplace: Option<String>,
}

impl Element {
    pub fn simple(source: String, dest: Option<String>) -> Self {
        Element { source, dest, nom: None, remplace: None }
    }
}

type Notes = Arc<Mutex<Vec<(String, Option<String>)>>>;

thread_local! {
    /// Un élément a échoué pour cause de réseau pendant l'opération de ce fil
    static COUPURE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Opérations qui attendent le retour du réseau pour reprendre (numéros)
static ATTENTES: Mutex<Vec<u64>> = Mutex::new(Vec::new());

pub fn attend_reseau(numero: u64) -> bool {
    ATTENTES.lock().unwrap_or_else(|e| e.into_inner()).contains(&numero)
}

/// Erreur de réseau (serveur perdu, connexion coupée) ou de lecteur retiré ou endormi (clé USB débranchée, disque
/// externe qui se réveille après la veille) : de quoi reprendre plus tard (N-02)
fn reseau(h: HRESULT) -> bool {
    let h = h.0 as u32;
    let code = if h & 0xFFFF_0000 == 0x8007_0000 { h & 0xFFFF } else { h };
    // 21 lecteur non prêt, 55 ressource plus disponible, 1117 erreur d'E/S du périphérique, 1167 périphérique non connecté
    matches!(code, 21 | 51 | 53 | 55 | 59 | 64 | 67 | 121 | 1117 | 1167 | 1222 | 1231 | 1232 | 1236 | 1240)
}

/// L'opération en cours est-elle bridée par la limite de vitesse réseau ? (barre d'état)
pub static LIMITEE: AtomicBool = AtomicBool::new(false);

/// Vrai seulement si le système dit « introuvable » (fichier ou dossier absent) ; un lien pendant existe encore (QS3-a)
fn source_disparue(chemin: &str) -> bool {
    let c = if chemin_piege(chemin) { avec_prefixe_long(chemin) } else { chemin.to_string() };
    matches!(std::fs::symlink_metadata(c), Err(e) if matches!(e.kind(), std::io::ErrorKind::NotFound))
}

unsafe fn executer(hwnd: isize, numero: u64, genre: Genre, elements: &[Element], controle: Controle, resultats: Notes, mis_de_cote: Arc<Mutex<Vec<(String, String)>>>, reprise: bool) -> Result<bool> {
    // QFIO6-a : une source disparue depuis la sélection (autre programme, Ctrl+Z d'un lot) faisait échouer tout le lot, car
    // `SHCreateItemFromParsingName` lève 0x80070002 avant la moindre action. On l'écarte : les autres sont traités, et le bilan
    // (`nombre` demandé contre éléments faits) annonce « N SUR M ». Seul « introuvable » écarte : un accès refusé ou un réseau
    // coupé gardent leur erreur (et la reprise sur coupure) au lieu d'être pris pour une disparition.
    let presents: Vec<Element> = elements.iter().filter(|e| !source_disparue(&e.source)).cloned().collect();
    if presents.len() < elements.len() {
        crate::journal::ecrire(crate::journal::Niveau::Avert, "operations", &format!("{} source(s) introuvable(s) ignorée(s) sur {}", elements.len() - presents.len(), elements.len()));
    }
    let elements = &presents[..];
    if elements.is_empty() {
        return Ok(false);
    }
    let op: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL)?;
    // Pas de fenêtre de progression Windows : la nôtre est en points. Les conflits sont réglés avant
    // (conflit.rs) ; restent à Windows les questions rares (suppression définitive, droits…).
    let mut drapeaux = FOF_SILENT.0 | FOF_NOCONFIRMMKDIR.0;
    match genre {
        Genre::Copier | Genre::Deplacer => {
            drapeaux |= FOF_ALLOWUNDO.0;
            // Reprise après coupure : ce qui était à moitié copié est remplacé sans question
            if reprise {
                drapeaux |= FOF_NOCONFIRMATION.0;
            }
            // Coller dans le même dossier : « Nom - Copie » comme l'Explorateur
            let meme_dossier = elements.iter().all(|e| {
                e.nom.is_none() && e.dest.as_deref().is_some_and(|d| e.source.rsplit_once('\\').is_some_and(|(p, _)| p.trim_end_matches('\\').eq_ignore_ascii_case(d.trim_end_matches('\\'))))
            });
            if meme_dossier {
                drapeaux |= FOF_RENAMEONCOLLISION.0;
            }
            // Les éléments remplacés partent à la corbeille (récupérables) sans nouvelle question : la carte
            // des conflits vient d'avoir la réponse. Windows prévient quand même si la corbeille est impossible.
            if elements.iter().any(|e| e.remplace.is_some()) {
                drapeaux |= FOFX_RECYCLEONDELETE.0 | FOF_NOCONFIRMATION.0 | FOF_WANTNUKEWARNING.0;
            }
        }
        Genre::Corbeille => drapeaux |= FOF_ALLOWUNDO.0 | FOFX_RECYCLEONDELETE.0,
        Genre::SupprimerDefinitivement => {}
    }
    // Tests seulement : Windows ouvre de vraies boîtes (suppression définitive, lecture seule, fichier en cours
    // d'utilisation) et attend un clic ; sans elles la suite dépendait de la durée de vie de ces boîtes (12 s à plus
    // de 500 s) et affichait des fenêtres sur le bureau de l'auteur. L'exe garde le comportement ci-dessus.
    #[cfg(test)]
    {
        drapeaux |= FOF_NOCONFIRMATION.0 | FOF_NOERRORUI.0;
    }
    op.SetOperationFlags(FILEOPERATION_FLAGS(drapeaux))?;
    op.SetOwnerWindow(HWND(hwnd as *mut _))?;
    let sources: Vec<String> = elements.iter().map(|e| e.source.clone()).collect();
    // Un `IShellItem` par source et par élément remplacé, créés avant `Advise` : le sink les compare à ceux que le moteur lui
    // rend (B1) et la boucle ci-dessous les réutilise
    let items: Vec<IShellItem> = elements.iter().map(|e| element(&e.source)).collect::<Result<_>>()?;
    let items_remplaces: Vec<Option<IShellItem>> = elements.iter().map(|e| e.remplace.as_deref().map(|r| element(r)).transpose()).collect::<Result<_>>()?;
    let sources_suivies: Vec<(String, IShellItem)> = sources.iter().cloned().zip(items.iter().cloned()).collect();
    let remplaces: Vec<(String, IShellItem)> = elements.iter().zip(&items_remplaces).filter_map(|(e, i)| Some((e.remplace.clone()?, i.clone()?))).collect();
    // Limite de vitesse (réglages) : seulement pour une copie ou un déplacement qui passe par le réseau
    let mo = crate::reglages::actuels().limite_reseau_mo as u64;
    let reseau = matches!(genre, Genre::Copier | Genre::Deplacer) && elements.iter().any(|e| sur_le_reseau(&e.source) || e.dest.as_deref().is_some_and(sur_le_reseau));
    let limite = if reseau { mo << 20 } else { 0 };
    let octets = if limite > 0 { taille_totale(&sources) } else { 0 };
    LIMITEE.store(limite > 0 && octets > 0, Ordering::Relaxed);
    let debut = std::time::Instant::now();
    let refuse = Arc::new(AtomicBool::new(false));
    let annule_dialogue = controle.annule.clone();
    let suivi: IFileOperationProgressSink = Suivi { fenetre: hwnd, numero, annule: controle.annule, refuse: refuse.clone(), pause: controle.pause, sources: sources_suivies, resultats, remplaces, mis_de_cote, limite, octets, debut, dernier_fait: AtomicU64::new(0), dernier_total: AtomicU64::new(0) }.into();
    let jeton = op.Advise(&suivi)?;
    // Garde : un `?` plus bas (DeleteItem, CopyItem, MoveItem, création d'un dossier de destination) saute sinon `Unadvise` et
    // le moteur garde une référence sur le rappel jusqu'à sa libération (S2-15)
    struct Desabonnement<'a>(&'a IFileOperation, u32);
    impl Drop for Desabonnement<'_> {
        fn drop(&mut self) {
            // SAFETY: `self.1` est le jeton rendu par `Advise` sur ce même objet, désabonné une seule fois (ici)
            let _ = unsafe { self.0.Unadvise(self.1) };
        }
    }
    let desabonnement = Desabonnement(&op, jeton);
    // SAFETY (durée de vie) : COM compte les références ; `op` garde la boîte jusqu'à sa libération en fin de fonction
    let dialogue: IOperationsProgressDialog = Annulation { annule: annule_dialogue }.into();
    // Une amélioration, pas une condition : si le Shell refuse (E_NOTIMPL, stratégie de groupe), l'opération se fait
    // quand même, avec l'annulation entre deux éléments seulement (I2)
    if let Err(e) = op.SetProgressDialog(&dialogue) {
        crate::journal::ecrire(crate::journal::Niveau::Avert, "operations", &format!("SetProgressDialog refusé : {}", message_com(&e)));
    }

    // Dossiers de destination : un seul IShellItem par dossier
    let mut dossiers: Vec<(String, IShellItem)> = Vec::new();
    for (i, e) in elements.iter().enumerate() {
        let item = items[i].clone();
        if let Some(r) = &items_remplaces[i] {
            op.DeleteItem(r, None)?;
        }
        let dest = match &e.dest {
            Some(d) => match dossiers.iter().find(|(c, _)| c.eq_ignore_ascii_case(d)) {
                Some((_, i)) => Some(i.clone()),
                None => {
                    let i = element(d)?;
                    dossiers.push((d.clone(), i.clone()));
                    Some(i)
                }
            },
            None => None,
        };
        let nom = e.nom.as_deref().map(wide);
        let nom = nom.as_ref().map_or(PCWSTR::null(), |w| PCWSTR(w.as_ptr()));
        match (genre, &dest) {
            (Genre::Copier, Some(d)) => op.CopyItem(&item, d, nom, None)?,
            (Genre::Deplacer, Some(d)) => op.MoveItem(&item, d, nom, None)?,
            _ => op.DeleteItem(&item, None)?,
        }
    }
    let r = op.PerformOperations();
    drop(desabonnement);
    // Annulé = Windows l'a signalé, ou un de nos rappels a refusé un élément à cause de l'annulation (D1)
    let interrompu = op.GetAnyOperationsAborted().map(|b| b.as_bool()).unwrap_or(false) || refuse.load(Ordering::Relaxed);
    match r {
        Ok(()) => Ok(interrompu),
        // Seules ces erreurs veulent dire « annulé » (COPYENGINE_E_USER_CANCELLED = 0x80270000, rendu par le moteur quand
        // notre boîte de progression répond PDOPS_CANCELLED au milieu d'un fichier) : une vraie erreur (disque plein, accès
        // refusé) n'est pas masquée parce que l'utilisateur a aussi annulé (M2)
        Err(e) if e.code() == E_ABORT || e.code() == ERROR_CANCELLED.to_hresult() || e.code().0 as u32 == 0x8027_0000 => Ok(true),
        Err(e) => Err(e),
    }
}

// ───────────────────────── Copie interrompue : marqueur et vérification (QRC1-a) ─────────────────────────
// Le Shell préalloue la taille finale puis écrit : un processus tué (plantage, coupure, `taskkill`) laisse un fichier à la bonne
// taille mais au contenu partiel (zéros), que ni la taille ni la date ne trahissent. Deux défenses :
//  1. à la fin d'une copie réussie, chaque fichier créé est comparé à son original (taille + premier et dernier bloc) ; la fin
//     n'annonce « copié » que si c'est vrai ;
//  2. avant de partir, la copie ou le déplacement note ses couples (origine, destination attendue) dans un petit fichier ; il est
//     effacé à la fin. S'il en reste un au démarrage dont le processus est mort, ses destinations sont contrôlées et signalées.
// Ce n'est PAS une somme de contrôle complète (trop coûteuse pour des Go) : un fichier dont seul le milieu diffère passe. Le
// réglage `copie_verifiee` (empreintes entières, supports externes) reste le contrôle fort.

const PREFIXE_MARQUEUR: &str = "copie-en-cours-";
/// Taille du premier et du dernier bloc comparés
const BLOC_CONTROLE: u64 = 64 * 1024;

/// Dossier du marqueur : celui des données locales (jamais le dossier de l'utilisateur)
fn dossier_marqueurs() -> Option<std::path::PathBuf> {
    crate::reglages::dossier_donnees(true)
}

/// Destination attendue d'un élément : dossier de destination + nom choisi, ou nom de la source
fn destination_attendue(e: &Element) -> Option<String> {
    let d = e.dest.as_deref()?;
    let nom = e.nom.clone().or_else(|| e.source.trim_end_matches('\\').rsplit('\\').next().map(str::to_string))?;
    Some(format!("{}\\{nom}", d.trim_end_matches('\\')))
}

/// Écrit le marqueur d'une copie ou d'un déplacement ; rend son chemin pour l'effacer à la fin. Un échec d'écriture n'empêche rien.
fn noter_copie_en_cours(dossier: &std::path::Path, pid: u32, numero: u64, genre: Genre, elements: &[Element]) -> Option<std::path::PathBuf> {
    if !matches!(genre, Genre::Copier | Genre::Deplacer) {
        return None;
    }
    let lignes: Vec<String> = elements.iter().filter_map(|e| Some(format!("{}\t{}", e.source, destination_attendue(e)?))).collect();
    if lignes.is_empty() {
        return None;
    }
    let _ = std::fs::create_dir_all(dossier);
    let fichier = dossier.join(format!("{PREFIXE_MARQUEUR}{pid}-{numero}.txt"));
    // En-tête (heure de création du processus) puis une ligne par élément, chacune terminée par un saut de ligne : un fichier
    // qui ne finit pas par un saut de ligne a été coupé (S1-18, S1-19). Les anciens marqueurs (sans en-tête) restent lisibles.
    let texte: String = std::iter::once(entete_marqueur()).chain(lignes.iter().map(|l| format!("{l}\r\n"))).collect();
    ecrire_marqueur(&fichier, texte.as_bytes()).ok().map(|_| fichier)
}

// ───────── Marqueurs de reprise (copie-en-cours-*, lot-en-cours-*) : écriture, lecture, propriétaire ─────────

/// Un marqueur plus vieux que cela est traité comme celui d'un processus mort, même si son pid « vit » (S1-18) : un pid libéré est
/// réattribué à un autre processus, qui sans cela garderait le marqueur ignoré pour toujours.
pub(crate) const AGE_ORPHELIN_MAX: std::time::Duration = std::time::Duration::from_secs(7 * 24 * 3600);

/// Écrit un marqueur par `atomique::ecrire` (temporaire, `sync_all`, renommage : jamais de marqueur à moitié écrit) ; à défaut
/// (dossier verrouillé, nom de temporaire refusé), repli sur `std::fs::write` : un marqueur imparfait vaut mieux que pas de marqueur.
pub(crate) fn ecrire_marqueur(fichier: &std::path::Path, octets: &[u8]) -> std::io::Result<()> {
    crate::atomique::ecrire(fichier, octets).or_else(|_| std::fs::write(fichier, octets))
}

/// Heure de création d'un processus (FILETIME en 100 ns, `None` si on ne peut pas l'obtenir). Avec le pid, elle identifie un
/// processus sans ambiguïté : un pid réutilisé a une autre heure de création.
pub(crate) fn heure_creation_processus(pid: u32) -> Option<u64> {
    use windows::Win32::Foundation::FILETIME;
    use windows::Win32::System::Threading::{GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
    // SAFETY: le handle ouvert est fermé avant de sortir ; les quatre FILETIME sont des structures locales
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let (mut creation, mut sortie, mut noyau, mut utilisateur) = (FILETIME::default(), FILETIME::default(), FILETIME::default(), FILETIME::default());
        let ok = GetProcessTimes(h, &mut creation, &mut sortie, &mut noyau, &mut utilisateur).is_ok();
        let _ = CloseHandle(h);
        ok.then(|| ((creation.dwHighDateTime as u64) << 32) | creation.dwLowDateTime as u64)
    }
}

/// Ligne d'en-tête d'un marqueur écrit par ce processus : `#processus <heure de création>` (sans tabulation : un ancien lecteur,
/// qui ne retient que les lignes à tabulation, l'ignore)
pub(crate) fn entete_marqueur() -> String {
    format!("#processus {}\r\n", heure_creation_processus(std::process::id()).unwrap_or(0))
}

/// Heure de création notée dans l'en-tête d'un marqueur (`None` : marqueur d'avant l'en-tête, ou illisible)
pub(crate) fn creation_notee(contenu: &str) -> Option<u64> {
    contenu.lines().next()?.strip_prefix("#processus ")?.trim().parse::<u64>().ok().filter(|c| *c != 0)
}

/// Le propriétaire d'un marqueur tourne-t-il encore ? Pid vivant ET, si l'heure de création est notée, même heure : un autre
/// processus qui a repris le pid n'est pas le propriétaire. Heure inconnue d'un côté ou de l'autre : on se fie au pid seul.
pub(crate) fn proprietaire_vivant(pid: u32, creation_notee: Option<u64>) -> bool {
    processus_vivant(pid) && creation_notee.map_or(true, |c| heure_creation_processus(pid).map_or(true, |actuelle| actuelle == c))
}

/// Le fichier est-il plus vieux que `AGE_ORPHELIN_MAX` ? (date de dernière écriture ; inconnue = non)
pub(crate) fn marqueur_trop_vieux(fichier: &std::path::Path) -> bool {
    std::fs::metadata(fichier)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|m| std::time::SystemTime::now().duration_since(m).ok())
        .is_some_and(|age| age > AGE_ORPHELIN_MAX)
}

/// Lignes de données d'un marqueur (celles qui ont une tabulation) et verdict « coupé ». Est coupé : un fichier vide, une ligne sans
/// tabulation (ni commentaire `#`), ou, pour un format qui termine toujours ses lignes (en-tête présent, ou `fin_exigee`), un
/// fichier qui ne finit pas par un saut de ligne ; la dernière ligne, incomplète, est alors écartée.
pub(crate) fn lignes_de_marqueur(contenu: &str, fin_exigee: bool) -> (Vec<&str>, bool) {
    let exige = fin_exigee || contenu.starts_with('#');
    let mut coupe = contenu.trim().is_empty() || (exige && !contenu.ends_with('\n'));
    let mut lignes = Vec::new();
    for brute in contenu.split_inclusive('\n') {
        if exige && !brute.ends_with('\n') {
            continue;
        }
        let l = brute.trim_end_matches(['\r', '\n']);
        if l.trim().is_empty() || l.starts_with('#') {
            continue;
        }
        if l.contains('\t') {
            lignes.push(l);
        } else {
            coupe = true;
        }
    }
    (lignes, coupe)
}

/// Le premier et le dernier bloc (au plus 64 Kio chacun) de deux fichiers de même taille sont-ils identiques ?
/// Limite connue (QRC1-a, S1-20) : seules les extrémités sont comparées, une corruption au milieu d'un gros fichier passe
/// inaperçue ; et si l'utilisateur modifie l'origine ou la destination avant le redémarrage, le contrôle peut accuser à tort une
/// copie intacte (faux positif : l'alerte dit « à refaire ou vérifier », pas « perdu »). La taille est comparée aussi, en premier.
fn memes_extremites(a: &std::path::Path, b: &std::path::Path) -> std::io::Result<bool> {
    use std::io::{Read, Seek, SeekFrom};
    let (mut fa, mut fb) = (std::fs::File::open(a)?, std::fs::File::open(b)?);
    let (la, lb) = (fa.metadata()?.len(), fb.metadata()?.len());
    if la != lb {
        return Ok(false);
    }
    let bloc = la.min(BLOC_CONTROLE) as usize;
    let (mut x, mut y) = (vec![0u8; bloc], vec![0u8; bloc]);
    for debut in [0, la.saturating_sub(BLOC_CONTROLE)] {
        fa.seek(SeekFrom::Start(debut))?;
        fb.seek(SeekFrom::Start(debut))?;
        fa.read_exact(&mut x)?;
        fb.read_exact(&mut y)?;
        if x != y {
            return Ok(false);
        }
    }
    Ok(true)
}

/// La destination est-elle suspecte par rapport à son origine ? Une destination absente ne l'est pas (rien n'a été écrit, ou
/// elle porte un autre nom) ; une origine absente non plus (déplacement abouti : rien à comparer). `profond` : un dossier est
/// parcouru (un élément manquant dedans est suspect) ; sinon seuls les fichiers sont comparés.
fn copie_suspecte(origine: &std::path::Path, dest: &std::path::Path, profond: bool) -> bool {
    let (Ok(mo), Ok(md)) = (std::fs::symlink_metadata(origine), std::fs::symlink_metadata(dest)) else { return false };
    if mo.is_dir() && md.is_dir() {
        if !profond {
            return false;
        }
        let Ok(enfants) = std::fs::read_dir(origine) else { return false };
        return enfants.flatten().any(|e| {
            let d = dest.join(e.file_name());
            std::fs::symlink_metadata(&d).is_err() || copie_suspecte(&e.path(), &d, true)
        });
    }
    if mo.is_file() && md.is_file() {
        // Illisible : on ne l'accuse pas, le contrôle est une aide
        return !memes_extremites(origine, dest).unwrap_or(true);
    }
    false
}

/// Au démarrage : contrôle les marqueurs laissés par un processus mort (`vivant` dit si un pid tourne encore), puis les efface.
/// Rend la phrase à afficher s'il y a des destinations suspectes (et la met au journal), sinon `None`.
///
/// `vivant(pid, heure_de_creation_notee)` dit si le propriétaire du marqueur tourne encore (un pid réutilisé par un autre processus
/// n'est pas le propriétaire, S1-18). Un marqueur de plus de `AGE_ORPHELIN_MAX` est contrôlé même si `vivant` répond oui. Un marqueur
/// coupé est journalisé en Avert puis effacé (S1-19).
fn copies_interrompues_dans(dossier: &std::path::Path, pid_courant: u32, vivant: impl Fn(u32, Option<u64>) -> bool) -> Option<String> {
    let mut suspects: Vec<String> = Vec::new();
    for e in std::fs::read_dir(dossier).ok()?.flatten() {
        let nom = e.file_name().to_string_lossy().into_owned();
        let Some(pid) = nom.strip_prefix(PREFIXE_MARQUEUR).and_then(|r| r.split('-').next()).and_then(|p| p.parse::<u32>().ok()) else { continue };
        if pid == pid_courant {
            continue;
        }
        // Illisible (verrouillé, mal encodé) : on le garde pour un prochain démarrage plutôt que de l'effacer sans l'avoir contrôlé
        let Ok(contenu) = std::fs::read_to_string(e.path()) else { continue };
        if !marqueur_trop_vieux(&e.path()) && vivant(pid, creation_notee(&contenu)) {
            continue;
        }
        let (lignes, coupe) = lignes_de_marqueur(&contenu, false);
        if coupe {
            crate::journal::ecrire(crate::journal::Niveau::Avert, "operations", &format!("marqueur de copie incomplet ({nom}) : efface, {} ligne(s) lisible(s)", lignes.len()));
        }
        for ligne in lignes {
            if let Some((origine, dest)) = ligne.split_once('\t') {
                if copie_suspecte(std::path::Path::new(origine), std::path::Path::new(dest), true) {
                    suspects.push(dest.to_string());
                }
            }
        }
        let _ = std::fs::remove_file(e.path());
    }
    if suspects.is_empty() {
        return None;
    }
    let noms: Vec<String> = suspects.iter().take(3).map(|d| d.rsplit('\\').next().unwrap_or(d).to_uppercase()).collect();
    crate::journal::ecrire(crate::journal::Niveau::Avert, "operations", &format!("copie interrompue : {} destination(s) différente(s) de l'origine : {}", suspects.len(), suspects.iter().map(|d| crate::journal::nom_seul(d)).collect::<Vec<_>>().join(" ; ")));
    Some(format!("COPIE INTERROMPUE : {} À REFAIRE OU VÉRIFIER ({})", fichiers_pluriel(suspects.len()), noms.join(", ")))
}

fn fichiers_pluriel(n: usize) -> String {
    format!("{n} FICHIER{}", if n > 1 { "S" } else { "" })
}

/// Un processus de ce numéro tourne-t-il encore ?
pub(crate) fn processus_vivant(pid: u32) -> bool {
    use windows::Win32::System::Threading::{GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
    // SAFETY: le handle ouvert est fermé avant de sortir ; `code` est un entier local
    unsafe {
        let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return false };
        let mut code = 0u32;
        let vivant = GetExitCodeProcess(h, &mut code).is_ok() && code == 259; // STILL_ACTIVE
        let _ = CloseHandle(h);
        vivant
    }
}

/// À appeler une fois au démarrage : phrase d'alerte si une copie a été coupée en pleine écriture lors d'une session précédente
pub fn copies_interrompues() -> Option<String> {
    copies_interrompues_dans(&dossier_marqueurs()?, std::process::id(), proprietaire_vivant)
}

/// Fin d'une copie réussie : les fichiers créés ressemblent-ils à leur original ? Rend les noms de ceux qui diffèrent.
fn copies_differentes(resultats: &[(String, Option<String>)]) -> Vec<String> {
    resultats
        .iter()
        .filter_map(|(o, n)| Some((o, n.as_ref()?)))
        .filter(|(o, n)| !o.eq_ignore_ascii_case(n) && copie_suspecte(std::path::Path::new(o.as_str()), std::path::Path::new(n.as_str()), false))
        .map(|(_, n)| n.rsplit('\\').next().unwrap_or(n).to_uppercase())
        .collect()
}

/// Commandes d'une opération en cours, partagées avec son fil
#[derive(Clone, Default)]
pub struct Controle {
    pub annule: Arc<AtomicBool>,
    pub pause: Arc<AtomicBool>,
}

/// Lance une copie, un déplacement ou une suppression dans un fil séparé.
/// `vides` : dossiers sources fusionnés dans un dossier existant, retirés après un déplacement s'ils sont vides.
pub fn lancer(hwnd: HWND, numero: u64, genre: Genre, elements: Vec<Element>, vides: Vec<String>, controle: Controle) {
    let fenetre = hwnd.0 as isize;
    let nombre = elements.len();
    let parti = std::thread::Builder::new().name("operation".into()).spawn(move || unsafe {
        // Refus avant de partir (hors du fil d'interface : le parcours et la lecture du volume peuvent être longs)
        if let Some(message) = refus_avant(genre, &elements) {
            crate::eco::progression::annoncer(numero, crate::eco::progression::Etat::Error, 0, 0);
            let bilan = Box::new(Bilan { numero, genre, nombre: elements.len(), annule: false, erreur: Some(message.to_string()), resultats: Vec::new(), remplaces: Vec::new() });
            let p = Box::into_raw(bilan);
            if PostMessageW(HWND(fenetre as *mut _), WM_OPERATION_FINIE, WPARAM(0), LPARAM(p as isize)).is_err() {
                drop(Box::from_raw(p));
            }
            return;
        }
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
        // QRC1-a : trace « copie en cours », effacée à la fin ; si le processus meurt avant, le démarrage suivant la contrôle
        let marqueur = dossier_marqueurs().and_then(|d| noter_copie_en_cours(&d, std::process::id(), numero, genre, &elements));
        let resultats = Arc::new(Mutex::new(Vec::new()));
        let mis_de_cote = Arc::new(Mutex::new(Vec::new()));
        let mut restants = elements.clone();
        let mut essais = 0;
        let r = loop {
            COUPURE.with(|c| c.set(false));
            let r = executer(fenetre, numero, genre, &restants, controle.clone(), resultats.clone(), mis_de_cote.clone(), essais > 0);
            let coupe = matches!(&r, Err(e) if reseau(e.code())) || COUPURE.with(|c| c.get());
            if !coupe || genre == Genre::SupprimerDefinitivement || essais >= 20 || controle.annule.load(Ordering::Relaxed) {
                break r;
            }
            // Coupure réseau (NAS, partage) : ce qui est fait ne se refait pas, le reste attend le retour du réseau
            let faits: std::collections::HashSet<String> = resultats.lock().unwrap_or_else(|e| e.into_inner()).iter().map(|(a, _)| a.trim_end_matches('\\').to_string()).collect();
            // Casse respectée : dans un dossier sensible à la casse, `a.txt` fait ne dit rien de `A.txt` (QFIO5-c). Les deux
            // chemins viennent de la même demande (l'origine du rappel est `e.source`), donc la casse est celle de la source.
            restants.retain(|e| !faits.contains(e.source.trim_end_matches('\\')));
            if restants.is_empty() {
                break Ok(false);
            }
            for e in &mut restants {
                if e.remplace.as_deref().is_some_and(|p| !std::path::Path::new(p).exists()) {
                    e.remplace = None;
                }
            }
            ATTENTES.lock().unwrap_or_else(|e| e.into_inner()).push(numero);
            let _ = windows::Win32::Graphics::Gdi::InvalidateRect(HWND(fenetre as *mut _), None, false);
            let joignable = |e: &Element| std::path::Path::new(&e.source).exists() && e.dest.as_deref().is_none_or(|d| std::path::Path::new(d).exists());
            // Jusqu'à 10 minutes, un essai toutes les 3 secondes
            let mut revenu = false;
            for _ in 0..200 {
                if controle.annule.load(Ordering::Relaxed) {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_secs(3));
                if joignable(&restants[0]) {
                    revenu = true;
                    break;
                }
            }
            ATTENTES.lock().unwrap_or_else(|e| e.into_inner()).retain(|&n| n != numero);
            let _ = windows::Win32::Graphics::Gdi::InvalidateRect(HWND(fenetre as *mut _), None, false);
            if !revenu {
                break if controle.annule.load(Ordering::Relaxed) { Ok(true) } else { r };
            }
            essais += 1;
        };
        if genre == Genre::Deplacer && matches!(r, Ok(false)) {
            // Les plus profonds d'abord ; un dossier qui n'est pas vide (élément ignoré) reste
            let mut vides = vides;
            crate::tri::trier_par_cle(&mut vides, |v| std::cmp::Reverse(v.len()));
            for v in vides {
                let _ = std::fs::remove_dir(v);
            }
        }
        // État final pour SpaceNotch (`progress`), jamais bloquant ; les chiffres sont ceux de la dernière mise à jour
        let etat_final = match &r {
            Ok(false) => crate::eco::progression::Etat::Done,
            Ok(true) => crate::eco::progression::Etat::Cancelled,
            Err(_) => crate::eco::progression::Etat::Error,
        };
        crate::eco::progression::annoncer(numero, etat_final, 0, 0);
        let resultats = std::mem::take(&mut *resultats.lock().unwrap_or_else(|e| e.into_inner()));
        let remplaces = std::mem::take(&mut *mis_de_cote.lock().unwrap_or_else(|e| e.into_inner()));
        // Une copie « réussie » dont un fichier diffère de son original (taille, premier ou dernier bloc) n'est plus annoncée « copié »
        let mut r = r;
        if genre == Genre::Copier && matches!(r, Ok(false)) {
            let differents = copies_differentes(&resultats);
            if !differents.is_empty() {
                let noms = differents.iter().take(3).cloned().collect::<Vec<_>>().join(", ");
                crate::journal::ecrire(crate::journal::Niveau::Avert, "operations", &format!("copie différente de l'origine : {} fichier(s)", differents.len()));
                r = Err(windows::core::Error::new(E_FAIL, format!("COPIE SUSPECTE : {} DIFFÉRENT DE L'ORIGINE ({noms}) · À REFAIRE", fichiers_pluriel(differents.len()))));
            }
        }
        if let Some(m) = marqueur {
            let _ = std::fs::remove_file(m);
        }
        let bilan = Box::new(Bilan {
            numero,
            resultats,
            remplaces,
            genre,
            nombre: elements.len(),
            annule: matches!(r, Ok(true)),
            erreur: r.err().map(|e| message_com(&e)),
        });
        CoUninitialize();
        let p = Box::into_raw(bilan);
        if PostMessageW(HWND(fenetre as *mut _), WM_OPERATION_FINIE, WPARAM(0), LPARAM(p as isize)).is_err() {
            drop(Box::from_raw(p));
        }
    });
    // Le fil n'a pas pu naître (mémoire, limite de fils) : un bilan en erreur part quand même, sinon la place au plafond et
    // le motif d'arrêt, pris au départ, ne seraient jamais rendus (`fin_operation` les libère à la réception du bilan)
    if let Err(e) = parti {
        crate::journal::ecrire(crate::journal::Niveau::Erreur, "operations", &format!("fil d'opération impossible à créer : {e}"));
        let bilan = Box::new(Bilan { numero, genre, nombre, annule: false, erreur: Some("LE FIL DE L'OPÉRATION N'A PAS PU DÉMARRER".to_string()), resultats: Vec::new(), remplaces: Vec::new() });
        let p = Box::into_raw(bilan);
        // SAFETY: `p` vient de `Box::into_raw` juste au-dessus ; reprise ici seulement si le message n'est pas posté
        unsafe {
            if PostMessageW(hwnd, WM_OPERATION_FINIE, WPARAM(0), LPARAM(p as isize)).is_err() {
                drop(Box::from_raw(p));
            }
        }
    }
}

// ───────────────────────── Renommer, nouveau dossier ─────────────────────────

/// Caractères interdits par Windows dans un nom
pub fn nom_valide(nom: &str) -> bool {
    let n = nom.trim();
    // Point ou espace final : Windows les retire d'un chemin court mais pas d'un chemin préfixé `\\?\` (plus de 260 caractères)
    if nom.ends_with('.') || nom.ends_with(' ') {
        return false;
    }
    !n.is_empty() && n != "." && n != ".." && !n.chars().any(|c| "\\/:*?\"<>|".contains(c) || (c as u32) < 32) && !nom_reserve(n)
}

/// Noms que Windows réserve à ses périphériques (CON, PRN, AUX, NUL, COM0 à COM9, LPT0 à LPT9) : seuls ou suivis d'une extension
/// (`con.txt`), sans tenir compte de la casse, ils ne se créent pas ou ouvrent le périphérique. Les chiffres en exposant (COM¹) aussi.
pub fn nom_reserve(nom: &str) -> bool {
    // Le radical est ce qui précède le premier point ; Windows ignore aussi les espaces qui le terminent (« con .txt »)
    let radical = nom.split('.').next().unwrap_or("").trim_end().to_uppercase();
    match radical.as_str() {
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$" => true,
        r => {
            let mut c = r.chars();
            let prefixe: String = c.by_ref().take(3).collect();
            let reste: Vec<char> = c.collect();
            (prefixe == "COM" || prefixe == "LPT") && reste.len() == 1 && (reste[0].is_ascii_digit() || matches!(reste[0], '¹' | '²' | '³'))
        }
    }
}

/// Déplace sans jamais remplacer : `fs::rename` écrase un fichier qui apparaît entre la vérification et
/// l'appel, `MoveFileW` échoue à la place (R18)
pub fn deplacer_sans_ecraser(de: &str, vers: &str) -> std::io::Result<()> {
    // `MoveFileW` refuse au-delà de 260 caractères sans préfixe long (D5) ; en dessous, le chemin reste tel quel,
    // sauf si un composant finit par un espace ou un point : Win32 le retirerait et déplacerait un AUTRE fichier (QFIO2-a)
    let long = |p: &str| if p.len() >= 248 || chemin_piege(p) { avec_prefixe_long(p) } else { p.to_string() };
    // SAFETY: les deux `HSTRING` (terminés par un nul) sont des temporaires qui vivent jusqu'à la fin de l'instruction,
    // donc pendant tout l'appel à `MoveFileW`
    unsafe {
        windows::Win32::Storage::FileSystem::MoveFileW(&windows::core::HSTRING::from(long(de)), &windows::core::HSTRING::from(long(vers)))
            .map_err(|e| std::io::Error::from_raw_os_error(e.code().0 & 0xFFFF))
    }
}

/// L'élément existe-t-il (même un lien cassé) ? Avec le préfixe `\\?\` quand un composant finit par un espace ou un point :
/// `Path::exists` sur `piege ` testerait `piege` (QFIO2-a) et un lien pendant n'est pas vu par `exists` (QS3-a).
pub fn existe(chemin: &str) -> bool {
    std::fs::symlink_metadata(if chemin_piege(chemin) { avec_prefixe_long(chemin) } else { chemin.to_string() }).is_ok()
}

/// Flux de données alternatifs d'un élément (`:Zone.Identifier`, etc.), avec leur taille ; le flux principal n'y est pas.
/// Un système de fichiers sans flux (FAT, exFAT) n'en a aucun : liste vide, pas une erreur.
fn flux_nommes(chemin: &std::path::Path) -> std::io::Result<Vec<(String, u64)>> {
    use windows::Win32::Storage::FileSystem::{FindClose, FindFirstStreamW, FindNextStreamW, FindStreamInfoStandard, WIN32_FIND_STREAM_DATA};
    let mut d = WIN32_FIND_STREAM_DATA::default();
    let nom = windows::core::HSTRING::from(chemin.to_string_lossy().as_ref());
    // SAFETY: `d` est une structure valide de la taille attendue par le niveau « standard » ; le handle de recherche est fermé
    // avant de sortir ; `nom` (terminé par un nul) vit pendant tout l'appel
    unsafe {
        let h = match FindFirstStreamW(&nom, FindStreamInfoStandard, &mut d as *mut _ as *mut std::ffi::c_void, 0) {
            Ok(h) => h,
            // 38 fin de fichier (aucun flux), 1 / 50 / 87 : volume sans flux alternatifs
            Err(e) if matches!(e.code().0 & 0xFFFF, 38 | 1 | 50 | 87) => return Ok(Vec::new()),
            Err(e) => return Err(std::io::Error::from_raw_os_error(e.code().0 & 0xFFFF)),
        };
        let mut flux = Vec::new();
        loop {
            let fin = d.cStreamName.iter().position(|&c| c == 0).unwrap_or(d.cStreamName.len());
            let n = String::from_utf16_lossy(&d.cStreamName[..fin]);
            // « :nom:$DATA » ; le flux principal est « ::$DATA »
            if let Some(court) = n.strip_suffix(":$DATA") {
                if court != ":" && court.len() > 1 {
                    flux.push((court.to_string(), d.StreamSize.max(0) as u64));
                }
            }
            if FindNextStreamW(h, &mut d as *mut _ as *mut std::ffi::c_void).is_err() {
                break;
            }
        }
        let _ = FindClose(h);
        Ok(flux)
    }
}

/// Recopie ce que `io::copy` perd : flux alternatifs, puis dates (création, accès, modification) et attributs (cachés,
/// système, archive, lecture seule). Les flux d'abord : les écrire change la date de modification. Un flux qui ne passe pas
/// (volume FAT, accès refusé) est une erreur : l'appelant garde l'original (QFIO5-a).
fn recopier_metadonnees(de: &std::path::Path, vers: &std::path::Path, m: &std::fs::Metadata) -> std::io::Result<()> {
    use std::os::windows::fs::{FileTimesExt, MetadataExt, OpenOptionsExt};
    for (flux, _) in flux_nommes(de)? {
        let (a, b) = (format!("{}{flux}", de.to_string_lossy()), format!("{}{flux}", vers.to_string_lossy()));
        let mut lecture = std::fs::File::open(&a)?;
        let mut ecriture = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .open(&b)
            .map_err(|e| std::io::Error::new(e.kind(), format!("FLUX {flux} NON COPIABLE : {}", message_io(&e))))?;
        std::io::copy(&mut lecture, &mut ecriture)?;
    }
    // FILE_WRITE_ATTRIBUTES (0x100) suffit, et FILE_FLAG_BACKUP_SEMANTICS (0x0200_0000) permet d'ouvrir un dossier
    let f = std::fs::OpenOptions::new().access_mode(0x100).custom_flags(0x0200_0000).open(vers)?;
    let mut t = std::fs::FileTimes::new();
    if let Ok(x) = m.accessed() {
        t = t.set_accessed(x);
    }
    if let Ok(x) = m.modified() {
        t = t.set_modified(x);
    }
    if let Ok(x) = m.created() {
        t = t.set_created(x);
    }
    f.set_times(t)?;
    drop(f);
    // Lecture seule en dernier : elle empêcherait d'écrire les flux et les dates ci-dessus
    let attributs = m.file_attributes() & (0x1 | 0x2 | 0x4 | 0x20 | 0x2000);
    if attributs != 0 {
        let chemin = windows::core::HSTRING::from(vers.to_string_lossy().as_ref());
        // SAFETY: appel Win32 sans pointeur de sortie, `HSTRING` terminée par un nul qui vit pendant l'appel
        unsafe { windows::Win32::Storage::FileSystem::SetFileAttributesW(&chemin, windows::Win32::Storage::FileSystem::FILE_FLAGS_AND_ATTRIBUTES(attributs)) }
            .map_err(|e| std::io::Error::from_raw_os_error(e.code().0 & 0xFFFF))?;
    }
    Ok(())
}

/// Copie récursive de `de` vers `vers`, qui ne doit pas exister ; ne suit aucun lien symbolique (refusé) et n'écrase rien
fn copier_arbre(de: &std::path::Path, vers: &std::path::Path) -> std::io::Result<()> {
    let m = std::fs::symlink_metadata(de)?;
    if m.file_type().is_symlink() {
        return Err(std::io::Error::new(std::io::ErrorKind::Unsupported, "LIEN SYMBOLIQUE : COPIE ENTRE DISQUES IMPOSSIBLE"));
    }
    if m.is_dir() {
        std::fs::create_dir(vers)?;
        for e in std::fs::read_dir(de)? {
            let e = e?;
            copier_arbre(&e.path(), &vers.join(e.file_name()))?;
        }
    } else {
        let mut src = std::fs::File::open(de)?;
        let mut dst = std::fs::OpenOptions::new().write(true).create_new(true).open(vers)?;
        std::io::copy(&mut src, &mut dst)?;
        dst.sync_all()?;
    }
    recopier_metadonnees(de, vers, &m)
}

/// Ce que la vérification compare : pour chaque élément (chemin relatif), dossier ou fichier, taille et flux alternatifs
type Inventaire = std::collections::BTreeMap<String, (bool, u64, Vec<(String, u64)>)>;

fn inventaire(racine: &std::path::Path, dossier: &std::path::Path, out: &mut Inventaire) -> std::io::Result<()> {
    for e in std::fs::read_dir(dossier)? {
        let e = e?;
        let m = std::fs::symlink_metadata(e.path())?;
        let rel = e.path().strip_prefix(racine).map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
        out.insert(rel, (m.is_dir(), if m.is_dir() { 0 } else { m.len() }, flux_nommes(&e.path())?));
        if m.is_dir() {
            inventaire(racine, &e.path(), out)?;
        }
    }
    Ok(())
}

/// Déplace un dossier en le copiant puis en supprimant l'original : seul recours entre deux volumes, où `MoveFileW` refuse
/// un dossier. L'original n'est supprimé qu'après une copie entière **et vérifiée** (QFIO5-a) : même arbre, mêmes tailles, mêmes
/// flux alternatifs des deux côtés. Sinon la copie (créée ici, la cible n'existait pas) est retirée et l'original reste, avec
/// la raison dans l'erreur. Gardés par la copie : dates de création, d'accès et de modification, attributs (lecture seule,
/// caché, système, archive) et flux alternatifs (`:Zone.Identifier`…) ; un flux que la cible refuse (FAT) arrête tout, original intact.
///
/// LIMITES CONNUES : les droits (ACL) ne sont pas recopiés, la cible hérite de ceux de son dossier parent (c'est aussi ce que fait
/// le Shell entre deux volumes) ; compression NTFS et fichiers creux (`sparse`) sont matérialisés ; un lien physique est dupliqué.
/// La suppression finale est un `remove_dir_all` irréversible (pas de corbeille), d'où la vérification.
/// Pourquoi on n'a pas basculé sur `IFileOperation::MoveItem` : sans drapeau d'interface, il ouvre ses propres boîtes de conflit ;
/// avec `FOF_NOCONFIRMATION` / `FOF_NOERRORUI`, il REMPLACE sans demander, ce qui romprait la garantie « jamais d'écrasement »
/// des deux appelants (restauration de la corbeille, annulation de l'historique) ; il exige en outre un fil COM initialisé et un
/// écran pour ses messages, et le comportement entre deux volumes n'est pas testable sans second volume sous la main. À reprendre
/// avec un `IFileOperationProgressSink` qui refuse tout conflit (`PreMoveItem` → échec) et un test sur disque amovible.
fn deplacer_dossier_par_copie(de: &str, vers: &str) -> std::io::Result<()> {
    let (src, dst) = (avec_prefixe_long(de), avec_prefixe_long(vers));
    // La cible est créée d'abord : si elle existe déjà, on s'arrête avant de rien écrire ni retirer
    std::fs::create_dir(&dst)?;
    let racine = std::path::Path::new(&dst);
    let origine = std::path::Path::new(&src);
    let copie = std::fs::read_dir(&src).and_then(|d| {
        for e in d {
            let e = e?;
            copier_arbre(&e.path(), &racine.join(e.file_name()))?;
        }
        Ok(())
    });
    // Vérification avant tout retrait : les deux inventaires doivent être identiques
    let verifie = copie.and_then(|()| {
        let (mut a, mut b) = (Inventaire::new(), Inventaire::new());
        inventaire(origine, origine, &mut a)?;
        inventaire(racine, racine, &mut b)?;
        if a == b {
            Ok(())
        } else {
            Err(std::io::Error::other("COPIE DIFFÉRENTE DE L'ORIGINE (TAILLES, ÉLÉMENTS OU FLUX) : ORIGINE CONSERVÉE"))
        }
    });
    // Dates et attributs du dossier racine : posés en dernier, la copie de son contenu les a modifiés
    let verifie = verifie.and_then(|()| recopier_metadonnees(origine, racine, &std::fs::symlink_metadata(origine)?));
    if let Err(e) = verifie {
        let _ = std::fs::remove_dir_all(&dst);
        return Err(e);
    }
    std::fs::remove_dir_all(&src).map_err(|e| std::io::Error::new(e.kind(), format!("COPIE FAITE MAIS ORIGINE NON SUPPRIMÉE : {}", message_io(&e))))
}

/// `deplacer_sans_ecraser`, avec repli copie + suppression pour un dossier d'un volume à l'autre (ERROR_NOT_SAME_DEVICE,
/// 17). Un fichier n'en a pas besoin : `MoveFileW` le copie lui-même entre volumes. Jamais d'écrasement.
pub fn deplacer_entre_volumes(de: &str, vers: &str) -> std::io::Result<()> {
    match deplacer_sans_ecraser(de, vers) {
        Err(e) if e.raw_os_error() == Some(17) && std::fs::symlink_metadata(avec_prefixe_long(de)).is_ok_and(|m| m.is_dir()) => deplacer_dossier_par_copie(de, vers),
        r => r,
    }
}

/// Renommer ne passe pas par `IFileOperation` (R6, assumé) : un renommage est atomique, ne pose aucune
/// question, et l'annulation est tenue par l'historique de l'application
pub fn renommer(dossier: &str, ancien: &str, nouveau: &str) -> std::result::Result<(), String> {
    let base = dossier.trim_end_matches('\\');
    let (de, vers) = (format!("{base}\\{ancien}"), format!("{base}\\{nouveau}"));
    deplacer_sans_ecraser(&de, &vers).map_err(|e| message_io(&e))?;
    // L'étiquette suit le nouveau nom (renommage, Ctrl+Z et palette passent tous par ici)
    crate::etiquettes::suivre(&de, &vers);
    Ok(())
}

/// Crée « Nouveau dossier », ou « Nouveau dossier (2) »… s'il existe déjà. Renvoie le nom choisi.
pub fn nouveau_dossier(dossier: &str) -> std::result::Result<String, String> {
    let base = dossier.trim_end_matches('\\');
    for n in 1..1000 {
        let nom = if n == 1 { "Nouveau dossier".to_string() } else { format!("Nouveau dossier ({n})") };
        match std::fs::create_dir(format!("{base}\\{nom}")) {
            Ok(()) => return Ok(nom),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(message_io(&e)),
        }
    }
    Err("TROP DE DOSSIERS NOUVEAUX".into())
}

/// « Nouveau document texte.txt » (ou (2), (3)…) dans ce dossier ; renvoie le nom créé
pub fn nouveau_fichier(dossier: &str) -> std::result::Result<String, String> {
    let base = dossier.trim_end_matches('\\');
    for n in 1..1000 {
        let nom = if n == 1 { "Nouveau document texte.txt".to_string() } else { format!("Nouveau document texte ({n}).txt") };
        match std::fs::OpenOptions::new().write(true).create_new(true).open(format!("{base}\\{nom}")) {
            Ok(_) => return Ok(nom),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(message_io(&e)),
        }
    }
    Err("TROP DE FICHIERS NOUVEAUX".into())
}

/// Erreur Windows (code Win32) dite simplement, avec ce qu'on peut y faire
pub fn message_code(code: u32) -> Option<&'static str> {
    Some(match code {
        5 => "ACCÈS REFUSÉ · CTRL+MAJ+A : ROUVRIR CE DOSSIER EN ADMINISTRATEUR",
        32 | 33 => "FICHIER OUVERT DANS UNE AUTRE APPLICATION · FERMEZ-LA PUIS RÉESSAYEZ",
        39 | 112 => "DISQUE PLEIN · LIBÉREZ DE LA PLACE PUIS RÉESSAYEZ",
        2 | 3 => "ÉLÉMENT INTROUVABLE · IL A PEUT-ÊTRE ÉTÉ DÉPLACÉ (ACTUALISEZ LE DOSSIER)",
        15 | 21 => "LECTEUR INDISPONIBLE · CLÉ OU DISQUE RETIRÉ ?",
        19 => "DISQUE PROTÉGÉ EN ÉCRITURE",
        80 | 183 => "CE NOM EXISTE DÉJÀ",
        123 => "NOM INVALIDE · CARACTÈRES INTERDITS : \\ / : * ? \" < > |",
        145 => "LE DOSSIER N'EST PAS VIDE",
        206 => "NOM OU CHEMIN TROP LONG",
        // ERREUR_FILE_TOO_LARGE : le fichier dépasse ce que le système de fichiers de destination accepte (FAT32 : 4 Go)
        223 => MESSAGE_FAT32,
        // ERROR_TIMEOUT : une extension du menu Windows n'a pas répondu à temps (coquille.rs, QX4-a)
        1460 => "EXTENSION DU MENU WINDOWS TROP LENTE · RÉESSAYEZ PLUS TARD",
        53 | 67 | 1231 => "SERVEUR INJOIGNABLE · VÉRIFIEZ LE RÉSEAU",
        1326 => "IDENTIFIANTS REFUSÉS PAR LE SERVEUR",
        1223 => "ANNULÉ",
        // FVE_E_LOCKED_VOLUME : volume BitLocker verrouillé ; « rouvrir en administrateur » n'y changerait rien (QFS7-a)
        0x8031_0000 => MESSAGE_VOLUME_VERROUILLE,
        0xFFF1 => MESSAGE_VOLUME_SANS_LETTRE,
        0xFFF0 => "NOM FINISSANT PAR UN ESPACE OU UN POINT : WINDOWS CONFONDRAIT AVEC UN AUTRE FICHIER · RENOMMEZ-LE (F2) D'ABORD",
        _ => return None,
    })
}

/// Vrai pour un texte que SpaceFiles a fabriqué lui-même (capitales, aucune minuscule) : il se garde tel quel, alors
/// qu'un texte du système ou d'une bibliothèque (minuscules, parfois anglais) passe par le repli français
fn texte_fabrique(t: &str) -> bool {
    t.chars().any(char::is_alphabetic) && !t.chars().any(char::is_lowercase)
}

/// Erreur COM (opérations du Shell) dite simplement
pub fn message_com(e: &windows::core::Error) -> String {
    let h = e.code().0 as u32;
    let code = if h & 0xFFFF_0000 == 0x8007_0000 { h & 0xFFFF } else { h };
    if let Some(m) = message_code(code) {
        return m.to_string();
    }
    // E_FAIL porteur d'un message en capitales : erreur fabriquée par SpaceFiles (ex. « COPIE SUSPECTE »)
    let texte = e.message();
    if h == 0x8000_4005 && texte_fabrique(&texte) {
        return texte;
    }
    message_generique(code)
}

/// Repli quand le code n'est pas dans `message_code` : jamais le texte brut du système (« OS ERROR », anglais selon la
/// langue de Windows, audit S7-19), mais une phrase française et le code en hexadécimal, écrit aussi dans le journal
fn message_generique(code: u32) -> String {
    crate::journal::ecrire(crate::journal::Niveau::Avert, "operations", &format!("erreur sans message dédié : code 0x{code:08X}"));
    format!("ACTION IMPOSSIBLE · RÉESSAYEZ (CODE 0x{code:08X})")
}

pub fn message_io(e: &std::io::Error) -> String {
    if let Some(m) = e.raw_os_error().and_then(|c| message_code(c as u32)) {
        return m.into();
    }
    // Erreur fabriquée par SpaceFiles (sans code système) : son texte français est déjà le bon
    if e.raw_os_error().is_none() {
        let t = e.to_string();
        if texte_fabrique(&t) {
            return t;
        }
    }
    match e.kind() {
        std::io::ErrorKind::PermissionDenied => message_code(5).unwrap_or("ACCÈS REFUSÉ").into(),
        std::io::ErrorKind::AlreadyExists => "CE NOM EXISTE DÉJÀ".into(),
        std::io::ErrorKind::NotFound => message_code(2).unwrap_or("ÉLÉMENT INTROUVABLE").into(),
        _ => message_generique(e.raw_os_error().map_or(0, |c| c as u32)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn message_io_de_repli_reste_en_francais() {
        // Code 1 (fonction incorrecte) : absent de la table, le texte du système serait « Incorrect function »
        let m = message_io(&std::io::Error::from_raw_os_error(1));
        assert_eq!(m, "ACTION IMPOSSIBLE · RÉESSAYEZ (CODE 0x00000001)", "{m}");
        assert!(!m.to_uppercase().contains("OS ERROR") && !m.to_uppercase().contains("INCORRECT"), "{m}");
        // Une erreur sans code système et au texte brut (minuscules) ne montre pas ce texte
        let m = message_io(&std::io::Error::new(std::io::ErrorKind::Other, "boom"));
        assert!(!m.to_uppercase().contains("BOOM") && m.contains("(CODE 0x"), "{m}");
    }

    /// Les messages français fabriqués par SpaceFiles ne sont pas remplacés par le repli générique
    #[test]
    fn message_io_garde_les_messages_fabriques() {
        use std::io::{Error, ErrorKind};
        for (k, t) in [
            (ErrorKind::Unsupported, "LIEN SYMBOLIQUE : COPIE ENTRE DISQUES IMPOSSIBLE"),
            (ErrorKind::Other, "COPIE DIFFÉRENTE DE L'ORIGINE (TAILLES, ÉLÉMENTS OU FLUX) : ORIGINE CONSERVÉE"),
            (ErrorKind::PermissionDenied, "COPIE FAITE MAIS ORIGINE NON SUPPRIMÉE : ACCÈS REFUSÉ"),
            (ErrorKind::NotFound, "FLUX :ZONE.IDENTIFIER NON COPIABLE : ACCÈS REFUSÉ"),
        ] {
            assert_eq!(message_io(&Error::new(k, t)), t);
        }
    }

    #[test]
    fn message_com_garde_le_texte_fabrique_et_remplace_le_reste() {
        use windows::core::HRESULT;
        let e = windows::core::Error::new(HRESULT(0x8000_4005u32 as i32), "COPIE SUSPECTE : 1 FICHIER DIFFÉRENT · À REFAIRE");
        assert_eq!(message_com(&e), "COPIE SUSPECTE : 1 FICHIER DIFFÉRENT · À REFAIRE");
        // Texte système (minuscules) ou code inconnu : repli français avec le code en hexadécimal
        let e = windows::core::Error::new(HRESULT(0x8000_4005u32 as i32), "Unspecified error");
        assert_eq!(message_com(&e), "ACTION IMPOSSIBLE · RÉESSAYEZ (CODE 0x80004005)");
        let e = windows::core::Error::new(HRESULT(0x8000_FFFFu32 as i32), "ERREUR");
        assert!(message_com(&e).contains("(CODE 0x8000FFFF)"));
    }

    #[test]
    fn est_dossier_avant_ne_sonde_plus_le_reseau_une_fois_la_limite_passee() {
        let d = std::env::temp_dir().to_string_lossy().to_string();
        let passee = std::time::Instant::now();
        // Local : lu quelle que soit la limite
        assert!(est_dossier_avant(&d, passee));
        assert!(!est_dossier_avant(&format!("{d}\\ne-existe-pas-{}", std::process::id()), passee));
        // Réseau, limite passée : absent tout de suite, sans sonde (ne doit pas attendre le délai de Windows)
        let debut = std::time::Instant::now();
        for _ in 0..5 {
            assert!(!est_dossier_avant("\\\\serveur-inexistant\\partage", passee));
        }
        assert!(debut.elapsed() < std::time::Duration::from_millis(300));
    }

    /// Un chemin `Z:/…` (restauration du terminal) a le même type de lecteur que `Z:\…`, donc le même budget de sondes
    #[test]
    fn lecteur_reconnu_avec_barre_oblique() {
        let t = type_de_lecteur("C:\\Windows");
        assert!(t.is_some());
        assert_eq!(type_de_lecteur("C:/Windows"), t);
        assert_eq!(type_de_lecteur("relatif\\x"), None);
        assert_eq!(type_de_lecteur("C:x"), None);
    }

    /// Un marqueur illisible (ici : pas de l'UTF-8) est gardé pour un prochain démarrage, pas effacé sans contrôle
    #[test]
    fn marqueur_illisible_est_conserve() {
        let d = std::env::temp_dir().join(format!("ne-marqueur-illisible-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let f = d.join(format!("{PREFIXE_MARQUEUR}4242-1.txt"));
        std::fs::write(&f, [0xff, 0xfe, 0xfa, b'\t', 0xc3]).unwrap();
        assert_eq!(copies_interrompues_dans(&d, 1, |_, _| false), None);
        assert!(f.exists(), "illisible : gardé");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn nature_lit_un_chemin_local_et_avec_delai_rend_la_main() {
        let d = std::env::temp_dir();
        assert_eq!(nature(&d.to_string_lossy()), (true, false));
        assert_eq!(nature(&d.join(format!("ne-existe-pas-{}", std::process::id())).to_string_lossy()), (false, false));
        assert!(est_dossier(&d.to_string_lossy()));
        assert_eq!(avec_delai(2000, || 7), Some(7));
        // Un travail trop long est abandonné : l'appelant n'attend pas
        let debut = std::time::Instant::now();
        assert_eq!(avec_delai(50, || std::thread::sleep(std::time::Duration::from_millis(600))), None);
        assert!(debut.elapsed() < std::time::Duration::from_millis(400));
    }

    #[test]
    fn volume_bitlocker_verrouille_a_son_message() {
        assert_eq!(message_code(0x8031_0000), Some(MESSAGE_VOLUME_VERROUILLE));
        assert!(!MESSAGE_VOLUME_VERROUILLE.contains("ADMINISTRATEUR"));
    }

    #[test]
    fn fat32_refuse_seulement_au_dessus_de_4_go_et_sur_fat32() {
        assert!(fat32_refuse(LIMITE_FAT32 + 1, "FAT32"));
        assert!(fat32_refuse(10 << 30, "fat32"));
        // FAT12 et FAT16 sont rendus sous le nom « FAT »
        assert!(fat32_refuse(10 << 30, "FAT"));
        // Exactement 4 Go moins un octet : permis
        assert!(!fat32_refuse(LIMITE_FAT32, "FAT32"));
        assert!(!fat32_refuse(10 << 30, "NTFS"));
        assert!(!fat32_refuse(10 << 30, "exFAT"));
        assert!(!fat32_refuse(10 << 30, "ReFS"));
        assert!(!fat32_refuse(10 << 30, ""));
    }

    #[test]
    fn code_223_a_un_message_fat32() {
        assert_eq!(message_code(223), Some("FAT32 : FICHIER > 4 GO"));
    }

    #[test]
    fn code_1460_a_un_message_de_delai() {
        assert!(message_code(1460).is_some_and(|m| m.contains("TROP LENTE")));
    }

    #[test]
    fn plus_gros_fichier_parcourt_les_sous_dossiers() {
        let d = std::env::temp_dir().join(format!("plus-gros-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("a")).unwrap();
        std::fs::write(d.join("petit.bin"), [0u8; 10]).unwrap();
        std::fs::write(d.join("a").join("gros.bin"), [0u8; 300]).unwrap();
        assert_eq!(plus_gros_fichier(&[d.to_string_lossy().into_owned()]), 300);
        assert_eq!(plus_gros_fichier(&[d.join("petit.bin").to_string_lossy().into_owned()]), 10);
        assert_eq!(plus_gros_fichier(&[d.join("absent").to_string_lossy().into_owned()]), 0);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn refus_avant_ne_touche_pas_aux_petits_fichiers_ni_aux_suppressions() {
        let d = std::env::temp_dir().join(format!("refus-avant-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let f = d.join("f.bin");
        std::fs::write(&f, [0u8; 10]).unwrap();
        let e = vec![Element::simple(f.to_string_lossy().into_owned(), Some(d.to_string_lossy().into_owned()))];
        assert_eq!(refus_avant(Genre::Copier, &e), None);
        assert_eq!(refus_avant(Genre::Corbeille, &e), None);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn chemin_trop_long_pour_corbeille_compte_en_unites_utf16() {
        let prefixe = r"C:\d\";
        let de = |n: usize| format!("{prefixe}{}", "a".repeat(n - prefixe.len()));
        assert!(!chemin_trop_long_pour_corbeille(&de(259)), "259 accepté");
        assert!(chemin_trop_long_pour_corbeille(&de(260)), "260 refusé");
        assert!(chemin_trop_long_pour_corbeille(&de(300)));
        // 258 unités ASCII + 1 caractère hors BMP (2 unités) = 260 unités pour 259 caractères
        let hors_bmp = format!("{}😀", "a".repeat(258));
        assert_eq!(hors_bmp.chars().count(), 259);
        assert!(chemin_trop_long_pour_corbeille(&hors_bmp), "hors BMP compté sur 2 unités");
        let sous = format!("{}😀", "a".repeat(257));
        assert!(!chemin_trop_long_pour_corbeille(&sous), "259 unités");
        // Seule la corbeille est concernée
        let e = vec![Element::simple(de(300), Some(r"C:\dst".to_string()))];
        assert_eq!(refus_avant_avec(Genre::Corbeille, &e, |_| None, |_| 0), Some(MESSAGE_CORBEILLE_CHEMIN_LONG));
        assert_eq!(refus_avant_avec(Genre::Copier, &e, |_| None, |_| 0), None);
        assert_eq!(refus_avant_avec(Genre::Deplacer, &e, |_| None, |_| 0), None);
        assert_eq!(refus_avant_avec(Genre::SupprimerDefinitivement, &e, |_| None, |_| 0), None);
    }

    /// Dossier court contenant un fichier long : la descendance la plus longue décide du refus de la corbeille
    #[test]
    fn corbeille_refusee_pour_un_dossier_court_qui_contient_un_fichier_long() {
        let base = std::env::temp_dir().join(format!("sf-desc-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let court = base.join("court");
        std::fs::create_dir_all(&court).unwrap();
        std::fs::write(court.join("a.txt"), b"x").unwrap();
        let c = court.to_string_lossy().into_owned();
        // mesure exacte : dossier + antislash + nom
        assert_eq!(plus_longue_descendance(&c, 10_000), c.encode_utf16().count() + 1 + "a.txt".len());
        assert!(!arbre_trop_long_pour_corbeille(&c), "arbre court accepté");
        assert_eq!(plus_longue_descendance(&base.join("absent").to_string_lossy(), 260), base.join("absent").to_string_lossy().encode_utf16().count());
        // un sous-dossier profond porte le chemin à 260 unités ou plus ; le dossier de départ reste court
        let profond = court.join("p".repeat(120)).join("q".repeat(120)).join("fichier-long.txt");
        std::fs::create_dir_all(profond.parent().unwrap()).unwrap();
        std::fs::write(&profond, b"x").unwrap();
        assert!(!chemin_trop_long_pour_corbeille(&c), "le dossier lui-même est court");
        assert!(arbre_trop_long_pour_corbeille(&c), "la descendance longue est détectée");
        let e = vec![Element::simple(c.clone(), None)];
        assert_eq!(refus_avant_avec(Genre::Corbeille, &e, |_| None, |_| 0), Some(MESSAGE_CORBEILLE_CHEMIN_LONG));
        assert_eq!(refus_avant_avec(Genre::Copier, &e, |_| None, |_| 0), None);
        // l'arrêt anticipé rend au moins le plafond
        assert!(plus_longue_descendance(&c, 100) >= 100);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn le_presse_papiers_n_est_vide_que_s_il_contient_encore_la_coupe() {
        let coupe = vec![r"C:\a\x.txt".to_string(), r"C:\a\y".to_string()];
        let meme = Some((vec![r"c:\a\Y\".to_string(), r"C:\a\x.txt".to_string()], true));
        assert!(contenu_est_la_coupe(meme, &coupe));
        assert!(!contenu_est_la_coupe(Some((coupe.clone(), false)), &coupe), "copié et non coupé");
        assert!(!contenu_est_la_coupe(Some((vec![r"C:\autre.txt".to_string()], true)), &coupe), "autre chose copié entre-temps");
        assert!(!contenu_est_la_coupe(None, &coupe), "texte ou illisible");
        assert!(!contenu_est_la_coupe(Some((coupe.clone(), true)), &[]));
    }

    #[test]
    fn volume_sans_lettre_est_reecrit_par_son_point_de_montage_ou_refuse() {
        let v = r"\\?\Volume{12345678-1234-1234-1234-123456789abc}";
        assert_eq!(decouper_volume(&format!(r"{v}\Windows\a.txt")), Some((format!(r"{v}\").as_str(), r"Windows\a.txt")));
        assert_eq!(decouper_volume(v), Some((v, "")));
        assert_eq!(decouper_volume(r"C:\Windows"), None);
        let montages = vec![r"E:\".to_string()];
        assert_eq!(par_point_de_montage(&format!(r"{v}\Windows\a.txt"), &montages).as_deref(), Some(r"E:\Windows\a.txt"));
        assert_eq!(par_point_de_montage(&format!(r"{v}\"), &montages).as_deref(), Some(r"E:\"));
        assert_eq!(par_point_de_montage(&format!(r"{v}\x"), &[]), None);
        assert_eq!(par_point_de_montage(r"C:\x", &montages), None);
        // Casse du préfixe libre ; racine sans `\` final acceptée, puis complétée pour l'API de volume
        let bas = r"\\?\volume{12345678-1234-1234-1234-123456789abc}";
        assert_eq!(decouper_volume(bas), Some((bas, "")));
        assert_eq!(decouper_volume(r"\\?\VOLUME{ab}\x\y"), Some((r"\\?\VOLUME{ab}\", r"x\y")));
        assert_eq!(decouper_volume(r"\\?\Volum"), None, "trop court");
        assert_eq!(decouper_volume(r"\\?\Volumé{ab}"), None, "pas de panique sur un caractère multi-octets");
        assert_eq!(racine_de_volume(v), format!(r"{v}\"));
        assert_eq!(racine_de_volume(&format!(r"{v}\")), format!(r"{v}\"));
        assert_eq!(par_point_de_montage(bas, &montages).as_deref(), Some(r"E:\"));
        assert_eq!(message_code(0xFFF1), Some(MESSAGE_VOLUME_SANS_LETTRE));
    }

    #[test]
    fn element_refuse_un_volume_sans_montage_avec_un_message_clair() {
        // GUID inexistant : aucun point de montage, donc refus net (jamais d'erreur obscure E_INVALIDARG)
        let r = unsafe { element(r"\\?\Volume{00000000-0000-0000-0000-000000000000}\a.txt") };
        let e = r.err().expect("un volume inconnu est refusé");
        assert_eq!(message_com(&e), MESSAGE_VOLUME_SANS_LETTRE);
    }

    #[test]
    fn refus_avant_n_enumere_la_source_que_pour_du_fat32() {
        use std::cell::Cell;
        let e = vec![Element::simple("C:\\src\\gros".to_string(), Some("E:\\".to_string()))];
        let appels = Cell::new(0);
        let gros = |_: &[String]| {
            appels.set(appels.get() + 1);
            LIMITE_FAT32 + 1
        };
        // NTFS : rien n'est énuméré, pas de refus
        assert_eq!(refus_avant_avec(Genre::Deplacer, &e, |_| Some("NTFS".into()), gros), None);
        assert_eq!(appels.get(), 0);
        // lecture impossible : on ne bloque pas et on n'énumère pas
        assert_eq!(refus_avant_avec(Genre::Copier, &e, |_| None, gros), None);
        assert_eq!(appels.get(), 0);
        // FAT32 : la source est énumérée et le gros fichier refusé
        assert_eq!(refus_avant_avec(Genre::Copier, &e, |_| Some("FAT32".into()), gros), Some(MESSAGE_FAT32));
        assert_eq!(appels.get(), 1);
    }

    #[test]
    fn nom_systeme_fichiers_lit_celui_du_volume_temporaire() {
        let fs = crate::dossier::nom_systeme_fichiers(&std::env::temp_dir().to_string_lossy()).expect("le volume de %TEMP% a un système de fichiers");
        assert!(!fs.is_empty());
    }

    #[test]
    fn nom_valide_refuse_un_point_ou_un_espace_final() {
        // Sous `\\?\` Windows ne retire plus ces caractères : le comportement dépendrait de la longueur du chemin (M6)
        assert!(!nom_valide("fichier."));
        assert!(!nom_valide("fichier "));
        assert!(!nom_valide("a.txt."));
        assert!(nom_valide("fichier.txt"));
        assert!(nom_valide(".gitignore"));
    }

    #[test]
    fn nom_valide_refuse_les_noms_reserves_de_windows() {
        for n in ["CON", "con", "Prn", "AUX", "nul", "COM1", "com9", "COM0", "LPT1", "lpt0", "LPT9", "con.txt", "NUL.tar.gz", "Aux.log", "COM3.txt", "COM¹"] {
            assert!(!nom_valide(n), "{n} est réservé");
        }
        // Un nom qui contient seulement ces lettres, ou un numéro de port hors 0 à 9, reste permis
        for n in ["console", "confiture.txt", "COM10", "LPT", "COM", "auxiliaire", "nulle.txt", "a.con", "my.con.txt", "rapport.pdf"] {
            assert!(nom_valide(n), "{n} est un nom permis");
        }
    }

    #[test]
    fn prefixe_long_laisse_un_chemin_de_peripherique_tel_quel() {
        assert_eq!(avec_prefixe_long(r"\\.\PHYSICALDRIVE0"), r"\\.\PHYSICALDRIVE0");
        assert_eq!(avec_prefixe_long(r"\\.\C:"), r"\\.\C:");
    }

    #[test]
    fn prefixe_long_ajoute_seulement_ou_il_manque() {
        assert_eq!(avec_prefixe_long(r"C:\a\b.txt"), r"\\?\C:\a\b.txt");
        assert_eq!(avec_prefixe_long(r"\\serveur\partage\b.txt"), r"\\?\UNC\serveur\partage\b.txt");
        assert_eq!(avec_prefixe_long(r"\\?\C:\a\b.txt"), r"\\?\C:\a\b.txt");
        assert_eq!(avec_prefixe_long("relatif.txt"), "relatif.txt");
    }

    /// S3-06 : un « couper » sans son effet préféré n'est pas un succès, une copie si
    #[test]
    fn presse_papiers_refuse_un_couper_sans_effet() {
        assert!(presse_papiers_reussi(true, true, true));
        assert!(!presse_papiers_reussi(true, false, true));
        assert!(presse_papiers_reussi(true, false, false));
        assert!(!presse_papiers_reussi(false, true, false));
    }

    /// S3-03 : le préfixe n'est ajouté qu'aux chemins piégés
    #[test]
    fn chemin_sur_prefixe_seulement_les_chemins_pieges() {
        assert_eq!(chemin_sur(r"C:\a\piege "), r"\\?\C:\a\piege ");
        assert_eq!(chemin_sur(r"\\srv\part\dossier."), r"\\?\UNC\srv\part\dossier.");
        assert_eq!(chemin_sur(r"C:\a\b.txt"), r"C:\a\b.txt");
        assert_eq!(chemin_sur(r"C:\a\.."), r"C:\a\..");
    }

    #[test]
    fn prefixe_long_remplace_les_barres_obliques() {
        assert_eq!(avec_prefixe_long("C:/a/b"), r"\\?\C:\a\b");
        assert_eq!(avec_prefixe_long("//srv/part/x"), r"\\?\UNC\srv\part\x");
        assert_eq!(avec_prefixe_long(r"\\?\C:\a/b"), r"\\?\C:\a/b");
    }

    #[test]
    fn nature_voit_un_dossier_a_espace_final_sans_confondre_avec_le_voisin() {
        let base = std::env::temp_dir().join(format!("sf_s3_nature_{}", std::process::id()));
        let piege = format!(r"\\?\{}\x ", base.display());
        std::fs::create_dir_all(&piege).unwrap();
        let chemin = format!(r"{}\x ", base.display());
        assert_eq!(nature(&chemin), (true, false));
        assert!(est_dossier_avant(&chemin, std::time::Instant::now() + std::time::Duration::from_secs(1)));
        // Le voisin sans l'espace n'existe pas : il ne doit pas être pris pour le dossier piégé
        assert_eq!(nature(&format!(r"{}\x", base.display())), (false, false));
        let _ = std::fs::remove_dir_all(format!(r"\\?\{}", base.display()));
    }

    #[test]
    fn chemin_piege_repere_espace_et_point_finaux() {
        assert!(chemin_piege(r"C:\a\piege "));
        assert!(chemin_piege(r"C:\a\point."));
        assert!(chemin_piege(r"C:\dossier \x.txt"));
        assert!(!chemin_piege(r"C:\a\b.txt"));
        assert!(!chemin_piege(r"C:\a\.gitignore"));
        assert!(!chemin_piege(r"C:\a\..\b"));
    }

    #[test]
    fn existe_ne_confond_pas_un_nom_a_espace_final_avec_son_voisin() {
        let d = std::env::temp_dir().join(format!("ne-existe-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let sans = d.join("seul");
        std::fs::write(&sans, "x").unwrap();
        let avec = format!("{} ", sans.display());
        // `seul` existe, pas `seul ` : `Path::exists` répondrait oui aux deux
        assert!(existe(sans.to_str().unwrap()));
        assert!(!existe(&avec), "`seul ` n'existe pas, seul `seul` existe");
        std::fs::write(avec_prefixe_long(&avec), "y").unwrap();
        assert!(existe(&avec));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn deplacer_dossier_par_copie_copie_puis_supprime_et_ne_remplace_rien() {
        let d = std::env::temp_dir().join(format!("ne-par-copie-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let src = d.join("src");
        std::fs::create_dir_all(src.join("sous")).unwrap();
        std::fs::write(src.join("a.txt"), "A").unwrap();
        std::fs::write(src.join("sous").join("b.txt"), "B").unwrap();
        let vers = d.join("vers");
        deplacer_dossier_par_copie(src.to_str().unwrap(), vers.to_str().unwrap()).unwrap();
        assert!(!src.exists(), "l'original est supprimé après la copie entière");
        assert_eq!(std::fs::read_to_string(vers.join("a.txt")).unwrap(), "A");
        assert_eq!(std::fs::read_to_string(vers.join("sous").join("b.txt")).unwrap(), "B");
        // Cible déjà là : erreur, et ni la cible ni la source ne sont touchées
        std::fs::create_dir_all(&src).unwrap();
        std::fs::write(src.join("c.txt"), "C").unwrap();
        let e = deplacer_dossier_par_copie(src.to_str().unwrap(), vers.to_str().unwrap()).unwrap_err();
        assert_eq!(e.kind(), std::io::ErrorKind::AlreadyExists);
        assert!(src.join("c.txt").exists() && vers.join("a.txt").exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    /// QFIO5-a : le repli garde dates, attributs et flux alternatifs, et ne supprime l'original qu'après avoir vérifié
    #[test]
    fn deplacer_dossier_par_copie_garde_dates_attributs_et_flux() {
        use std::os::windows::fs::MetadataExt;
        let d = std::env::temp_dir().join(format!("ne-par-copie-meta-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let src = d.join("src");
        std::fs::create_dir_all(&src).unwrap();
        let f = src.join("a.txt");
        std::fs::write(&f, "contenu").unwrap();
        // Flux alternatif (comme `:Zone.Identifier`) : le volume de %TEMP% est NTFS ; sinon l'essai est sans objet
        let flux_ok = std::fs::write(format!("{}:Zone.Identifier", f.to_string_lossy()), "[ZoneTransfer]\r\nZoneId=3").is_ok();
        let vieux = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_500_000_000);
        std::fs::File::options().write(true).open(&f).unwrap().set_modified(vieux).unwrap();
        // Caché + archive
        let w = windows::core::HSTRING::from(f.to_string_lossy().as_ref());
        unsafe { windows::Win32::Storage::FileSystem::SetFileAttributesW(&w, windows::Win32::Storage::FileSystem::FILE_FLAGS_AND_ATTRIBUTES(0x2 | 0x20)).unwrap() };
        let vers = d.join("vers");
        deplacer_dossier_par_copie(src.to_str().unwrap(), vers.to_str().unwrap()).unwrap();
        assert!(!src.exists());
        let m = std::fs::metadata(vers.join("a.txt")).unwrap();
        assert_eq!(m.modified().unwrap(), vieux, "date de modification gardée");
        assert_eq!(m.file_attributes() & 0x2, 0x2, "attribut caché gardé");
        if flux_ok {
            let flux = std::fs::read_to_string(format!("{}:Zone.Identifier", vers.join("a.txt").to_string_lossy())).unwrap();
            assert!(flux.contains("ZoneId=3"), "flux alternatif copié");
        }
        let _ = std::fs::remove_dir_all(&d);
    }

    /// QFIO5-a : deux arbres qui diffèrent ne sont pas pris pour identiques (l'original resterait alors en place)
    #[test]
    fn inventaire_voit_une_taille_ou_un_element_different() {
        let d = std::env::temp_dir().join(format!("ne-inventaire-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let (a, b) = (d.join("a"), d.join("b"));
        for r in [&a, &b] {
            std::fs::create_dir_all(r.join("sous")).unwrap();
            std::fs::write(r.join("sous").join("x.bin"), [1u8; 10]).unwrap();
        }
        let (mut ia, mut ib) = (Inventaire::new(), Inventaire::new());
        inventaire(&a, &a, &mut ia).unwrap();
        inventaire(&b, &b, &mut ib).unwrap();
        assert_eq!(ia, ib);
        std::fs::write(b.join("sous").join("x.bin"), [1u8; 9]).unwrap();
        let mut ib = Inventaire::new();
        inventaire(&b, &b, &mut ib).unwrap();
        assert_ne!(ia, ib, "taille différente");
        std::fs::write(b.join("sous").join("x.bin"), [1u8; 10]).unwrap();
        std::fs::write(b.join("en_plus.txt"), "?").unwrap();
        let mut ib = Inventaire::new();
        inventaire(&b, &b, &mut ib).unwrap();
        assert_ne!(ia, ib, "élément en plus");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// QRC1-a : un fichier à la bonne taille mais dont la fin est vide (copie coupée) est suspect ; un identique non
    #[test]
    fn copie_suspecte_voit_une_fin_vide_et_un_dossier_incomplet() {
        let d = std::env::temp_dir().join(format!("ne-suspecte-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let contenu: Vec<u8> = (0..300_000u32).map(|i| (i % 251) as u8 + 1).collect();
        let (o, bon, coupe) = (d.join("o.bin"), d.join("bon.bin"), d.join("coupe.bin"));
        std::fs::write(&o, &contenu).unwrap();
        std::fs::write(&bon, &contenu).unwrap();
        // Comme le Shell préalloué : taille finale, début écrit, reste à zéro
        let mut partiel = vec![0u8; contenu.len()];
        partiel[..100_000].copy_from_slice(&contenu[..100_000]);
        std::fs::write(&coupe, &partiel).unwrap();
        assert!(!copie_suspecte(&o, &bon, false));
        assert!(copie_suspecte(&o, &coupe, false));
        assert!(!copie_suspecte(&o, &d.join("absent.bin"), false), "rien d'écrit : pas suspect");
        // Dossier : un fichier manquant dans la copie n'est vu qu'en mode profond
        let (do_, dd) = (d.join("do"), d.join("dd"));
        std::fs::create_dir_all(&do_).unwrap();
        std::fs::create_dir_all(&dd).unwrap();
        std::fs::write(do_.join("a"), "A").unwrap();
        assert!(copie_suspecte(&do_, &dd, true));
        assert!(!copie_suspecte(&do_, &dd, false));
        // Bilan d'une copie finie : seul le fichier coupé est nommé
        let r = vec![(o.to_string_lossy().into_owned(), Some(bon.to_string_lossy().into_owned())), (o.to_string_lossy().into_owned(), Some(coupe.to_string_lossy().into_owned()))];
        assert_eq!(copies_differentes(&r), vec!["COUPE.BIN".to_string()]);
        let _ = std::fs::remove_dir_all(&d);
    }

    /// QRC1-a : marqueur d'une copie en cours, contrôlé au démarrage seulement si son processus est mort, puis effacé
    #[test]
    fn marqueur_de_copie_controle_au_demarrage() {
        let d = std::env::temp_dir().join(format!("ne-marqueur-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let (dossier, vers) = (d.join("m"), d.join("vers"));
        std::fs::create_dir_all(&vers).unwrap();
        let contenu: Vec<u8> = (0..200_000u32).map(|i| (i % 250) as u8 + 1).collect();
        let origine = d.join("gros.bin");
        std::fs::write(&origine, &contenu).unwrap();
        // Destination « préallouée » : bonne taille, contenu à zéro
        std::fs::write(vers.join("gros.bin"), vec![0u8; contenu.len()]).unwrap();
        let e = Element::simple(origine.to_string_lossy().into_owned(), Some(vers.to_string_lossy().into_owned()));
        let m = noter_copie_en_cours(&dossier, 4242, 7, Genre::Copier, std::slice::from_ref(&e)).expect("marqueur écrit");
        assert!(noter_copie_en_cours(&dossier, 4242, 8, Genre::Corbeille, &[e]).is_none(), "pas de marqueur pour une suppression");
        // Processus encore vivant (ou le nôtre) : on n'y touche pas
        assert_eq!(copies_interrompues_dans(&dossier, 1, |_, _| true), None);
        assert_eq!(copies_interrompues_dans(&dossier, 4242, |_, _| false), None);
        assert!(m.exists());
        // Le marqueur porte l'heure de création du processus qui l'a écrit (celui des tests, bien vivant)
        let texte = std::fs::read_to_string(&m).unwrap();
        assert!(creation_notee(&texte).is_some(), "{texte}");
        // Processus mort : destination suspecte signalée, marqueur effacé
        // (limite S1-20 : seules les extrémités sont comparées ; ici la destination à zéro les rend différentes)
        let alerte = copies_interrompues_dans(&dossier, 1, |_, _| false).expect("alerte");
        assert!(alerte.contains("COPIE INTERROMPUE") && alerte.contains("GROS.BIN"), "{alerte}");
        assert!(!m.exists());
        assert_eq!(copies_interrompues_dans(&dossier, 1, |_, _| false), None);
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Dossier de travail et copie « préallouée » (bonne taille, zéros) prête à être contrôlée : (racine, marqueurs, élément)
    fn copie_coupee(nom: &str) -> (std::path::PathBuf, std::path::PathBuf, Element) {
        let d = std::env::temp_dir().join(format!("ne-marqueur-{nom}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let (dossier, vers) = (d.join("m"), d.join("vers"));
        std::fs::create_dir_all(&vers).unwrap();
        let origine = d.join("gros.bin");
        std::fs::write(&origine, vec![7u8; 100_000]).unwrap();
        std::fs::write(vers.join("gros.bin"), vec![0u8; 100_000]).unwrap();
        let e = Element::simple(origine.to_string_lossy().into_owned(), Some(vers.to_string_lossy().into_owned()));
        (d, dossier, e)
    }

    /// S1-18 : un pid réutilisé (vivant, mais d'une autre heure de création) n'est pas le propriétaire du marqueur
    #[test]
    fn pid_reutilise_ne_protege_pas_le_marqueur() {
        let (d, dossier, e) = copie_coupee("pid");
        let m = noter_copie_en_cours(&dossier, 4242, 1, Genre::Copier, std::slice::from_ref(&e)).unwrap();
        let notee = creation_notee(&std::fs::read_to_string(&m).unwrap()).expect("heure notée");
        // Même heure de création : le propriétaire est bien là, le marqueur reste
        assert_eq!(copies_interrompues_dans(&dossier, 1, |_, c| c == Some(notee)), None);
        assert!(m.exists());
        // Autre heure de création pour ce pid : traité comme interrompu
        let alerte = copies_interrompues_dans(&dossier, 1, |_, c| c.is_some_and(|c| c + 1 == notee)).expect("alerte");
        assert!(alerte.contains("GROS.BIN"), "{alerte}");
        assert!(!m.exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    /// S1-18 : un marqueur de plus de 7 jours est traité comme interrompu même si son pid « vit » ; un récent reste
    #[test]
    fn marqueur_orphelin_de_plus_de_sept_jours() {
        let (d, dossier, e) = copie_coupee("age");
        let m = noter_copie_en_cours(&dossier, 4242, 1, Genre::Copier, std::slice::from_ref(&e)).unwrap();
        assert!(!marqueur_trop_vieux(&m));
        assert_eq!(copies_interrompues_dans(&dossier, 1, |_, _| true), None);
        assert!(m.exists(), "récent et propriétaire vivant : on n'y touche pas");
        let vieux = std::time::SystemTime::now() - AGE_ORPHELIN_MAX - std::time::Duration::from_secs(3600);
        std::fs::OpenOptions::new().write(true).open(&m).unwrap().set_modified(vieux).unwrap();
        assert!(marqueur_trop_vieux(&m));
        assert!(copies_interrompues_dans(&dossier, 1, |_, _| true).is_some());
        assert!(!m.exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    /// S1-19 : un marqueur coupé (dernière ligne sans saut de ligne, ligne sans tabulation, fichier vide) est effacé, et seules
    /// les lignes complètes sont contrôlées ; un ancien marqueur (sans en-tête, sans saut de ligne final) reste lisible
    #[test]
    fn marqueur_tronque_efface_et_ancien_format_lu() {
        let (d, dossier, e) = copie_coupee("tronque");
        std::fs::create_dir_all(&dossier).unwrap();
        let (o, v) = (e.source.clone(), destination_attendue(&e).unwrap());
        // Nouveau format coupé au milieu de la 2e ligne : la 1re (complète) est contrôlée, la 2e écartée
        let f = dossier.join(format!("{PREFIXE_MARQUEUR}4242-1.txt"));
        std::fs::write(&f, format!("#processus 123\r\n{o}\t{v}\r\n{o}\tC:\\par")).unwrap();
        let alerte = copies_interrompues_dans(&dossier, 1, |_, _| false).expect("la ligne complète est suspecte");
        assert!(alerte.contains("1 FICHIER "), "{alerte}");
        assert!(!f.exists(), "marqueur coupé effacé");
        // Vide, ou sans aucune tabulation : effacé sans alerte
        std::fs::write(&f, "").unwrap();
        assert_eq!(copies_interrompues_dans(&dossier, 1, |_, _| false), None);
        assert!(!f.exists());
        std::fs::write(&f, "n'importe quoi").unwrap();
        assert_eq!(copies_interrompues_dans(&dossier, 1, |_, _| false), None);
        assert!(!f.exists());
        // Ancien format : une ligne, pas d'en-tête, pas de saut de ligne final
        std::fs::write(&f, format!("{o}\t{v}")).unwrap();
        assert!(copies_interrompues_dans(&dossier, 1, |_, _| false).is_some());
        assert!(!f.exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn lignes_de_marqueur_verdicts() {
        assert_eq!(lignes_de_marqueur("a\tb\r\nc\td\r\n", true), (vec!["a\tb", "c\td"], false));
        assert_eq!(lignes_de_marqueur("a\tb\nc\td", true), (vec!["a\tb"], true), "pas de saut de ligne final : coupé");
        assert_eq!(lignes_de_marqueur("a\tb\nc\td", false), (vec!["a\tb", "c\td"], false), "ancien format : final non exigé");
        assert_eq!(lignes_de_marqueur("#processus 5\r\na\tb", false), (vec![], true), "avec en-tête, le final est exigé");
        assert_eq!(lignes_de_marqueur("", false).1, true);
    }

    /// Déplacer écrit aussi un marqueur, contrôlé de la même façon (QRC1-a) ; un dossier dont un fichier manque est suspect
    #[test]
    fn marqueur_de_deplacement_et_de_dossier() {
        let d = std::env::temp_dir().join(format!("ne-marqueur-dep-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let (dossier, vers, src) = (d.join("m"), d.join("vers"), d.join("dossier"));
        std::fs::create_dir_all(&vers).unwrap();
        std::fs::create_dir_all(vers.join("dossier")).unwrap();
        std::fs::create_dir_all(&src).unwrap();
        std::fs::write(src.join("a"), "A").unwrap();
        std::fs::write(src.join("b"), "B").unwrap();
        std::fs::write(vers.join("dossier").join("a"), "A").unwrap(); // « b » n'est pas arrivé
        let e = Element::simple(src.to_string_lossy().into_owned(), Some(vers.to_string_lossy().into_owned()));
        let m = noter_copie_en_cours(&dossier, 4242, 1, Genre::Deplacer, std::slice::from_ref(&e)).expect("marqueur de déplacement");
        let alerte = copies_interrompues_dans(&dossier, 1, |_, _| false).expect("dossier incomplet signalé");
        assert!(alerte.contains("DOSSIER"), "{alerte}");
        assert!(!m.exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn deplacer_entre_volumes_refuse_aussi_le_remplacement() {
        let d = std::env::temp_dir().join(format!("ne-entre-vol-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let (a, b) = (d.join("a.txt"), d.join("b.txt"));
        std::fs::write(&a, "a").unwrap();
        std::fs::write(&b, "b").unwrap();
        assert!(deplacer_entre_volumes(a.to_str().unwrap(), b.to_str().unwrap()).is_err());
        assert_eq!(std::fs::read_to_string(&b).unwrap(), "b");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn deplacer_sans_ecraser_refuse_le_remplacement() {
        let d = std::env::temp_dir().join(format!("ne-deplacer-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let (a, b) = (d.join("a.txt"), d.join("b.txt"));
        std::fs::write(&a, "a").unwrap();
        std::fs::write(&b, "b").unwrap();
        let e = deplacer_sans_ecraser(a.to_str().unwrap(), b.to_str().unwrap()).unwrap_err();
        assert_eq!(e.kind(), std::io::ErrorKind::AlreadyExists);
        assert_eq!(std::fs::read_to_string(&b).unwrap(), "b");
        // Changement de casse seul : permis
        deplacer_sans_ecraser(a.to_str().unwrap(), d.join("A.txt").to_str().unwrap()).unwrap();
        let _ = std::fs::remove_dir_all(&d);
    }
}

#[cfg(test)]
mod matrice_tests;
