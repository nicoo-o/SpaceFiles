// Intégration avec le Shell de Windows : menu clic droit complet, glisser vers les autres applications,
// déposer depuis elles

use std::cell::RefCell;

use windows::core::{implement, Interface, Result, HSTRING, PCSTR, PCWSTR, PSTR};
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Ole::*;
use windows::Win32::System::SystemServices::{MK_CONTROL, MK_RBUTTON, MK_SHIFT, MODIFIERKEYS_FLAGS};
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Input::KeyboardAndMouse::GetKeyState;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

// Options de CMINVOKECOMMANDINFOEX
const CMIC_MASK_UNICODE: u32 = 0x0000_4000;
const CMIC_MASK_PTINVOKE: u32 = 0x2000_0000;
const CMIC_MASK_SHIFT_DOWN: u32 = 0x1000_0000;
const CMIC_MASK_CONTROL_DOWN: u32 = 0x4000_0000;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Identifiant Shell d'un élément (libéré automatiquement)
struct Pidl(*mut ITEMIDLIST);

impl Drop for Pidl {
    fn drop(&mut self) {
        unsafe { CoTaskMemFree(Some(self.0 as *const _)) }
    }
}

unsafe fn pidl(chemin: &str) -> Result<Pidl> {
    let w = wide(chemin);
    let mut p = std::ptr::null_mut();
    SHParseDisplayName(PCWSTR(w.as_ptr()), None, &mut p, 0, None)?;
    Ok(Pidl(p))
}

/// Objet Shell (menu, données à glisser…) pour des éléments d'un même dossier
unsafe fn objet_elements<T: Interface>(hwnd: HWND, chemins: &[String]) -> Result<T> {
    // Le dossier parent vient du premier élément : mélanger des dossiers (recherche, récents, groupes)
    // ferait agir le Shell sur des homonymes du premier dossier. On refuse plutôt que de viser à côté.
    let dossier = |c: &String| std::path::Path::new(c).parent().map(|p| p.to_string_lossy().to_lowercase());
    if chemins.iter().any(|c| dossier(c) != dossier(&chemins[0])) {
        return Err(windows::Win32::Foundation::E_INVALIDARG.into());
    }
    let pidls = chemins.iter().map(|c| pidl(c)).collect::<Result<Vec<_>>>()?;
    let parent: IShellFolder = SHBindToParent(pidls[0].0, None)?;
    let enfants: Vec<*const ITEMIDLIST> = pidls.iter().map(|p| ILFindLastID(p.0) as *const _).collect();
    parent.GetUIObjectOf(hwnd, &enfants, None)
}

/// Le dossier lui-même, vu par le Shell
unsafe fn dossier_shell(chemin: &str) -> Result<IShellFolder> {
    let p = pidl(chemin)?;
    SHGetDesktopFolder()?.BindToObject(p.0, None)
}

// ───────────────────────── Menu clic droit ─────────────────────────

thread_local! {
    /// Menu affiché : ses sous-menus (Ouvrir avec, Envoyer vers…) se remplissent à l'ouverture
    static MENU: RefCell<Option<IContextMenu2>> = const { RefCell::new(None) };
}

/// À appeler pour WM_INITMENUPOPUP, WM_DRAWITEM, WM_MEASUREITEM et WM_MENUCHAR
pub fn message_menu(msg: u32, wparam: WPARAM, lparam: LPARAM) -> Option<LRESULT> {
    MENU.with(|m| {
        let m = m.borrow();
        let menu = m.as_ref()?;
        unsafe {
            if let Ok(m3) = menu.cast::<IContextMenu3>() {
                let mut r = LRESULT(0);
                m3.HandleMenuMsg2(msg, wparam, lparam, Some(&mut r)).ok()?;
                return Some(r);
            }
            menu.HandleMenuMsg(msg, wparam, lparam).ok()?;
            Some(LRESULT(0))
        }
    })
}

pub enum Choix {
    Rien,
    /// « Renommer » : on renomme dans la ligne au lieu de laisser faire Windows
    Renommer,
    Fait,
    /// Menu réduit (extension lente) : à l'appelant de supprimer la sélection (corbeille avec Annuler) ou de coller
    Supprimer,
    Coller,
}

const PREMIER: u32 = 1;
const DERNIER: u32 = 0x7FFF;

// ───────────────────────── Extensions Shell lentes (QX4-a) ─────────────────────────
//
// `QueryContextMenu` charge dans le processus toutes les extensions de menu enregistrées (archivage, cloud, antivirus…) ; une qui
// attend un disque ou le réseau figeait la fenêtre sans limite. Les objets COM d'une extension appartiennent à l'appartement qui les
// crée : on ne peut ni construire le menu ailleurs puis l'afficher ici, ni abandonner un appel COM en cours. On fait donc **sonder**
// la construction par un fil à part (appartement STA, sans fenêtre propriétaire) : le fil d'interface attend au plus `DELAI_SONDE`.
// Si la sonde répond, les extensions sont chargées et tièdes : le vrai menu se construit ici, vite. Sinon (ou si une sonde précédente
// n'a pas fini), un menu réduit, natif et sans extension, est montré à la place. Un fil de sonde bloqué à jamais n'est pas tué (impossible
// sans risque) : il reste, un seul à la fois, et son drapeau interdit d'en empiler d'autres.
//
// Limites connues, non corrigées (N3 bis, revérification du 26/11/2026) : (a) la construction est faite **deux fois** quand tout répond
// (une à blanc dans la sonde, une pour de bon ici). L'éviter exigerait d'afficher dans le fil d'interface un menu construit dans l'appartement
// du fil de sonde : c'est précisément ce que la règle COM ci-dessus interdit, donc pas de correctif simple et sûr. Le second coup est « tiède »
// (extensions déjà chargées) ; sa durée est désormais écrite au journal à chaque menu (`tracer_duree`, ZR-06), avec celle de `InvokeCommand`,
// pour la mesurer sur le PC de l'auteur. (b) Au premier menu après un démarrage à froid, charger OneDrive/archiveurs/antivirus peut dépasser
// 1,5 s : le menu réduit s'affiche alors alors que le complet aurait suivi. (c) Tant qu'une sonde abandonnée n'a pas fini, les menus suivants
// sont réduits sans attente. À essayer à la main après un redémarrage. (d) Il n'existe pas de liste d'extensions écartées : une construction ou
// une commande de plus d'une seconde est seulement journalisée (niveau AVERT, avec le verbe), rien n'est écarté automatiquement ; décider
// d'écarter une extension demande de savoir laquelle est lente (`QueryContextMenu` ne le dit pas), donc de la mesurer d'abord.

