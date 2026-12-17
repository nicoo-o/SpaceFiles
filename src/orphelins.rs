// Orphelins d'un dossier (idée N1) : fichiers vides, dossiers vides et raccourcis `.lnk` dont la cible a disparu, sous le dossier
// ouvert. Lecture seule : l'envoi à la Corbeille passe par la carte de confirmation de la palette, et chaque chemin est revérifié
// juste avant de partir. Un raccourci n'est jamais « résolu » (`IShellLink::Resolve` cherche la cible, ouvre le réseau et peut
// afficher une boîte) : on lit le chemin écrit dedans, et il n'est jugé que s'il est sur un disque fixe de ce PC, sans lien ni
// jonction sur le trajet.

use std::io::Read;
use std::os::windows::fs::MetadataExt;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use windows::core::{Interface, HSTRING};
use windows::Win32::System::Com::{CoCreateInstance, IPersistFile, CLSCTX_INPROC_SERVER, STGM_READ};
use windows::Win32::UI::Shell::{IShellLinkW, ShellLink, SLGP_RAWPATH};

use crate::dossier::Entree;

const MAX_LUS: usize = 200_000;
const MAX_TROUVES: usize = 5_000;
/// Un disque lent ou un partage ne garde pas la vue en attente : passé ce délai, la liste est rendue partielle
const DUREE_MAX: Duration = Duration::from_secs(30);
/// Fichier ou dossier caché ou système : jamais proposé
const CACHE_OU_SYSTEME: u32 = 0x2 | 0x4;
/// Lien, jonction ou fichier du nuage : ni suivi, ni proposé
const POINT_D_ANALYSE: u32 = 0x400;

#[derive(Default)]
struct Parcours {
    numero: AtomicUsize,
    tronque: AtomicBool,
}

/// Jeton des parcours d'un onglet : un nouveau parcours, un changement de vue ou la fermeture de l'onglet arrête le précédent.
/// Un par onglet : la recherche lancée dans un onglet n'arrête pas celle d'un autre.
#[derive(Default)]
pub struct Jeton(Arc<Parcours>);

/// Un parcours donné, emporté par le fil de lecture
pub struct Marche {
    p: Arc<Parcours>,
    n: usize,
}

impl Jeton {
    pub fn marche(&self) -> Marche {
        Marche { p: self.0.clone(), n: self.0.numero.fetch_add(1, Ordering::SeqCst) + 1 }
    }

    pub fn arreter(&self) {
        self.0.numero.fetch_add(1, Ordering::SeqCst);
    }

    /// La dernière liste rendue s'est arrêtée avant la fin
    pub fn tronque(&self) -> bool {
        self.0.tronque.load(Ordering::Relaxed)
    }
}

impl Drop for Jeton {
    fn drop(&mut self) {
        self.arreter();
    }
}

impl Marche {
    fn arretee(&self) -> bool {
        self.p.numero.load(Ordering::Relaxed) != self.n
    }
}

/// Texte d'état de la vue
pub fn resume(entrees: &[Entree], tronque: bool) -> String {
    let dossiers = entrees.iter().filter(|e| e.est_conteneur()).count();
    let raccourcis = entrees.iter().filter(|e| !e.est_conteneur() && e.taille > 0).count();
    let fichiers = entrees.len() - dossiers - raccourcis;
    let s = |n: usize| if n > 1 { "S" } else { "" };
    let fin = if tronque { " · LISTE PARTIELLE : OUVREZ UN SOUS-DOSSIER" } else { "" };
    format!(
        "ORPHELINS · {fichiers} FICHIER{} VIDE{} · {dossiers} DOSSIER{} VIDE{} · {raccourcis} RACCOURCI{} CASSÉ{} · SUPPR : CORBEILLE{fin}",
        s(fichiers),
        s(fichiers),
        s(dossiers),
        s(dossiers),
        s(raccourcis),
        s(raccourcis)
    )
}

