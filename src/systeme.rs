// Petits services Windows : ouvrir un fichier, formater dates et tailles

use windows::core::PCWSTR;
use windows::Win32::Foundation::{FILETIME, HWND, SYSTEMTIME};
use windows::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::UI::Shell::*;

use crate::dossier::Emplacement;
use crate::icones::Icone;
use windows::Win32::UI::WindowsAndMessaging::{SW_HIDE, SW_SHOWNORMAL};

/// Garde d'initialisation COM d'un fil : `CoUninitialize` au `Drop`, seulement si `CoInitializeEx` a réussi (S_OK ou S_FALSE, qui
/// comptent tous deux une référence ; `RPC_E_CHANGED_MODE` n'en compte pas). À déclarer **avant** les objets COM du fil : ils sont
/// alors libérés avant la désinitialisation (S2-03).
pub struct GardeCom(bool, std::marker::PhantomData<*const ()>);

impl GardeCom {
    /// Appartement mono-fil (STA), requis par le Shell
    pub fn apartement() -> Self {
        // SAFETY: appel sans pointeur ; l'appariement est assuré par le Drop sur le même fil (la garde ne quitte pas son fil : `*const ()` la rend !Send)
        Self(unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED) }.is_ok(), std::marker::PhantomData)
    }
    /// Appartement multifil (MTA), pour WIC
    pub fn multifil() -> Self {
        // SAFETY: idem `apartement`
        Self(unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED) }.is_ok(), std::marker::PhantomData)
    }
}

impl Drop for GardeCom {
    fn drop(&mut self) {
        if self.0 {
            // SAFETY: apparié au CoInitializeEx réussi de `apartement` / `multifil`, sur le même fil
            unsafe { windows::Win32::System::Com::CoUninitialize() };
        }
    }
}

/// Chemin réel d'un dossier connu de Windows (suit les redirections, vers OneDrive par exemple)
pub(crate) fn dossier_connu(id: &windows::core::GUID) -> Option<String> {
    unsafe {
        let p = SHGetKnownFolderPath(id, KNOWN_FOLDER_FLAG(0), None).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as *const _));
        s
    }
}

/// Dossiers connus du volet : (chemin en minuscules, libellé en majuscules, icône). Le libellé est le nom que le Shell
/// affiche (« Téléchargements » même si le dossier s'appelle « Downloads » sur le disque), lu une seule fois.
fn dossiers_connus() -> &'static Vec<(String, String, Icone, Emplacement)> {
    static LISTE: std::sync::OnceLock<Vec<(String, String, Icone, Emplacement)>> = std::sync::OnceLock::new();
    LISTE.get_or_init(lire_dossiers_connus)
}

/// Lance la lecture des dossiers connus dans un fil : au démarrage elle dure ~90 ms et se fait ainsi pendant la création de la
/// fenêtre au lieu de la précéder. Un appel à `favoris` / `nom_dossier_connu` avant la fin attend simplement le résultat.
pub fn precharger_favoris() {
    let _ = std::thread::Builder::new().name("favoris".into()).spawn(|| {
        let _ = dossiers_connus();
    });
}

fn lire_dossiers_connus() -> Vec<(String, String, Icone, Emplacement)> {
    let liste = [
        (&FOLDERID_Profile, "PERSONNEL", Icone::Maison),
        (&FOLDERID_Desktop, "", Icone::Bureau),
        (&FOLDERID_Documents, "", Icone::Document),
        (&FOLDERID_Downloads, "", Icone::Telechargement),
        (&FOLDERID_Pictures, "", Icone::Image),
        (&FOLDERID_Music, "", Icone::Musique),
        (&FOLDERID_Videos, "", Icone::Video),
    ];
    // SAFETY: appels Shell sur le fil courant (celui de la fenêtre ou le fil `favoris`, qui entre dans son propre appartement COM) ;
    // l'IShellItem et la chaîne rendue sont libérés avant le retour
    let _com = GardeCom::apartement();
    liste
        .into_iter()
        .filter_map(|(id, force, icone)| {
            let chemin = dossier_connu(id)?;
            let nom = if force.is_empty() { nom_shell(id).unwrap_or_else(|| crate::dossier::nom_affiche(&chemin)).to_uppercase() } else { force.to_string() };
            Some((chemin.trim_end_matches('\\').to_lowercase(), nom, icone, Emplacement::dossier(&chemin)))
        })
        .collect()
}