/// Écrit au journal la durée d'une étape du menu Windows qui tient le fil d'interface (ZR-06) : une ligne d'information, ou d'avertissement
/// au-delà d'une seconde. Le journal est plafonné (`journal::MAX_OCTETS`), une ligne par menu ne le fait pas grossir sans limite.
fn tracer_duree(quoi: &str, depuis: std::time::Instant) {
    let ms = depuis.elapsed().as_millis();
    let niveau = if ms > 1000 { crate::journal::Niveau::Avert } else { crate::journal::Niveau::Info };
    crate::journal::ecrire(niveau, "coquille", &format!("menu Windows : {quoi} en {ms} ms"));
}

/// Au-delà, le menu Windows complet n'est pas attendu
const DELAI_SONDE: std::time::Duration = std::time::Duration::from_millis(1500);

/// Une sonde qui dure plus que cela est tenue pour perdue : la suivante part quand même
const AGE_SONDE_PERIMEE: std::time::Duration = std::time::Duration::from_secs(120);

/// Départ de la sonde en cours, en millisecondes depuis le lancement du processus (voir `maintenant_ms`)
static DEBUT_SONDE_MS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Horloge monotone propre au module, en ms (une sonde jamais lancée vaut 0, donc « très ancienne » : ne gêne pas la première)
fn maintenant_ms() -> u64 {
    static ORIGINE: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    ORIGINE.get_or_init(std::time::Instant::now).elapsed().as_millis() as u64 + 1
}

/// La sonde lancée à `depuis` (ms) est-elle trop vieille à `maintenant` (ms) pour qu'on l'attende encore ?
fn sonde_perimee(depuis: u64, maintenant: u64) -> bool {
    maintenant.saturating_sub(depuis) >= AGE_SONDE_PERIMEE.as_millis() as u64
}

/// Une sonde est en cours (ou bloquée) : pas d'autre tant qu'elle n'a pas fini
static SONDE_EN_COURS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Lance `travail` dans un fil à part et attend son résultat au plus `delai`. `None` : trop lent, fil impossible à créer, ou
/// une sonde précédente (`en_cours`) n'a pas fini (aucune attente alors). Le drapeau retombe quand le travail finit, même
/// si personne n'attend plus son résultat.
fn sonder<T: Send + 'static>(en_cours: &'static std::sync::atomic::AtomicBool, delai: std::time::Duration, travail: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    use std::sync::atomic::Ordering;
    if en_cours.swap(true, Ordering::AcqRel) {
        // Une sonde bloquée à jamais rendrait tous les menus réduits jusqu'au redémarrage (ZR-07) : passé `AGE_SONDE_PERIMEE`, on
        // l'abandonne (son fil reste, on ne tue pas un appel COM) et on en lance une neuve. Au pire deux sondes se recouvrent.
        let depuis = DEBUT_SONDE_MS.load(Ordering::Acquire);
        if !sonde_perimee(depuis, maintenant_ms()) {
            return None;
        }
    }
    DEBUT_SONDE_MS.store(maintenant_ms(), Ordering::Release);
    let (tx, rx) = std::sync::mpsc::channel();
    let lance = std::thread::Builder::new().name("sonde-menu".into()).spawn(move || {
        let v = travail();
        en_cours.store(false, Ordering::Release);
        // Personne n'écoute plus si le délai est passé : l'envoi échoue, sans conséquence
        let _ = tx.send(v);
    });
    if lance.is_err() {
        en_cours.store(false, Ordering::Release);
        return None;
    }
    rx.recv_timeout(delai).ok()
}

/// Construit le menu Windows pour rien (menu détruit aussitôt) : ce qui charge les extensions. Fil de sonde seulement.
unsafe fn construire_a_blanc(chemins: &[String], dossier: Option<&str>, etendu: bool) {
    // SAFETY (appartement) : COM propre à ce fil, libéré à sa fin ; les objets COM sont relâchés avant `CoUninitialize`
    let init = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE).is_ok();
    {
        let cm: Result<IContextMenu> = if chemins.is_empty() {
            match dossier {
                Some(d) => dossier_shell(d).and_then(|f| f.CreateViewObject(HWND::default())),
                None => Err(E_INVALIDARG.into()),
            }
        } else {
            objet_elements(HWND::default(), chemins)
        };
        if let (Ok(cm), Ok(hmenu)) = (cm, CreatePopupMenu()) {
            let mut drapeaux = CMF_NORMAL | CMF_CANRENAME;
            if etendu {
                drapeaux |= CMF_EXTENDEDVERBS;
            }
            let _ = cm.QueryContextMenu(hmenu, 0, PREMIER, DERNIER, drapeaux);
            let _ = DestroyMenu(hmenu);
        }
    }
    if init {
        CoUninitialize();
    }
}

