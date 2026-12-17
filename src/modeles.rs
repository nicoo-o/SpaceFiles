// N12 : modèles de dossier. Un modèle est la liste des chemins relatifs d'une arborescence (`modeles\NOM.txt` dans les
// données de l'application, un dossier par ligne finie par `\`), jamais le contenu des fichiers : ceux-ci sont recréés
// vides. Profondeur et nombre bornés. Le modèle est revalidé avant toute écriture (le fichier a pu être modifié à la main) et
// la création ne remplace jamais rien : dossier neuf, puis `create_new`.

use std::io::Read;
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};

const PROFONDEUR_MAX: usize = 6;
const ENTREES_MAX: usize = 500;
const FICHIER_MAX: u64 = 256 << 10;

pub fn dossier() -> Option<PathBuf> {
    Some(crate::reglages::dossier_donnees(false)?.join("modeles"))
}

/// Un nom de dossier ou de fichier sans danger : ni chemin, ni nom de périphérique, ni nom que Windows réécrirait
fn composant_sur(c: &str) -> bool {
    !c.is_empty()
        && c.encode_utf16().count() <= 255
        && !c.ends_with(['.', ' '])
        && !c.chars().any(|c| c.is_control() || crate::eco::ouvrir::bidi(c) || "<>:\"/\\|?*".contains(c))
        && !crate::eco::ouvrir::nom_reserve(c)
}

/// Le nom tapé, devenu nom de fichier du modèle : `None` s'il ne convient pas
pub fn nom_valide(nom: &str) -> Option<&str> {
    let n = nom.trim();
    (composant_sur(n) && n.chars().count() <= 60).then_some(n)
}

/// Noms des modèles enregistrés, triés
pub fn noms(d: &Path) -> Vec<String> {
    let Ok(lus) = std::fs::read_dir(d) else { return Vec::new() };
    let mut v: Vec<String> = lus
        .flatten()
        .filter_map(|e| {
            let n = e.file_name().into_string().ok()?;
            let (radical, ext) = n.rsplit_once('.')?;
            (ext.eq_ignore_ascii_case("txt") && nom_valide(radical).is_some()).then(|| radical.to_string())
        })
        .collect();
    crate::tri::trier_par_cle(&mut v, |n| n.to_lowercase());
    v.truncate(200);
    v
}

/// Ni dépôt ni dépendances téléchargées, ni fichiers cachés ou système (2 et 4 : attributs Windows)
fn a_garder(nom: &str, attributs: u32) -> bool {
    attributs & 6 == 0 && !["desktop.ini", "thumbs.db", ".git", "node_modules"].iter().any(|x| nom.eq_ignore_ascii_case(x))
}

/// L'arborescence de `racine`, niveau par niveau (une limite atteinte garde les niveaux du haut). Les liens et jonctions
/// ne sont pas suivis. Rend les lignes et vrai si une limite a écarté quelque chose.
fn structure(racine: &Path) -> std::io::Result<(Vec<String>, bool)> {
    let mut lignes = Vec::new();
    let mut tronque = false;
    let mut file = vec![(racine.to_path_buf(), String::new(), 1)];
    let mut suivant = 0;
    while let Some((chemin, prefixe, profondeur)) = file.get(suivant).cloned() {
        suivant += 1;
        let lus = match std::fs::read_dir(&chemin) {
            Ok(l) => l,
            Err(e) if prefixe.is_empty() => return Err(e),
            Err(_) => {
                tronque = true;
                continue;
            }
        };
        // Borne aussi la lecture d'un dossier énorme
        let mut ici: Vec<(String, bool)> = lus
            .flatten()
            .filter_map(|e| {
                let (t, m) = (e.file_type().ok()?, e.metadata().ok()?);
                let nom = e.file_name().into_string().ok()?;
                (!t.is_symlink() && a_garder(&nom, m.file_attributes()) && composant_sur(&nom)).then(|| (nom, t.is_dir()))
            })
            // Garde-fou de mémoire, très au-dessus de la limite : le tri précède la coupe
            .take(100 * ENTREES_MAX)
            .collect();
        crate::tri::trier_par_cle(&mut ici, |(n, d)| (!d, n.to_lowercase()));
        for (nom, est_dossier) in ici {
            if lignes.len() == ENTREES_MAX {
                return Ok((lignes, true));
            }
            let relatif = format!("{prefixe}{nom}");
            if !est_dossier {
                lignes.push(relatif);
                continue;
            }
            let relatif = relatif + "\\";
            lignes.push(relatif.clone());
            if profondeur < PROFONDEUR_MAX {
                file.push((chemin.join(&nom), relatif, profondeur + 1));
            } else {
                tronque = true;
            }
        }
    }
    Ok((lignes, tronque))
}