/// Nom d'un dossier connu tel que le Shell l'affiche (SIGDN_NORMALDISPLAY)
fn nom_shell(id: &windows::core::GUID) -> Option<String> {
    unsafe {
        let item: IShellItem = SHGetKnownFolderItem(id, KF_FLAG_DEFAULT, None).ok()?;
        let p = item.GetDisplayName(SIGDN_NORMALDISPLAY).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as *const _));
        s
    }
}

/// Libellé du volet pour un dossier connu (onglets et fil d'Ariane l'utilisent aussi : un seul nom par dossier).
/// Aucun appel Shell ici : la liste est lue une fois, puis comparée au chemin.
pub fn nom_dossier_connu(chemin: &str) -> Option<&'static str> {
    let c = chemin.trim_end_matches('\\');
    dossiers_connus().iter().find(|(p, ..)| p.eq_ignore_ascii_case(c)).map(|(_, n, ..)| n.as_str())
}

/// Favoris du volet : dossier personnel, Bureau, Documents, Téléchargements, Images, Musique, Vidéos
pub fn favoris() -> Vec<(String, Emplacement, Icone)> {
    let mut v: Vec<(String, Emplacement, Icone)> = dossiers_connus().iter().map(|(_, nom, icone, e)| (nom.clone(), e.clone(), *icone)).collect();
    v.insert(v.len().min(1), ("RÉCENTS".into(), Emplacement::Recents, Icone::Horloge));
    v
}

/// Fichiers et dossiers ouverts récemment : les raccourcis que Windows range dans « Recent »,
/// suivis jusqu'à leur cible (celles qui existent encore). La date d'arrivée est celle de l'ouverture.
pub fn recents() -> Vec<crate::dossier::Entree> {
    use std::os::windows::fs::MetadataExt;
    use windows::core::Interface;
    use windows::Win32::System::Com::*;
    let Some(dossier) = std::env::var_os("APPDATA").map(|a| std::path::Path::new(&a).join("Microsoft\\Windows\\Recent")) else { return Vec::new() };
    let mut liens: Vec<(u64, std::path::PathBuf)> = std::fs::read_dir(&dossier)
        .map(|it| {
            it.flatten()
                .filter(|e| e.path().extension().is_some_and(|x| x.eq_ignore_ascii_case("lnk")))
                .filter_map(|e| Some((e.metadata().ok()?.last_write_time(), e.path())))
                .collect()
        })
        .unwrap_or_default();
    crate::tri::trier_par_cle(&mut liens, |a| std::cmp::Reverse(a.0));
    let mut vus = std::collections::HashSet::new();
    let mut v = Vec::new();
    let _com = GardeCom::apartement();
    unsafe {
        for (quand, lnk) in liens.into_iter().take(300) {
            if v.len() >= 150 {
                break;
            }
            let Ok(lien) = CoCreateInstance::<_, IShellLinkW>(&ShellLink, None, CLSCTX_INPROC_SERVER) else { continue };
            let Ok(fichier) = lien.cast::<IPersistFile>() else { continue };
            if fichier.Load(&windows::core::HSTRING::from(lnk.as_os_str()), STGM_READ).is_err() {
                continue;
            }
            let mut buf = [0u16; 1024];
            // Sans résolution (SLGP_RAWPATH évité) : rapide, et pas de recherche sur le disque
            if lien.GetPath(&mut buf, std::ptr::null_mut(), 0).is_err() {
                continue;
            }
            let n = buf.iter().position(|&c| c == 0).unwrap_or(0);
            let cible = String::from_utf16_lossy(&buf[..n]);
            if cible.len() < 3 || !vus.insert(cible.to_lowercase()) {
                continue;
            }
            let Ok(m) = std::fs::metadata(&cible) else { continue };
            let Some((parent, nom)) = cible.trim_end_matches('\\').rsplit_once('\\') else { continue };
            let parent = if parent.len() == 2 { format!("{parent}\\") } else { parent.to_string() };
            let mut e = crate::dossier::entree_fichier(nom, m.len(), m.last_write_time(), m.is_dir());
            e.ajout = quand;
            e.nuage = crate::dossier::nuage_de_attributs(m.file_attributes());
            e.parent = Some(std::sync::Arc::from(parent.as_str()));
            v.push(e);
        }
    }
    v
}