/// Les extensions de menu répondent-elles dans le délai ? Faux : montrer le menu réduit.
fn extensions_repondent(chemins: &[String], dossier: Option<&str>, etendu: bool) -> bool {
    let (c, d) = (chemins.to_vec(), dossier.map(str::to_string));
    // SAFETY : voir `construire_a_blanc` ; les données sont des copies, le fil ne touche à aucun état de la fenêtre
    let repond = sonder(&SONDE_EN_COURS, DELAI_SONDE, move || unsafe { construire_a_blanc(&c, d.as_deref(), etendu) }).is_some();
    if !repond {
        crate::journal::ecrire(crate::journal::Niveau::Avert, "coquille", "menu Windows : une extension de menu ne répond pas, menu réduit");
    }
    repond
}

/// Menu natif minimal, sans aucune extension Shell : OUVRIR, COPIER, SUPPRIMER, PROPRIETES (sur le fond d'un dossier : COLLER,
/// PROPRIETES). Montré quand une extension de menu est trop lente (QX4-a).
unsafe fn menu_reduit(hwnd: HWND, chemins: &[String], dossier: Option<&str>, x: i32, y: i32) -> Result<Choix> {
    const OUVRIR: usize = 1;
    const COPIER: usize = 2;
    const SUPPRIMER: usize = 3;
    const PROPRIETES: usize = 4;
    const COLLER: usize = 5;
    const RENOMMER: usize = 6;
    let hmenu = CreatePopupMenu()?;
    let ajouter = |id: usize, texte: &str, actif: bool| {
        let w = wide(texte);
        let _ = AppendMenuW(hmenu, if actif { MF_STRING } else { MF_STRING | MF_GRAYED }, id, PCWSTR(w.as_ptr()));
    };
    ajouter(0, "MENU RÉDUIT · EXTENSION WINDOWS LENTE", false);
    let _ = AppendMenuW(hmenu, MF_SEPARATOR, 0, PCWSTR::null());
    if chemins.is_empty() {
        ajouter(COLLER, "COLLER", crate::operations::fichiers_a_coller());
    } else {
        ajouter(OUVRIR, "OUVRIR", true);
        ajouter(COPIER, "COPIER", true);
        ajouter(SUPPRIMER, "SUPPRIMER", true);
        // Un seul élément : le renommage en place est celui de l'application (menus.rs), qui ne dépend d'aucune extension Shell (ZR-07)
        if chemins.len() == 1 {
            ajouter(RENOMMER, "RENOMMER", true);
        }
        let _ = AppendMenuW(hmenu, MF_SEPARATOR, 0, PCWSTR::null());
    }
    ajouter(PROPRIETES, "PROPRIÉTÉS", true);
    // Boucle modale : un message qui reprendrait l'état de la fenêtre attend (voir `GardeModale`)
    let garde = crate::fenetre::GardeModale::nouvelle(hwnd);
    let id = TrackPopupMenuEx(hmenu, (TPM_RETURNCMD | TPM_RIGHTBUTTON).0, x, y, hwnd, None).0 as usize;
    drop(garde);
    let _ = DestroyMenu(hmenu);
    Ok(match id {
        OUVRIR => {
            // Au plus quelques éléments d'un coup : un lancement par élément, sur un fil à part (`systeme::lancer`)
            for c in chemins.iter().take(8) {
                crate::systeme::lancer(hwnd, c);
            }
            Choix::Fait
        }
        COPIER => {
            crate::operations::copier_fichiers(hwnd, chemins, false);
            Choix::Fait
        }
        SUPPRIMER => Choix::Supprimer,
        RENOMMER => Choix::Renommer,
        COLLER => Choix::Coller,
        PROPRIETES => {
            if let Some(c) = chemins.first().map(String::as_str).or(dossier) {
                proprietes(hwnd, c);
            }
            Choix::Fait
        }
        _ => Choix::Rien,
    })
}

/// Fenêtre Propriétés de Windows pour un chemin, sans passer par le menu contextuel (donc sans ses extensions)
unsafe fn proprietes(hwnd: HWND, chemin: &str) {
    let w = wide(chemin);
    let _ = SHObjectProperties(hwnd, SHOP_FILEPATH, PCWSTR(w.as_ptr()), PCWSTR::null());
}

