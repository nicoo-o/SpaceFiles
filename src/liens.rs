// Liens NTFS (idée N29) : montrer la cible d'un lien symbolique ou d'une jonction et les noms d'un fichier à plusieurs liens
// durs ; créer un lien dur, une jonction (sans administrateur) ou un lien symbolique (mode développeur). Rien n'est jamais
// écrasé : chaque création échoue si le nom est pris.

use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::os::windows::io::AsRawHandle;
use std::path::Path;

use windows::core::{HSTRING, PWSTR};
use windows::Win32::Foundation::HANDLE;
use windows::Win32::Storage::FileSystem::{FindClose, FindFirstFileNameW, FindFirstFileW, FindNextFileNameW, GetDriveTypeW, GetFileInformationByHandle, GetVolumePathNameW, BY_HANDLE_FILE_INFORMATION, WIN32_FIND_DATAW};
use windows::Win32::System::IO::DeviceIoControl;

use crate::constat::Ligne;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Sorte {
    Dur,
    Jonction,
    Symbolique,
}

impl Sorte {
    pub fn nom(self) -> &'static str {
        match self {
            Sorte::Dur => "LIEN DUR",
            Sorte::Jonction => "JONCTION",
            Sorte::Symbolique => "LIEN SYMBOLIQUE",
        }
    }

    /// Un dossier n'a pas de lien dur, un fichier pas de jonction
    pub fn pour(dossier: bool) -> [Sorte; 2] {
        [if dossier { Sorte::Jonction } else { Sorte::Dur }, Sorte::Symbolique]
    }
}

const POINT_D_ANALYSE: u32 = 0x400;
const ETIQUETTE_JONCTION: u32 = 0xA000_0003;
const ETIQUETTE_SYMBOLIQUE: u32 = 0xA000_000C;
const FSCTL_POSER_POINT_D_ANALYSE: u32 = 0x000900A4;
/// Ouvrir un dossier, et le lien lui-même plutôt que sa cible
const DOSSIER_SANS_SUIVRE: u32 = 0x0200_0000 | 0x0020_0000;
/// `GetDriveTypeW` : lecteur réseau
const LECTEUR_RESEAU: u32 = 4;

/// Le chemin du lien à créer : un chemin complet tel quel, sinon un simple nom dans `ici`
pub fn destination(ici: &str, saisie: &str) -> Option<String> {
    let s = saisie.trim();
    let complet = Path::new(s).is_absolute();
    let reste = if complet { s.get(2..).unwrap_or_default() } else { s };
    let interdit = reste.chars().any(|c| "<>:\"|?*".contains(c) || c.is_control() || (!complet && (c == '\\' || c == '/')));
    if s.is_empty() || s == "." || s == ".." || interdit || s.ends_with(['.', '\\', '/']) {
        return None;
    }
    Some(if complet { s.to_string() } else { Path::new(ici).join(s).to_string_lossy().into_owned() })
}

/// Nom proposé : « nom - lien.ext »
pub fn nom_propose(cible: &str, dossier: bool) -> String {
    let p = Path::new(cible);
    let de = |o: Option<&std::ffi::OsStr>| o.map(|s| s.to_string_lossy().into_owned());
    match (de(p.file_stem()), de(p.extension())) {
        (Some(n), Some(e)) if !dossier => format!("{n} - lien.{e}"),
        _ => format!("{} - lien", de(p.file_name()).unwrap_or_else(|| "lecteur".into())),
    }
}

/// Crée le lien `lien` vers `cible` ; le message d'erreur dit quoi faire
pub fn creer(sorte: Sorte, cible: &str, lien: &str) -> Result<(), String> {
    let dossier = std::fs::metadata(cible).map_err(|_| "CIBLE INTROUVABLE : ACTUALISEZ (F5) PUIS RÉESSAYEZ".to_string())?.is_dir();
    if !Sorte::pour(dossier).contains(&sorte) {
        return Err(format!("{} IMPOSSIBLE ICI : JONCTION POUR UN DOSSIER, LIEN DUR POUR UN FICHIER", sorte.nom()));
    }
    // Un lien de dossier rangé dans sa cible boucle sans fin pour qui le suit ; chemins réels comparés (casse, jonctions)
    let reel = |p: &Path| std::fs::canonicalize(p).ok();
    if dossier && Path::new(lien).parent().and_then(reel).zip(reel(Path::new(cible))).is_some_and(|(ici, c)| ici.starts_with(c)) {
        return Err("UN LIEN DE DOSSIER NE SE CRÉE PAS DANS SA CIBLE : CHOISISSEZ UNE DESTINATION HORS DE CE DOSSIER".into());
    }
    let r = match sorte {
        Sorte::Dur => std::fs::hard_link(cible, lien),
        Sorte::Symbolique if dossier => std::os::windows::fs::symlink_dir(cible, lien),
        Sorte::Symbolique => std::os::windows::fs::symlink_file(cible, lien),
        Sorte::Jonction => jonction(cible, lien),
    };
    r.map_err(|e| {
        match e.raw_os_error() {
            Some(80 | 183) => "CE NOM EXISTE DÉJÀ : RIEN N'A ÉTÉ REMPLACÉ, CHOISISSEZ-EN UN AUTRE",
            Some(1314) => "LIEN SYMBOLIQUE REFUSÉ : ACTIVEZ LE MODE DÉVELOPPEUR DE WINDOWS, OU CRÉEZ UNE JONCTION",
            Some(17) => "UN LIEN DUR RESTE SUR LE MÊME DISQUE : CHOISISSEZ UNE DESTINATION SUR CE DISQUE",
            _ if e.kind() == std::io::ErrorKind::Unsupported => "UNE JONCTION NE VISE QU'UN DOSSIER D'UN DISQUE DE CE PC : CRÉEZ UN LIEN SYMBOLIQUE",
            _ => "LIEN NON CRÉÉ : VÉRIFIEZ LES DROITS ET LE FORMAT DU DISQUE (NTFS)",
        }
        .to_string()
    })
}

