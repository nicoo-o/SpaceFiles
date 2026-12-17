// Disques amovibles (clés USB, cartes) : branchement, retrait et éjection (bogue B1 du plan Santé du PC)
//
// Avant : la liste des disques n'était lue qu'au démarrage et à la navigation. Une clé branchée ensuite n'apparaissait pas
// (ou avec « le lecteur n'est pas lu », le montage n'étant pas prêt), et l'Éjecter de Windows échouait tant que SpaceFiles
// tenait un dossier de la clé ouvert (surveillance, lecture). Ici :
//  - `WM_DEVICECHANGE` (arrivée, retrait) relance la lecture des disques, avec des nouvelles tentatives espacées : le
//    volume est parfois annoncé avant d'être lisible ;
//  - pour chaque disque amovible, une poignée de volume est inscrite auprès de Windows (`RegisterDeviceNotificationW`) ;
//    à `DBT_DEVICEQUERYREMOVE`, l'appelant lâche tout ce qui pointe sur la clé et la poignée est fermée, puis Windows éjecte.

use std::cell::RefCell;
use std::time::Duration;

use windows::core::PCWSTR;
use windows::Win32::Foundation::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Relire la liste des disques (posté par `planifier_relecture`, sans paramètre)
pub const WM_DISQUES: u32 = WM_APP + 66;

/// Délais (ms) des relectures après un branchement ou un retrait : tout de suite, puis quand le montage a fini
pub const RETARDS_MS: [u64; 4] = [0, 400, 1500, 4000];

/// Vrai pour un `wparam` de `WM_DEVICECHANGE` qui change la liste des disques (arrivée, retrait, nœuds modifiés) ou qui annule
/// une éjection : à `DBT_DEVICEQUERYREMOVEFAILED` (retrait refusé, fichier ouvert ailleurs) le volume était déjà sorti du suivi
/// et sa poignée fermée ; la relecture rappelle `inscrire`, qui le suit de nouveau (S2-06).
pub fn evenement_relit(wparam: usize) -> bool {
    matches!(wparam as u32, DBT_DEVNODES_CHANGED | DBT_DEVICEARRIVAL | DBT_DEVICEREMOVECOMPLETE | DBT_DEVICEQUERYREMOVEFAILED)
}

/// Poste `WM_DISQUES` à `hwnd` selon `RETARDS_MS`, depuis un fil de fond (jamais de pause dans le fil d'interface)
pub fn planifier_relecture(hwnd: HWND) {
    let fenetre = hwnd.0 as isize;
    let _ = std::thread::Builder::new().name("disques".into()).spawn(move || {
        for ms in RETARDS_MS {
            if ms > 0 {
                std::thread::sleep(Duration::from_millis(ms));
            }
            // SAFETY: PostMessageW est sûr depuis n'importe quel fil ; si la fenêtre n'existe plus, l'appel échoue et on s'arrête
            let ok = unsafe { PostMessageW(HWND(fenetre as *mut _), WM_DISQUES, WPARAM(0), LPARAM(0)).is_ok() };
            if !ok {
                return;
            }
        }
    });
}

/// Un disque amovible suivi : sa lettre, la poignée de volume et l'inscription auprès de Windows
struct Suivi {
    lettre: char,
    poignee: HANDLE,
    notif: HDEVNOTIFY,
    /// Poignée déjà fermée (demande de retrait reçue) ; l'inscription reste jusqu'au retrait fait ou refusé
    ferme: bool,
}

thread_local! {
    // Tout se passe dans le fil d'interface (procédure de fenêtre) : pas de verrou nécessaire
    static SUIVIS: RefCell<Vec<Suivi>> = const { RefCell::new(Vec::new()) };
}

/// Lettres des disques amovibles présents (`GetDriveTypeW == DRIVE_REMOVABLE`)
fn lettres_amovibles() -> Vec<char> {
    // SAFETY: GetLogicalDrives ne prend aucun pointeur
    let masque = unsafe { GetLogicalDrives() };
    (0..26u32)
        .filter(|i| masque & (1 << i) != 0)
        .map(|i| (b'A' + i as u8) as char)
        .filter(|&l| {
            let racine: Vec<u16> = format!("{l}:\\").encode_utf16().chain(std::iter::once(0)).collect();
            // SAFETY: tampon terminé par 0, vivant pendant l'appel
            unsafe { GetDriveTypeW(PCWSTR(racine.as_ptr())) == 2 }
        })
        .collect()
}

/// Inscrit les disques amovibles pas encore suivis et oublie ceux qui ont disparu. À rappeler après chaque relecture.
pub fn inscrire(hwnd: HWND) {
    let presentes = lettres_amovibles();
    SUIVIS.with(|s| {
        let mut s = s.borrow_mut();
        // Disparus : fermer poignée et inscription
        s.retain(|x| {
            let reste = presentes.contains(&x.lettre);
            if !reste {
                fermer(x);
            }
            reste
        });
        for l in presentes {
            if s.iter().any(|x| x.lettre == l) {
                continue;
            }
            if let Some(x) = ouvrir(hwnd, l) {
                s.push(x);
            }
        }
    });
}

