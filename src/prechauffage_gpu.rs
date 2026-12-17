// Préchauffage du pilote graphique au lancement (étape O1, docs/mesures/o1-2026-12-10.md). Mesure : la création de la cible
// Direct2D de la fenêtre (`CreateHwndRenderTarget`, au premier WM_PAINT) prenait ~200 ms à chaud, presque tout dans le chargement
// et l'initialisation du pilote graphique (périphérique Direct3D). Un fil crée un périphérique Direct3D 11 jetable dès l'entrée de
// `main`, pendant que la fenêtre se prépare : quand le fil d'interface crée sa cible, le pilote est déjà chargé.
// Le périphérique est gardé jusqu'à la première image présentée (sinon le pilote pourrait se décharger avant), puis libéré ; le fil
// s'arrête alors (au plus tard après `ATTENTE_MAX`). Rien n'est dessiné avec ce périphérique.
// d3d11.dll est chargée à la demande depuis System32 (pas d'import statique : rien de plus à charger avant `main`).

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Sender};
use std::sync::Mutex;
use std::time::Duration;

use windows::core::{s, w, IUnknown, Interface, HRESULT};
use windows::Win32::Foundation::{FreeLibrary, HMODULE};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32};

/// Au-delà, le périphérique est libéré même sans première image (fenêtre jamais dessinée, création échouée)
const ATTENTE_MAX: Duration = Duration::from_secs(10);
/// `D3D_DRIVER_TYPE_HARDWARE`
const PILOTE_MATERIEL: i32 = 1;
/// `D3D11_CREATE_DEVICE_BGRA_SUPPORT` : le même genre de périphérique que celui que Direct2D demande
const BGRA: u32 = 0x20;
/// `D3D11_SDK_VERSION`
const VERSION_SDK: u32 = 7;

type D3D11CreateDevice = unsafe extern "system" fn(
    *mut c_void,
    i32,
    HMODULE,
    u32,
    *const i32,
    u32,
    u32,
    *mut *mut c_void,
    *mut i32,
    *mut *mut c_void,
) -> HRESULT;

/// Fin demandée par la première image (l'émetteur lâché réveille le fil)
static FIN: Mutex<Option<Sender<()>>> = Mutex::new(None);
/// Vrai tant qu'un préchauffage attend sa fin : évite le verrou à chaque image une fois la première passée
static EN_COURS: AtomicBool = AtomicBool::new(false);

/// Lance le préchauffage dans un fil (une fois par processus, fenêtre principale seulement)
pub fn lancer() {
    let (tx, rx) = channel::<()>();
    if let Ok(mut f) = FIN.lock() {
        if f.is_some() {
            return;
        }
        *f = Some(tx);
    }
    EN_COURS.store(true, Ordering::Release);
    let lance = std::thread::Builder::new().name("prechauffage-gpu".into()).spawn(move || {
        // SAFETY : d3d11.dll est une DLL système chargée par chemin System32 ; la fonction obtenue a la signature documentée de
        // `D3D11CreateDevice` ; les sorties sont des pointeurs locaux valides pendant l'appel ; chaque interface rendue est prise
        // en propriété par `IUnknown::from_raw` (libérée à sa sortie de portée), avant `FreeLibrary`, qui ne fait que rendre la
        // référence prise ici par `LoadLibraryExW` (Direct2D garde la sienne).
        unsafe {
            let Ok(dll) = LoadLibraryExW(w!("d3d11.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32) else { return };
            if let Some(f) = GetProcAddress(dll, s!("D3D11CreateDevice")) {
                let creer: D3D11CreateDevice = std::mem::transmute(f);
                let (mut peripherique, mut contexte, mut niveau) = (std::ptr::null_mut(), std::ptr::null_mut(), 0i32);
                let hr = creer(std::ptr::null_mut(), PILOTE_MATERIEL, HMODULE::default(), BGRA, std::ptr::null(), 0, VERSION_SDK, &mut peripherique, &mut niveau, &mut contexte);
                crate::chrono_demarrage::reperer(if hr.is_ok() { "gpu_pret" } else { "gpu_echec" });
                let garde = (
                    (!peripherique.is_null()).then(|| IUnknown::from_raw(peripherique)),
                    (!contexte.is_null()).then(|| IUnknown::from_raw(contexte)),
                );
                if hr.is_ok() {
                    // Retour à la première image (émetteur lâché) ou au bout de l'attente
                    let _ = rx.recv_timeout(ATTENTE_MAX);
                }
                drop(garde);
            }
            let _ = FreeLibrary(dll);
        }
    });
    if lance.is_err() {
        liberer();
    }
}

/// Première image présentée : le périphérique de préchauffage n'a plus d'usage, son fil le libère et s'arrête
#[inline]
pub fn liberer() {
    // Lecture simple d'abord : après la première image, plus aucune écriture atomique à chaque image
    if EN_COURS.load(Ordering::Relaxed) && EN_COURS.swap(false, Ordering::AcqRel) {
        if let Ok(mut f) = FIN.lock() {
            f.take();
        }
    }
}
