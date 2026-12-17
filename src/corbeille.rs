// Corbeille Glyph (O7) : remplissage de la Corbeille en points (vue Ce PC), et vidage avec dissolution

use std::sync::Mutex;

use windows::core::{HSTRING, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
use windows::Win32::UI::Shell::{SHEmptyRecycleBinW, SHQueryRecycleBinW, SHQUERYRBINFO};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

/// Contenu de la Corbeille (tous les disques)
#[derive(Clone, Copy, Default)]
pub struct Etat {
    pub octets: u64,
    pub elements: u64,
    /// Place réservée à la Corbeille (somme des disques), 0 si inconnue
    pub capacite: u64,
}

static ETAT: Mutex<Option<Etat>> = Mutex::new(None);

pub fn etat() -> Option<Etat> {
    *ETAT.lock().unwrap_or_else(|e| e.into_inner())
}

/// Place réservée par Windows : « MaxCapacity » (Mo) de chaque disque, dans le registre de l'utilisateur
fn capacite() -> u64 {
    let base = r"Software\Microsoft\Windows\CurrentVersion\Explorer\BitBucket\Volume";
    let Some(cle) = crate::stockages::ouvrir(HKEY_CURRENT_USER, base) else { return 0 };
    crate::stockages::sous_cles(&cle)
        .iter()
        .filter_map(|v| {
            let mut mo = 0u32;
            let mut taille = 4u32;
            let r = unsafe { RegGetValueW(HKEY_CURRENT_USER, &HSTRING::from(format!(r"{base}\{v}")), &HSTRING::from("MaxCapacity"), RRF_RT_REG_DWORD, None, Some(&mut mo as *mut u32 as *mut _), Some(&mut taille)) };
            r.is_ok().then_some(mo as u64 * 1024 * 1024)
        })
        .sum()
}

/// Relit la Corbeille en arrière-plan ; la fenêtre est redessinée quand c'est prêt
pub fn actualiser(hwnd: HWND) {
    let h = hwnd.0 as isize;
    std::thread::spawn(move || {
        let mut info = SHQUERYRBINFO { cbSize: std::mem::size_of::<SHQUERYRBINFO>() as u32, ..Default::default() };
        if unsafe { SHQueryRecycleBinW(PCWSTR::null(), &mut info) }.is_err() {
            return;
        }
        let e = Etat { octets: info.i64Size.max(0) as u64, elements: info.i64NumItems.max(0) as u64, capacite: capacite() };
        *ETAT.lock().unwrap_or_else(|e| e.into_inner()) = Some(e);
        unsafe {
            let _ = PostMessageW(HWND(h as *mut _), crate::index::WM_INDEX, WPARAM(0), LPARAM(0));
        }
    });
}

/// Points allumés sur 100 : part de la place réservée (au moins un point s'il y a quelque chose)
pub fn points(e: &Etat) -> usize {
    if e.elements == 0 {
        return 0;
    }
    let capacite = if e.capacite > 0 { e.capacite } else { e.octets.max(1) };
    ((e.octets as f64 * 100.0 / capacite as f64).ceil() as usize).clamp(1, 100)
}

/// Vide la Corbeille ; Windows demande confirmation. Vrai si elle a été vidée
pub fn vider(hwnd: HWND) -> bool {
    let ok = unsafe { SHEmptyRecycleBinW(hwnd, PCWSTR::null(), 0) }.is_ok();
    if ok {
        let capacite = etat().map_or(0, |e| e.capacite);
        *ETAT.lock().unwrap_or_else(|e| e.into_inner()) = Some(Etat { capacite, ..Default::default() });
    }
    ok
}

// ── Contenu de la Corbeille dans notre vue (V9) ──
// Lu dans les fichiers `$I` de `X:\$Recycle.Bin\<SID>` (nom d'origine, taille, date de suppression) sans passer par
// les objets du Shell ; le contenu lui-même est le fichier `$R` voisin, que l'on ouvre, copie ou prévisualise tel quel.

/// Un élément de la Corbeille : fichier `$R`, fichier `$I`, date de suppression (FILETIME)
type Reel = (String, String, u64);

/// Chemin d'origine (minuscules) → éléments supprimés de ce chemin, du plus ancien au plus récent. Plusieurs éléments peuvent
/// partager une origine (supprimer `a.txt`, en recréer un, le supprimer encore) : une simple table les écrasait (QRC5-b).
type Table = std::collections::HashMap<String, Vec<Reel>>;
static REELS: Mutex<Option<Table>> = Mutex::new(None);

/// Ajoute un élément à la table en gardant l'ordre par date de suppression
fn inscrire(table: &mut Table, origine: &str, reel: Reel) {
    let v = table.entry(origine.to_lowercase()).or_default();
    v.push(reel);
    crate::tri::trier_par_cle(v, |r| r.2);
}

/// Lit un fichier `$I` : taille, date de suppression (FILETIME), chemin d'origine. Versions 1 (Windows 7 à 8) et 2 (10 et 11).
pub fn analyser_i(o: &[u8]) -> Option<(u64, u64, String)> {
    let u64_ = |i: usize| o.get(i..i + 8).and_then(|b| <[u8; 8]>::try_from(b).ok()).map(u64::from_le_bytes);
    let (version, taille, date) = (u64_(0)?, u64_(8)?, u64_(16)?);
    let texte = match version {
        1 => o.get(24..)?,
        2 => {
            let n = u32::from_le_bytes(o.get(24..28)?.try_into().ok()?) as usize;
            o.get(28..28 + n.checked_mul(2)?)?
        }
        _ => return None,
    };
    let unites: Vec<u16> = texte.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|&u| u != 0).collect();
    let chemin = String::from_utf16(&unites).ok().filter(|c| !c.is_empty())?;
    Some((taille, date, chemin))
}