/// Dossiers où l'on cherche d'abord le plus récent : Téléchargements, Bureau, Images, Vidéos, Musique
pub fn dossier_recent(chemin: &str) -> bool {
    static LISTE: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
    let liste = LISTE.get_or_init(|| {
        [&FOLDERID_Downloads, &FOLDERID_Desktop, &FOLDERID_Pictures, &FOLDERID_Videos, &FOLDERID_Music, &FOLDERID_Screenshots]
            .into_iter()
            .filter_map(dossier_connu)
            .collect()
    });
    let c = chemin.trim_end_matches('\\');
    liste.iter().any(|d| d.eq_ignore_ascii_case(c))
}

/// Le dossier Téléchargements (regroupé par date la première fois)
/// Chemin du dossier Téléchargements
pub fn chemin_telechargements() -> Option<String> {
    dossier_connu(&FOLDERID_Downloads)
}

pub fn dossier_telechargements(chemin: &str) -> bool {
    static D: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
    D.get_or_init(|| dossier_connu(&FOLDERID_Downloads)).as_deref().is_some_and(|d| d.eq_ignore_ascii_case(chemin.trim_end_matches('\\')))
}

/// Jour local d'une date FILETIME : (numéro du jour, année, mois)
fn jour_local(ft: u64) -> Option<(i64, u16, u16)> {
    let f = FILETIME { dwLowDateTime: ft as u32, dwHighDateTime: (ft >> 32) as u32 };
    let mut utc = SYSTEMTIME::default();
    let mut loc = SYSTEMTIME::default();
    unsafe {
        FileTimeToSystemTime(&f, &mut utc).ok()?;
        SystemTimeToTzSpecificLocalTime(None, &utc, &mut loc).ok()?;
    }
    // Jours depuis une origine fixe (calendrier grégorien)
    let (a, m, j) = (loc.wYear as i64, loc.wMonth as i64, loc.wDay as i64);
    let (a2, m2) = if m <= 2 { (a - 1, m + 9) } else { (a, m - 3) };
    let ere = a2.div_euclid(400);
    let ae = a2 - ere * 400;
    let ja = (153 * m2 + 2) / 5 + j - 1;
    let je = ae * 365 + ae / 4 - ae / 100 + ja;
    Some((ere * 146097 + je, loc.wYear, loc.wMonth))
}

/// Sections du regroupement par date
/// (« DANS LE FUTUR » en dernier : horloge fautive ou fichier de cloud, ne doit pas se mêler à « AUJOURD'HUI », S3-07)
pub const TRANCHES_DATE: [&str; 8] = ["AUJOURD'HUI", "HIER", "CETTE SEMAINE", "CE MOIS-CI", "CETTE ANNÉE", "PLUS ANCIEN", "SANS DATE", "DANS LE FUTUR"];

/// Section d'une date : 0 aujourd'hui, 1 hier, 2 cette semaine, 3 ce mois-ci, 4 cette année, 5 plus ancien, 6 sans date, 7 jour à venir
pub fn tranche_date(ft: u64) -> u32 {
    if ft == 0 {
        return 6;
    }
    let maintenant = unsafe { windows::Win32::System::SystemInformation::GetSystemTimeAsFileTime() };
    let maintenant = (maintenant.dwHighDateTime as u64) << 32 | maintenant.dwLowDateTime as u64;
    let (Some((auj, a, m)), Some((jour, a2, m2))) = (jour_local(maintenant), jour_local(ft)) else { return 6 };
    let ecart = auj - jour;
    // Jours écoulés depuis lundi (le jour 0 de l'origine est un mercredi)
    let depuis_lundi = (auj + 2).rem_euclid(7);
    match ecart {
        0 => 0,
        e if e < 0 => 7,
        1 => 1,
        e if e <= depuis_lundi => 2,
        _ if a == a2 && m == m2 => 3,
        _ if a == a2 => 4,
        _ => 5,
    }
}

