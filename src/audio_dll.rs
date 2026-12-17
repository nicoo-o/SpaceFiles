// Les huit fonctions de Media Foundation dont `audio.rs` a besoin, chargées à la première utilisation (`LoadLibraryExW` dans
// System32). Les liaisons du crate `windows` mettraient `mf.dll`, `mfplat.dll` et `mfreadwrite.dll` dans les imports de l'exe :
// chargées à chaque lancement, résident compris (budget de 16 Mo), et l'app ne démarrerait pas sur un Windows « N » qui ne les a pas.
// Mêmes noms et mêmes rôles que dans le crate ; une DLL ou une fonction absente donne une erreur, jamais une panique.

use std::ffi::c_void;
use windows::core::{Error, Interface, Result, GUID, HRESULT, HSTRING, PCSTR, PCWSTR};
use windows::Win32::Foundation::E_NOTIMPL;
use windows::Win32::Media::MediaFoundation::{IMFActivate, IMFAttributes, IMFCollection, IMFMediaType, IMFSinkWriter, IMFSourceReader, MFT_ENUM_FLAG, MFT_REGISTER_TYPE_INFO};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32};

/// Adresse de la fonction `nom` (terminé par un zéro) de la DLL système `dll` ; la DLL reste chargée
fn adresse(dll: &str, nom: &'static [u8]) -> Result<unsafe extern "system" fn() -> isize> {
    // SAFETY: nom de DLL en UTF-16 terminé par `HSTRING`, nom de fonction terminé par un zéro
    unsafe {
        // La DLL n'est jamais libérée : les pointeurs de fonction qu'on en tire restent valides jusqu'à la fin du processus
        let module = LoadLibraryExW(&HSTRING::from(dll), None, LOAD_LIBRARY_SEARCH_SYSTEM32)?;
        GetProcAddress(module, PCSTR(nom.as_ptr())).ok_or_else(|| Error::from(E_NOTIMPL))
    }
}

/// Transforme l'adresse en pointeur de fonction du type donné (signature reprise du crate `windows` 0.58)
// SAFETY (chaque emploi) : le type `$t` est la signature documentée de la fonction `$nom`, avec la même convention d'appel
// `system` ; un pointeur de fonction a la taille de celui rendu par `GetProcAddress`
macro_rules! fonction {
    ($dll:literal, $nom:literal, $t:ty) => {
        std::mem::transmute::<unsafe extern "system" fn() -> isize, $t>(adresse($dll, concat!($nom, "\0").as_bytes())?)
    };
}

/// Interface rendue dans un pointeur de sortie
///
/// # Safety
/// Si `r` est un succès, `p` doit être nul ou porter une référence possédée de l'interface `T`.
unsafe fn interface<T: Interface>(p: *mut c_void, r: HRESULT) -> Result<T> {
    r.ok()?;
    if p.is_null() {
        return Err(Error::from(E_NOTIMPL));
    }
    // SAFETY: succès et pointeur non nul : une référence de l'interface demandée nous est donnée
    Ok(T::from_raw(p))
}

/// # Safety
/// Tout succès doit être apparié à un `MFShutdown` (voir `audio::GardeMf`).
#[allow(non_snake_case)]
pub unsafe fn MFStartup(version: u32, drapeaux: u32) -> Result<()> {
    // SAFETY: arguments passés par valeur, aucun pointeur
    fonction!("mfplat.dll", "MFStartup", unsafe extern "system" fn(u32, u32) -> HRESULT)(version, drapeaux).ok()
}

/// # Safety
/// Un appel par `MFStartup` réussi, après la libération des objets Media Foundation du fil.
#[allow(non_snake_case)]
pub unsafe fn MFShutdown() -> Result<()> {
    // SAFETY: sans argument
    fonction!("mfplat.dll", "MFShutdown", unsafe extern "system" fn() -> HRESULT)().ok()
}

/// # Safety
/// Media Foundation doit être démarré.
#[allow(non_snake_case)]
pub unsafe fn MFCreateMediaType() -> Result<IMFMediaType> {
    let mut p = std::ptr::null_mut();
    // SAFETY: `p` est un pointeur de sortie local ; `interface` vérifie le succès avant de le prendre
    let r = fonction!("mfplat.dll", "MFCreateMediaType", unsafe extern "system" fn(*mut *mut c_void) -> HRESULT)(&mut p);
    interface(p, r)
}

