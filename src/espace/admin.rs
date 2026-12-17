// E10 : lectures qui demandent l'administrateur (hibernation, points de restauration, magasin de composants Windows).
//
// Le résident n'est jamais élevé. Seule exception, voulue : la commande « Administrateur » (`commandes/mod.rs`) ouvre une
// NOUVELLE fenêtre élevée sur le dossier courant, après l'UAC. Ici, un geste explicite sur la page (touche M) lance un SECOND processus,
// `spacefiles.exe --admin lecture-systeme`, par `ShellExecuteExW` verbe `runas` : l'UAC s'affiche à chaque fois, rien n'est
// mémorisé. Le processus élevé n'accepte qu'une action d'une liste fermée (`Admin`), appelle les exécutables de Windows par
// chemin absolu (dossier système demandé à Windows, pas à l'environnement) et rend ses chiffres par un tube nommé que le parent a créé (réservé aux
// Administrateurs) : le processus élevé n'écrit jamais dans le profil de l'utilisateur. Chiffre absent = « non mesuré », jamais 0.
// Conception validée le 23/11/2026 : `docs/espace/CONCEPTION-E10-E16.md` (A : même exe ; C : sans /ResetBase). La décision B
// (lecture seule) a été levée par l'auteur le 23/11/2026 : trois actions d'écriture, listées dans `Admin` et lancées depuis
// la page OUTILS (`outils.rs`) derrière une carte de confirmation ; aucune ne reçoit de chemin en argument.

use std::path::PathBuf;

// ───────────────────── QS1-a : empreinte de l'exe avant l'élévation ─────────────────────
//
// Menace visée : un exe remplacé sur le disque pendant que l'application tourne, puis lancé avec les droits d'administrateur par
// notre propre `runas`. Mesure : (1) l'empreinte SHA-256 de l'exe est prise au premier usage de la session (en fil de fond après
// la première image, sinon à la demande : jamais avant `ShowWindow`) et gardée en mémoire ; (2) juste avant `runas`, le parent
// recalcule et compare (c'est LA vérification qui a une valeur : elle refuse l'UAC si l'exe a changé depuis le début de la session) ;
// (3) pour `--admin`, le parent passe l'empreinte annoncée en 4e argument et le processus élevé recalcule la sienne avant d'agir
// (code 9 si elle diffère ou manque).
// LIMITES, dites sans fard : (3) n'est PAS une défense de sécurité, seulement un contrôle de cohérence de version (parent et
// élevé sont bien le même exe). Un exe piégé n'appellerait jamais `verifier_annonce` : il ferait ce qu'il veut dès son lancement,
// et l'empreinte annoncée passe en clair dans la ligne de commande. Il reste aussi une fenêtre (TOCTOU) entre la lecture de l'exe
// par le parent et son chargement par Windows. Ni l'une ni l'autre ne protège d'un exe déjà piégé au premier usage. La vraie
// défense serait d'installer l'exe sous Program Files (dossier non modifiable sans droits d'administrateur) ou de le signer
// (Authenticode) et de faire vérifier la signature par Windows. La commande « Administrateur » (fenêtre élevée complète) n'est
// vérifiée que côté parent.

/// Message de barre d'état quand l'exe a changé depuis le premier usage de la session
pub const MSG_EXE_MODIFIE: &str = "EXE MODIFIÉ DEPUIS LE DÉMARRAGE : ÉLÉVATION REFUSÉE";

/// Code de sortie du processus élevé qui refuse de s'exécuter (exe différent de l'annonce)
pub const CODE_EXE_REFUSE: i32 = 9;

/// Pourquoi l'élévation est refusée
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum RefusExe {
    /// L'empreinte actuelle diffère de la référence (ou de l'annonce du parent)
    Modifie,
    /// L'exe n'a pas pu être lu : sans preuve, pas d'élévation
    Illisible(String),
}

impl RefusExe {
    pub fn message(&self) -> String {
        match self {
            RefusExe::Modifie => MSG_EXE_MODIFIE.to_string(),
            RefusExe::Illisible(e) => format!("EXE ILLISIBLE ({e}) : ÉLÉVATION REFUSÉE"),
        }
    }
}

/// Une empreinte SHA-256 en hexadécimal : 64 chiffres, casse libre
pub fn empreinte_valide(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|c| c.is_ascii_hexdigit())
}

/// Même empreinte, sans tenir compte de la casse ; une valeur mal formée ne correspond jamais
pub fn empreintes_egales(a: &str, b: &str) -> bool {
    empreinte_valide(a) && empreinte_valide(b) && a.eq_ignore_ascii_case(b)
}

/// Logique pure : la référence (ou l'annonce) et l'empreinte du moment concordent-elles ? Renvoie l'empreinte du moment.
pub fn comparer(reference: &Result<String, String>, actuelle: &Result<String, String>) -> Result<String, RefusExe> {
    let reference = reference.as_ref().map_err(|e| RefusExe::Illisible(e.clone()))?;
    let actuelle = actuelle.as_ref().map_err(|e| RefusExe::Illisible(e.clone()))?;
    if empreintes_egales(reference, actuelle) { Ok(actuelle.clone()) } else { Err(RefusExe::Modifie) }
}

fn empreinte_de_l_exe() -> Result<String, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    crate::outils::empreinte(&exe.to_string_lossy())
}

/// Seul un SUCCÈS est mémorisé : un échec de lecture passager (antivirus qui verrouille l'exe) ne doit pas interdire l'élévation
/// pour toute la session.
static REFERENCE_EXE: std::sync::OnceLock<String> = std::sync::OnceLock::new();