/// Affiche le menu Windows des éléments (ou du fond du dossier si `chemins` est vide) au point écran (x, y).
/// `garder_suppression` : le verbe « delete » du système n'est pas lancé, l'application confirme et revérifie elle-même.
#[allow(clippy::too_many_arguments)]
pub unsafe fn menu(hwnd: HWND, chemins: &[String], dossier: Option<&str>, x: i32, y: i32, etendu: bool, garder_suppression: bool) -> Result<Choix> {
    if !extensions_repondent(chemins, dossier, etendu) {
        return menu_reduit(hwnd, chemins, dossier, x, y);
    }
    let cm: IContextMenu = if chemins.is_empty() {
        let Some(d) = dossier else { return Ok(Choix::Rien) };
        dossier_shell(d)?.CreateViewObject(hwnd)?
    } else {
        objet_elements(hwnd, chemins)?
    };
    let hmenu = CreatePopupMenu()?;
    let mut drapeaux = CMF_NORMAL | CMF_CANRENAME;
    if etendu {
        drapeaux |= CMF_EXTENDEDVERBS;
    }
    // Durée de la seconde construction, celle qui tient le fil d'interface : la sonde ne mesure que la première (ZR-06). Toujours écrite
    // au journal (avertissement au-delà d'une seconde), pour savoir quelle situation (extension, démarrage à froid) mérite un correctif.
    let debut = std::time::Instant::now();
    let r = cm.QueryContextMenu(hmenu, 0, PREMIER, DERNIER, drapeaux);
    tracer_duree("2e construction sur le fil d'interface", debut);
    if let Err(e) = r {
        let _ = DestroyMenu(hmenu);
        return Err(e);
    }
    MENU.with(|m| *m.borrow_mut() = cm.cast::<IContextMenu2>().ok());
    // Boucle modale : un message qui reprendrait l'état de la fenêtre attend (voir `GardeModale`)
    let garde = crate::fenetre::GardeModale::nouvelle(hwnd);
    let id = TrackPopupMenuEx(hmenu, (TPM_RETURNCMD | TPM_RIGHTBUTTON).0, x, y, hwnd, None).0 as u32;
    drop(garde);
    MENU.with(|m| *m.borrow_mut() = None);

    let mut choix = Choix::Rien;
    if id >= PREMIER {
        let decalage = id - PREMIER;
        let nom_verbe = verbe(&cm, decalage);
        if nom_verbe.eq_ignore_ascii_case("rename") {
            choix = Choix::Renommer;
        } else if garder_suppression && nom_verbe.eq_ignore_ascii_case("delete") {
            choix = Choix::Supprimer;
        } else {
            let mut masque = CMIC_MASK_UNICODE | CMIC_MASK_PTINVOKE;
            if GetKeyState(0x11) < 0 {
                masque |= CMIC_MASK_CONTROL_DOWN;
            }
            if GetKeyState(0x10) < 0 {
                masque |= CMIC_MASK_SHIFT_DOWN;
            }
            let dossier_w = dossier.map(wide);
            let info = CMINVOKECOMMANDINFOEX {
                cbSize: std::mem::size_of::<CMINVOKECOMMANDINFOEX>() as u32,
                fMask: masque,
                hwnd,
                // Une commande désignée par son numéro se passe à la place du texte du verbe
                lpVerb: PCSTR(decalage as usize as *const u8),
                lpVerbW: PCWSTR(decalage as usize as *const u16),
                lpDirectoryW: dossier_w.as_ref().map_or(PCWSTR::null(), |d| PCWSTR(d.as_ptr())),
                nShow: SW_SHOWNORMAL.0,
                ptInvoke: POINT { x, y },
                ..Default::default()
            };
            // Une commande du menu (Propriétés, Partager, Ouvrir avec…) ouvre souvent une boîte avec cette fenêtre pour parent
            let garde_commande = crate::fenetre::GardeModale::nouvelle(hwnd);
            // La durée inclut la boîte que la commande ouvre éventuellement (attente de l'utilisateur) : elle sert à repérer un blocage, pas à
            // chiffrer une extension ; le verbe dit de quelle commande il s'agit
            let debut_commande = std::time::Instant::now();
            let r = cm.InvokeCommand(&info as *const _ as *const CMINVOKECOMMANDINFO);
            tracer_duree(&format!("commande « {nom_verbe} » (InvokeCommand)"), debut_commande);
            drop(garde_commande);
            choix = Choix::Fait;
            if let Err(e) = r {
                // L'utilisateur qui annule une boîte de dialogue n'est pas une erreur
                if e.code() != ERROR_CANCELLED.to_hresult() {
                    let _ = DestroyMenu(hmenu);
                    return Err(e);
                }
            }
        }
    }
    let _ = DestroyMenu(hmenu);
    Ok(choix)
}