/// Ouvre un fichier avec son application associée, **sans jamais bloquer le fil d'interface** : `ShellExecuteW` attend
/// parfois l'application (DDE, COM : Inventor sur un `.ipt`) et gelait la fenêtre tant qu'elle ne répondait pas.
/// Le lancement part donc sur un fil à part (appartement STA, sans fenêtre propriétaire) ; l'échec est journalisé.
pub fn lancer(hwnd: HWND, chemin: &str) {
    let chemin = chemin.to_string();
    // L'échec doit se voir (S3-04) : le fil le poste à la fenêtre, qui l'affiche dans la barre d'état (comme une tâche de fond)
    let fenetre = hwnd.0 as isize;
    let r = std::thread::Builder::new().name("ouvrir".into()).spawn(move || {
        // SAFETY: initialisation COM propre à ce fil, libérée à sa fin ; le Shell exige un appartement STA
        let ok = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED | windows::Win32::System::Com::COINIT_DISABLE_OLE1DDE).is_ok() };
        if let Some(code) = lancer_bloquant(&chemin) {
            annoncer_echec_ouverture(fenetre, code, &chemin);
        }
        if ok {
            unsafe { windows::Win32::System::Com::CoUninitialize() };
        }
    });
    if r.is_err() {
        crate::journal::ecrire(crate::journal::Niveau::Erreur, "systeme", "impossible de creer le fil d'ouverture");
    }
}

/// Message de la barre d'état quand l'ouverture échoue : la cause connue du Shell (codes `SE_ERR_*` et erreurs Win32), puis le nom
pub fn message_echec_ouverture(code: isize, chemin: &str) -> String {
    // SE_ERR_FNF 2, SE_ERR_PNF 3, SE_ERR_ACCESSDENIED 5, SE_ERR_ASSOCINCOMPLETE 27, SE_ERR_NOASSOC 31
    let cause = match code {
        2 | 3 => "ÉLÉMENT INTROUVABLE",
        5 => "ACCÈS REFUSÉ",
        27 | 31 => "AUCUNE APPLICATION ASSOCIÉE",
        _ => "OUVERTURE IMPOSSIBLE",
    };
    format!("{cause} : {}", crate::journal::nom_seul(chemin).to_uppercase())
}

/// Poste l'échec à la fenêtre (`WM_OUTIL`, le même chemin qu'une tâche de fond). Sans fenêtre (0), rien : le journal suffit.
fn annoncer_echec_ouverture(fenetre: isize, code: isize, chemin: &str) {
    if fenetre == 0 {
        return;
    }
    let r = Box::new(crate::app::Fini { message: message_echec_ouverture(code, chemin), erreur: true, copier: None, lancer: None });
    // SAFETY: le pointeur appartient au message ; s'il n'est pas posté, il est repris et libéré ici
    unsafe {
        let p = Box::into_raw(r);
        if windows::Win32::UI::WindowsAndMessaging::PostMessageW(HWND(fenetre as *mut _), crate::app::WM_OUTIL, windows::Win32::Foundation::WPARAM(0), windows::Win32::Foundation::LPARAM(p as isize)).is_err() {
            drop(Box::from_raw(p));
        }
    }
}

