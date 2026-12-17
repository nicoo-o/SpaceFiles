// N53 : « Préparer un rapport de support ». Un seul fichier texte sous %TEMP% : version, Windows, réglages et extrait du
// journal. RIEN n'est envoyé, le fichier s'ouvre et l'utilisateur décide. Le rapport est construit par listes blanches, pas en
// effaçant ce qui semble personnel dans un texte libre : du journal ne restent que la date, la gravité, le module et les codes
// d'erreur (un message peut porter un nom de fichier, d'utilisateur, de machine ou une adresse) ; des réglages, des clés choisies
// dont la valeur est un booléen, un nombre ou un mot connu.

use std::path::{Path, PathBuf};

/// Partie du journal relue (même plafond que le journal lui-même)
pub const JOURNAL_MAX: usize = 256 * 1024;
/// Lignes de journal gardées, les plus récentes
pub const LIGNES_MAX: usize = 200;

/// Les seuls réglages joints : un réglage ajouté plus tard n'y entre pas tant qu'on ne l'a pas relu
const REGLAGES_PUBLICS: &[&str] = &[
    "format", "restaurer_onglets", "fichiers_caches", "dates_relatives", "apercu", "apercu_systeme", "animations", "sons", "un_clic",
    "ressort_ms", "nettoyage_jours", "nettoyer_copies", "arbre", "nettoyer_archives", "ranger_auto", "copie_verifiee",
    "telechargements_navigateur", "etat_cloud", "taille_lignes", "contraste", "theme", "volet_dense", "mouvement", "trame", "reflet",
    "yeux_pixel", "pixel", "conflit_defaut", "vue_defaut", "volet_replie", "volet_masque", "retenir_recents", "limite_reseau_mo",
    "chronologie", "historique_espace", "poids_sonore", "experimental", "profil",
];

/// Mots acceptés comme valeur d'un réglage texte (thème, pixel, mouvement, profil)
const MOTS: &[&str] = &["auto", "sombre", "clair", "systeme", "jour", "soir", "nuit", "reduit", "complet", "simple", "expert"];

/// Modules du journal (les appelants de `journal::ecrire`) ; un autre nom devient « autre »
const MODULES: &[&str] = &[
    "arret", "audio", "coquille", "defaut", "documents", "espace", "ffmpeg", "gel", "historique", "hote_apercu", "images", "index",
    "journal_historique", "lot", "main", "marquage", "marques", "migration", "minuterie", "mouvement", "navigateur", "operations",
    "plantage", "polices", "raccourci", "reglages", "rendu", "session", "surveillance", "systeme", "terminal", "webvue",
];

/// « AAAA-MM-JJ HH:MM:SS » en tête de ligne
fn date(ligne: &str) -> Option<&str> {
    let d = ligne.get(..19)?;
    d.bytes().zip(b"0000-00-00 00:00:00").all(|(c, m)| if *m == b'0' { c.is_ascii_digit() } else { c == *m }).then_some(d)
}

/// Les codes d'erreur d'un message : hexadécimaux (HRESULT, adresses du filtre de plantage) et « os error N »
fn codes(message: &str) -> String {
    let mots: Vec<&str> = message.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '=')).filter(|m| !m.is_empty()).collect();
    let mut v = String::new();
    for (i, mot) in mots.iter().enumerate() {
        let (cle, valeur) = mot.rsplit_once('=').unwrap_or(("", mot));
        let hexa = valeur.strip_prefix("0x").is_some_and(|h| {
            h.bytes().all(|c| c.is_ascii_hexdigit()) && if cle.is_empty() { h.len() == 8 } else { (1..=16).contains(&h.len()) }
        });
        if hexa && matches!(cle, "" | "code" | "adresse" | "decalage_exe") {
            v += " ";
            v += mot;
        } else if *mot == "os" && mots.get(i + 1) == Some(&"error") {
            if let Some(n) = mots.get(i + 2).filter(|n| n.len() <= 5 && n.bytes().all(|c| c.is_ascii_digit())) {
                v += " os error ";
                v += n;
            }
        }
    }
    v
}