/// Prend (si ce n'est pas déjà fait) l'empreinte de référence : appelée dans un fil après la première image ; la première
/// demande d'élévation la prend elle-même si le fil n'a pas fini. Deux calculs simultanés sont possibles (rares) : le premier
/// résultat gardé fait foi.
pub fn memoriser_empreinte_de_reference() -> Result<String, String> {
    if let Some(h) = REFERENCE_EXE.get() {
        return Ok(h.clone());
    }
    let h = empreinte_de_l_exe()?;
    Ok(REFERENCE_EXE.get_or_init(|| h).clone())
}

/// À appeler (hors fil d'interface si possible) juste avant `runas` : renvoie l'empreinte à annoncer à l'élevé
pub fn verifier_avant_elevation() -> Result<String, RefusExe> {
    comparer(&memoriser_empreinte_de_reference(), &empreinte_de_l_exe())
}

/// Côté processus élevé : l'exe courant est-il celui que le parent a annoncé ? (annonce absente ou mal formée : non)
pub fn verifier_annonce(annoncee: Option<&str>, actuelle: &Result<String, String>) -> Result<(), RefusExe> {
    match annoncee {
        Some(a) if empreinte_valide(a) => comparer(&Ok(a.to_string()), actuelle).map(|_| ()),
        _ => Err(RefusExe::Modifie),
    }
}

/// Les seules actions que le processus élevé accepte
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Admin {
    /// Taille de `hiberfil.sys`, des points de restauration et du magasin de composants : trois lectures
    LectureSysteme,
    /// `DISM /Online /Cleanup-Image /StartComponentCleanup` (sans /ResetBase)
    NettoyageComposants,
    /// `vssadmin resize shadowstorage` : plafond de `PLAFOND_RESTAURATION_GO` Go sur le lecteur de Windows
    ReductionRestauration,
    /// `wsl --shutdown` puis `diskpart compact vdisk` sur chaque `.vhdx` que `outils::candidats_vhdx` trouve (liste recalculée ici)
    CompactageVhdx,
    /// Pose la sous-clé WER `LocalDumps\spacefiles.exe` dans HKLM (`plantages.rs`) : valeurs fixes, aucun chemin reçu
    ActiverRapportsPlantage,
    /// Retire cette sous-clé
    DesactiverRapportsPlantage,
}

impl Admin {
    pub fn nom(self) -> &'static str {
        match self {
            Admin::LectureSysteme => "lecture-systeme",
            Admin::NettoyageComposants => "nettoyage-composants",
            Admin::ReductionRestauration => "reduction-restauration",
            Admin::CompactageVhdx => "compactage-vhdx",
            Admin::ActiverRapportsPlantage => "rapports-plantage-activer",
            Admin::DesactiverRapportsPlantage => "rapports-plantage-desactiver",
        }
    }

    /// `None` pour tout argument inconnu : le processus élevé sort alors sans rien faire (code 2)
    pub fn depuis_arg(a: &str) -> Option<Admin> {
        match a {
            "lecture-systeme" => Some(Admin::LectureSysteme),
            "nettoyage-composants" => Some(Admin::NettoyageComposants),
            "reduction-restauration" => Some(Admin::ReductionRestauration),
            "compactage-vhdx" => Some(Admin::CompactageVhdx),
            "rapports-plantage-activer" => Some(Admin::ActiverRapportsPlantage),
            "rapports-plantage-desactiver" => Some(Admin::DesactiverRapportsPlantage),
            _ => None,
        }
    }

    /// Délai d'attente du processus élevé, en millisecondes : DISM et diskpart sont longs, les lectures non
    pub fn delai_ms(self) -> u32 {
        match self {
            Admin::LectureSysteme | Admin::ActiverRapportsPlantage | Admin::DesactiverRapportsPlantage => 180_000,
            Admin::NettoyageComposants | Admin::CompactageVhdx => 1_800_000,
            Admin::ReductionRestauration => 300_000,
        }
    }
}

/// Ce que le processus élevé a pu lire (octets) ; `None` = non mesuré
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Mesures {
    pub hibernation: Option<u64>,
    pub restauration: Option<u64>,
    pub composants: Option<u64>,
}

/// Issue d'un lancement élevé
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Issue {
    Fait(Mesures),
    /// L'UAC a été refusé (erreur 1223) : rien n'a été lu
    Refuse,
    Echec(String),
}

/// Taille lue dans une ligne de sortie d'outil, `12,34 GB` ou `7.12 Go` (après le dernier `:`), en octets
pub fn taille_de_ligne(ligne: &str) -> Option<u64> {
    let apres = ligne.rsplit(':').next()?;
    let mut it = apres.chars().skip_while(|c| !c.is_ascii_digit()).peekable();
    let mut nombre = String::new();
    while let Some(&c) = it.peek() {
        if c.is_ascii_digit() {
            nombre.push(c);
        } else if c == '.' || c == ',' {
            nombre.push('.');
        } else if c == '\u{a0}' || c == '\u{202f}' || c == ' ' {
            // Séparateur de milliers français (« 1 234,5 Go ») : seulement s'il est suivi d'un chiffre
            let mut suite = it.clone();
            suite.next();
            if !suite.peek().is_some_and(|d| d.is_ascii_digit()) {
                break;
            }
        } else {
            break;
        }
        it.next();
    }
    let valeur: f64 = nombre.parse().ok()?;
    let unite: String = it.skip_while(|c| c.is_whitespace() || *c == '\u{a0}' || *c == '\u{202f}').take_while(|c| c.is_alphabetic()).collect::<String>().to_lowercase();
    let facteur: f64 = match unite.as_str() {
        "o" | "b" | "octets" | "bytes" => 1.0,
        "ko" | "kb" => 1024.0,
        "mo" | "mb" => 1024.0 * 1024.0,
        "go" | "gb" => 1024.0 * 1024.0 * 1024.0,
        "to" | "tb" => 1024.0 * 1024.0 * 1024.0 * 1024.0,
        _ => return None,
    };
    let octets = valeur * facteur;
    (octets.is_finite() && octets >= 0.0).then_some(octets as u64)
}