/// Chemin réel (liens et noms courts résolus quand le système le permet), sans préfixe long, en minuscules
fn normal(chemin: &str) -> String {
    let c = std::fs::canonicalize(chemin).map(|c| c.to_string_lossy().into_owned()).unwrap_or_else(|_| chemin.to_string());
    c.strip_prefix(r"\\?\").unwrap_or(&c).trim_end_matches('\\').to_lowercase()
}

/// Pourquoi la recherche est refusée ici. Dans Windows et les programmes, un fichier ou un dossier vide est voulu : le retirer
/// casse une installation. La racine d'un disque les contient tous.
pub fn refus(racine: &str) -> Option<&'static str> {
    let ici = normal(racine);
    let est_racine = |c: &str| c.len() == 2 && c.ends_with(':');
    if est_racine(&ici) || est_racine(racine.trim_end_matches('\\')) {
        return Some("PAS D'ORPHELINS À LA RACINE D'UN DISQUE : OUVREZ UN DOSSIER");
    }
    let reserve = ["SystemRoot", "ProgramFiles", "ProgramFiles(x86)", "ProgramW6432", "ProgramData"].iter().filter_map(|v| std::env::var(v).ok()).filter(|d| !d.is_empty()).any(|d| {
        let d = normal(&d);
        ici.strip_prefix(&d).is_some_and(|reste| reste.is_empty() || reste.starts_with('\\'))
    });
    reserve.then_some("PAS D'ORPHELINS DANS LES DOSSIERS DE WINDOWS OU DES PROGRAMMES : OUVREZ UN DE VOS DOSSIERS")
}

/// Vides exprès : marqueurs de paquets Python, verrous, témoins d'installation ou de fin de traitement
fn vide_expres(nom: &str) -> bool {
    let n = nom.to_ascii_lowercase();
    matches!(n.as_str(), "__init__.py" | "__init__.pyi" | "py.typed" | "lock" | "lockfile" | "requested" | "_success") || n.ends_with(".lock") || n.ends_with(".lck")
}

/// `%VAR%` remplacées ; `None` si l'une est inconnue (le chemin ne peut pas être jugé)
fn developper(chemin: &str) -> Option<String> {
    let mut morceaux = chemin.split('%');
    let mut s = morceaux.next()?.to_string();
    while let Some(nom) = morceaux.next() {
        s.push_str(&std::env::var(nom).ok()?);
        s.push_str(morceaux.next()?);
    }
    Some(s)
}

/// Vrai seulement si la cible manque à coup sûr. Réseau, clé absente, lecteur amovible, lien sur le trajet, accès refusé, chemin
/// avec `.` ou `..` : on ne sait pas, donc faux. Le trajet est suivi nom par nom pour ne jamais traverser un lien qui mènerait au
/// réseau.
fn cible_disparue(cible: &str, fixe: impl Fn(u8) -> bool) -> bool {
    let o = cible.as_bytes();
    if o.len() < 4 || !o[0].is_ascii_alphabetic() || &o[1..3] != b":\\" || !fixe(o[0]) {
        return false;
    }
    if cible[3..].split(['\\', '/']).any(|n| n == "." || n == "..") {
        return false;
    }
    let mut chemin = std::path::PathBuf::from(&cible[..3]);
    for nom in cible[3..].split(['\\', '/']).filter(|n| !n.is_empty()) {
        chemin.push(nom);
        match std::fs::symlink_metadata(&chemin) {
            Ok(m) if m.file_type().is_symlink() => return false,
            Ok(_) => {}
            Err(e) => return e.kind() == std::io::ErrorKind::NotFound,
        }
    }
    false
}

/// Chemin écrit dans le raccourci. `None` : illisible, sans chemin de fichier (application du Store, élément du système), ou
/// raccourci « annoncé » d'un installateur MSI, dont le chemin écrit ne dit rien.
fn cible_brute(lnk: &str) -> Option<String> {
    let mut entete = [0u8; 24];
    std::fs::File::open(lnk).ok()?.read_exact(&mut entete).ok()?;
    // LinkFlags à l'octet 20 ; 0x1000 = HasDarwinID
    if entete[0] != 0x4C || u32::from_le_bytes([entete[20], entete[21], entete[22], entete[23]]) & 0x1000 != 0 {
        return None;
    }
    // SAFETY: interfaces créées et lâchées sur ce fil, COM initialisé par l'appelant ; `tampon` vit pendant l'appel
    unsafe {
        let lien: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        let fichier: IPersistFile = lien.cast().ok()?;
        fichier.Load(&HSTRING::from(lnk), STGM_READ).ok()?;
        let mut tampon = [0u16; 1024];
        lien.GetPath(&mut tampon, std::ptr::null_mut(), SLGP_RAWPATH.0 as u32).ok()?;
        let n = tampon.iter().position(|&c| c == 0)?;
        developper(&String::from_utf16_lossy(&tampon[..n])).filter(|c| !c.is_empty())
    }
}

