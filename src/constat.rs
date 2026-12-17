// Constats en lecture seule montrés dans la liste de la palette (idées N29, N5, N6) : la palette s'ouvre tout de suite, un fil
// de fond la remplit (jamais de disque ni de réseau sur le fil d'interface) et fermer la palette annule le parcours.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};

/// Un constat est prêt : la palette ouverte se remplit à nouveau (rien dans les paramètres, le résultat est dans la demande)
pub const WM_CONSTAT: u32 = WM_APP + 77;

/// Une ligne d'un constat ; `aller` : le dossier qu'Entrée ouvre
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ligne {
    pub titre: String,
    pub detail: String,
    pub aller: Option<String>,
}

impl Ligne {
    pub fn nouvelle(titre: impl Into<String>, detail: impl Into<String>) -> Self {
        Self { titre: titre.into(), detail: detail.into(), aller: None }
    }
}

#[derive(Default)]
struct Etude {
    annule: Arc<AtomicBool>,
    lignes: Mutex<Option<Vec<Ligne>>>,
}

/// La dernière copie qui la porte disparaît avec la palette : le parcours s'arrête
struct Garde(Arc<Etude>);

impl Drop for Garde {
    fn drop(&mut self) {
        self.0.annule.store(true, Ordering::Relaxed);
    }
}

#[derive(Clone)]
pub struct Demande {
    pub titre: &'static str,
    etude: Arc<Etude>,
    garde: Option<Arc<Garde>>,
}

impl PartialEq for Demande {
    fn eq(&self, autre: &Self) -> bool {
        Arc::ptr_eq(&self.etude, &autre.etude)
    }
}

impl std::fmt::Debug for Demande {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.titre)
    }
}

impl Demande {
    /// `None` tant que le fil de fond travaille
    pub fn lignes(&self) -> Option<Vec<Ligne>> {
        self.etude.lignes.lock().ok()?.clone()
    }

    /// Pour une copie qui ne sert qu'au dessin : elle ne retient pas le parcours
    pub fn lacher(&mut self) {
        self.garde = None;
    }
}

/// Lance `f` hors du fil d'interface ; `f` regarde le drapeau d'annulation entre deux éléments
pub fn lancer(hwnd: isize, titre: &'static str, f: impl FnOnce(&AtomicBool) -> Vec<Ligne> + Send + 'static) -> Demande {
    let etude = Arc::new(Etude::default());
    let fil = etude.clone();
    std::thread::spawn(move || {
        let lignes = f(&fil.annule);
        if let Ok(mut l) = fil.lignes.lock() {
            *l = Some(lignes);
        }
        // SAFETY: message sans charge ; une fenêtre détruite le refuse, sans rien à libérer
        unsafe {
            let _ = PostMessageW(HWND(hwnd as *mut _), WM_CONSTAT, WPARAM(0), LPARAM(0));
        }
    });
    Demande { titre, garde: Some(Arc::new(Garde(etude.clone()))), etude }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fermer_la_palette_annule_le_parcours() {
        let (tx, rx) = std::sync::mpsc::channel();
        let d = lancer(0, "ESSAI", move |annule| {
            let debut = std::time::Instant::now();
            while !annule.load(Ordering::Relaxed) && debut.elapsed().as_secs() < 20 {
                std::thread::yield_now();
            }
            let _ = tx.send(annule.load(Ordering::Relaxed));
            Vec::new()
        });
        let mut dessin = d.clone();
        dessin.lacher();
        assert!(rx.try_recv().is_err(), "la palette est ouverte : le parcours continue");
        drop(d);
        // La copie du dessin vit encore, le parcours s'arrête quand même
        assert!(rx.recv_timeout(std::time::Duration::from_secs(10)).unwrap());
        drop(dessin);
    }
}