/// Enregistre `source` comme modèle `nom` dans `d`. Le message dit ce qui a été retenu.
pub fn enregistrer(d: &Path, source: &str, nom: &str) -> Result<String, String> {
    let nom = nom_valide(nom).ok_or("NOM DE MODÈLE REFUSÉ : SANS \\ / : * ? \" < > |")?;
    let (lignes, tronque) = structure(Path::new(source)).map_err(|_| "DOSSIER ILLISIBLE : VÉRIFIEZ LES DROITS, PUIS RÉESSAYEZ")?;
    if lignes.is_empty() {
        return Err("DOSSIER VIDE : RIEN À ENREGISTRER COMME MODÈLE".into());
    }
    let (n, texte) = (lignes.len(), lignes.join("\n"));
    if texte.len() as u64 > FICHIER_MAX {
        return Err("MODÈLE TROP GRAND (256 KO AU PLUS) : CHOISISSEZ UN DOSSIER PLUS PETIT".into());
    }
    crate::atomique::ecrire(&d.join(format!("{nom}.txt")), texte.as_bytes()).map_err(|_| "MODÈLE NON ENREGISTRÉ : VÉRIFIEZ LA PLACE LIBRE, PUIS RÉESSAYEZ")?;
    let limite = if tronque { " · LIMITE ATTEINTE (6 NIVEAUX, 500 ÉLÉMENTS)" } else { "" };
    Ok(format!("MODÈLE « {nom} » ENREGISTRÉ · {n} ÉLÉMENT{}{limite}", if n > 1 { "S" } else { "" }))
}

/// Les entrées d'un modèle (composants, est un dossier). Une seule ligne douteuse fait refuser le tout.
fn analyser(texte: &str) -> Option<Vec<(Vec<&str>, bool)>> {
    let mut v = Vec::new();
    for l in texte.lines().filter(|l| !l.is_empty()) {
        let est_dossier = l.ends_with('\\');
        let parts: Vec<&str> = l.strip_suffix('\\').unwrap_or(l).split('\\').collect();
        if v.len() == ENTREES_MAX || parts.len() > PROFONDEUR_MAX || !parts.iter().all(|c| composant_sur(c)) {
            return None;
        }
        v.push((parts, est_dossier));
    }
    Some(v).filter(|v| !v.is_empty())
}