/// Fichier que la vue propose : vide (et pas vide exprès), ou raccourci dont la cible a disparu. `reseau` : dossier d'un partage,
/// où les raccourcis ne sont pas jugés. COM doit être initialisé sur ce fil.
fn fichier_orphelin(chemin: &str, nom: &str, m: &std::fs::Metadata, reseau: bool) -> bool {
    if vide_expres(nom) {
        return false;
    }
    if m.len() == 0 {
        return true;
    }
    !reseau
        && m.len() < 1 << 20
        && nom.to_ascii_lowercase().ends_with(".lnk")
        && crate::dossier::nuage_de_attributs(m.file_attributes()) != crate::dossier::Nuage::EnLigne
        && cible_brute(chemin).is_some_and(|c| cible_disparue(&c, crate::idees::disque_fixe))
}

/// Parmi ces chemins, ceux qui sont encore orphelins à cet instant, et le nombre de ceux qui ne le sont plus (remplis, réparés,
/// disparus, devenus illisibles) : la liste affichée a pu vieillir avant la Corbeille.
pub fn encore_orphelins(mut chemins: Vec<String>) -> (Vec<String>, usize) {
    let _com = crate::systeme::GardeCom::apartement();
    let avant = chemins.len();
    chemins.retain(|c| {
        let sur = crate::operations::chemin_sur(c);
        let Ok(m) = std::fs::symlink_metadata(&sur) else { return false };
        if m.file_attributes() & (CACHE_OU_SYSTEME | POINT_D_ANALYSE) != 0 {
            return false;
        }
        if m.is_dir() {
            return std::fs::read_dir(&sur).is_ok_and(|mut l| l.next().is_none());
        }
        let nom = c.rsplit('\\').next().unwrap_or(c);
        fichier_orphelin(c, nom, &m, crate::idees::unc_possible(c))
    });
    let laisses = avant - chemins.len();
    (chemins, laisses)
}

/// Ce que dit la barre d'état des éléments laissés en place
pub fn message_laisses(n: usize) -> String {
    if n > 1 {
        format!("{n} ÉLÉMENTS LAISSÉS EN PLACE : PLUS ORPHELINS · F5 POUR ACTUALISER")
    } else {
        "1 ÉLÉMENT LAISSÉ EN PLACE : IL N'EST PLUS ORPHELIN · F5 POUR ACTUALISER".to_string()
    }
}

