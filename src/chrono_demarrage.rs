// Chronomètre du démarrage (étape O1) : repères horodatés de l'entrée de `main()` à la première image présentée, écrits dans le
// fichier nommé par la variable d'environnement `SPACEFILES_MESURE_DEMARRAGE` (banc : `tools/bench/demarrage.ps1`).
// Sans cette variable : rien n'est mesuré ni écrit ; chaque repère coûte une lecture atomique.
// Horloge : QueryPerformanceCounter, ancrée une fois sur l'heure système précise (FILETIME, 100 ns) pour situer chaque repère par
// rapport à la création du processus (GetProcessTimes) et à l'heure de lancement notée par le banc (avant `CreateProcess`).
// Un repère n'est noté qu'à son premier passage : on peut l'appeler depuis un chemin chaud (WM_PAINT, réception d'une lecture).
// O2 : chaque repère porte aussi la mémoire privée et le working set du processus à cet instant (GetProcessMemoryInfo, quelques µs,
// seulement quand la mesure est active) : la différence entre deux repères est le coût mémoire d'une étape (tools/bench/memoire.ps1).

use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::Mutex;

use windows::Win32::Foundation::FILETIME;
use windows::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};
use windows::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX};
use windows::Win32::System::SystemInformation::GetSystemTimePreciseAsFileTime;
use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};

/// Variable qui active la mesure : chemin du fichier de repères à écrire
pub const VARIABLE: &str = "SPACEFILES_MESURE_DEMARRAGE";

const INCONNU: u8 = 0;
const INACTIF: u8 = 1;
const ACTIF: u8 = 2;
/// Au-delà de ce nombre d'images, plus aucun repère : la mesure du démarrage est finie, la fenêtre vit sans chronomètre
const IMAGES_NOTEES: u32 = 3;
/// Plafond quand aucun dossier n'arrive (relecture O1)
const IMAGES_MAX: u32 = 20;

static ETAT: AtomicU8 = AtomicU8::new(INCONNU);

struct Mesure {
    fichier: std::path::PathBuf,
    frequence: i64,
    ancre_qpc: i64,
    ancre_ft: i64,
    creation_ft: i64,
    /// Nom, QPC, mémoire privée (octets), working set (octets)
    reperes: Vec<(String, i64, u64, u64)>,
    images: u32,
    dossier_lu: bool,
    image_avec_dossier: bool,
}

static MESURE: Mutex<Option<Mesure>> = Mutex::new(None);

fn ft(f: FILETIME) -> i64 {
    ((f.dwHighDateTime as i64) << 32) | f.dwLowDateTime as i64
}

fn qpc() -> i64 {
    let mut v = 0i64;
    // SAFETY : `v` est un entier local valide pendant l'appel ; QueryPerformanceCounter ne fait qu'y écrire
    let _ = unsafe { QueryPerformanceCounter(&mut v) };
    v
}

/// Mémoire privée (PrivateUsage) et working set du processus, en octets ; (0, 0) si l'appel échoue
fn memoire() -> (u64, u64) {
    let mut c = PROCESS_MEMORY_COUNTERS_EX { cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32, ..Default::default() };
    // SAFETY : pseudo-handle du processus courant (pas à fermer) ; `c` est une structure locale dont `cb` donne la taille exacte,
    // PROCESS_MEMORY_COUNTERS_EX commence par les champs de PROCESS_MEMORY_COUNTERS (même disposition), d'où la conversion du pointeur.
    let ok = unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), std::ptr::addr_of_mut!(c).cast::<PROCESS_MEMORY_COUNTERS>(), c.cb) }.as_bool();
    if ok {
        (c.PrivateUsage as u64, c.WorkingSetSize as u64)
    } else {
        (0, 0)
    }
}

/// Premier appel de `main()` : lit la variable une fois ; si elle est posée, ancre l'horloge et note le repère `main`.
pub fn demarrer() {
    let Some(fichier) = std::env::var_os(VARIABLE).filter(|v| !v.is_empty()) else {
        ETAT.store(INACTIF, Ordering::Relaxed);
        return;
    };
    let ancre_qpc = qpc();
    let mut frequence = 0i64;
    // SAFETY : appels sans pointeur durable ; chaque sortie est une variable locale valide pendant l'appel. `GetCurrentProcess`
    // est un pseudo-handle qui n'a pas à être fermé.
    let (ancre_ft, creation_ft) = unsafe {
        let _ = QueryPerformanceFrequency(&mut frequence);
        let maintenant = ft(GetSystemTimePreciseAsFileTime());
        let (mut c, mut e, mut k, mut u) = (FILETIME::default(), FILETIME::default(), FILETIME::default(), FILETIME::default());
        let creation = if GetProcessTimes(GetCurrentProcess(), &mut c, &mut e, &mut k, &mut u).is_ok() { ft(c) } else { 0 };
        (maintenant, creation)
    };
    let (prive, ws) = memoire();
    if let Ok(mut m) = MESURE.lock() {
        *m = Some(Mesure {
            fichier: fichier.into(),
            frequence: frequence.max(1),
            ancre_qpc,
            ancre_ft,
            creation_ft,
            reperes: vec![("main".to_string(), ancre_qpc, prive, ws)],
            images: 0,
            dossier_lu: false,
            image_avec_dossier: false,
        });
    }
    ETAT.store(ACTIF, Ordering::Release);
}