/// L'appel qui peut bloquer : à ne faire que sur un fil de fond (voir `lancer`). Rend le code d'échec du Shell (`None` = ouvert).
fn lancer_bloquant(chemin: &str) -> Option<isize> {
    let hwnd = HWND::default();
    // Espace ou point final : sans préfixe, le Shell ouvrirait le voisin sans ce caractère (S3-03)
    let w: Vec<u16> = crate::operations::chemin_sur(chemin).encode_utf16().chain(std::iter::once(0)).collect();
    let verbe: Vec<u16> = "open\0".encode_utf16().collect();
    // Sans fenêtre propriétaire : plus de boucle modale dans notre procédure (l'ancienne `GardeModale` n'est plus utile ici).
    // SAFETY: les tampons finissent par 0 et vivent jusqu'au retour des appels
    let mut r = unsafe { ShellExecuteW(hwnd, PCWSTR(verbe.as_ptr()), PCWSTR(w.as_ptr()), PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL) };
    if r.0 as isize <= 32 {
        // Sans fenêtre propriétaire ni verbe : le Shell choisit l'action par défaut
        r = unsafe { ShellExecuteW(HWND::default(), PCWSTR::null(), PCWSTR(w.as_ptr()), PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL) };
        if r.0 as isize <= 32 {
            crate::journal::operation("OUVRIR ÉCHEC", &format!("code {} : {chemin}", r.0 as isize));
            crate::journal::ecrire(crate::journal::Niveau::Erreur, "systeme", &format!("ShellExecute a echoue (code {}) : {}", r.0 as isize, crate::journal::nom_seul(&chemin)));
            return Some(r.0 as isize);
        }
    }
    None
}

/// Applique un verbe du Shell à un dossier, sans fenêtre (« pintohome » : l'épingler à l'Accès rapide de
/// Windows, que les boîtes Ouvrir et Enregistrer de toutes les applis montrent). Vrai si le Shell l'a accepté.
pub fn verbe_dossier(chemin: &str, verbe: &str) -> bool {
    let w: Vec<u16> = chemin.encode_utf16().chain(std::iter::once(0)).collect();
    let v: Vec<u16> = verbe.encode_utf16().chain(std::iter::once(0)).collect();
    // SAFETY: les deux tampons finissent par 0 et vivent jusqu'au retour de l'appel
    let r = unsafe { ShellExecuteW(HWND::default(), PCWSTR(v.as_ptr()), PCWSTR(w.as_ptr()), PCWSTR::null(), PCWSTR::null(), SW_HIDE) };
    r.0 as isize > 32
}

/// Épingle ces dossiers à l'Accès rapide, un par un, **à appeler sur un fil de fond** (le verbe peut bloquer). Rend le nombre accepté.
/// Appartement STA comme `lancer` : le Shell l'exige pour ses extensions.
pub fn epingler_acces_rapide(dossiers: &[String]) -> usize {
    // SAFETY: initialisation COM propre à ce fil, libérée avant de sortir
    let ok = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED | windows::Win32::System::Com::COINIT_DISABLE_OLE1DDE).is_ok() };
    let n = dossiers.iter().filter(|d| verbe_dossier(d, "pintohome")).count();
    if ok {
        unsafe { windows::Win32::System::Com::CoUninitialize() };
    }
    n
}

/// « 20/10/2026 14:03 » en heure locale
pub fn date(ft: u64) -> String {
    if ft == 0 {
        return String::new();
    }
    let f = FILETIME { dwLowDateTime: ft as u32, dwHighDateTime: (ft >> 32) as u32 };
    let mut utc = SYSTEMTIME::default();
    let mut loc = SYSTEMTIME::default();
    unsafe {
        if FileTimeToSystemTime(&f, &mut utc).is_err() || SystemTimeToTzSpecificLocalTime(None, &utc, &mut loc).is_err() {
            return String::new();
        }
    }
    format!("{:02}/{:02}/{} {:02}:{:02}", loc.wDay, loc.wMonth, loc.wYear, loc.wHour, loc.wMinute)
}