/// `vssadmin list shadowstorage` : somme de l'espace utilisé par les points de restauration (un volume par bloc).
/// Libellés anglais ou français ; `None` si aucune ligne reconnue.
pub fn restauration_depuis_vssadmin(sortie: &str) -> Option<u64> {
    let mut somme: Option<u64> = None;
    for l in sortie.lines() {
        let m = l.to_lowercase();
        let utilise = (m.contains("used") && m.contains("shadow")) || (m.contains("utilis") && (m.contains("stockage") || m.contains("cliché") || m.contains("clich")));
        if utilise && l.contains(':') {
            if let Some(o) = taille_de_ligne(l) {
                somme = Some(somme.unwrap_or(0).saturating_add(o));
            }
        }
    }
    somme
}

/// `DISM /Analyze­ComponentStore` : la taille réelle du magasin de composants (libellé anglais « Actual Size… » ou français « …réelle… »)
pub fn composants_depuis_dism(sortie: &str) -> Option<u64> {
    for l in sortie.lines() {
        let m = l.to_lowercase();
        let reelle = m.contains("actual size") || (m.contains("taille") && m.contains("magasin") && m.contains("elle"));
        if reelle && l.contains(':') {
            return taille_de_ligne(l);
        }
    }
    None
}

/// Le JSON du résultat : des nombres ou `null`, jamais de texte libre
pub fn vers_json(m: &Mesures) -> String {
    let n = |o: Option<u64>| o.map_or("null".to_string(), |v| v.to_string());
    format!("{{\"action\":\"lecture-systeme\",\"hibernation\":{},\"restauration\":{},\"composants\":{}}}", n(m.hibernation), n(m.restauration), n(m.composants))
}

/// Relit le JSON : tout champ inconnu est ignoré, un champ qui n'est pas un entier ≥ 0 vaut « non mesuré »
pub fn depuis_json(texte: &str) -> Option<Mesures> {
    use crate::eco::json::{analyser_json, champ, Json};
    if texte.len() > 64 * 1024 {
        return None;
    }
    let Json::Objet(o) = analyser_json(texte)? else { return None };
    let lire = |cle: &str| match champ(&o, cle) {
        Some(Json::Nombre(n)) if n.is_finite() && *n >= 0.0 && n.fract() == 0.0 => Some(*n as u64),
        _ => None,
    };
    Some(Mesures { hibernation: lire("hibernation"), restauration: lire("restauration"), composants: lire("composants") })
}

/// Dossier de Windows (`GetSystemDirectoryW`), jamais une variable d'environnement : le processus élevé reconstruit son
/// environnement depuis `HKCU\Environment`, que n'importe quel processus de l'utilisateur peut écrire (détournement de `SystemRoot`).
fn dossier_systeme() -> PathBuf {
    use windows::Win32::System::SystemInformation::GetSystemDirectoryW;
    let mut tampon = [0u16; 260];
    // SAFETY : le tampon local est valide pour sa longueur ; l'appel rend le nombre de caractères écrits (0 = échec).
    let n = unsafe { GetSystemDirectoryW(Some(&mut tampon)) } as usize;
    if n == 0 || n >= tampon.len() {
        return PathBuf::from("C:\\Windows\\System32");
    }
    PathBuf::from(String::from_utf16_lossy(&tampon[..n]))
}

fn systeme32(exe: &str) -> PathBuf {
    dossier_systeme().join(exe)
}

fn sortie_de(exe: &str, args: &[&str]) -> Option<String> {
    use std::os::windows::process::CommandExt;
    let o = std::process::Command::new(systeme32(exe)).args(args).creation_flags(0x0800_0000).stdin(std::process::Stdio::null()).output().ok()?;
    Some(String::from_utf8_lossy(&o.stdout).into_owned())
}

/// Lance un exécutable de Windows (chemin absolu) sans fenêtre ; `entree` va sur son entrée standard. Rend (succès, sortie).
fn lancer(exe: &str, args: &[&str], entree: Option<&str>) -> Option<(bool, String)> {
    use std::io::Write;
    use std::os::windows::process::CommandExt;
    use std::process::Stdio;
    let mut c = std::process::Command::new(systeme32(exe));
    c.args(args).creation_flags(0x0800_0000).stdin(if entree.is_some() { Stdio::piped() } else { Stdio::null() }).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut enfant = c.spawn().ok()?;
    if let (Some(texte), Some(mut stdin)) = (entree, enfant.stdin.take()) {
        let _ = stdin.write_all(texte.as_bytes());
    }
    let o = enfant.wait_with_output().ok()?;
    Some((o.status.success(), String::from_utf8_lossy(&o.stdout).into_owned()))
}

fn lecteur_systeme() -> String {
    // Le lecteur de Windows vient du dossier système (`C:\Windows\System32`), pas de `SystemDrive`
    dossier_systeme().to_string_lossy().chars().take(2).collect()
}