/// Lance une commande du menu Windows par son verbe (« properties », « Windows.ModernShare »…) sans afficher le menu
pub unsafe fn invoquer(hwnd: HWND, chemins: &[String], verbe_a: &str) -> Result<()> {
    // Même garde que le menu (QX4-a) : le gestionnaire du verbe se charge avec les extensions, parfois lentes
    if !extensions_repondent(chemins, None, false) {
        // Propriétés n'a pas besoin des extensions de menu : la fenêtre s'ouvre quand même
        if verbe_a == "properties" {
            if let Some(c) = chemins.first() {
                proprietes(hwnd, c);
                return Ok(());
            }
        }
        return Err(windows::core::Error::new(ERROR_TIMEOUT.to_hresult(), "extension de menu Windows trop lente"));
    }
    let cm: IContextMenu = objet_elements(hwnd, chemins)?;
    // Certains gestionnaires ne connaissent leurs verbes qu'après QueryContextMenu
    let hmenu = CreatePopupMenu()?;
    let _ = cm.QueryContextMenu(hmenu, 0, PREMIER, DERNIER, CMF_NORMAL);
    let a: Vec<u8> = verbe_a.bytes().chain(std::iter::once(0)).collect();
    let w = wide(verbe_a);
    let info = CMINVOKECOMMANDINFOEX {
        cbSize: std::mem::size_of::<CMINVOKECOMMANDINFOEX>() as u32,
        fMask: CMIC_MASK_UNICODE,
        hwnd,
        lpVerb: PCSTR(a.as_ptr()),
        lpVerbW: PCWSTR(w.as_ptr()),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    // La commande peut ouvrir une boîte modale (Propriétés, Partager) : voir `GardeModale`
    let garde = crate::fenetre::GardeModale::nouvelle(hwnd);
    let r = cm.InvokeCommand(&info as *const _ as *const CMINVOKECOMMANDINFO);
    drop(garde);
    let _ = DestroyMenu(hmenu);
    match r {
        Err(e) if e.code() != ERROR_CANCELLED.to_hresult() => Err(e),
        _ => Ok(()),
    }
}

/// Application capable d'ouvrir un type de fichier (sous-menu OUVRIR AVEC)
pub struct Application {
    pub nom: String,
    gestionnaire: IAssocHandler,
}

/// Applications conseillées par Windows pour cette extension (« .txt »), sans doublons
pub unsafe fn applications(ext: &str) -> Vec<Application> {
    let mut v: Vec<Application> = Vec::new();
    let w = wide(&format!(".{}", ext.trim_start_matches('.')));
    let Ok(liste) = SHAssocEnumHandlers(PCWSTR(w.as_ptr()), ASSOC_FILTER_RECOMMENDED) else { return v };
    let mut un = [None];
    let mut n = 0;
    while liste.Next(&mut un, Some(&mut n)).is_ok() && n == 1 {
        let Some(g) = un[0].take() else { break };
        let Ok(p) = g.GetUIName() else { continue };
        let nom = p.to_string().unwrap_or_default();
        CoTaskMemFree(Some(p.0 as *const _));
        if !nom.is_empty() && !v.iter().any(|a| a.nom.eq_ignore_ascii_case(&nom)) {
            v.push(Application { nom, gestionnaire: g });
        }
        if v.len() >= 12 {
            break;
        }
    }
    v
}

/// Ouvre les fichiers avec cette application
pub unsafe fn ouvrir_avec(hwnd: HWND, chemins: &[String], a: &Application) -> Result<()> {
    let donnees: IDataObject = objet_elements(hwnd, chemins)?;
    // Certaines applications montrent une boîte modale avant de s'ouvrir (voir `GardeModale`)
    let _garde = crate::fenetre::GardeModale::nouvelle(hwnd);
    a.gestionnaire.Invoke(&donnees)
}

/// Boîte « Ouvrir avec » de Windows (toutes les applications, Microsoft Store, « toujours utiliser »)
pub unsafe fn choisir_application(hwnd: HWND, chemin: &str) -> Result<()> {
    let w = wide(chemin);
    let info = OPENASINFO { pcszFile: PCWSTR(w.as_ptr()), pcszClass: PCWSTR::null(), oaifInFlags: OAIF_ALLOW_REGISTRATION | OAIF_REGISTER_EXT | OAIF_EXEC };
    // Boîte modale : voir `GardeModale`
    let _garde = crate::fenetre::GardeModale::nouvelle(hwnd);
    match SHOpenWithDialog(hwnd, &info) {
        Err(e) if e.code() != ERROR_CANCELLED.to_hresult() => Err(e),
        _ => Ok(()),
    }
}

/// Nom interne d'une commande du menu (« rename », « delete »…)
unsafe fn verbe(cm: &IContextMenu, decalage: u32) -> String {
    let mut tampon = [0u16; 64];
    if cm.GetCommandString(decalage as usize, GCS_VERBW, None, PSTR(tampon.as_mut_ptr() as *mut u8), tampon.len() as u32).is_ok() {
        let n = tampon.iter().position(|&c| c == 0).unwrap_or(0);
        String::from_utf16_lossy(&tampon[..n])
    } else {
        String::new()
    }
}

// ───────────────────────── Glisser vers une autre application ─────────────────────────

/// Glisse les éléments (bloquant jusqu'au dépôt). Le Shell fournit l'aperçu et le curseur.
pub unsafe fn glisser(hwnd: HWND, chemins: &[String]) -> Result<DROPEFFECT> {
    let donnees: IDataObject = objet_elements(hwnd, chemins)?;
    // Boucle modale jusqu'au dépôt (voir `GardeModale`)
    // Les deux appelants (`messages/souris.rs`, `bras_mousemove`, et `messages/clics.rs`, `bras_lbuttondown`) ne se servent plus de leur `&mut Fenetre` après cet appel :
    // le dessin et les minuteries continuent pendant le glisser (voir `sort_en_glisse`)
    let _garde = crate::fenetre::GardeModale::nouvelle_glisser(hwnd);
    SHDoDragDrop(hwnd, &donnees, None, DROPEFFECT_COPY | DROPEFFECT_MOVE | DROPEFFECT_LINK)
}

// ───────────────────────── Déposer dans SpaceFiles ─────────────────────────

/// Liens entre la cible de dépôt et la fenêtre
pub struct Rappels {
    /// Point écran → dossier où déposer, ou None si on ne peut pas déposer là
    pub destination: unsafe fn(HWND, POINT) -> Option<String>,
    /// Point écran → ce qu'il faut mettre en évidence (None : rien)
    pub survol: unsafe fn(HWND, Option<POINT>),
    /// Fichiers déposés : (sources, dossier, déplacer ?)
    pub deposer: unsafe fn(HWND, Vec<String>, String, bool),
    /// Fichiers déposés avec le bouton droit : (sources, dossier, point écran) — on demande quoi faire
    pub deposer_droit: unsafe fn(HWND, Vec<String>, String, POINT),
}

/// Crée un raccourci « nom - Raccourci.lnk » dans `dest` pour chaque source ; renvoie combien
pub unsafe fn raccourcis(sources: &[String], dest: &str) -> Result<usize> {
    raccourcis_crees(sources, dest).map(|v| v.len())
}

/// Comme `raccourcis`, mais rend les chemins des `.lnk` créés (l'historique les défait par la corbeille). Si l'un échoue, les
/// précédents restent en place : l'erreur ne les liste pas (`raccourcis_partiels` les garde).
pub unsafe fn raccourcis_crees(sources: &[String], dest: &str) -> Result<Vec<String>> {
    match raccourcis_partiels(sources, dest) {
        (crees, None) => Ok(crees),
        (_, Some(e)) => Err(e),
    }
}

/// Crée les raccourcis un à un et rend ce qui existe déjà même si l'un échoue (chemin trop long, destination en lecture seule) :
/// sans cela les `.lnk` déjà écrits échappent à l'historique, et Ctrl+Z ne les défait pas.
pub unsafe fn raccourcis_partiels(sources: &[String], dest: &str) -> (Vec<String>, Option<windows::core::Error>) {
    let dossier = dest.trim_end_matches('\\');
    let mut crees = Vec::new();
    for s in sources {
        match raccourci_un(s, dossier) {
            Ok(cible) => crees.push(cible),
            Err(e) => return (crees, Some(e)),
        }
    }
    (crees, None)
}

unsafe fn raccourci_un(s: &str, dossier: &str) -> Result<String> {
    let lien: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
    lien.SetPath(&HSTRING::from(s))?;
    let _ = lien.SetWorkingDirectory(&HSTRING::from(parent(s)));
    let nom: String = s.trim_end_matches('\\').rsplit('\\').next().unwrap_or(s).chars().filter(|c| *c != ':').collect();
    let mut cible = format!("{dossier}\\{nom} - Raccourci.lnk");
    let mut k = 2;
    while std::path::Path::new(&cible).exists() {
        cible = format!("{dossier}\\{nom} - Raccourci ({k}).lnk");
        k += 1;
    }
    let fichier: IPersistFile = lien.cast()?;
    fichier.Save(&HSTRING::from(cible.as_str()), TRUE)?;
    Ok(cible)
}

/// Chemins d'un glisser-déposer de fichiers (format CF_HDROP)
unsafe fn fichiers(d: &IDataObject) -> Option<Vec<String>> {
    let format = FORMATETC { cfFormat: CF_HDROP.0, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32 };
    let mut m = d.GetData(&format).ok()?;
    let hdrop = HDROP(m.u.hGlobal.0);
    let n = DragQueryFileW(hdrop, u32::MAX, None);
    let mut v = Vec::new();
    for i in 0..n {
        let len = DragQueryFileW(hdrop, i, None) as usize;
        let mut buf = vec![0u16; len + 1];
        DragQueryFileW(hdrop, i, Some(&mut buf));
        v.push(String::from_utf16_lossy(&buf[..len]));
    }
    ReleaseStgMedium(&mut m);
    if v.is_empty() {
        None
    } else {
        Some(v)
    }
}

fn parent(chemin: &str) -> &str {
    let c = chemin.trim_end_matches('\\');
    match c.rfind('\\') {
        Some(i) if i <= 2 => &c[..=i],
        Some(i) => &c[..i],
        None => c,
    }
}

fn meme_chemin(a: &str, b: &str) -> bool {
    a.trim_end_matches('\\').eq_ignore_ascii_case(b.trim_end_matches('\\'))
}

/// Effet d'un dépôt de fichiers, comme l'Explorateur : déplacer sur le même disque, copier sinon,
/// Ctrl force la copie, Maj le déplacement
fn effet_fichiers(sources: &[String], dest: &str, touches: MODIFIERKEYS_FLAGS, permis: DROPEFFECT) -> DROPEFFECT {
    // Groupe ou téléphone du volet : rien ne bouge sur le disque, la source ne doit rien effacer
    if dest.starts_with('\u{1}') {
        return if permis.0 & DROPEFFECT_COPY.0 != 0 { DROPEFFECT_COPY } else if permis.0 & DROPEFFECT_LINK.0 != 0 { DROPEFFECT_LINK } else { DROPEFFECT_NONE };
    }
    let dest_n = dest.trim_end_matches('\\').to_lowercase();
    for s in sources {
        let s_n = s.trim_end_matches('\\').to_lowercase();
        // Un dossier dans lui-même ou dans un de ses sous-dossiers
        if dest_n == s_n || dest_n.starts_with(&format!("{s_n}\\")) {
            return DROPEFFECT_NONE;
        }
    }
    let deja_la = sources.iter().all(|s| meme_chemin(parent(s), dest));
    let racine = |c: &str| c.get(..2).map(str::to_lowercase);
    let meme_disque = !dest.starts_with("\\\\") && sources.iter().all(|s| racine(s) == racine(dest));
    let voulu = if touches.0 & MK_CONTROL.0 != 0 {
        DROPEFFECT_COPY
    } else if touches.0 & MK_SHIFT.0 != 0 || meme_disque {
        DROPEFFECT_MOVE
    } else {
        DROPEFFECT_COPY
    };
    // Déplacer vers le dossier où ils sont déjà ne fait rien
    if voulu == DROPEFFECT_MOVE && deja_la {
        return DROPEFFECT_NONE;
    }
    if permis.0 & voulu.0 != 0 {
        voulu
    } else if permis.0 & DROPEFFECT_COPY.0 != 0 && !deja_la {
        DROPEFFECT_COPY
    } else {
        DROPEFFECT_NONE
    }
}

#[derive(Default)]
struct EnCours {
    donnees: Option<IDataObject>,
    /// Fichiers ordinaires : on les copie nous-mêmes (barre de progression en points)
    fichiers: Option<Vec<String>>,
    /// Autres données (pièce jointe, image d'un navigateur…) : confiées au Shell du dossier visé
    shell: Option<(String, IDropTarget)>,
    effet: DROPEFFECT,
    /// Glisser avec le bouton droit : au dépôt, un menu demande quoi faire
    droit: bool,
}

#[implement(IDropTarget)]
pub struct Depot {
    fenetre: isize,
    rappels: Rappels,
    aide: Option<IDropTargetHelper>,
    etat: RefCell<EnCours>,
}

impl Depot {
    pub fn nouveau(hwnd: HWND, rappels: Rappels) -> IDropTarget {
        let aide = unsafe { CoCreateInstance(&CLSID_DragDropHelper, None, CLSCTX_INPROC_SERVER).ok() };
        Depot { fenetre: hwnd.0 as isize, rappels, aide, etat: RefCell::new(EnCours::default()) }.into()
    }

    fn hwnd(&self) -> HWND {
        HWND(self.fenetre as *mut _)
    }

    /// Calcule l'effet au point donné, et prépare le dépôt Shell si besoin
    unsafe fn survoler(&self, touches: MODIFIERKEYS_FLAGS, pt: &POINTL, effet: *mut DROPEFFECT) {
        let p = POINT { x: pt.x, y: pt.y };
        let permis = *effet;
        let dest = (self.rappels.destination)(self.hwnd(), p);
        // L'emprunt ne dure que le temps de copier l'état : DragEnter/DragOver/DragLeave du dossier Shell visé peuvent pomper des messages,
        // et OLE rappeler notre propre DragOver ; un `borrow_mut` encore tenu y paniquerait, donc abandon (`panic = abort`, QUI5-a).
        // Le dépôt Shell actuel est sorti de l'état pendant les appels COM, puis remis.
        let (fichiers, donnees, shell_actuel) = {
            let mut e = self.etat.borrow_mut();
            (e.fichiers.clone(), e.donnees.clone(), e.shell.take())
        };
        let mut shell = shell_actuel;
        let resultat = match (&dest, fichiers) {
            (None, _) => DROPEFFECT_NONE,
            (Some(d), Some(f)) => effet_fichiers(&f, d, touches, permis),
            (Some(d), None) => {
                // Le dossier visé a changé : on quitte l'ancien dépôt Shell et on entre dans le nouveau
                if shell.as_ref().is_none_or(|(c, _)| !meme_chemin(c, d)) {
                    if let Some((_, ancien)) = shell.take() {
                        let _ = ancien.DragLeave();
                    }
                    if let (Ok(cible), Some(donnees)) = (dossier_shell(d).and_then(|s| s.CreateViewObject::<_, IDropTarget>(self.hwnd())), &donnees) {
                        let mut ef = permis;
                        if cible.DragEnter(donnees, touches, *pt, &mut ef).is_ok() {
                            shell = Some((d.clone(), cible));
                        }
                    }
                }
                match &shell {
                    Some((_, cible)) => {
                        let mut ef = permis;
                        if cible.DragOver(touches, *pt, &mut ef).is_ok() {
                            ef
                        } else {
                            DROPEFFECT_NONE
                        }
                    }
                    None => DROPEFFECT_NONE,
                }
            }
        };
        {
            let mut e = self.etat.borrow_mut();
            e.shell = shell;
            e.effet = resultat;
        }
        *effet = resultat;
        (self.rappels.survol)(self.hwnd(), if resultat == DROPEFFECT_NONE { None } else { Some(p) });
    }

    unsafe fn terminer(&self) {
        // DragLeave du Shell hors de l'emprunt : une ré-entrée y trouverait l'état déjà pris (QUI5-a)
        let shell = self.etat.borrow_mut().shell.take();
        if let Some((_, cible)) = shell {
            let _ = cible.DragLeave();
        }
        *self.etat.borrow_mut() = EnCours::default();
        (self.rappels.survol)(self.hwnd(), None);
    }
}

#[allow(non_snake_case)]
impl IDropTarget_Impl for Depot_Impl {
    fn DragEnter(&self, donnees: Option<&IDataObject>, touches: MODIFIERKEYS_FLAGS, pt: &POINTL, effet: *mut DROPEFFECT) -> Result<()> {
        unsafe {
            {
                let mut e = self.etat.borrow_mut();
                *e = EnCours::default();
                e.donnees = donnees.cloned();
                e.fichiers = donnees.and_then(|d| fichiers(d));
                e.droit = touches.0 & MK_RBUTTON.0 != 0;
            }
            if let (Some(aide), Some(d)) = (&self.aide, donnees) {
                let _ = aide.DragEnter(self.hwnd(), d, &POINT { x: pt.x, y: pt.y }, *effet);
            }
            self.survoler(touches, pt, effet);
        }
        Ok(())
    }

    fn DragOver(&self, touches: MODIFIERKEYS_FLAGS, pt: &POINTL, effet: *mut DROPEFFECT) -> Result<()> {
        unsafe {
            self.survoler(touches, pt, effet);
            if let Some(aide) = &self.aide {
                let _ = aide.DragOver(&POINT { x: pt.x, y: pt.y }, *effet);
            }
        }
        Ok(())
    }

    fn DragLeave(&self) -> Result<()> {
        unsafe {
            if let Some(aide) = &self.aide {
                let _ = aide.DragLeave();
            }
            self.terminer();
        }
        Ok(())
    }

    fn Drop(&self, donnees: Option<&IDataObject>, touches: MODIFIERKEYS_FLAGS, pt: &POINTL, effet: *mut DROPEFFECT) -> Result<()> {
        unsafe {
            self.survoler(touches, pt, effet);
            if let (Some(aide), Some(d)) = (&self.aide, donnees) {
                let _ = aide.Drop(d, &POINT { x: pt.x, y: pt.y }, *effet);
            }
            let p = POINT { x: pt.x, y: pt.y };
            let dest = (self.rappels.destination)(self.hwnd(), p);
            let mut e = self.etat.borrow_mut();
            if *effet != DROPEFFECT_NONE {
                if let (Some(d), Some(f)) = (dest, e.fichiers.take()) {
                    let deplacer = *effet == DROPEFFECT_MOVE;
                    let droit = e.droit;
                    drop(e);
                    if droit {
                        // La source ne doit rien effacer : c'est le menu qui décidera
                        *effet = DROPEFFECT_COPY;
                        (self.rappels.deposer_droit)(self.hwnd(), f, d, p);
                    } else {
                        (self.rappels.deposer)(self.hwnd(), f, d, deplacer);
                    }
                    self.terminer();
                    return Ok(());
                }
                if let (Some((_, cible)), Some(d)) = (e.shell.take(), donnees) {
                    drop(e);
                    let _ = cible.Drop(d, touches, *pt, effet);
                    self.terminer();
                    return Ok(());
                }
            }
            drop(e);
            self.terminer();
        }
        Ok(())
    }
}

/// Menus Win32 (clic droit) en thème sombre ou clair selon le thème de la fenêtre : fonctions non documentées d'uxtheme,
/// utilisées par l'Explorateur. À rappeler quand le thème change (le menu est recréé à chaque clic droit).
///
/// Ordinaux 135 (SetPreferredAppMode) et 136 (FlushMenuThemes) : valables depuis Windows 10 1903 (build 18362) ; en 1809 le
/// 135 est AllowDarkModeForApp (BOOL), sans effet utile ici. Le projet cible Windows 11 : introuvables, on ne fait rien.
pub fn menus_theme(clair: bool) {
    use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress, LoadLibraryW};
    // SAFETY: appelée sur le fil d'interface. uxtheme.dll est déjà chargée dans tout processus à fenêtres (GetModuleHandleW
    // ne compte pas de référence : rien à libérer) ; en dernier recours on la charge une fois, elle reste ensuite chargée.
    // Chaque adresse est transmutée vers la signature réelle de l'ordinal (SetPreferredAppMode(int) -> int,
    // FlushMenuThemes() sans argument) et n'est appelée que si GetProcAddress l'a trouvée.
    unsafe {
        let ux = match GetModuleHandleW(windows::core::w!("uxtheme.dll")) {
            Ok(m) => m,
            Err(_) => match LoadLibraryW(windows::core::w!("uxtheme.dll")) {
                Ok(m) => m,
                Err(_) => return,
            },
        };
        // 135 : SetPreferredAppMode(ForceDark = 2, ForceLight = 3), 136 : FlushMenuThemes
        if let Some(f) = GetProcAddress(ux, PCSTR(135 as *const u8)) {
            let f: unsafe extern "system" fn(i32) -> i32 = std::mem::transmute(f);
            f(if clair { 3 } else { 2 });
        }
        if let Some(f) = GetProcAddress(ux, PCSTR(136 as *const u8)) {
            let f: unsafe extern "system" fn() = std::mem::transmute(f);
            f();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    /// Une sonde bloquée à jamais finit par être abandonnée, sans quoi les menus restent réduits jusqu'au redémarrage (ZR-07)
    #[test]
    fn une_sonde_bloquee_est_perimee_apres_deux_minutes() {
        assert!(!sonde_perimee(1_000, 1_000 + 119_999));
        assert!(sonde_perimee(1_000, 1_000 + 120_000));
        assert!(!sonde_perimee(5_000, 1_000), "horloge en arrière : jamais périmée");
    }

    /// Une extension lente n'est pas attendue au-delà du délai ; une sonde encore en cours bloque les suivantes sans attente ;
    /// le drapeau retombe quand le travail finit, même après l'abandon
    #[test]
    fn sonde_rend_la_main_au_delai_et_ne_s_empile_pas() {
        static EN_COURS: AtomicBool = AtomicBool::new(false);
        let debut = std::time::Instant::now();
        let lent = sonder(&EN_COURS, Duration::from_millis(60), || {
            std::thread::sleep(Duration::from_millis(400));
            7
        });
        assert_eq!(lent, None);
        assert!(debut.elapsed() < Duration::from_millis(300), "l'attente est bornée par le délai");
        // Sonde précédente toujours en cours : refus immédiat
        let t = std::time::Instant::now();
        assert_eq!(sonder(&EN_COURS, Duration::from_secs(5), || 1), None);
        assert!(t.elapsed() < Duration::from_millis(100));
        // Quand le travail abandonné a fini, une nouvelle sonde est possible
        std::thread::sleep(Duration::from_millis(600));
        assert!(!EN_COURS.load(Ordering::Acquire));
        assert_eq!(sonder(&EN_COURS, Duration::from_secs(5), || 42), Some(42));
        assert!(!EN_COURS.load(Ordering::Acquire));
    }

    /// La sonde du vrai menu construit le menu d'un dossier réel puis rend la main (aucune fenêtre affichée)
    #[test]
    fn sonde_du_menu_windows_repond_pour_un_dossier_temporaire() {
        static EN_COURS: AtomicBool = AtomicBool::new(false);
        let d = std::env::temp_dir().to_string_lossy().into_owned();
        let r = sonder(&EN_COURS, Duration::from_secs(20), move || unsafe { construire_a_blanc(&[], Some(&d), false) });
        assert!(r.is_some());
    }

    /// Un vrai `.lnk` est écrit par l'API shell, sans écraser un raccourci du même nom (« (2) »), et les chemins créés sont rendus
    #[test]
    fn raccourcis_crees_ecrit_de_vrais_lnk_sans_ecraser() {
        // SAFETY: fil de test, COM initialisé ici ; les chaînes vivent pendant les appels
        unsafe {
            let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED);
            let dossier = std::env::temp_dir().join("spacefiles-test-raccourcis");
            let _ = std::fs::remove_dir_all(&dossier);
            std::fs::create_dir_all(&dossier).unwrap();
            let source = dossier.join("cible.txt");
            std::fs::write(&source, b"x").unwrap();
            let (s, d) = (source.to_string_lossy().to_string(), dossier.to_string_lossy().to_string());
            let premier = raccourcis_crees(&[s.clone()], &d).expect("premier raccourci");
            let second = raccourcis_crees(&[s.clone()], &d).expect("second raccourci");
            assert_eq!(premier.len(), 1);
            assert!(premier[0].ends_with("cible.txt - Raccourci.lnk"), "{premier:?}");
            assert!(second[0].ends_with("cible.txt - Raccourci (2).lnk"), "{second:?}");
            assert!(std::fs::metadata(&premier[0]).unwrap().len() > 0 && std::path::Path::new(&second[0]).exists());
            assert_eq!(raccourcis(&[s], &d).unwrap(), 1);
            let _ = std::fs::remove_dir_all(&dossier);
        }
    }
}