/// Jour local d'une date (FILETIME) : nombre de jours depuis 1601, à l'heure de ce PC.
/// Le décalage est calculé pour CETTE date (S3-08) : un fichier d'hiver et un fichier d'été se rangent dans le bon jour
/// même quand l'heure d'été change le décalage actuel (un biais figé au premier appel les décalait d'une heure).
pub fn numero_jour(ft: u64) -> u32 {
    let f = FILETIME { dwLowDateTime: ft as u32, dwHighDateTime: (ft >> 32) as u32 };
    let (mut s, mut l, mut fl) = (SYSTEMTIME::default(), SYSTEMTIME::default(), FILETIME::default());
    let local = unsafe {
        if FileTimeToSystemTime(&f, &mut s).is_err() || SystemTimeToTzSpecificLocalTime(None, &s, &mut l).is_err() || windows::Win32::System::Time::SystemTimeToFileTime(&l, &mut fl).is_err() {
            ft
        } else {
            (fl.dwHighDateTime as u64) << 32 | fl.dwLowDateTime as u64
        }
    };
    (local / 864_000_000_000) as u32
}

/// « MAR 12/10 » pour un numéro de jour (numero_jour)
pub fn jour_court(jour: u32) -> String {
    let ft = jour as u64 * 864_000_000_000 + 1;
    let f = FILETIME { dwLowDateTime: ft as u32, dwHighDateTime: (ft >> 32) as u32 };
    let mut s = SYSTEMTIME::default();
    unsafe {
        if FileTimeToSystemTime(&f, &mut s).is_err() {
            return String::new();
        }
    }
    const JOURS: [&str; 7] = ["DIM", "LUN", "MAR", "MER", "JEU", "VEN", "SAM"];
    format!("{} {:02}/{:02}", JOURS[s.wDayOfWeek as usize % 7], s.wDay, s.wMonth)
}

/// Premier jour du mois ? (repère dans la chronologie)
pub fn debut_de_mois(jour: u32) -> bool {
    let ft = jour as u64 * 864_000_000_000 + 1;
    let f = FILETIME { dwLowDateTime: ft as u32, dwHighDateTime: (ft >> 32) as u32 };
    let mut s = SYSTEMTIME::default();
    unsafe { FileTimeToSystemTime(&f, &mut s).is_ok() && s.wDay == 1 }
}

/// « IL Y A 5 MIN », « HIER 14:02 », sinon la date complète (réglage dates relatives)
pub fn date_relative(ft: u64) -> String {
    if ft == 0 {
        return String::new();
    }
    let maintenant = unsafe { windows::Win32::System::SystemInformation::GetSystemTimeAsFileTime() };
    let maintenant = (maintenant.dwHighDateTime as u64) << 32 | maintenant.dwLowDateTime as u64;
    let complete = date(ft);
    if ft > maintenant {
        return complete;
    }
    let s = (maintenant - ft) / 10_000_000;
    let heure = complete.rsplit(' ').next().unwrap_or("").to_string();
    match s {
        0..=59 => "A L'INSTANT".into(),
        60..=3599 => format!("IL Y A {} MIN", s / 60),
        3600..=21599 => format!("IL Y A {} H", s / 3600),
        _ => {
            // Jours calendaires : on compare les dates locales
            let jour = |t: u64| date(t).split(' ').next().unwrap_or("").to_string();
            let hier = jour(maintenant - 864_000_000_000);
            if jour(ft) == jour(maintenant) {
                format!("AUJOURD'HUI {heure}")
            } else if jour(ft) == hier {
                format!("HIER {heure}")
            } else if s < 7 * 86400 {
                format!("IL Y A {} JOURS", s.div_ceil(86400))
            } else {
                complete
            }
        }
    }
}

/// Date pour la colonne MODIFIE selon le réglage
pub fn date_liste(ft: u64) -> String {
    if crate::reglages::DATES_RELATIVES.load(std::sync::atomic::Ordering::Relaxed) {
        date_relative(ft)
    } else {
        date(ft)
    }
}