/// Données d'un point de montage (`REPARSE_DATA_BUFFER`) : en-tête, puis le nom réel (`\??\…`) et le nom montré, chacun
/// terminé par un zéro que les longueurs ne comptent pas
fn donnees_jonction(cible: &str) -> Vec<u8> {
    let reel: Vec<u16> = format!(r"\??\{cible}").encode_utf16().collect();
    let montre: Vec<u16> = cible.encode_utf16().collect();
    let (lr, lm) = (reel.len() as u16 * 2, montre.len() as u16 * 2);
    let mut v = ETIQUETTE_JONCTION.to_le_bytes().to_vec();
    for n in [8 + lr + 2 + lm + 2, 0, 0, lr, lr + 2, lm] {
        v.extend(n.to_le_bytes());
    }
    for u in reel.into_iter().chain([0]).chain(montre).chain([0]) {
        v.extend(u.to_le_bytes());
    }
    v
}

fn jonction(cible: &str, lien: &str) -> std::io::Result<()> {
    let cible = cible.strip_prefix(r"\\?\").unwrap_or(cible);
    // « C:\ » : `get` refuse une coupe au milieu d'un caractère
    // SAFETY: chaîne terminée par `HSTRING`, lecture seule
    let locale = cible.get(..3).is_some_and(|r| r.ends_with(":\\") && unsafe { GetDriveTypeW(&HSTRING::from(r)) } != LECTEUR_RESEAU);
    if !locale || cible.len() > 8000 {
        return Err(std::io::ErrorKind::Unsupported.into());
    }
    // Échoue si le nom est pris : rien n'est écrasé
    std::fs::create_dir(lien)?;
    let pose = std::fs::OpenOptions::new().write(true).custom_flags(DOSSIER_SANS_SUIVRE).open(lien).and_then(|d| {
        let donnees = donnees_jonction(cible);
        // SAFETY: poignée ouverte tant que `d` vit ; tampon d'entrée de la taille annoncée, aucune sortie. Appel synchrone :
        // le compte d'octets rendus est obligatoire
        let mut rendus = 0;
        unsafe { DeviceIoControl(HANDLE(d.as_raw_handle()), FSCTL_POSER_POINT_D_ANALYSE, Some(donnees.as_ptr().cast()), donnees.len() as u32, None, 0, Some(&mut rendus), None) }.map_err(std::io::Error::other)
    });
    if pose.is_err() {
        // Seul le dossier vide créé à l'instant est retiré
        let _ = std::fs::remove_dir(lien);
    }
    pose
}

/// Chemin sans le préfixe long ; un partage garde ses deux barres
fn sans_prefixe(c: &str) -> String {
    match c.strip_prefix(r"\\?\UNC\") {
        Some(partage) => format!(r"\\{partage}"),
        None => c.strip_prefix(r"\\?\").unwrap_or(c).to_string(),
    }
}

/// Étiquette du point d'analyse, qui distingue une jonction d'un lien symbolique
fn etiquette(chemin: &str) -> u32 {
    let mut d = WIN32_FIND_DATAW::default();
    // SAFETY: `d` vit pendant l'appel ; la poignée de recherche est fermée aussitôt
    unsafe {
        match FindFirstFileW(&HSTRING::from(chemin), &mut d) {
            Ok(h) => {
                let _ = FindClose(h);
                d.dwReserved0
            }
            Err(_) => 0,
        }
    }
}

/// Nombre de liens durs d'un fichier (0 : illisible)
fn nombre_de_liens(chemin: &str) -> u32 {
    let Ok(f) = std::fs::OpenOptions::new().access_mode(0).open(chemin) else { return 0 };
    let mut i = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: poignée ouverte tant que `f` vit, structure de la bonne taille
    match unsafe { GetFileInformationByHandle(HANDLE(f.as_raw_handle()), &mut i) } {
        Ok(()) => i.nNumberOfLinks,
        Err(_) => 0,
    }
}

/// Les noms d'un fichier à plusieurs liens durs, chemin complet (500 au plus)
fn noms(chemin: &str) -> Vec<String> {
    let mut v = Vec::new();
    // Les noms rendus partent de la racine du volume : lecteur, dossier de montage ou partage
    let mut volume = vec![0u16; 32_768];
    // SAFETY: chaîne terminée par `HSTRING`, tampon de la taille passée avec lui
    if unsafe { GetVolumePathNameW(&HSTRING::from(chemin), &mut volume) }.is_err() {
        return v;
    }
    let volume = String::from_utf16_lossy(&volume[..volume.iter().position(|&c| c == 0).unwrap_or(0)]);
    let racine = volume.trim_end_matches('\\');
    let mut tampon = vec![0u16; 32_768];
    let mut n = tampon.len() as u32;
    // SAFETY: `n` annonce la taille du tampon à chaque appel ; la recherche est fermée à la fin
    unsafe {
        let Ok(h) = FindFirstFileNameW(&HSTRING::from(chemin), 0, &mut n, PWSTR(tampon.as_mut_ptr())) else { return v };
        loop {
            let fin = (n as usize).saturating_sub(1).min(tampon.len());
            v.push(format!("{racine}{}", String::from_utf16_lossy(&tampon[..fin])));
            n = tampon.len() as u32;
            if v.len() >= 500 || FindNextFileNameW(h, &mut n, PWSTR(tampon.as_mut_ptr())).is_err() {
                break;
            }
        }
        let _ = FindClose(h);
    }
    v
}

fn dossier_parent(chemin: &str) -> Option<String> {
    Path::new(chemin).parent().map(|p| p.to_string_lossy().into_owned())
}

/// Ce que la palette montre pour l'élément choisi
pub fn constat(chemin: &str) -> Vec<Ligne> {
    let Ok(m) = std::fs::symlink_metadata(chemin) else {
        return vec![Ligne::nouvelle("ÉLÉMENT ILLISIBLE", "ACTUALISEZ (F5) OU VÉRIFIEZ LES DROITS")];
    };
    if m.file_attributes() & POINT_D_ANALYSE != 0 {
        let sorte = match etiquette(chemin) {
            ETIQUETTE_JONCTION => "JONCTION",
            ETIQUETTE_SYMBOLIQUE => "LIEN SYMBOLIQUE",
            _ => return vec![Ligne::nouvelle("PAS UN LIEN", "POINT D'ANALYSE D'UN AUTRE GENRE (NUAGE, APPLICATION)")],
        };
        let Ok(c) = std::fs::read_link(chemin) else { return vec![Ligne::nouvelle(sorte, "CIBLE ILLISIBLE : VÉRIFIEZ LES DROITS")] };
        let c = sans_prefixe(&c.to_string_lossy());
        // Une cible relative part du dossier du lien
        let complete = Path::new(chemin).parent().map_or_else(|| Path::new(&c).to_path_buf(), |p| p.join(&c));
        let presente = complete.exists();
        let mut l = Ligne::nouvelle(c, format!("{sorte}{}", if presente { " · ENTRÉE : ALLER À LA CIBLE" } else { " · CIBLE INTROUVABLE" }));
        l.aller = presente.then(|| if complete.is_dir() { Some(complete.to_string_lossy().into_owned()) } else { dossier_parent(&complete.to_string_lossy()) }).flatten();
        return vec![l];
    }
    if m.is_dir() {
        return vec![Ligne::nouvelle("PAS UN LIEN", "DOSSIER ORDINAIRE")];
    }
    let n = nombre_de_liens(chemin);
    if n < 2 {
        return vec![Ligne::nouvelle("PAS UN LIEN", if n == 1 { "1 SEUL LIEN DUR : FICHIER ORDINAIRE" } else { "NOMBRE DE LIENS ILLISIBLE SUR CE DISQUE" })];
    }
    let mut v = vec![Ligne::nouvelle(format!("{n} LIENS DURS"), "LE MÊME CONTENU SOUS CES NOMS")];
    v.extend(noms(chemin).into_iter().map(|p| Ligne { aller: dossier_parent(&p), titre: p, detail: "LIEN DUR".into() }));
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Essai(std::path::PathBuf);

    impl Essai {
        fn nouveau(nom: &str) -> Self {
            let d = std::env::temp_dir().join(format!("sf_liens_{nom}_{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&d);
            std::fs::create_dir_all(&d).unwrap();
            Self(d)
        }
        fn chemin(&self, nom: &str) -> String {
            self.0.join(nom).to_string_lossy().into_owned()
        }
    }

    impl Drop for Essai {
        fn drop(&mut self) {
            // La jonction d'abord : `remove_dir` la retire sans toucher à sa cible
            let _ = std::fs::remove_dir(self.0.join("j"));
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn lien_dur_cree_compte_et_jamais_ecrase() {
        let e = Essai::nouveau("dur");
        let (a, b, pris) = (e.chemin("a.txt"), e.chemin("b.txt"), e.chemin("pris.txt"));
        std::fs::write(&a, "contenu").unwrap();
        std::fs::write(&pris, "à garder").unwrap();
        for sorte in [Sorte::Dur, Sorte::Symbolique] {
            assert!(creer(sorte, &a, &pris).is_err());
            assert_eq!(std::fs::read_to_string(&pris).unwrap(), "à garder");
        }
        creer(Sorte::Dur, &a, &b).unwrap();
        assert_eq!(nombre_de_liens(&b), 2);
        let c = constat(&a);
        assert_eq!(c[0].titre, "2 LIENS DURS");
        assert_eq!(c.len(), 3);
        assert!(c[1..].iter().any(|l| l.titre.ends_with("b.txt")));
        assert!(c[1..].iter().all(|l| Path::new(&l.titre).is_file()), "{c:?}");
        assert!(creer(Sorte::Jonction, &a, &e.chemin("x")).is_err());
    }

    #[test]
    fn jonction_creee_lue_et_jamais_ecrasee() {
        let e = Essai::nouveau("jonction");
        let (cible, j, pris) = (e.chemin("cible"), e.chemin("j"), e.chemin("pris"));
        std::fs::create_dir(&cible).unwrap();
        std::fs::write(e.chemin("cible\\f"), "x").unwrap();
        std::fs::create_dir(&pris).unwrap();
        std::fs::write(e.chemin("pris\\garde"), "y").unwrap();
        assert!(creer(Sorte::Jonction, &cible, &pris).unwrap_err().contains("EXISTE DÉJÀ"));
        assert!(Path::new(&e.chemin("pris\\garde")).exists());
        creer(Sorte::Jonction, &cible, &j).unwrap();
        assert!(Path::new(&e.chemin("j\\f")).exists());
        let c = constat(&j);
        assert!(c[0].detail.starts_with("JONCTION"), "{c:?}");
        assert!(c[0].titre.eq_ignore_ascii_case(&cible), "{c:?}");
        assert!(c[0].aller.is_some());
        assert!(jonction(r"\\serveur\partage", &e.chemin("k")).is_err());
        assert!(!Path::new(&e.chemin("k")).exists());
    }

    #[test]
    fn prefixe_long_retire_sans_casser_un_partage() {
        assert_eq!(sans_prefixe(r"\\?\UNC\serveur\partage\a"), r"\\serveur\partage\a");
        assert_eq!(sans_prefixe(r"\\?\C:\a"), r"C:\a");
        assert_eq!(sans_prefixe(r"..\a"), r"..\a");
    }

    #[test]
    fn lien_de_dossier_refuse_dans_sa_propre_cible() {
        let e = Essai::nouveau("boucle");
        let cible = e.chemin("cible");
        std::fs::create_dir_all(e.chemin("cible\\sous")).unwrap();
        for sorte in [Sorte::Jonction, Sorte::Symbolique] {
            for lien in [e.chemin("cible\\j"), e.chemin("CIBLE\\sous\\j")] {
                assert!(creer(sorte, &cible, &lien).unwrap_err().contains("DANS SA CIBLE"), "{lien}");
                assert!(std::fs::symlink_metadata(&lien).is_err());
            }
        }
        // Un voisin au nom qui commence pareil n'est pas « dedans »
        std::fs::create_dir(e.chemin("cible2")).unwrap();
        creer(Sorte::Jonction, &cible, &e.chemin("cible2\\j")).unwrap();
        std::fs::remove_dir(e.chemin("cible2\\j")).unwrap();
    }

    #[test]
    fn nom_du_lien_valide_ou_refuse() {
        assert_eq!(destination("C:\\a", " b.txt ").unwrap(), "C:\\a\\b.txt");
        assert_eq!(destination("C:\\a", "D:\\z\\b").unwrap(), "D:\\z\\b");
        for s in ["", "..", "x\\y", "a:b", "a?", "fin.", "D:\\z\\"] {
            assert!(destination("C:\\a", s).is_none(), "{s}");
        }
        assert_eq!(nom_propose("C:\\a\\photo.jpg", false), "photo - lien.jpg");
        assert_eq!(nom_propose("C:\\a\\v1.2", true), "v1.2 - lien");
    }
}