fn lire_systeme() -> Mesures {
    let lecteur = lecteur_systeme();
    let hibernation = std::fs::metadata(format!("{lecteur}\\hiberfil.sys")).ok().map(|m| m.len());
    let restauration = sortie_de("vssadmin.exe", &["list", "shadowstorage"]).and_then(|s| restauration_depuis_vssadmin(&s));
    let composants = sortie_de("dism.exe", &["/Online", "/Cleanup-Image", "/AnalyzeComponentStore"]).and_then(|s| composants_depuis_dism(&s));
    Mesures { hibernation, restauration, composants }
}

/// Dans le processus élevé : fait l'action (aucune écriture ailleurs que dans le tube du parent, sauf ce que l'outil de
/// Windows fait lui-même). `Err(code)` : l'outil a échoué, le code est celui du processus.
fn executer(a: Admin) -> Result<Mesures, i32> {
    match a {
        Admin::LectureSysteme => Ok(lire_systeme()),
        Admin::NettoyageComposants => {
            let (ok, _) = lancer("dism.exe", &["/Online", "/Cleanup-Image", "/StartComponentCleanup"], None).ok_or(4)?;
            if !ok {
                return Err(4);
            }
            Ok(Mesures { composants: sortie_de("dism.exe", &["/Online", "/Cleanup-Image", "/AnalyzeComponentStore"]).and_then(|s| composants_depuis_dism(&s)), ..Default::default() })
        }
        Admin::ReductionRestauration => {
            let l = lecteur_systeme();
            let (pour, sur, max) = (format!("/For={l}"), format!("/On={l}"), format!("/MaxSize={}GB", super::outils::PLAFOND_RESTAURATION_GO));
            let (ok, _) = lancer("vssadmin.exe", &["resize", "shadowstorage", &pour, &sur, &max], None).ok_or(4)?;
            if !ok {
                return Err(4);
            }
            Ok(Mesures { restauration: sortie_de("vssadmin.exe", &["list", "shadowstorage"]).and_then(|s| restauration_depuis_vssadmin(&s)), ..Default::default() })
        }
        Admin::ActiverRapportsPlantage | Admin::DesactiverRapportsPlantage => {
            crate::plantages::ecrire_hklm(a == Admin::ActiverRapportsPlantage).map(|_| Mesures::default()).map_err(|_| crate::plantages::CODE_ECHEC_REGISTRE)
        }
        Admin::CompactageVhdx => {
            // Le dossier local vient du Shell, pas de l'environnement que le processus élevé a reconstruit depuis HKCU
            let local = super::outils::dossier_local().ok_or(4)?;
            let fichiers = super::outils::candidats_vhdx(&local);
            if fichiers.is_empty() {
                return Err(5);
            }
            // WSL arrêté : sans cela le disque est ouvert et `attach` échoue. Un échec ici n'arrête pas : diskpart le dira.
            let _ = lancer("wsl.exe", &["--shutdown"], None);
            let mut echecs = 0;
            for f in &fichiers {
                match lancer("diskpart.exe", &[], Some(&super::outils::script_diskpart(f))) {
                    Some((true, _)) => {}
                    _ => echecs += 1,
                }
            }
            if echecs == fichiers.len() { Err(6) } else { Ok(Mesures::default()) }
        }
    }
}

/// Forme du nom de tube accepté par le processus élevé : `spacefiles-admin-` puis 8 à 64 chiffres hexadécimaux
const PREFIXE_TUBE: &str = "spacefiles-admin-";

pub fn nom_de_tube_valide(nom: &str) -> bool {
    match nom.strip_prefix(PREFIXE_TUBE) {
        Some(h) => (8..=64).contains(&h.len()) && h.bytes().all(|c| c.is_ascii_hexdigit()),
        None => false,
    }
}

/// Nom imprévisible d'un coup d'œil : heure, identifiant du processus et compteur mélangés (la DACL du tube est la vraie garde)
fn nom_de_tube_neuf() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static N: AtomicU64 = AtomicU64::new(0);
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos() as u64);
    let mut x = t ^ (std::process::id() as u64).rotate_left(32) ^ N.fetch_add(1, Ordering::Relaxed).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    x ^= x >> 33;
    x = x.wrapping_mul(0xFF51_AFD7_ED55_8CCD);
    x ^= x >> 33;
    format!("{PREFIXE_TUBE}{:016x}{:08x}", x, std::process::id())
}

/// Point d'entrée de `spacefiles.exe --admin <action> <tube>` (appelé tout au début de `main`). Code de sortie : 0 fait,
/// 2 action, nom de tube ou empreinte absents ou mal formés, 3 résultat non écrit, 4 à 7 outil en échec, 9 exe différent de l'empreinte annoncée par le
/// parent (QS1-a : rien n'est exécuté). Le processus élevé n'écrit QUE dans le tube que le parent a créé :
/// aucun chemin du profil (dont l'environnement est reconstruit côté élevé) n'est touché.
pub fn main_admin(arg: Option<&str>, tube: Option<&str>, empreinte: Option<&str>) -> i32 {
    use std::io::Write;
    use std::os::windows::fs::OpenOptionsExt;
    let Some(a) = arg.and_then(Admin::depuis_arg) else { return 2 };
    let Some(tube) = tube.filter(|t| nom_de_tube_valide(t)) else { return 2 };
    if !empreinte.is_some_and(empreinte_valide) {
        return 2;
    }
    // Contrôle de COHÉRENCE DE VERSION, pas une sécurité : un exe piégé n'appellerait jamais cette fonction (voir l'en-tête, QS1-a).
    // Il évite seulement d'agir si le disque a changé entre l'annonce du parent et ce lancement.
    if verifier_annonce(empreinte, &empreinte_de_l_exe()).is_err() {
        return CODE_EXE_REFUSE;
    }
    let m = match executer(a) {
        Ok(m) => m,
        Err(code) => return code,
    };
    // SECURITY_SQOS_PRESENT est ajouté par la bibliothèque ; SECURITY_IDENTIFICATION (0x10000) : un faux serveur qui aurait
    // pris le nom ne pourrait pas se faire passer pour nous
    let ouverture = std::fs::OpenOptions::new().write(true).security_qos_flags(0x0001_0000).open(format!("\\\\.\\pipe\\{tube}"));
    match ouverture {
        Ok(mut f) => {
            if f.write_all(vers_json(&m).as_bytes()).is_ok() { 0 } else { 3 }
        }
        Err(_) => 3,
    }
}