/// Crée dans `parent` un dossier neuf « nom » (ou « nom (2) »…) d'après le modèle
pub fn creer(d: &Path, parent: &str, nom: &str) -> Result<String, String> {
    const ILLISIBLE: &str = "MODÈLE ILLISIBLE OU MODIFIÉ À LA MAIN : ENREGISTREZ-LE À NOUVEAU";
    let nom = nom_valide(nom).ok_or(ILLISIBLE)?;
    let mut texte = String::new();
    std::fs::File::open(d.join(format!("{nom}.txt"))).and_then(|f| f.take(FICHIER_MAX + 1).read_to_string(&mut texte)).map_err(|_| ILLISIBLE)?;
    // Coupé à la borne, le modèle serait créé à moitié : il est refusé
    if texte.len() as u64 > FICHIER_MAX {
        return Err(ILLISIBLE.into());
    }
    let entrees = analyser(&texte).ok_or(ILLISIBLE)?;
    let mut racine = None;
    for k in 1..100 {
        let n = if k == 1 { nom.to_string() } else { format!("{nom} ({k})") };
        let c = Path::new(parent).join(&n);
        match std::fs::create_dir(&c) {
            Ok(()) => {
                racine = Some((c, n));
                break;
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(_) => break,
        }
    }
    let (racine, cree) = racine.ok_or("DOSSIER NON CRÉÉ : VÉRIFIEZ LES DROITS DE CE DOSSIER, PUIS RÉESSAYEZ")?;
    let echecs = entrees
        .iter()
        .filter(|(parts, est_dossier)| {
            let c = parts.iter().fold(racine.clone(), |c, p| c.join(p));
            let fait = if *est_dossier {
                std::fs::create_dir_all(&c)
            } else {
                c.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|()| std::fs::OpenOptions::new().write(true).create_new(true).open(&c).map(drop))
            };
            fait.is_err()
        })
        .count();
    let n = entrees.len() - echecs;
    let rate = if echecs > 0 { format!(" · {echecs} NON CRÉÉ{} : VÉRIFIEZ LA LONGUEUR DES CHEMINS", if echecs > 1 { "S" } else { "" }) } else { String::new() };
    Ok(format!("« {} » CRÉÉ · {n} ÉLÉMENT{}{rate}", cree.to_uppercase(), if n > 1 { "S" } else { "" }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base(nom: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("spacefiles-modeles-{}-{nom}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn enregistrer_puis_creer_sans_contenu_ni_ecrasement() {
        let d = base("tour");
        let (source, modeles, ici) = (d.join("Projet"), d.join("modeles"), d.join("ici"));
        std::fs::create_dir_all(source.join("Docs\\a\\b\\c\\d\\e\\f\\g")).unwrap();
        std::fs::create_dir_all(&ici).unwrap();
        std::fs::write(source.join("Docs\\notes.txt"), "secret").unwrap();
        let m = enregistrer(&modeles, &source.to_string_lossy(), "Client").unwrap();
        assert!(m.contains("LIMITE ATTEINTE"), "{m}");
        assert_eq!(noms(&modeles), ["Client"]);
        let ou = ici.to_string_lossy().into_owned();
        creer(&modeles, &ou, "Client").unwrap();
        assert_eq!(std::fs::read(ici.join("Client\\Docs\\notes.txt")).unwrap(), b"", "le contenu n'est jamais copié");
        assert!(ici.join("Client\\Docs\\a\\b\\c\\d\\e").is_dir() && !ici.join("Client\\Docs\\a\\b\\c\\d\\e\\f").exists());
        std::fs::write(ici.join("Client\\Docs\\notes.txt"), "à moi").unwrap();
        assert!(creer(&modeles, &ou, "Client").unwrap().contains("CLIENT (2)"));
        assert_eq!(std::fs::read_to_string(ici.join("Client\\Docs\\notes.txt")).unwrap(), "à moi");
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn taille_bornee_et_elements_ecartes() {
        let d = base("borne");
        let (source, modeles) = (d.join("s"), d.join("m"));
        for n in [".git\\objets", "node_modules\\x", "garde"] {
            std::fs::create_dir_all(source.join(n)).unwrap();
        }
        assert!(a_garder("a", 0x20) && !a_garder("a", 0x2) && !a_garder("a", 0x4) && !a_garder("Node_Modules", 0));
        enregistrer(&modeles, &source.to_string_lossy(), "M").unwrap();
        std::fs::rename(modeles.join("M.txt"), modeles.join("M.TXT")).unwrap();
        assert_eq!(noms(&modeles), ["M"]);
        assert_eq!(std::fs::read_to_string(modeles.join("M.TXT")).unwrap(), "garde\\");
        // Plus de 256 Ko : refusé à l'enregistrement (500 chemins longs) et à la lecture
        let long = "n".repeat(100);
        let profond = source.join(&long).join(&long);
        let large = format!(r"\\?\{}", profond.to_string_lossy());
        std::fs::create_dir_all(&large).unwrap();
        for k in 0..499 {
            std::fs::write(format!(r"{large}\{}{k:03}", "é".repeat(200)), "").unwrap();
        }
        assert!(enregistrer(&modeles, &source.to_string_lossy(), "G").unwrap_err().contains("TROP GRAND"));
        std::fs::write(modeles.join("H.txt"), "a\n".repeat(10) + &"\n".repeat(FICHIER_MAX as usize)).unwrap();
        assert!(creer(&modeles, &d.to_string_lossy(), "H").is_err() && !d.join("H").exists());
        let _ = std::fs::remove_dir_all(format!(r"\\?\{}", d.to_string_lossy()));
    }

    #[test]
    fn modele_hostile_refuse_avant_toute_ecriture() {
        let d = base("hostile");
        let ici = d.join("ici");
        std::fs::create_dir_all(&ici).unwrap();
        for (k, texte) in ["ok\\\n..\\dehors", "C:\\Windows\\x", "\\\\serveur\\x", "a/..\\b", "CON", "fin. ", "a\\b\\c\\d\\e\\f\\g", &"a\n".repeat(501), ""].iter().enumerate() {
            let nom = format!("m{k}");
            std::fs::write(d.join(format!("{nom}.txt")), texte).unwrap();
            assert!(creer(&d, &ici.to_string_lossy(), &nom).is_err(), "{texte}");
        }
        assert_eq!(std::fs::read_dir(&ici).unwrap().count(), 0);
        for n in ["..", "a\\b", "NUL", "", "x:y"] {
            assert_eq!(nom_valide(n), None, "{n}");
        }
        let _ = std::fs::remove_dir_all(d);
    }
}