#[inline]
fn actif() -> bool {
    ETAT.load(Ordering::Acquire) == ACTIF
}

/// Note le repère `nom` (premier passage seulement). Après la première image, le fichier est réécrit à chaque repère nouveau.
#[inline]
pub fn reperer(nom: &str) {
    if actif() {
        noter(nom, qpc());
    }
}

#[cold]
fn noter(nom: &str, t: i64) {
    let Ok(mut g) = MESURE.lock() else { return };
    let Some(m) = g.as_mut() else { return };
    if m.reperes.iter().any(|(n, ..)| n == nom) {
        return;
    }
    let (prive, ws) = memoire();
    m.reperes.push((nom.to_string(), t, prive, ws));
    if nom == "dossier_lu" {
        m.dossier_lu = true;
    }
    if m.images > 0 {
        ecrire(m);
    }
}

/// Fin d'un `EndDraw` réussi : image présentée. Note `image_1` à `image_3`, puis `image_avec_dossier` (première image dessinée
/// après la réception du premier dossier), et écrit le fichier. Ensuite, la mesure s'arrête.
#[inline]
pub fn image_presentee() {
    if actif() {
        image(qpc());
    }
}

#[cold]
fn image(t: i64) {
    let Ok(mut g) = MESURE.lock() else { return };
    let Some(m) = g.as_mut() else { return };
    m.images += 1;
    let (prive, ws) = memoire();
    if m.images <= IMAGES_NOTEES {
        m.reperes.push((format!("image_{}", m.images), t, prive, ws));
    }
    if m.dossier_lu && !m.image_avec_dossier {
        m.image_avec_dossier = true;
        m.reperes.push(("image_avec_dossier".to_string(), t, prive, ws));
    }
    ecrire(m);
    // Départ sur Ce PC ou Réglages : aucun dossier lu, la mesure s'arrête quand même (sinon un fichier réécrit à chaque image)
    if m.images >= IMAGES_NOTEES && (m.image_avec_dossier || m.images >= IMAGES_MAX) {
        ETAT.store(INACTIF, Ordering::Release);
    }
}

/// Texte du fichier : `nom;ms depuis la création du processus;FILETIME absolu;mémoire privée;working set` (octets), une ligne par
/// repère, la première étant `creation` (sans mémoire : le processus n'a pas encore exécuté de code à lui)
fn texte(m: &Mesure) -> String {
    let mut s = format!("creation;0.000;{}\n", m.creation_ft);
    for (nom, t, prive, ws) in &m.reperes {
        let ft = m.ancre_ft + ((t - m.ancre_qpc) as i128 * 10_000_000 / m.frequence as i128) as i64;
        s.push_str(&format!("{};{:.3};{};{};{}\n", nom, (ft - m.creation_ft) as f64 / 10_000.0, ft, prive, ws));
    }
    s
}

/// Écrit dans un fichier voisin puis le renomme : le banc ne lit jamais un fichier à moitié écrit
fn ecrire(m: &Mesure) {
    let mut provisoire = m.fichier.clone().into_os_string();
    provisoire.push(".tmp");
    if std::fs::write(&provisoire, texte(m)).is_ok() {
        let _ = std::fs::rename(&provisoire, &m.fichier);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texte_situe_les_reperes_depuis_la_creation() {
        let m = Mesure {
            fichier: std::path::PathBuf::new(),
            frequence: 10_000_000,
            ancre_qpc: 1_000,
            ancre_ft: 50_000,
            creation_ft: 40_000,
            reperes: vec![("main".into(), 1_000, 4_096, 8_192), ("image_1".into(), 1_000 + 2_500_000, 1 << 20, 2 << 20)],
            images: 1,
            dossier_lu: false,
            image_avec_dossier: false,
        };
        let t = texte(&m);
        let l: Vec<&str> = t.lines().collect();
        assert_eq!(l[0], "creation;0.000;40000");
        // 10 000 unités de 100 ns = 1 ms entre la création et `main`
        assert_eq!(l[1], "main;1.000;50000;4096;8192");
        // 2 500 000 tops à 10 MHz = 250 ms après `main`
        assert_eq!(l[2], "image_1;251.000;2550000;1048576;2097152");
    }

    #[test]
    fn la_memoire_du_processus_est_lue() {
        // Un processus de test a forcément une mémoire privée et un working set non nuls
        let (prive, ws) = memoire();
        assert!(prive > 0 && ws > 0, "privé {prive}, working set {ws}");
    }

    #[test]
    fn sans_variable_rien_n_est_note() {
        // L'état par défaut n'est jamais actif : un repère sans `demarrer` ne prend pas le verrou
        assert_ne!(ETAT.load(Ordering::Relaxed), ACTIF);
        reperer("essai");
        assert!(MESURE.lock().unwrap().is_none());
    }
}