/// Administrateurs et SYSTEM seulement
const SDDL_ELEVE: &str = "D:P(A;;GA;;;BA)(A;;GA;;;SY)";

/// Le tube du parent : une seule instance, entrante, réservée aux Administrateurs et à SYSTEM (le processus élevé en fait partie)
struct Tube(windows::Win32::Foundation::HANDLE);

// SAFETY : un handle de tube peut changer de fil ; un seul fil à la fois s'en sert (le fil lecteur), puis le parent le ferme.
unsafe impl Send for Tube {}
unsafe impl Sync for Tube {}

impl Tube {
    /// `sddl` : la DACL du tube (`SDDL_ELEVE` en production ; un test, qui ne tourne pas élevé, en passe une plus large)
    fn creer(nom: &str, sddl: &str) -> Option<Tube> {
        use windows::core::{HSTRING, PCWSTR};
        use windows::Win32::Foundation::{LocalFree, HLOCAL};
        use windows::Win32::Security::Authorization::{ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1};
        use windows::Win32::Security::{PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES};
        use windows::Win32::Storage::FileSystem::{FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_INBOUND};
        use windows::Win32::System::Pipes::{CreateNamedPipeW, PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_WAIT};
        let chemin = HSTRING::from(format!("\\\\.\\pipe\\{nom}"));
        let sddl = HSTRING::from(sddl);
        // SAFETY : `chemin` et le SDDL sont terminés par 0 et vivent pendant l'appel ; `sd` est alloué par Windows et libéré par
        // LocalFree après CreateNamedPipeW (qui garde sa copie) ; `attributs` vit jusqu'à la fin de l'appel, `nLength` exact.
        unsafe {
            let mut sd = PSECURITY_DESCRIPTOR::default();
            ConvertStringSecurityDescriptorToSecurityDescriptorW(PCWSTR(sddl.as_ptr()), SDDL_REVISION_1, &mut sd, None).ok()?;
            let attributs = SECURITY_ATTRIBUTES { nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32, lpSecurityDescriptor: sd.0, bInheritHandle: false.into() };
            let h = CreateNamedPipeW(
                PCWSTR(chemin.as_ptr()),
                PIPE_ACCESS_INBOUND | FILE_FLAG_FIRST_PIPE_INSTANCE,
                PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
                1,
                0,
                4096,
                0,
                Some(&attributs),
            );
            let _ = LocalFree(HLOCAL(sd.0));
            (!h.is_invalid()).then_some(Tube(h))
        }
    }

    /// Attend le client, puis lit jusqu'à la fin du tube ou 64 Kio + 1 octet (la limite est vérifiée par `depuis_json`)
    fn lire_tout(&self) -> Vec<u8> {
        use windows::Win32::Foundation::{GetLastError, ERROR_NO_DATA, ERROR_PIPE_CONNECTED};
        use windows::Win32::Storage::FileSystem::ReadFile;
        use windows::Win32::System::Pipes::ConnectNamedPipe;
        let mut sortie = Vec::new();
        // SAFETY : `self.0` est un handle de tube valide tant que le `Tube` vit (fermé par Drop, après que ce fil a fini
        // grâce au compteur de références) ; les tampons de lecture sont locaux et valides pour leur longueur.
        unsafe {
            // Le client peut déjà être venu (PIPE_CONNECTED) et reparti (NO_DATA) : ce qu'il a écrit reste lisible
            if ConnectNamedPipe(self.0, None).is_err() {
                let e = GetLastError();
                if e != ERROR_PIPE_CONNECTED && e != ERROR_NO_DATA {
                    return sortie;
                }
            }
            let mut tampon = [0u8; 4096];
            while sortie.len() <= 64 * 1024 {
                let mut lus = 0u32;
                if ReadFile(self.0, Some(&mut tampon), Some(&mut lus), None).is_err() || lus == 0 {
                    break;
                }
                sortie.extend_from_slice(&tampon[..lus as usize]);
            }
        }
        sortie
    }
}

impl Drop for Tube {
    fn drop(&mut self) {
        // SAFETY : handle possédé, fermé une seule fois (ici).
        unsafe {
            let _ = windows::Win32::Foundation::CloseHandle(self.0);
        }
    }
}

/// Vrai tant qu'un processus élevé dépassé en délai tourne encore : les appelants ne libèrent alors pas `ADMIN_EN_COURS`,
/// c'est le fil de surveillance qui le fait à la fin du processus.
static ELEVE_ENCORE_VIVANT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// À appeler par les fils d'outil quand `lancer_eleve` a rendu la main : libère le drapeau « un outil élevé est en cours »,
/// sauf si un processus élevé dépassé en délai tourne encore (le fil de surveillance le libérera).
pub(super) fn liberer_drapeau_admin() {
    use std::sync::atomic::Ordering;
    if !ELEVE_ENCORE_VIVANT.load(Ordering::Acquire) {
        super::rapport::ADMIN_EN_COURS.store(false, Ordering::Release);
    }
}