/// Éléments de la Corbeille de l'utilisateur, tous disques fixes confondus
pub fn lire() -> Vec<crate::dossier::Entree> {
    // Un fil par disque présent : chercher les 26 lettres l'une après l'autre prenait 0,6 s
    let presents = unsafe { windows::Win32::Storage::FileSystem::GetLogicalDrives() };
    let parts: Vec<_> = std::thread::scope(|s| {
        // Les lecteurs réseau sont écartés : un lecteur mappé mort bloque `read_dir` pendant des dizaines de secondes
        // et `scope` attend tous les fils (QX2-c) ; Windows ne tient pas de Corbeille par utilisateur sur un partage
        let fils: Vec<_> = ('A'..='Z')
            .filter(|l| presents & (1 << (*l as u8 - b'A')) != 0 && lecteur_a_lire(*l))
            .map(|l| s.spawn(move || lire_disque(l)))
            .collect();
        fils.into_iter().filter_map(|f| f.join().ok()).collect()
    });
    let mut reels = Table::new();
    let mut v = Vec::new();
    for (e, r) in parts {
        v.extend(e);
        for (cle, elements) in r {
            for el in elements {
                inscrire(&mut reels, &cle, el);
            }
        }
    }
    *REELS.lock().unwrap_or_else(|e| e.into_inner()) = Some(reels);
    v
}

/// Vrai si le type de lecteur (`GetDriveTypeW`) peut porter une Corbeille lue sans risque de blocage réseau
pub fn type_de_lecteur_lisible(genre: u32) -> bool {
    // Valeurs de GetDriveTypeW : 2 amovible, 3 fixe, 4 réseau, 5 CD (la constante demande une fonctionnalité de plus du crate)
    genre == 3 || genre == 2
}