/// L'endroit d'une panique, seulement s'il est dans le code de SpaceFiles (`src\fichier.rs:ligne:colonne`)
fn endroit(reste: &str) -> &str {
    let e = reste.trim_end_matches(':');
    let sur = (e.starts_with("src\\") || e.starts_with("src/"))
        && e.len() <= 80
        && e.contains(".rs:")
        && e.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || b"_\\/.:".contains(&c));
    if sur { e } else { "(hors du code de SpaceFiles)" }
}

/// Les avertissements, erreurs et plantages du journal, réduits à ce qui ne peut rien dire de l'utilisateur
pub fn journal_nettoye(texte: &str) -> String {
    let mut debut = texte.len().saturating_sub(JOURNAL_MAX);
    while !texte.is_char_boundary(debut) {
        debut += 1;
    }
    let mut v: Vec<String> = Vec::new();
    for ligne in texte[debut..].lines() {
        if let Some(e) = ligne.strip_prefix("panicked at ") {
            v.push(format!("  panique : {}", endroit(e)));
            continue;
        }
        let Some(d) = date(ligne) else { continue };
        let reste = ligne[19..].trim_start();
        if reste.starts_with("ERREUR ") || reste.starts_with("AVERT ") {
            let mut mots = reste.splitn(3, ' ');
            let niveau = mots.next().unwrap_or_default();
            let module = mots.next().unwrap_or_default();
            let module = MODULES.iter().find(|m| **m == module).copied().unwrap_or("autre");
            v.push(format!("{d} {niveau} {module}{}", codes(mots.next().unwrap_or_default())));
        } else if reste.starts_with("· version ") {
            v.push(format!("{d} PLANTAGE"));
        }
    }
    v[v.len().saturating_sub(LIGNES_MAX)..].join("\r\n")
}

fn valeur_sure(v: &str) -> bool {
    matches!(v, "true" | "false")
        || (!v.is_empty() && v.len() <= 9 && v.bytes().all(|c| c.is_ascii_digit()))
        || v.strip_prefix('"').and_then(|v| v.strip_suffix('"')).is_some_and(|m| MOTS.contains(&m))
}

/// Les réglages de la liste blanche, une ligne `cle = valeur` chacun ; une valeur inattendue est masquée
pub fn reglages_joints(texte: &str) -> String {
    let mut sortie = Vec::new();
    for ligne in texte.lines() {
        let Some((cle, valeur)) = ligne.split_once('=') else { continue };
        let Some(cle) = REGLAGES_PUBLICS.iter().find(|c| **c == cle.trim()) else { continue };
        let valeur = valeur.trim();
        sortie.push(format!("{cle} = {}", if valeur_sure(valeur) { valeur } else { "(masqué)" }));
    }
    sortie.join("\r\n")
}

/// Le texte du rapport : fonction pure de ce qui a été lu
pub fn rapport(exe_octets: Option<u64>, systeme: &str, reglages: &str, journal: &str) -> String {
    format!(
        "RAPPORT DE SUPPORT SPACEFILES (rien n'est envoyé)\r\nversion {} · exécutable : {} octets\r\n\r\n[SYSTÈME]\r\n{systeme}\r\n[RÉGLAGES]\r\n{}\r\n\r\n[JOURNAL] date, gravité, module et codes d'erreur (les messages sont retirés)\r\n{}\r\n",
        env!("CARGO_PKG_VERSION"),
        exe_octets.map_or("?".into(), |o| o.to_string()),
        reglages_joints(reglages),
        journal_nettoye(journal),
    )
}

/// Écrit dans un fichier neuf (`base.txt`, sinon `base-2.txt`…) : jamais d'écrasement
fn ecrire_neuf(dossier: &Path, base: &str, contenu: &str) -> Result<PathBuf, String> {
    use std::io::Write;
    for n in 1..=100 {
        let suffixe = if n == 1 { String::new() } else { format!("-{n}") };
        let chemin = dossier.join(format!("{base}{suffixe}.txt"));
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&chemin) {
            Ok(mut f) => return f.write_all(contenu.as_bytes()).map(|()| chemin).map_err(|e| format!("non écrit : {e}")),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(format!("non créé : {e}")),
        }
    }
    Err("trop de rapports déjà présents".into())
}