/// « 12,4 MO »
pub fn taille(o: u64) -> String {
    const UNITES: [&str; 5] = ["O", "KO", "MO", "GO", "TO"];
    if o < 1024 {
        return format!("{o} O");
    }
    let mut v = o as f64;
    let mut u = 0;
    while v >= 1024.0 && u < UNITES.len() - 1 {
        v /= 1024.0;
        u += 1;
    }
    // Arrondi avant le test de l'unité : 1 048 575 o vaut 1023,999 KO, qui s'arrondit à « 1024 KO » ; il passe alors à l'unité
    // suivante. Même chose de 99,95 à 100 (« 100,0 » deviendrait « 100 »).
    let mut s = if v < 100.0 { format!("{v:.1}") } else { format!("{v:.0}") };
    if s.parse::<f64>().is_ok_and(|x| x >= 1024.0) && u < UNITES.len() - 1 {
        v /= 1024.0;
        u += 1;
        s = format!("{v:.1}");
    } else if v < 100.0 && s.parse::<f64>().is_ok_and(|x| x >= 100.0) {
        s = format!("{v:.0}");
    }
    format!("{} {}", s.replace('.', ","), UNITES[u])
}

/// Nombre avec espace des milliers : « 12 345 »
pub fn nombre(n: usize) -> String {
    let s = n.to_string();
    let mut r = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            r.push(' ');
        }
        r.push(c);
    }
    r
}

/// Maintenant, en FILETIME
pub fn maintenant() -> u64 {
    let t = unsafe { windows::Win32::System::SystemInformation::GetSystemTimeAsFileTime() };
    (t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64
}

/// FILETIME (UTC) d'une date donnée en heure locale
pub fn filetime(annee: u32, mois: u32, jour: u32, heure: u32, minute: u32) -> u64 {
    let local = SYSTEMTIME { wYear: annee as u16, wMonth: mois as u16, wDay: jour as u16, wHour: heure as u16, wMinute: minute as u16, ..Default::default() };
    let (mut st, mut ft) = (SYSTEMTIME::default(), FILETIME::default());
    unsafe {
        if windows::Win32::System::Time::TzSpecificLocalTimeToSystemTime(None, &local, &mut st).is_err() || windows::Win32::System::Time::SystemTimeToFileTime(&st, &mut ft).is_err() {
            return 0;
        }
    }
    (ft.dwHighDateTime as u64) << 32 | ft.dwLowDateTime as u64
}

/// « 2026-10-20 » en heure locale (renommage par lot)
pub fn date_iso(ft: u64) -> String {
    let d = date(ft);
    let mut p = d.split(' ').next().unwrap_or("").split('/');
    match (p.next(), p.next(), p.next()) {
        (Some(j), Some(m), Some(a)) => format!("{a}-{m}-{j}"),
        _ => String::new(),
    }
}

/// Boîte de choix de Windows : un dossier (`dossier`) ou un fichier .toml. None si l'utilisateur annule.
pub fn choisir(hwnd: HWND, dossier: bool) -> Option<String> {
    use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};
    // SAFETY: boîte modale sur le fil d'interface ; la chaîne rendue est copiée puis libérée
    unsafe {
        let d: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        let options = d.GetOptions().ok()?;
        d.SetOptions(options | if dossier { FOS_PICKFOLDERS } else { FOS_FORCEFILESYSTEM }).ok()?;
        if !dossier {
            let nom: Vec<u16> = "Réglages (*.toml)".encode_utf16().chain(std::iter::once(0)).collect();
            let motif: Vec<u16> = "*.toml".encode_utf16().chain(std::iter::once(0)).collect();
            let filtre = [windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC { pszName: PCWSTR(nom.as_ptr()), pszSpec: PCWSTR(motif.as_ptr()) }];
            d.SetFileTypes(&filtre).ok()?;
        }
        // Boucle modale (voir `GardeModale`) ; la garde se détruit à la sortie de la fonction, `Show` rendu
        let _garde = crate::fenetre::GardeModale::nouvelle(hwnd);
        d.Show(hwnd).ok()?;
        let r = d.GetResult().ok()?;
        let p = r.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as *const _));
        s
    }
}

#[cfg(test)]
mod tests_lancer {
    use super::*;

    /// B2 : `lancer` rend la main tout de suite, même si le Shell met longtemps à répondre (le lancement est sur un fil à part).
    #[test]
    fn lancer_ne_bloque_pas_l_appelant() {
        let t = std::time::Instant::now();
        lancer(HWND::default(), r"C:/chemin/inexistant/essai-b2.ipt");
        assert!(t.elapsed() < std::time::Duration::from_millis(100), "lancer a bloque {:?}", t.elapsed());
    }