/// `GetDriveTypeW` ne touche pas le réseau : il répond tout de suite, même pour un lecteur mappé mort
fn lecteur_a_lire(lettre: char) -> bool {
    let racine = windows::core::HSTRING::from(format!(r"{lettre}:\"));
    type_de_lecteur_lisible(unsafe { windows::Win32::Storage::FileSystem::GetDriveTypeW(&racine) })
}

type Lu = (Vec<crate::dossier::Entree>, Table);

/// Corbeille d'un disque
fn lire_disque(lettre: char) -> Lu {
    let mut reels = Table::new();
    let mut v = Vec::new();
    {
        let racine = format!(r"{lettre}:\$Recycle.Bin");
        // Les dossiers des autres utilisateurs refusent l'accès : ils sont ignorés
        let Ok(sids) = std::fs::read_dir(&racine) else { return (v, reels) };
        for sid in sids.flatten() {
            let Ok(fichiers) = std::fs::read_dir(sid.path()) else { continue };
            for f in fichiers.flatten() {
                let nom_i = f.file_name().to_string_lossy().into_owned();
                let Some(suite) = nom_i.strip_prefix("$I") else { continue };
                let chemin_i = f.path();
                let chemin_r = chemin_i.with_file_name(format!("$R{suite}"));
                let (Ok(octets), Ok(meta)) = (std::fs::read(&chemin_i), std::fs::symlink_metadata(&chemin_r)) else { continue };
                let Some((taille, date, origine)) = analyser_i(&octets) else { continue };
                let Some((parent, nom)) = origine.rsplit_once('\\') else { continue };
                let mut e = crate::dossier::entree_fichier(nom, if meta.is_dir() { 0 } else { taille }, date, meta.is_dir());
                e.ajout = date;
                e.nuage = crate::dossier::nuage_de_attributs(std::os::windows::fs::MetadataExt::file_attributes(&meta));
                e.parent = Some(std::sync::Arc::from(parent));
                inscrire(&mut reels, &origine, (chemin_r.to_string_lossy().into_owned(), chemin_i.to_string_lossy().into_owned(), date));
                v.push(e);
            }
        }
    }
    (v, reels)
}

/// Le fichier réel (`$R…`) derrière un élément affiché de la Corbeille
pub fn reel(origine: &str) -> Option<String> {
    REELS.lock().unwrap_or_else(|e| e.into_inner()).as_ref()?.get(&origine.to_lowercase())?.last().map(|x| x.0.clone())
}

/// Remet un élément à son emplacement d'origine ; refuse d'écraser quoi que ce soit
pub fn restaurer(origine: &str) -> Result<(), String> {
    // Le plus récemment supprimé d'abord ; les plus anciens restent dans la table pour une restauration suivante (QRC5-b)
    let (r, i, _) = REELS.lock().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|m| m.get(&origine.to_lowercase())?.last().cloned()).ok_or("ÉLÉMENT INTROUVABLE DANS LA CORBEILLE")?;
    // `existe` voit aussi un lien pendant et ne confond pas `a ` avec `a` ; `deplacer_entre_volumes` ne remplace jamais une
    // cible apparue entre-temps (`fs::rename` l'écrasait : QS3-a) et sait déplacer un dossier d'un disque à l'autre (QFIO3-b)
    if crate::operations::existe(origine) {
        return Err(format!("{origine} EXISTE DÉJÀ : RIEN N'EST ÉCRASÉ"));
    }
    if let Some(p) = std::path::Path::new(origine).parent() {
        std::fs::create_dir_all(crate::operations::avec_prefixe_long(&p.to_string_lossy())).map_err(|e| format!("DOSSIER D'ORIGINE INACCESSIBLE : {}", crate::operations::message_io(&e)))?;
    }
    crate::operations::deplacer_entre_volumes(&r, origine).map_err(|e| format!("RESTAURATION IMPOSSIBLE : {}", crate::operations::message_io(&e)))?;
    let _ = std::fs::remove_file(&i);
    if let Some(v) = REELS.lock().unwrap_or_else(|e| e.into_inner()).as_mut().and_then(|m| m.get_mut(&origine.to_lowercase())) {
        v.retain(|x| x.1 != i);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn corbeille_ignore_les_lecteurs_reseau() {
        assert!(type_de_lecteur_lisible(3) && type_de_lecteur_lisible(2));
        assert!(!type_de_lecteur_lisible(4) && !type_de_lecteur_lisible(5) && !type_de_lecteur_lisible(0));
    }

    #[test]
    fn restauration_sans_ecraser() {
        let d = std::env::temp_dir().join(format!("ne-corbeille-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let (r, i, origine) = (d.join("$RABC.txt"), d.join("$IABC.txt"), d.join("sous").join("a.txt"));
        std::fs::write(&r, "contenu").unwrap();
        std::fs::write(&i, "meta").unwrap();
        let (o, cle) = (origine.to_string_lossy().into_owned(), origine.to_string_lossy().to_lowercase());
        let enregistrer = || inscrire(REELS.lock().unwrap().get_or_insert_with(Default::default), &cle, (r.to_string_lossy().into_owned(), i.to_string_lossy().into_owned(), 1));
        enregistrer();
        restaurer(&o).unwrap();
        assert_eq!(std::fs::read_to_string(&origine).unwrap(), "contenu");
        assert!(!i.exists());
        // Un second élément du même nom ne remplace pas le premier
        std::fs::write(&r, "autre").unwrap();
        enregistrer();
        assert!(restaurer(&o).unwrap_err().contains("EXISTE DÉJÀ"));
        assert_eq!(std::fs::read_to_string(&origine).unwrap(), "contenu");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn deux_elements_de_meme_origine_restent_atteignables() {
        let mut t = Table::new();
        inscrire(&mut t, "C:/X/A.txt", ("r2".into(), "i2".into(), 20));
        inscrire(&mut t, "c:/x/a.TXT", ("r1".into(), "i1".into(), 10));
        let v = &t["c:/x/a.txt"];
        // Les deux sont gardés, du plus ancien au plus récent : le dernier est celui que `restaurer` prend d'abord
        assert_eq!(v.iter().map(|x| x.0.as_str()).collect::<Vec<_>>(), ["r1", "r2"]);
    }

    #[test]
    fn fichier_i_versions_1_et_2() {
        let utf16 = |s: &str| s.encode_utf16().flat_map(|u| u.to_le_bytes()).collect::<Vec<u8>>();
        let mut v2 = [2u64.to_le_bytes(), 1234u64.to_le_bytes(), 99u64.to_le_bytes()].concat();
        let nom = r"C:\Users\nico\été.txt";
        v2.extend((nom.encode_utf16().count() as u32 + 1).to_le_bytes());
        v2.extend(utf16(nom));
        v2.extend([0, 0]);
        assert_eq!(analyser_i(&v2), Some((1234, 99, nom.to_string())));
        let mut v1 = [1u64.to_le_bytes(), 5u64.to_le_bytes(), 7u64.to_le_bytes()].concat();
        v1.extend(utf16(r"D:\a.bin"));
        v1.extend(vec![0u8; 520 - 18]);
        assert_eq!(analyser_i(&v1), Some((5, 7, r"D:\a.bin".to_string())));
        assert_eq!(analyser_i(&[0u8; 10]), None);
        // Longueur annoncée plus grande que le fichier : refusé, pas de panique
        let mut faux = [2u64.to_le_bytes(), 1u64.to_le_bytes(), 1u64.to_le_bytes()].concat();
        faux.extend(u32::MAX.to_le_bytes());
        assert_eq!(analyser_i(&faux), None);
    }
}