/// Système : version de Windows (registre), mémoire physique, mémoire de SpaceFiles
pub fn systeme() -> String {
    use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    let mut m = MEMORYSTATUSEX { dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    // SAFETY : `m` est initialisée avec sa taille, comme l'exige l'API
    let memoire = if unsafe { GlobalMemoryStatusEx(&mut m) }.is_ok() {
        format!("mémoire physique : {} Mo au total, {} Mo libres", m.ullTotalPhys / (1 << 20), m.ullAvailPhys / (1 << 20))
    } else {
        "mémoire physique : non lue".to_string()
    };
    let valeurs = crate::stockages::ouvrir(windows::Win32::System::Registry::HKEY_LOCAL_MACHINE, r"SOFTWARE\Microsoft\Windows NT\CurrentVersion").map(|c| crate::stockages::valeurs(&c)).unwrap_or_default();
    let lire = |nom: &str| valeurs.iter().find(|(n, _)| n == nom).map_or("?".to_string(), |(_, v)| v.clone());
    format!(
        "Windows : {} {} (build {})\r\n{memoire}\r\nprocesseurs logiques : {}\r\n",
        lire("ProductName"),
        lire("DisplayVersion"),
        lire("CurrentBuildNumber"),
        std::thread::available_parallelism().map_or(0, |n| n.get())
    )
}

/// Lit le vrai profil, écrit le rapport et rend son chemin. Le seul appel qui touche au disque de l'utilisateur.
pub fn preparer() -> Result<PathBuf, String> {
    let lire = |p: Option<PathBuf>| p.and_then(|p| std::fs::read(p).ok()).map(|o| String::from_utf8_lossy(&o).into_owned()).unwrap_or_default();
    let texte = rapport(
        std::env::current_exe().ok().and_then(|e| std::fs::metadata(e).ok()).map(|m| m.len()),
        &(systeme() + &crate::plantages::ligne_diagnostic(crate::plantages::dossier_reel().and_then(|d| crate::plantages::compter_dumps(&d)))),
        &lire(crate::reglages::chemin_fichier()),
        &lire(crate::reglages::dossier_donnees(true).map(|d| d.join("journal.txt"))),
    );
    let h = crate::journal::horodatage().replace(['-', ':'], "").replace(' ', "-");
    ecrire_neuf(&std::env::temp_dir(), &format!("SpaceFiles-rapport-{h}"), &texte)
}

/// Vrai tant qu'une préparation tourne (un second appel est ignoré : même seconde, même dossier)
static EN_COURS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Prépare le rapport dans un fil de fond (lecture du journal jusqu'à 256 Ko, du registre, écriture : rien de cela
/// n'a sa place sur le fil d'interface), ouvre le fichier, puis dit le résultat à la barre d'état par `WM_RAPPORT`.
/// `hwnd` : valeur brute de la fenêtre (un `HWND` ne passe pas d'un fil à l'autre).
pub fn lancer(hwnd: isize) {
    use std::sync::atomic::Ordering;
    use crate::espace::rapport::{livrer, Livraison};
    if EN_COURS.swap(true, Ordering::AcqRel) {
        livrer(hwnd, Livraison::Annonce { texte: "RAPPORT DE SUPPORT DÉJÀ EN PRÉPARATION".into(), erreur: true });
        return;
    }
    let parti = std::thread::Builder::new().name("rapport-support".into()).spawn(move || {
        let annonce = match preparer() {
            // Rien n'est envoyé : le fichier s'ouvre, l'utilisateur relit et décide de le joindre ou non
            Ok(fichier) => {
                crate::systeme::lancer(windows::Win32::Foundation::HWND(hwnd as *mut _), &fichier.to_string_lossy());
                Livraison::Annonce { texte: "RAPPORT DE SUPPORT PRÊT (RIEN N'EST ENVOYÉ)".into(), erreur: false }
            }
            Err(e) => Livraison::Annonce { texte: format!("RAPPORT DE SUPPORT IMPOSSIBLE : {} · RÉESSAYEZ", e.to_uppercase()), erreur: true },
        };
        EN_COURS.store(false, Ordering::Release);
        livrer(hwnd, annonce);
    });
    if parti.is_err() {
        EN_COURS.store(false, Ordering::Release);
        livrer(hwnd, Livraison::Annonce { texte: "RAPPORT DE SUPPORT : ÉCHEC DU DÉMARRAGE, RÉESSAYEZ".into(), erreur: true });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Données hostiles : noms d'utilisateur et de machine, chemins avec espaces, fichiers, adresses, partout où le journal et
    /// les réglages peuvent en porter
    const JOURNAL: &str = "2026-12-12 10:00:00 INFO main demarrage jeandupont\r\n\
2026-12-12 10:00:01 ERREUR operations lecture de C:\\Users\\Jean Dupont\\Mes Documents\\bulletin paie.pdf impossible (os error 5) HRESULT(0x80070005)\r\n\
2026-12-12 10:00:02 AVERT jeandupont PC-DE-JEAN sftp://jean@nas.maison.local:22/secret 192.168.0.10 \\\\NAS\\jean code=JEAN 0xJEAN os error jean\r\n\
2026-12-12 10:00:03 ERREUR plantage exception native code=0xc0000005 adresse=0x7ff6 decalage_exe=0x1234\r\n\
2026-12-12 10:00:04 · version 0.1.0 · fil « Jean Dupont »\r\n\
panicked at src\\dossier.rs:12:5:\r\n\
impossible d'ouvrir bulletin.pdf sur PC-DE-JEAN\r\n\
panicked at C:\\Users\\jean\\.cargo\\x.rs:1:1:\r\n\
jean@exemple.fr 2026-12-12 é\r\n";

    #[test]
    fn le_rapport_ne_contient_rien_de_personnel() {
        let reglages = "format = 1\nsons = true\ntheme = \"jeandupont\"\nprofil = \"expert\"\nressort_ms = jean\n\
depart = \"C:\\\\Users\\\\Jean\"\nnotes = [\"C:\\\\x|rdv = jean\"]\nsauvegarde_dest = \"\\\\\\\\NAS\\\\jean\"\n[[stockage]]\nnom = \"Zima de Jean\"\n\
adresse = \"nas.maison.local\"\nutilisateur = \"jean\"\n";
        let r = rapport(Some(6_000_000), "Windows : test\r\n", reglages, JOURNAL);
        let bas = r.to_lowercase();
        for interdit in ["jean", "dupont", "bulletin", "paie", ".pdf", "documents", "users", "nas", "maison", "secret", "192.168", "sftp", "zima", "rdv", "c:", "\\\\", "@"] {
            assert!(!bas.contains(interdit), "« {interdit} » ne doit pas sortir :\n{r}");
        }
        for attendu in [
            "format = 1", "sons = true", "theme = (masqué)", "profil = \"expert\"", "ressort_ms = (masqué)",
            "10:00:01 ERREUR operations os error 5 0x80070005", "10:00:02 AVERT autre",
            "ERREUR plantage code=0xc0000005 adresse=0x7ff6 decalage_exe=0x1234", "10:00:04 PLANTAGE",
            "panique : src\\dossier.rs:12:5", "panique : (hors du code de SpaceFiles)", concat!("version ", env!("CARGO_PKG_VERSION_MAJOR"), ".", env!("CARGO_PKG_VERSION_MINOR")), "Windows : test",
        ] {
            assert!(r.contains(attendu), "« {attendu} » manque :\n{r}");
        }
    }

    #[test]
    fn les_reglages_par_defaut_sortent_en_clair_et_le_journal_est_borne() {
        let r = reglages_joints(&crate::reglages::ecrire(&crate::reglages::Reglages::default()));
        assert_eq!(r.lines().count(), REGLAGES_PUBLICS.len(), "{r}");
        assert!(!r.contains("(masqué)"), "{r}");
        let long = "2026-12-12 10:00:00 ERREUR index é\r\n".repeat(20_000);
        assert_eq!(journal_nettoye(&long).lines().count(), LIGNES_MAX);
    }

    #[test]
    fn un_rapport_n_en_ecrase_jamais_un_autre() {
        let d = std::env::temp_dir().join(format!("sf-rapport-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let a = ecrire_neuf(&d, "r", "un").unwrap();
        let b = ecrire_neuf(&d, "r", "deux").unwrap();
        assert!(a != b && b.ends_with("r-2.txt"));
        assert_eq!(std::fs::read_to_string(&a).unwrap(), "un");
        let _ = std::fs::remove_dir_all(&d);
    }
}