/// Prend possession du handle d'un processus élevé encore actif après le délai : un fil attend sa fin, ferme le handle puis libère
/// le drapeau. Si le fil ne peut pas être créé, on ferme le handle et on libère tout de suite (mieux que de bloquer les outils).
fn surveiller_eleve_encore_vivant(processus: windows::Win32::Foundation::HANDLE) {
    use std::sync::atomic::Ordering;
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::System::Threading::{WaitForSingleObject, INFINITE};
    ELEVE_ENCORE_VIVANT.store(true, Ordering::Release);
    let brut = processus.0 as isize;
    let parti = std::thread::Builder::new().name("admin-surveille".into()).spawn(move || {
        let h = HANDLE(brut as *mut _);
        // SAFETY : le handle a été transféré à ce fil (l'appelant ne le touche plus) ; fermé ici, une seule fois.
        unsafe {
            WaitForSingleObject(h, INFINITE);
            let _ = CloseHandle(h);
        }
        ELEVE_ENCORE_VIVANT.store(false, Ordering::Release);
        super::rapport::ADMIN_EN_COURS.store(false, Ordering::Release);
    });
    if parti.is_err() {
        // SAFETY : le fil n'existe pas : le handle est encore à nous, fermé une seule fois.
        unsafe {
            let _ = CloseHandle(processus);
        }
        ELEVE_ENCORE_VIVANT.store(false, Ordering::Release);
    }
}