/// # Safety
/// Media Foundation doit être démarré.
#[allow(non_snake_case)]
pub unsafe fn MFCreateAttributes(taille: u32) -> Result<IMFAttributes> {
    let mut p = std::ptr::null_mut();
    // SAFETY: `p` est un pointeur de sortie local ; `interface` vérifie le succès avant de le prendre
    let r = fonction!("mfplat.dll", "MFCreateAttributes", unsafe extern "system" fn(*mut *mut c_void, u32) -> HRESULT)(&mut p, taille);
    interface(p, r)
}

/// Le bloc rendu dans `liste` se libère par `CoTaskMemFree`, après chacune de ses `n` interfaces
///
/// # Safety
/// Media Foundation démarré ; l'appelant devient propriétaire du bloc et des interfaces et doit les libérer (`audio::liberer`).
#[allow(non_snake_case)]
pub unsafe fn MFTEnumEx(categorie: GUID, drapeaux: MFT_ENUM_FLAG, sortie: &MFT_REGISTER_TYPE_INFO, liste: &mut *mut Option<IMFActivate>, n: &mut u32) -> Result<()> {
    type F = unsafe extern "system" fn(GUID, u32, *const MFT_REGISTER_TYPE_INFO, *const MFT_REGISTER_TYPE_INFO, *mut *mut Option<IMFActivate>, *mut u32) -> HRESULT;
    // SAFETY: type d'entrée nul (permis), `sortie`, `liste` et `n` sont des références valides pendant tout l'appel
    fonction!("mfplat.dll", "MFTEnumEx", F)(categorie, drapeaux.0 as u32, std::ptr::null(), sortie, liste, n).ok()
}

/// # Safety
/// Media Foundation doit être démarré.
#[allow(non_snake_case)]
pub unsafe fn MFTranscodeGetAudioOutputAvailableTypes(sous_type: &GUID, drapeaux: u32) -> Result<IMFCollection> {
    type F = unsafe extern "system" fn(*const GUID, u32, *mut c_void, *mut *mut c_void) -> HRESULT;
    let mut p = std::ptr::null_mut();
    // SAFETY: `sous_type` vit pendant l'appel, attributs de configuration nuls (permis), `p` pointeur de sortie local
    let r = fonction!("mf.dll", "MFTranscodeGetAudioOutputAvailableTypes", F)(sous_type, drapeaux, std::ptr::null_mut(), &mut p);
    interface(p, r)
}

/// # Safety
/// Media Foundation doit être démarré, et le rester tant que le lecteur existe.
#[allow(non_snake_case)]
pub unsafe fn MFCreateSourceReaderFromURL(chemin: &HSTRING) -> Result<IMFSourceReader> {
    type F = unsafe extern "system" fn(PCWSTR, *mut c_void, *mut *mut c_void) -> HRESULT;
    let mut p = std::ptr::null_mut();
    // SAFETY: `HSTRING` terminé par un zéro et vivant pendant l'appel, attributs nuls (permis), `p` pointeur de sortie local
    let r = fonction!("mfreadwrite.dll", "MFCreateSourceReaderFromURL", F)(PCWSTR(chemin.as_ptr()), std::ptr::null_mut(), &mut p);
    interface(p, r)
}

/// # Safety
/// Media Foundation doit être démarré, et le rester tant que l'écrivain existe.
#[allow(non_snake_case)]
pub unsafe fn MFCreateSinkWriterFromURL(chemin: &HSTRING, attributs: &IMFAttributes) -> Result<IMFSinkWriter> {
    type F = unsafe extern "system" fn(PCWSTR, *mut c_void, *mut c_void, *mut *mut c_void) -> HRESULT;
    let mut p = std::ptr::null_mut();
    // SAFETY: chaîne et attributs vivants pendant l'appel (`as_raw` n'en cède pas la référence), flux d'octets nul (permis)
    let r = fonction!("mfreadwrite.dll", "MFCreateSinkWriterFromURL", F)(PCWSTR(chemin.as_ptr()), std::ptr::null_mut(), attributs.as_raw(), &mut p);
    interface(p, r)
}