fn ouvrir(hwnd: HWND, lettre: char) -> Option<Suivi> {
    let chemin: Vec<u16> = format!("\\\\.\\{lettre}:").encode_utf16().chain(std::iter::once(0)).collect();
    // SAFETY: chemin terminé par 0 ; accès 0 (attributs seulement) avec partage complet : cette poignée n'empêche rien, elle
    // sert à Windows pour nous prévenir avant l'éjection
    let poignee = unsafe {
        CreateFileW(
            PCWSTR(chemin.as_ptr()),
            0,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            None,
            OPEN_EXISTING,
            FILE_FLAG_BACKUP_SEMANTICS,
            None,
        )
    }
    .ok()?;
    let filtre = DEV_BROADCAST_HANDLE {
        dbch_size: std::mem::size_of::<DEV_BROADCAST_HANDLE>() as u32,
        dbch_devicetype: DBT_DEVTYP_HANDLE.0,
        dbch_reserved: 0,
        dbch_handle: poignee,
        dbch_hdevnotify: HDEVNOTIFY::default(),
        dbch_eventguid: Default::default(),
        dbch_nameoffset: 0,
        dbch_data: [0],
    };
    // SAFETY: `filtre` est valide pendant l'appel (Windows le copie) ; `hwnd` est notre fenêtre
    let notif = unsafe { RegisterDeviceNotificationW(HANDLE(hwnd.0), &filtre as *const _ as *const _, DEVICE_NOTIFY_WINDOW_HANDLE) };
    match notif {
        Ok(notif) => Some(Suivi { lettre, poignee, notif, ferme: false }),
        Err(_) => {
            // SAFETY: poignée valide ouverte ci-dessus, fermée une seule fois
            unsafe {
                let _ = CloseHandle(poignee);
            }
            None
        }
    }
}

fn fermer(x: &Suivi) {
    // SAFETY: poignée et inscription créées par `ouvrir`, fermées ici une seule fois (le suivi est retiré de la liste ensuite)
    unsafe {
        let _ = UnregisterDeviceNotification(x.notif);
        if !x.ferme {
            let _ = CloseHandle(x.poignee);
        }
    }
}

/// Windows va retirer ou éjecter le volume décrit par `lparam` (`DBT_DEVICEQUERYREMOVE`, `DBT_DEVICEREMOVEPENDING` ou
/// `DBT_DEVICEREMOVECOMPLETE` d'un `DBT_DEVTYP_HANDLE`) : rend sa lettre et ferme notre poignée. `None` si ce n'est pas un des nôtres.
pub fn volume_a_lacher(evenement: u32, lparam: LPARAM) -> Option<char> {
    if lparam.0 == 0 {
        return None;
    }
    // SAFETY: pour ces messages, `lparam` pointe sur un `DEV_BROADCAST_HDR` valable pendant l'appel (contrat de Windows) ;
    // on ne lit la partie « poignée » que si le type l'annonce
    let h = unsafe { &*(lparam.0 as *const DEV_BROADCAST_HDR) };
    if h.dbch_devicetype != DBT_DEVTYP_HANDLE {
        return None;
    }
    // SAFETY: le type annonce un `DEV_BROADCAST_HANDLE`
    let (poignee, notif) = unsafe {
        let d = &*(lparam.0 as *const DEV_BROADCAST_HANDLE);
        (d.dbch_handle, d.dbch_hdevnotify)
    };
    SUIVIS.with(|s| {
        let mut s = s.borrow_mut();
        // `dbch_hdevnotify` identifie l'inscription même quand la poignée est déjà fermée (sa valeur peut être réutilisée)
        let i = s.iter().position(|x| x.notif.0 == notif.0 || (!x.ferme && x.poignee == poignee))?;
        match evenement {
            // Demande de retrait : fermer la poignée seulement. L'inscription reste, sinon Windows n'enverrait jamais
            // `DBT_DEVICEQUERYREMOVEFAILED` si un autre programme refuse le retrait (S2-06).
            0x8001 => {
                if !s[i].ferme {
                    s[i].ferme = true;
                    // SAFETY: poignée ouverte par `ouvrir`, fermée une seule fois grâce à `ferme`
                    unsafe {
                        let _ = CloseHandle(s[i].poignee);
                    }
                }
                Some(s[i].lettre)
            }
            // Retrait refusé : on oublie ce suivi ; la relecture qui suit rappelle `inscrire`, qui rouvre la poignée
            0x8002 => {
                let x = s.remove(i);
                fermer(&x);
                None
            }
            // Retrait fait : tout fermer
            _ => {
                let x = s.remove(i);
                fermer(&x);
                Some(x.lettre)
            }
        }
    })
}

/// Vrai si `chemin` est sur le disque `lettre` (comparaison sans casse)
pub fn sur_disque(chemin: &str, lettre: char) -> bool {
    let mut c = chemin.chars();
    matches!((c.next(), c.next()), (Some(a), Some(':')) if a.eq_ignore_ascii_case(&lettre))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arrivee_retrait_et_noeuds_relancent_la_lecture() {
        assert!(evenement_relit(0x8000));
        assert!(evenement_relit(0x8004));
        assert!(evenement_relit(0x0007));
        // retrait refusé (0x8002) : annulation de l'éjection, le disque doit être suivi de nouveau
        assert!(evenement_relit(0x8002));
        // demande de retrait (0x8001) : traitée à part, pas une simple relecture
        assert!(!evenement_relit(0x8001));
        assert!(!evenement_relit(0x0018));
    }

    #[test]
    fn les_nouvelles_tentatives_commencent_tout_de_suite_et_restent_bornees() {
        assert_eq!(RETARDS_MS[0], 0);
        assert!(RETARDS_MS.windows(2).all(|p| p[0] < p[1]));
        assert!(*RETARDS_MS.last().unwrap() <= 5000);
    }

    #[test]
    fn sur_disque_ignore_la_casse_et_le_reste_du_chemin() {
        assert!(sur_disque("E:\\Projets\\a.ipt", 'e'));
        assert!(sur_disque("e:/x", 'E'));
        assert!(!sur_disque("D:\\x", 'E'));
        assert!(!sur_disque("\\\\serveur\\E:", 'E'));
        assert!(!sur_disque("E", 'E'));
    }
}