/// Lance le processus élevé et attend sa fin (délai de `Admin::delai_ms` : DISM et diskpart sont lents). À appeler depuis un fil de fond.
/// `hwnd` : fenêtre propriétaire de l'invite UAC (0 = aucune).
pub fn lancer_eleve(a: Admin, hwnd: isize) -> Issue {
    use std::os::windows::io::AsRawHandle;
    use windows::core::{Error, HRESULT, HSTRING};
    use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, WAIT_OBJECT_0, WAIT_TIMEOUT};
    use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
    use windows::Win32::System::Threading::{GetExitCodeProcess, WaitForSingleObject};
    use windows::Win32::System::IO::CancelSynchronousIo;
    use windows::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW};
    use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;
    let Ok(exe) = std::env::current_exe() else { return Issue::Echec("exécutable introuvable".into()) };
    // QS1-a : l'exe est-il toujours celui du premier usage ? Sinon pas d'UAC du tout
    let empreinte = match verifier_avant_elevation() {
        Ok(e) => e,
        Err(r) => return Issue::Echec(r.message()),
    };
    let nom = nom_de_tube_neuf();
    let Some(tube) = Tube::creer(&nom, SDDL_ELEVE) else { return Issue::Echec("tube de résultat impossible à créer".into()) };
    let tube = std::sync::Arc::new(tube);
    let lecteur = {
        let t = tube.clone();
        match std::thread::Builder::new().name("admin-tube".into()).spawn(move || t.lire_tout()) {
            Ok(l) => l,
            Err(_) => return Issue::Echec("fil de lecture impossible à créer".into()),
        }
    };
    // Débloque le lecteur s'il attend encore un client qui ne viendra pas (refus, plantage, délai), puis le joint
    let finir_lecteur = |l: std::thread::JoinHandle<Vec<u8>>| -> Vec<u8> {
        for _ in 0..100 {
            if l.is_finished() {
                break;
            }
            // SAFETY : le handle du fil appartient à `l`, encore vivant ; l'appel n'a d'effet que sur une E/S synchrone en cours.
            unsafe {
                let _ = CancelSynchronousIo(HANDLE(l.as_raw_handle()));
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        if l.is_finished() { l.join().unwrap_or_default() } else { Vec::new() }
    };
    // ShellExecuteEx peut passer par des extensions du Shell : COM doit être initialisé dans ce fil
    // SAFETY : appariés ci-dessous (CoUninitialize seulement si l'initialisation a réussi).
    let com = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok();
    let verbe = HSTRING::from("runas");
    let fichier = HSTRING::from(exe.as_os_str());
    let parametres = HSTRING::from(format!("--admin {} {} {}", a.nom(), nom, empreinte));
    let mut info = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        // NOASYNC : l'appel est synchrone (le fil appelant est un fil de fond sans boucle de messages : sans cela, ShellExecuteEx
        // peut rendre la main avant la fin du lancement)
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
        hwnd: HWND(hwnd as *mut _),
        lpVerb: windows::core::PCWSTR(verbe.as_ptr()),
        lpFile: windows::core::PCWSTR(fichier.as_ptr()),
        lpParameters: windows::core::PCWSTR(parametres.as_ptr()),
        nShow: SW_HIDE.0,
        ..Default::default()
    };
    // SAFETY : `info` est entièrement initialisée (cbSize exact, le reste à zéro) et les HSTRING (terminés par 0) vivent
    // jusqu'à la fin de l'appel ; le handle rendu est fermé ci-dessous, sur tous les chemins.
    let lance = unsafe { ShellExecuteExW(&mut info) };
    if com {
        // SAFETY : apparié au CoInitializeEx réussi plus haut.
        unsafe { CoUninitialize() };
    }
    if let Err(e) = lance {
        finir_lecteur(lecteur);
        return if e.code() == HRESULT::from_win32(1223) { Issue::Refuse } else { Issue::Echec(Error::from(e).message()) };
    }
    if info.hProcess.is_invalid() {
        finir_lecteur(lecteur);
        return Issue::Echec("aucun processus lancé".into());
    }
    // SAFETY : `hProcess` est un handle valide que nous possédons (SEE_MASK_NOCLOSEPROCESS) ; il reste valide jusqu'à sa fermeture
    // ci-dessous (ou son transfert au fil de surveillance en cas de délai) : aucun autre fil n'y touche avant.
    let attente = unsafe { WaitForSingleObject(info.hProcess, a.delai_ms()) };
    let mut code = 0u32;
    // SAFETY : même handle, encore ouvert ; `code` est un u32 local.
    let code_lu = attente == WAIT_OBJECT_0 && unsafe { GetExitCodeProcess(info.hProcess, &mut code) }.is_ok();
    if attente == WAIT_TIMEOUT {
        // Le processus élevé tourne toujours : on garde le drapeau « outil en cours » jusqu'à sa fin (sinon un second outil
        // élevé pourrait se lancer en parallèle d'un DISM ou d'un diskpart encore actif)
        surveiller_eleve_encore_vivant(info.hProcess);
    } else {
        // SAFETY : handle possédé, fermé une seule fois (ici).
        unsafe {
            let _ = CloseHandle(info.hProcess);
        }
    }
    let octets = finir_lecteur(lecteur);
    if attente == WAIT_TIMEOUT {
        return Issue::Echec(format!("délai dépassé ({} min)", a.delai_ms() / 60_000));
    }
    if attente != WAIT_OBJECT_0 {
        return Issue::Echec("attente du processus élevé impossible".into());
    }
    if !code_lu {
        return Issue::Echec("code de sortie du processus élevé illisible".into());
    }
    if code == CODE_EXE_REFUSE as u32 {
        return Issue::Echec(MSG_EXE_MODIFIE.into());
    }
    if code != 0 {
        return Issue::Echec(format!("le processus élevé a rendu le code {code}"));
    }
    match String::from_utf8(octets).ok().and_then(|t| depuis_json(&t)) {
        Some(m) => Issue::Fait(m),
        None => Issue::Echec("résultat illisible".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn une_taille_se_lit_en_anglais_et_en_francais() {
        assert_eq!(taille_de_ligne("Actual Size of Component Store : 7.12 GB"), Some((7.12 * 1073741824.0) as u64));
        assert_eq!(taille_de_ligne("Taille réelle : 1 234,5 Mo"), Some((1234.5 * 1048576.0) as u64));
        assert_eq!(taille_de_ligne("Used : 512 bytes"), Some(512));
        assert_eq!(taille_de_ligne("sans chiffre : abc"), None);
        assert_eq!(taille_de_ligne("Used : 5 parsecs"), None, "unité inconnue : non mesuré");
    }

    #[test]
    fn vssadmin_somme_les_volumes() {
        let s = "Shadow Copy Storage association\n   Used Shadow Copy Storage space: 4.5 GB (1%)\n   Allocated Shadow Copy Storage space: 5 GB\nFor volume: (D:)\n   Used Shadow Copy Storage space: 512 MB (0%)\n";
        assert_eq!(restauration_depuis_vssadmin(s), Some((4.5 * 1073741824.0) as u64 + 512 * 1048576));
        assert_eq!(restauration_depuis_vssadmin("rien"), None);
    }

    #[test]
    fn dism_prend_la_taille_reelle_pas_celle_de_l_explorateur() {
        let en = "Windows Explorer Reported Size of Component Store : 9.00 GB\nActual Size of Component Store : 7.12 GB\n";
        assert_eq!(composants_depuis_dism(en), Some((7.12 * 1073741824.0) as u64));
        let fr = "Taille du magasin de composants rapportée par l'Explorateur Windows : 9,00 Go\nTaille réelle du magasin de composants : 7,12 Go\n";
        assert_eq!(composants_depuis_dism(fr), Some((7.12 * 1073741824.0) as u64));
        // Sortie OEM mal décodée : la lettre accentuée devient U+FFFD, la ligne est reconnue quand même
        assert_eq!(composants_depuis_dism("Taille r\u{fffd}elle du magasin de composants : 1 Go\n"), Some(1073741824));
    }

    #[test]
    fn le_json_fait_l_aller_retour_et_ignore_le_reste() {
        let m = Mesures { hibernation: Some(6_000_000_000), restauration: None, composants: Some(7) };
        assert_eq!(depuis_json(&vers_json(&m)), Some(m));
        let hostile = "{\"hibernation\":-5,\"restauration\":1.5,\"composants\":\"x\",\"autre\":{\"a\":1}}";
        assert_eq!(depuis_json(hostile), Some(Mesures::default()), "négatif, fractionnaire, texte : non mesurés");
        assert_eq!(depuis_json("pas du json"), None);
        assert_eq!(depuis_json(&"x".repeat(70_000)), None, "taille bornée");
    }

    #[test]
    fn seule_la_liste_fermee_est_acceptee() {
        assert_eq!(Admin::depuis_arg("lecture-systeme"), Some(Admin::LectureSysteme));
        // Chaque action se relit par son nom et seulement par lui ; aucune ne porte de chemin ni d'index
        for a in [Admin::LectureSysteme, Admin::NettoyageComposants, Admin::ReductionRestauration, Admin::CompactageVhdx, Admin::ActiverRapportsPlantage, Admin::DesactiverRapportsPlantage] {
            assert_eq!(Admin::depuis_arg(a.nom()), Some(a));
            assert!(a.delai_ms() >= 180_000);
        }
        for mauvais in ["", "cmd /c del", "LECTURE-SYSTEME", "lecture-systeme ", "--admin", "../x", "compactage-vhdx:0", "compactage-vhdx C:\\a.vhdx", "nettoyage-composants/ResetBase"] {
            assert_eq!(Admin::depuis_arg(mauvais), None, "{mauvais:?}");
        }
        let h = "a".repeat(64);
        assert_eq!(main_admin(Some("inconnu"), Some("spacefiles-admin-0123456789abcdef"), Some(&h)), 2);
        assert_eq!(main_admin(None, None, None), 2);
        assert_eq!(main_admin(Some("lecture-systeme"), None, Some(&h)), 2, "sans nom de tube : rien n'est lu");
        assert_eq!(main_admin(Some("lecture-systeme"), Some("C:\\Windows\\x"), Some(&h)), 2, "un chemin n'est pas un nom de tube");
        let tube = "spacefiles-admin-0123456789abcdef";
        assert_eq!(main_admin(Some("lecture-systeme"), Some(tube), None), 2, "sans empreinte annoncée : refusé");
        assert_eq!(main_admin(Some("lecture-systeme"), Some(tube), Some("abc")), 2, "empreinte mal formée : refusé");
        // Empreinte bien formée mais qui n'est pas celle de cet exe : code 4, avant toute action
        assert_eq!(main_admin(Some("lecture-systeme"), Some(tube), Some(&h)), CODE_EXE_REFUSE);
    }

    #[test]
    fn la_comparaison_d_empreintes_refuse_au_moindre_doute() {
        let a = "0123456789abcdef".repeat(4);
        let b = format!("{}0", &a[..63]);
        let ok = |s: &str| Ok::<String, String>(s.to_string());
        assert_eq!(comparer(&ok(&a), &ok(&a)), Ok(a.clone()));
        assert_eq!(comparer(&ok(&a), &ok(&a.to_uppercase())), Ok(a.to_uppercase()), "la casse ne compte pas");
        assert_eq!(comparer(&ok(&a), &ok(&b)), Err(RefusExe::Modifie));
        assert_eq!(comparer(&ok(&a), &Err("accès refusé".into())), Err(RefusExe::Illisible("accès refusé".into())));
        assert_eq!(comparer(&Err("x".into()), &ok(&a)), Err(RefusExe::Illisible("x".into())));
        // Deux valeurs vides ou mal formées ne sont jamais « égales »
        assert_eq!(comparer(&ok(""), &ok("")), Err(RefusExe::Modifie));
        assert_eq!(comparer(&ok("abc"), &ok("abc")), Err(RefusExe::Modifie));
        assert!(RefusExe::Modifie.message().contains("EXE MODIFIÉ DEPUIS LE DÉMARRAGE : ÉLÉVATION REFUSÉE"));
    }

    #[test]
    fn l_eleve_verifie_l_annonce_du_parent() {
        let a = "ab".repeat(32);
        let b = "cd".repeat(32);
        assert_eq!(verifier_annonce(Some(&a), &Ok(a.clone())), Ok(()));
        assert_eq!(verifier_annonce(Some(&a), &Ok(b.clone())), Err(RefusExe::Modifie));
        assert_eq!(verifier_annonce(None, &Ok(a.clone())), Err(RefusExe::Modifie), "annonce absente");
        assert_eq!(verifier_annonce(Some("xyz"), &Ok("xyz".into())), Err(RefusExe::Modifie), "annonce mal formée");
        assert!(verifier_annonce(Some(&a), &Err("e".into())).is_err());
    }

    #[test]
    fn l_empreinte_de_l_exe_de_test_est_stable() {
        let r = memoriser_empreinte_de_reference();
        assert!(r.as_ref().is_ok_and(|h| empreinte_valide(h)), "{r:?}");
        assert_eq!(r, memoriser_empreinte_de_reference(), "la référence mémorisée ne change pas");
        assert!(verifier_avant_elevation().is_ok(), "l'exe ne change pas pendant le test");
    }

    #[test]
    fn le_nom_de_tube_est_strict() {
        assert!(nom_de_tube_valide(&nom_de_tube_neuf()));
        assert_ne!(nom_de_tube_neuf(), nom_de_tube_neuf());
        for mauvais in ["", "spacefiles-admin-", "spacefiles-admin-xyz12345", "spacefiles-admin-1234567", "..\\spacefiles-admin-12345678", "spacefiles-admin-12345678\\..", "autre-12345678"] {
            assert!(!nom_de_tube_valide(mauvais), "{mauvais:?}");
        }
    }

    #[test]
    fn le_dossier_systeme_vient_de_windows_pas_de_l_environnement() {
        let d = dossier_systeme();
        assert!(d.join("dism.exe").is_file(), "{d:?}");
    }

    #[test]
    fn le_tube_rend_ce_que_le_client_ecrit() {
        use std::io::Write;
        let nom = nom_de_tube_neuf();
        let tube = std::sync::Arc::new(Tube::creer(&nom, "D:P(A;;GA;;;WD)").expect("tube"));
        let t = tube.clone();
        let l = std::thread::spawn(move || t.lire_tout());
        let m = Mesures { hibernation: Some(1), restauration: None, composants: Some(3) };
        let mut f = (0..100).find_map(|_| std::fs::OpenOptions::new().write(true).open(format!("\\\\.\\pipe\\{nom}")).ok().or_else(|| { std::thread::sleep(std::time::Duration::from_millis(20)); None })).expect("client");
        f.write_all(vers_json(&m).as_bytes()).unwrap();
        drop(f);
        let octets = l.join().unwrap();
        assert_eq!(depuis_json(&String::from_utf8(octets).unwrap()), Some(m));
    }
}