/// Parcourt `racine` (sous-dossiers compris, hors cachés, `.nom` et dossiers de compilation). Appelée hors du fil d'interface.
/// `marche` : `None` pour un parcours que rien n'arrête.
pub fn chercher(racine: &str, marche: Option<&Marche>) -> Result<Vec<Entree>, String> {
    if let Some(m) = refus(racine) {
        return Err(m.into());
    }
    let _com = crate::systeme::GardeCom::apartement();
    let reseau = crate::idees::unc_possible(racine);
    let debut = Instant::now();
    let mut v: Vec<Entree> = Vec::new();
    // (chemin, date) : la date sert à la ligne d'un dossier vide
    let mut pile = vec![(racine.to_string(), 0u64)];
    let (mut lus, mut tronque) = (0usize, false);
    while let Some((dossier, modif)) = pile.pop() {
        if marche.is_some_and(Marche::arretee) {
            return Err("RECHERCHE ARRÊTÉE".into());
        }
        if lus > MAX_LUS || v.len() >= MAX_TROUVES || debut.elapsed() > DUREE_MAX {
            tronque = true;
            break;
        }
        // `chemin_sur` : sans lui, un dossier « x. » serait lu comme son voisin « x »
        let lecture = match std::fs::read_dir(crate::operations::chemin_sur(&dossier)) {
            Ok(l) => l,
            Err(e) if dossier == racine => return Err(crate::operations::message_io(&e)),
            Err(_) => continue,
        };
        let parent: Arc<str> = Arc::from(dossier.as_str());
        // Une entrée illisible compte : le dossier n'est alors pas déclaré vide
        let mut vide = true;
        for e in lecture {
            vide = false;
            lus += 1;
            let Ok(e) = e else { continue };
            // `DirEntry::metadata` ne suit pas les liens et n'ouvre rien
            let Ok(m) = e.metadata() else { continue };
            let nom = e.file_name().to_string_lossy().into_owned();
            if m.file_attributes() & (CACHE_OU_SYSTEME | POINT_D_ANALYSE) != 0 || nom.starts_with('.') {
                continue;
            }
            let chemin = crate::dossier::joindre(&dossier, &nom);
            if m.is_dir() {
                if !crate::doublons::est_dossier_de_build(&nom) {
                    pile.push((chemin, m.last_write_time()));
                }
                continue;
            }
            if fichier_orphelin(&chemin, &nom, &m, reseau) {
                let mut ligne = crate::dossier::entree_fichier(&nom, m.len(), m.last_write_time(), false);
                ligne.parent = Some(parent.clone());
                v.push(ligne);
            }
        }
        if vide && dossier != racine {
            if let Some((haut, nom)) = dossier.rsplit_once('\\') {
                let mut ligne = crate::dossier::entree_fichier(nom, 0, modif, true);
                ligne.parent = Some(Arc::from(if haut.len() == 2 { &dossier[..3] } else { haut }));
                v.push(ligne);
            }
        }
    }
    if let Some(m) = marche.filter(|m| !m.arretee()) {
        m.p.tronque.store(tronque, Ordering::Relaxed);
    }
    Ok(v)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn essai(nom: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("sf-orphelins-{nom}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn raccourci_vers(racine: &str, cible: &std::path::Path) {
        let chemin = cible.to_str().unwrap().to_string();
        // SAFETY: appel sur ce fil, COM initialisé par l'appelant
        assert!(unsafe { crate::coquille::raccourcis_partiels(&[chemin], racine) }.1.is_none());
    }

    #[test]
    fn fichiers_dossiers_vides_et_raccourcis_casses() {
        let d = essai("liste");
        let racine = d.to_str().unwrap().to_string();
        std::fs::create_dir_all(d.join("vide")).unwrap();
        std::fs::create_dir_all(d.join("plein").join("dedans vide")).unwrap();
        std::fs::create_dir_all(d.join("node_modules")).unwrap();
        std::fs::write(d.join("zero.txt"), b"").unwrap();
        std::fs::write(d.join(".gitkeep"), b"").unwrap();
        for expres in ["__init__.py", "py.typed", "LOCK", "Cargo.lock"] {
            std::fs::write(d.join("plein").join(expres), b"").unwrap();
        }
        std::fs::write(d.join("plein").join("a.txt"), b"a").unwrap();
        std::fs::write(d.join("cible.txt"), b"x").unwrap();
        std::fs::write(d.join("partie.txt"), b"x").unwrap();
        std::fs::write(d.join("faux.lnk"), b"pas un raccourci").unwrap();
        // Vrais raccourcis, écrits par l'API du système : l'un vers un fichier qui reste, l'autre vers un fichier retiré
        let _com = crate::systeme::GardeCom::apartement();
        for c in ["cible.txt", "partie.txt"] {
            raccourci_vers(&racine, &d.join(c));
        }
        std::fs::remove_file(d.join("partie.txt")).unwrap();

        let v = chercher(&racine, None).unwrap();
        let mut noms: Vec<&str> = v.iter().map(|e| &*e.nom).collect();
        noms.sort_unstable();
        assert_eq!(noms, ["dedans vide", "partie.txt - Raccourci.lnk", "vide", "zero.txt"]);
        assert!(v.iter().all(|e| e.parent.is_some()));
        assert!(resume(&v, false).starts_with("ORPHELINS · 1 FICHIER VIDE · 2 DOSSIERS VIDES · 1 RACCOURCI CASSÉ · "), "{}", resume(&v, false));
        assert!(resume(&v, true).ends_with("LISTE PARTIELLE : OUVREZ UN SOUS-DOSSIER"));
        assert!(d.join("zero.txt").exists() && d.join("vide").exists(), "lecture seule");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn ce_qui_n_est_plus_orphelin_reste_en_place() {
        let d = essai("reverif");
        let racine = d.to_str().unwrap().to_string();
        std::fs::create_dir_all(d.join("vide")).unwrap();
        std::fs::create_dir_all(d.join("rempli")).unwrap();
        for nom in ["zero.txt", "ecrit.txt", "parti.txt"] {
            std::fs::write(d.join(nom), b"").unwrap();
        }
        let _com = crate::systeme::GardeCom::apartement();
        for c in ["a.txt", "b.txt"] {
            std::fs::write(d.join(c), b"x").unwrap();
            raccourci_vers(&racine, &d.join(c));
            std::fs::remove_file(d.join(c)).unwrap();
        }
        let listes: Vec<String> = chercher(&racine, None).unwrap().iter().map(|e| crate::dossier::joindre(e.parent.as_deref().unwrap(), &e.nom)).collect();
        assert_eq!(listes.len(), 7, "{listes:?}");
        assert_eq!(encore_orphelins(listes.clone()), (listes.clone(), 0), "rien n'a changé : tout part");
        // Entre la liste et la Corbeille : un fichier écrit, un dossier rempli, une cible revenue, un élément disparu
        std::fs::write(d.join("ecrit.txt"), b"contenu").unwrap();
        std::fs::write(d.join("rempli").join("x"), b"x").unwrap();
        std::fs::write(d.join("b.txt"), b"x").unwrap();
        std::fs::remove_file(d.join("parti.txt")).unwrap();
        let (restent, laisses) = encore_orphelins(listes);
        let mut noms: Vec<&str> = restent.iter().map(|c| c.rsplit('\\').next().unwrap()).collect();
        noms.sort_unstable();
        assert_eq!(noms, ["a.txt - Raccourci.lnk", "vide", "zero.txt"]);
        assert_eq!(laisses, 4);
        assert!(message_laisses(1).starts_with("1 ÉLÉMENT LAISSÉ ") && message_laisses(4).starts_with("4 ÉLÉMENTS LAISSÉS "));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn dossiers_reserves_et_racines_refuses() {
        let windows = std::env::var("SystemRoot").unwrap();
        for c in [r"C:\", "C:", &windows, &format!(r"{}\System32", windows.to_uppercase()), &std::env::var("ProgramFiles").unwrap(), &std::env::var("ProgramFiles(x86)").unwrap(), &std::env::var("ProgramData").unwrap()] {
            assert!(refus(c).is_some(), "{c}");
            assert!(chercher(c, None).is_err(), "{c}");
        }
        let d = essai("permis");
        assert_eq!(refus(d.to_str().unwrap()), None);
        assert_eq!(refus(&format!("{windows}-bis")), None, "même début de nom, autre dossier");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn un_onglet_ferme_arrete_son_parcours_et_lui_seul() {
        let d = essai("jeton");
        let racine = d.to_str().unwrap();
        let (un, deux) = (Jeton::default(), Jeton::default());
        let (a, b) = (un.marche(), deux.marche());
        assert!(chercher(racine, Some(&a)).is_ok() && chercher(racine, Some(&b)).is_ok(), "un onglet n'arrête pas l'autre");
        drop(un);
        assert!(chercher(racine, Some(&a)).is_err());
        assert!(chercher(racine, Some(&b)).is_ok());
        deux.arreter();
        assert!(chercher(racine, Some(&b)).is_err());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn une_cible_qu_on_ne_peut_pas_juger_n_est_pas_cassee() {
        let fixe = |_| true;
        let d = essai("cible");
        let absente = d.join("absent").join("x.exe");
        assert!(cible_disparue(absente.to_str().unwrap(), fixe));
        assert!(!cible_disparue(d.to_str().unwrap(), fixe));
        assert!(!cible_disparue(absente.to_str().unwrap(), |_| false), "lecteur amovible, réseau ou absent");
        for c in [r"\\serveur\partage\x", r"\\?\C:\x", "http://exemple/x", "", "C:", r"C:\absent\..\x", r"C:\.\absent", r"C:\absent/../x"] {
            assert!(!cible_disparue(c, fixe), "{c}");
        }
        // Une jonction sur le trajet n'est pas traversée : elle pourrait mener au réseau
        let fait = std::process::Command::new("cmd").args(["/C", "mklink", "/J"]).arg(d.join("lien")).arg(&d).output().unwrap();
        assert!(fait.status.success());
        assert!(!cible_disparue(d.join("lien").join("absent").to_str().unwrap(), fixe));
        std::fs::remove_dir(d.join("lien")).unwrap();
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn variables_d_environnement() {
        let racine = std::env::var("SystemRoot").unwrap();
        assert_eq!(developper(r"%SystemRoot%\notepad.exe"), Some(format!(r"{racine}\notepad.exe")));
        assert_eq!(developper(r"%INCONNUE_XYZ%\a"), None);
        assert_eq!(developper(r"C:\100%.txt"), None);
    }
}