    /// S3-04 : l'échec d'ouverture dit la cause et le nom, en majuscules
    #[test]
    fn message_echec_ouverture_dit_la_cause_et_le_nom() {
        assert_eq!(message_echec_ouverture(2, r"C:\a\rapport.pdf"), "ÉLÉMENT INTROUVABLE : RAPPORT.PDF");
        assert_eq!(message_echec_ouverture(31, r"C:\a\x.zzz"), "AUCUNE APPLICATION ASSOCIÉE : X.ZZZ");
        assert_eq!(message_echec_ouverture(5, r"C:\a\x.txt"), "ACCÈS REFUSÉ : X.TXT");
        assert_eq!(message_echec_ouverture(11, r"C:\a\x.txt"), "OUVERTURE IMPOSSIBLE : X.TXT");
    }

    /// S3-04 : un échec sans fenêtre ne poste rien et ne plante pas
    #[test]
    fn annonce_sans_fenetre_ne_fait_rien() {
        annoncer_echec_ouverture(0, 2, r"C:\a\x.txt");
    }

    /// S3-07 : une date dans le futur n'est plus « AUJOURD'HUI »
    #[test]
    fn date_future_hors_aujourd_hui() {
        let maintenant = unsafe { windows::Win32::System::SystemInformation::GetSystemTimeAsFileTime() };
        let m = (maintenant.dwHighDateTime as u64) << 32 | maintenant.dwLowDateTime as u64;
        assert_eq!(tranche_date(m), 0);
        let dans_3_jours = m + 3 * 864_000_000_000;
        assert_eq!(tranche_date(dans_3_jours), 7);
        assert_eq!(TRANCHES_DATE[7], "DANS LE FUTUR");
    }

    /// S3-09 : l'arrondi ne montre jamais 1024 dans une unité
    #[test]
    fn taille_n_affiche_pas_1024_au_seuil() {
        assert_eq!(taille(1_048_575), "1,0 MO");
        assert_eq!(taille(1_073_741_823), "1,0 GO");
        assert_eq!(taille(102_375), "100 KO");
        assert_eq!(taille(1023), "1023 O");
        assert_eq!(taille(1024), "1,0 KO");
        assert_eq!(taille(1_536), "1,5 KO");
        assert_eq!(taille(5 * 1024 * 1024), "5,0 MO");
    }
}

#[cfg(test)]
mod tests_numero_jour {
    use super::*;

    /// S3-08 : le jour rangé par `numero_jour` est celui qu'affiche `date` (heure locale de cette date), en été comme en hiver
    #[test]
    fn numero_jour_suit_le_decalage_de_la_date_ete_et_hiver() {
        // 15/07/2026 et 15/01/2026, à 00:30 et 23:30 UTC (autour de minuit local pour les fuseaux proches de l'Europe)
        for ft in [134_285_490_000_000_000u64, 134_286_318_000_000_000, 134_129_106_000_000_000, 134_129_934_000_000_000] {
            let d = date(ft); // « JJ/MM/AAAA HH:MM »
            let attendu = format!("{}/{}", &d[0..2], &d[3..5]);
            let c = jour_court(numero_jour(ft)); // « MAR 12/10 »
            assert!(c.ends_with(&attendu), "ft {ft} : date {d} mais jour {c}");
            // l'heure du jour reste dans le jour : minuit local = début du numéro
            assert_eq!(numero_jour(ft), numero_jour(ft + 1));
        }
    }

    /// Deux instants du même jour local gardent le même numéro, deux jours consécutifs diffèrent de 1
    #[test]
    fn numero_jour_consecutifs() {
        let midi = 134_285_490_000_000_000u64 + 12 * 36_000_000_000;
        assert_eq!(numero_jour(midi + 24 * 36_000_000_000), numero_jour(midi) + 1);
        assert_eq!(numero_jour(midi), numero_jour(midi + 1_000_000));
    }
}
