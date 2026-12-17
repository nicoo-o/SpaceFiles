// Les dix fonctions de WinHTTP dont `ffmpeg.rs` a besoin, chargées à la première utilisation (`LoadLibraryExW` dans System32),
// sur le modèle de `audio_dll.rs`. Les liaisons du crate `windows` mettraient `winhttp.dll` dans les imports de l'exe : chargée à
// chaque lancement, résident compris (budget de 16 Mo), pour un téléchargement fait une fois. Mêmes noms et mêmes rôles que dans
// le crate (constantes et types viennent toujours de lui) ; une DLL ou une fonction absente donne une erreur, jamais une panique.

use std::ffi::c_void;
use windows::core::{Error, Result, HSTRING, PCSTR, PCWSTR};
use windows::Win32::Foundation::{BOOL, E_NOTIMPL};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32};

/// Adresse de la fonction `nom` (terminé par un zéro) de `winhttp.dll` ; la DLL reste chargée
fn adresse(nom: &'static [u8]) -> Result<unsafe extern "system" fn() -> isize> {
    // SAFETY: nom de DLL en UTF-16 terminé par `HSTRING`, nom de fonction terminé par un zéro
    unsafe {
        // La DLL n'est jamais libérée : les pointeurs de fonction qu'on en tire restent valides jusqu'à la fin du processus
        let module = LoadLibraryExW(&HSTRING::from("winhttp.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32)?;
        GetProcAddress(module, PCSTR(nom.as_ptr())).ok_or_else(|| Error::from(E_NOTIMPL))
    }
}

/// Transforme l'adresse en pointeur de fonction du type donné (signature reprise du crate `windows` 0.58)
// SAFETY (chaque emploi) : le type `$t` est la signature documentée de la fonction `$nom`, avec la même convention d'appel
// `system` ; un pointeur de fonction a la taille de celui rendu par `GetProcAddress`
macro_rules! fonction {
    ($nom:literal, $t:ty) => {
        std::mem::transmute::<unsafe extern "system" fn() -> isize, $t>(adresse(concat!($nom, "\0").as_bytes())?)
    };
}

/// Poignée rendue par WinHTTP : nulle = échec, expliqué par `GetLastError`
fn poignee(h: *mut c_void) -> Result<*mut c_void> {
    if h.is_null() {
        Err(Error::from_win32())
    } else {
        Ok(h)
    }
}

/// # Safety
/// Les chaînes vivent pendant l'appel ; la poignée rendue se ferme une fois par `WinHttpCloseHandle`.
#[allow(non_snake_case)]
pub unsafe fn WinHttpOpen(agent: &HSTRING, acces: u32) -> Result<*mut c_void> {
    type F = unsafe extern "system" fn(PCWSTR, u32, PCWSTR, PCWSTR, u32) -> *mut c_void;
    // SAFETY: `agent` terminé par un zéro et vivant pendant l'appel ; proxy et exceptions nuls (permis), session synchrone
    poignee(fonction!("WinHttpOpen", F)(PCWSTR(agent.as_ptr()), acces, PCWSTR::null(), PCWSTR::null(), 0))
}

/// # Safety
/// `h` est une poignée de session ouverte.
#[allow(non_snake_case)]
pub unsafe fn WinHttpSetTimeouts(h: *mut c_void, resolution: i32, connexion: i32, envoi: i32, reception: i32) -> Result<()> {
    // SAFETY: arguments passés par valeur
    fonction!("WinHttpSetTimeouts", unsafe extern "system" fn(*mut c_void, i32, i32, i32, i32) -> BOOL)(h, resolution, connexion, envoi, reception).ok()
}

/// # Safety
/// `session` est ouverte et le reste tant que la connexion existe.
#[allow(non_snake_case)]
pub unsafe fn WinHttpConnect(session: *mut c_void, hote: &HSTRING, port: u16) -> Result<*mut c_void> {
    type F = unsafe extern "system" fn(*mut c_void, PCWSTR, u16, u32) -> *mut c_void;
    // SAFETY: `hote` terminé par un zéro et vivant pendant l'appel ; argument réservé nul
    poignee(fonction!("WinHttpConnect", F)(session, PCWSTR(hote.as_ptr()), port, 0))
}

/// # Safety
/// `connexion` est ouverte et le reste tant que la requête existe.
#[allow(non_snake_case)]
pub unsafe fn WinHttpOpenRequest(connexion: *mut c_void, verbe: &HSTRING, chemin: &HSTRING, drapeaux: u32) -> Result<*mut c_void> {
    type F = unsafe extern "system" fn(*mut c_void, PCWSTR, PCWSTR, PCWSTR, PCWSTR, *const PCWSTR, u32) -> *mut c_void;
    // SAFETY: chaînes vivantes pendant l'appel ; version, origine et types acceptés nuls (permis)
    poignee(fonction!("WinHttpOpenRequest", F)(connexion, PCWSTR(verbe.as_ptr()), PCWSTR(chemin.as_ptr()), PCWSTR::null(), PCWSTR::null(), std::ptr::null(), drapeaux))
}

/// # Safety
/// `h` est une poignée ouverte et `valeur` a le format attendu par `option`.
#[allow(non_snake_case)]
pub unsafe fn WinHttpSetOption(h: *mut c_void, option: u32, valeur: &[u8]) -> Result<()> {
    type F = unsafe extern "system" fn(*mut c_void, u32, *const c_void, u32) -> BOOL;
    // SAFETY: tampon valide pour la longueur annoncée, copié par WinHTTP pendant l'appel
    fonction!("WinHttpSetOption", F)(h, option, valeur.as_ptr().cast(), valeur.len() as u32).ok()
}

/// # Safety
/// `requete` est une requête ouverte.
#[allow(non_snake_case)]
pub unsafe fn WinHttpSendRequest(requete: *mut c_void) -> Result<()> {
    type F = unsafe extern "system" fn(*mut c_void, PCWSTR, u32, *const c_void, u32, u32, usize) -> BOOL;
    // SAFETY: ni en-têtes ni corps (pointeurs nuls, longueurs nulles), pas de contexte
    fonction!("WinHttpSendRequest", F)(requete, PCWSTR::null(), 0, std::ptr::null(), 0, 0, 0).ok()
}

/// # Safety
/// `requete` a été envoyée.
#[allow(non_snake_case)]
pub unsafe fn WinHttpReceiveResponse(requete: *mut c_void) -> Result<()> {
    // SAFETY: argument réservé nul
    fonction!("WinHttpReceiveResponse", unsafe extern "system" fn(*mut c_void, *mut c_void) -> BOOL)(requete, std::ptr::null_mut()).ok()
}

/// En-tête numérique de la réponse (code HTTP)
///
/// # Safety
/// La réponse de `requete` a été reçue et `niveau` demande un nombre (`WINHTTP_QUERY_FLAG_NUMBER`).
#[allow(non_snake_case)]
pub unsafe fn WinHttpQueryNombre(requete: *mut c_void, niveau: u32) -> Result<u32> {
    type F = unsafe extern "system" fn(*mut c_void, u32, PCWSTR, *mut c_void, *mut u32, *mut u32) -> BOOL;
    let (mut valeur, mut longueur) = (0u32, 4u32);
    // SAFETY: `valeur` et `longueur` locaux, la longueur annoncée est celle de `valeur` ; nom et rang nuls (permis)
    fonction!("WinHttpQueryHeaders", F)(requete, niveau, PCWSTR::null(), (&mut valeur as *mut u32).cast(), &mut longueur, std::ptr::null_mut()).ok()?;
    Ok(valeur)
}

/// Octets lus dans `tampon` ; 0 : fin de la réponse
///
/// # Safety
/// La réponse de `requete` a été reçue.
#[allow(non_snake_case)]
pub unsafe fn WinHttpReadData(requete: *mut c_void, tampon: &mut [u8]) -> Result<usize> {
    type F = unsafe extern "system" fn(*mut c_void, *mut c_void, u32, *mut u32) -> BOOL;
    let mut lus = 0u32;
    // SAFETY: `tampon` valide en écriture pour la longueur annoncée ; `lus` local
    fonction!("WinHttpReadData", F)(requete, tampon.as_mut_ptr().cast(), tampon.len() as u32, &mut lus).ok()?;
    Ok(lus as usize)
}

/// # Safety
/// `h` est une poignée rendue par WinHTTP, pas encore fermée.
#[allow(non_snake_case)]
pub unsafe fn WinHttpCloseHandle(h: *mut c_void) -> Result<()> {
    // SAFETY: poignée passée par valeur
    fonction!("WinHttpCloseHandle", unsafe extern "system" fn(*mut c_void) -> BOOL)(h).ok()
}
