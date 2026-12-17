// Doublons (O9) : fichiers identiques sous un dossier. Même taille d'abord (rien à lire), puis une empreinte
// rapide (début et fin du fichier), enfin le SHA-256 complet pour confirmer. Les lots sont rangés par place
// à gagner ; la liste les montre en sections (« 3 × 12 MO · 24 MO A GAGNER »).

use std::collections::HashMap;
use std::io::{Read, Seek, SeekFrom};
use std::os::windows::fs::MetadataExt;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use crate::dossier::Entree;

/// Lot de chaque fichier trouvé (chemin en minuscules) : rang (le plus gros gain d'abord) et titre de section
static LOTS: Mutex<Option<HashMap<String, (u32, String)>>> = Mutex::new(None);
/// Recherche en cours : une nouvelle arrête la précédente
static TRAVAIL: AtomicU64 = AtomicU64::new(0);

/// Ce que la dernière analyse n'a pas pu regarder (QFN2-d) : dit par `resume`, pour que « N LOTS · X A GAGNER » ne passe pas pour le
/// bilan complet du dossier. Vide quand rien n'a été omis.
static OMISSIONS: Mutex<String> = Mutex::new(String::new());

/// Au-delà, le parcours s'arrête (dossier énorme)
const MAX_FICHIERS: usize = 300_000;
/// Plus gros que ça, l'empreinte rapide (début, milieu, fin) suffit : tout relire serait trop long
const MAX_COMPLET: u64 = 1 << 30;

/// Section d'un élément de la liste des doublons
pub fn section(e: &Entree) -> (u32, String) {
    let c = crate::dossier::joindre(e.parent.as_deref().unwrap_or(""), &e.nom).to_lowercase();
    LOTS.lock().unwrap_or_else(|x| x.into_inner()).as_ref().and_then(|m| m.get(&c).cloned()).unwrap_or((u32::MAX, String::new()))
}

/// Fin du titre d'un lot que seule l'empreinte rapide (début, milieu, fin) a rapproché : rien ne prouve qu'il est identique
const MARQUE_NON_VERIFIE: &str = " · NON VÉRIFIÉ (CTRL+ALT+H POUR COMPARER)";

/// QS10-b : le titre de section est-il celui d'un lot non vérifié (plus de 1 Go, pas de SHA-256) ? La suppression de ses
/// fichiers est refusée : deux gros fichiers qui ne diffèrent que dans une zone non lue passeraient pour des doublons.
pub fn titre_non_verifie(titre: &str) -> bool {
    titre.ends_with(MARQUE_NON_VERIFIE)
}

/// Cet élément de la liste appartient-il à un lot non vérifié ?
pub fn est_non_verifie(e: &Entree) -> bool {
    titre_non_verifie(&section(e).1)
}

/// Empreinte rapide : taille, 64 Ko au début, au milieu et à la fin
fn empreinte_rapide(chemin: &str, taille: u64) -> Option<u64> {
    use std::hash::{Hash, Hasher};
    let mut f = std::fs::File::open(chemin).ok()?;
    let mut h = std::collections::hash_map::DefaultHasher::new();
    taille.hash(&mut h);
    let mut buf = vec![0u8; 64 << 10];
    for pos in [0, taille / 2, taille.saturating_sub(64 << 10)] {
        f.seek(SeekFrom::Start(pos)).ok()?;
        let n = f.read(&mut buf).ok()?;
        buf[..n].hash(&mut h);
    }
    Some(h.finish())
}

/// Range des chemins par clé, ne garde que les clés partagées par au moins deux fichiers
/// `illisibles` compte les fichiers sans clé (verrouillés, disparus) : ils sortent de la comparaison et on le dira.
fn par_cle<K: std::hash::Hash + Eq>(chemins: Vec<(String, u64, u64)>, cle: impl Fn(&str, u64) -> Option<K>, arret: &dyn Fn() -> bool, illisibles: &mut usize) -> Option<Vec<Vec<(String, u64, u64)>>> {
    let mut m: HashMap<K, Vec<(String, u64, u64)>> = HashMap::new();
    for c in chemins {
        if arret() {
            return None;
        }
        match cle(&c.0, c.1) {
            Some(k) => m.entry(k).or_default().push(c),
            None => *illisibles += 1,
        }
    }
    Some(m.into_values().filter(|v| v.len() > 1).collect())
}

/// Texte des omissions d'une analyse (vide s'il n'y en a pas)
fn texte_omissions(tronque: bool, en_ligne: usize, illisibles: usize) -> String {
    let mut v = Vec::new();
    if tronque {
        v.push(format!("DOSSIER COUPÉ À {MAX_FICHIERS} FICHIERS"));
    }
    if en_ligne > 0 {
        v.push(format!("{en_ligne} EN LIGNE SEULEMENT IGNORÉS"));
    }
    if illisibles > 0 {
        v.push(format!("{illisibles} ILLISIBLES IGNORÉS"));
    }
    if v.is_empty() {
        String::new()
    } else {
        format!(" · ANALYSE PARTIELLE ({})", v.join(", "))
    }
}

/// Cherche les doublons sous `racine` (sous-dossiers compris)
pub fn chercher(racine: &str) -> Result<Vec<Entree>, String> {
    chercher_avec(racine, MAX_FICHIERS)
}

/// Lots de doublons trouvés sous un dossier, sans toucher à l'état global de la vue DOUBLONS (réutilisé par la règle
/// « Doublons » de la page AUTOMATIQUE)
pub struct Recherche {
    /// Chaque lot : (chemin, taille, date d'écriture Windows) de ses exemplaires
    pub lots: Vec<Vec<(String, u64, u64)>>,
    /// Premier chemin des lots que seule l'empreinte rapide a rapprochés (plus de 1 Go, pas de SHA-256)
    pub non_verifies: std::collections::HashSet<String>,
    /// Texte des omissions (vide si rien n'a été omis)
    pub omissions: String,
}

/// Cherche les lots de doublons sous `racine`. `arret` est interrogé souvent : vrai arrête la recherche (`Err`).
///
/// Parcours prudent (règle « Doublons » de la page AUTOMATIQUE, qui peut effacer) : les fichiers cachés ou système et les
/// dossiers de compilation ou de dépendances (`DOSSIERS_DE_BUILD`) ne sont ni lus ni proposés. La vue DOUBLONS, elle, montre tout.
pub fn chercher_lots(racine: &str, arret: &dyn Fn() -> bool) -> Result<Recherche, String> {
    chercher_lots_avec(racine, MAX_FICHIERS, true, arret)
}

/// Dossiers de compilation et de dépendances : leurs fichiers se régénèrent ou appartiennent à un outil
pub const DOSSIERS_DE_BUILD: [&str; 5] = ["bin", "obj", "target", "node_modules", ".git"];

/// Fichier ou dossier caché ou système (`HIDDEN | SYSTEM`)
const CACHE_OU_SYSTEME: u32 = 0x2 | 0x4;

/// Ce nom de dossier est-il un dossier de compilation ou de dépendances ?
pub fn est_dossier_de_build(nom: &str) -> bool {
    DOSSIERS_DE_BUILD.iter().any(|d| nom.eq_ignore_ascii_case(d))
}

fn chercher_lots_avec(racine: &str, max_fichiers: usize, prudent: bool, arret: &dyn Fn() -> bool) -> Result<Recherche, String> {
    // 1. Tous les fichiers non vides, rangés par taille
    let mut par_taille: HashMap<u64, Vec<(String, u64, u64)>> = HashMap::new();
    let mut pile = vec![racine.to_string()];
    let mut n = 0usize;
    let (mut tronque, mut en_ligne, mut illisibles) = (false, 0usize, 0usize);
    while let Some(d) = pile.pop() {
        let Ok(lecture) = std::fs::read_dir(&d) else { continue };
        for e in lecture.flatten() {
            let Ok(m) = std::fs::symlink_metadata(e.path()) else { continue };
            let chemin = crate::dossier::joindre(&d, &e.file_name().to_string_lossy());
            // Fichiers cloud seulement en ligne : les lire les téléchargerait
            const EN_LIGNE: u32 = 0x0040_0000 | 0x0004_0000 | 0x0000_1000;
            if prudent && (m.file_attributes() & CACHE_OU_SYSTEME != 0 || (m.is_dir() && est_dossier_de_build(&e.file_name().to_string_lossy()))) {
                // Caché, système, ou dossier de compilation : hors du parcours prudent
            } else if m.is_dir() {
                if m.file_attributes() & 0x400 == 0 {
                    pile.push(chemin);
                }
            } else if m.file_attributes() & 0x400 != 0 {
                // Lien symbolique de fichier : ni suivi, ni proposé
            } else if m.len() > 0 && m.file_attributes() & EN_LIGNE != 0 {
                en_ligne += 1;
            } else if m.len() > 0 {
                par_taille.entry(m.len()).or_default().push((chemin, m.len(), m.last_write_time()));
                n += 1;
            }
        }
        if n > max_fichiers {
            tronque = true;
            break;
        }
        if arret() {
            break;
        }
    }
    if arret() {
        return Err("RECHERCHE ARRÊTÉE".into());
    }
    // 2. Même taille → même empreinte rapide → même SHA-256
    let candidats: Vec<(String, u64, u64)> = par_taille.into_values().filter(|v| v.len() > 1).flatten().collect();
    let rapides = par_cle(candidats, |c, t| empreinte_rapide(c, t).map(|h| (t, h)), arret, &mut illisibles).ok_or("RECHERCHE ARRÊTÉE")?;
    let mut lots = Vec::new();
    // Lots seulement confirmés par l'empreinte rapide : annoncés comme tels, pas comme des doublons prouvés
    let mut non_verifies = std::collections::HashSet::new();
    for groupe in rapides {
        if groupe[0].1 > MAX_COMPLET {
            non_verifies.insert(groupe[0].0.clone());
            lots.push(groupe);
            continue;
        }
        lots.extend(par_cle(groupe, |c, _| crate::outils::empreinte(c).ok(), arret, &mut illisibles).ok_or("RECHERCHE ARRÊTÉE")?);
    }
    Ok(Recherche { lots, non_verifies, omissions: texte_omissions(tronque, en_ligne, illisibles) })
}

/// `chercher` avec sa limite de fichiers en paramètre (testable sans créer 300 000 fichiers)
fn chercher_avec(racine: &str, max_fichiers: usize) -> Result<Vec<Entree>, String> {
    let travail = TRAVAIL.fetch_add(1, Ordering::SeqCst) + 1;
    let Recherche { mut lots, non_verifies, omissions } = chercher_lots_avec(racine, max_fichiers, false, &|| TRAVAIL.load(Ordering::Relaxed) != travail)?;
    // 3. Le plus de place à gagner d'abord
    crate::tri::trier_par_cle(&mut lots, |l| std::cmp::Reverse(l[0].1 * (l.len() as u64 - 1)));
    let mut carte = HashMap::new();
    let mut v = Vec::new();
    for (rang, lot) in lots.iter().enumerate() {
        let t = lot[0].1;
        let titre = format!("{} × {} · {} À GAGNER{}", lot.len(), crate::systeme::taille(t), crate::systeme::taille(t * (lot.len() as u64 - 1)), if non_verifies.contains(&lot[0].0) { MARQUE_NON_VERIFIE } else { "" });
        for (c, taille, modif) in lot {
            carte.insert(c.to_lowercase(), (rang as u32, titre.clone()));
            let (parent, nom) = c.rsplit_once('\\').unwrap_or(("", c));
            let mut e = crate::dossier::entree_fichier(nom, *taille, *modif, false);
            e.parent = Some(Arc::from(if parent.len() == 2 { format!("{parent}\\") } else { parent.to_string() }.as_str()));
            v.push(e);
        }
    }
    *LOTS.lock().unwrap_or_else(|x| x.into_inner()) = Some(carte);
    *OMISSIONS.lock().unwrap_or_else(|x| x.into_inner()) = omissions;
    Ok(v)
}

/// Résumé pour la barre d'état : nombre de lots et place à gagner
pub fn resume(entrees: &[Entree]) -> String {
    let m = LOTS.lock().unwrap_or_else(|x| x.into_inner());
    let Some(m) = m.as_ref() else { return String::new() };
    let mut lots: HashMap<u32, (usize, u64)> = HashMap::new();
    for e in entrees {
        let c = crate::dossier::joindre(e.parent.as_deref().unwrap_or(""), &e.nom).to_lowercase();
        if let Some((r, _)) = m.get(&c) {
            let x = lots.entry(*r).or_insert((0, e.taille));
            x.0 += 1;
        }
    }
    let gain: u64 = lots.values().map(|(n, t)| t * (*n as u64).saturating_sub(1)).sum();
    format!("{} LOT{} · {} À GAGNER{}", lots.len(), if lots.len() > 1 { "S" } else { "" }, crate::systeme::taille(gain), OMISSIONS.lock().unwrap_or_else(|x| x.into_inner()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Les tests de `chercher` partagent `TRAVAIL`, `LOTS` et `OMISSIONS` (état global) : un à la fois
    static SERIE: Mutex<()> = Mutex::new(());

    fn dossier_d_essai(nom: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("sf-doublons-{nom}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// `chercher` rend les vrais doublons (même contenu, noms et sous-dossiers différents), pas les fichiers de même taille ou vides
    #[test]
    fn chercher_trouve_les_doublons_et_pas_les_faux() {
        let _s = SERIE.lock().unwrap_or_else(|e| e.into_inner());
        let d = dossier_d_essai("lots");
        std::fs::create_dir_all(d.join("sous")).unwrap();
        std::fs::write(d.join("a.txt"), "contenu identique").unwrap();
        std::fs::write(d.join("sous").join("copie.txt"), "contenu identique").unwrap();
        std::fs::write(d.join("meme-taille.txt"), "contenu different").unwrap();
        std::fs::write(d.join("vide1.txt"), "").unwrap();
        std::fs::write(d.join("vide2.txt"), "").unwrap();
        let v = chercher(&d.to_string_lossy()).unwrap();
        let mut noms: Vec<&str> = v.iter().map(|e| e.nom.as_str()).collect();
        noms.sort();
        assert_eq!(noms, ["a.txt", "copie.txt"], "seuls les deux fichiers identiques forment un lot");
        assert!(resume(&v).starts_with("1 LOT · "), "{}", resume(&v));
        assert!(!resume(&v).contains("PARTIELLE"), "rien d'omis : pas d'annonce");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Une jonction n'est pas suivie : un dossier relié par une jonction ne double pas les fichiers (et ne boucle pas)
    #[test]
    fn chercher_ne_suit_pas_les_jonctions() {
        let _s = SERIE.lock().unwrap_or_else(|e| e.into_inner());
        let d = dossier_d_essai("jonction");
        std::fs::create_dir_all(d.join("vrai")).unwrap();
        std::fs::write(d.join("vrai").join("f.txt"), "un contenu").unwrap();
        let lien = d.join("lien");
        let ok = std::process::Command::new("cmd").args(["/c", "mklink", "/J"]).arg(&lien).arg(d.join("vrai")).output().is_ok_and(|o| o.status.success());
        if ok {
            let v = chercher(&d.to_string_lossy()).unwrap();
            assert!(v.is_empty(), "le même fichier vu par la jonction n'est pas un doublon : {}", v.len());
            // `remove_dir` retire la jonction sans toucher à sa cible
            std::fs::remove_dir(&lien).unwrap();
        }
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Parcours prudent (règle AUTOMATIQUE) : fichiers cachés ou système et dossiers `node_modules`, `.git`, `bin`, `obj`, `target`
    /// ignorés ; le parcours de la vue DOUBLONS garde tout
    #[test]
    fn le_parcours_prudent_ecarte_caches_systeme_et_dossiers_de_build() {
        let _s = SERIE.lock().unwrap_or_else(|e| e.into_inner());
        let d = dossier_d_essai("prudent");
        std::fs::create_dir_all(d.join("Docs")).unwrap();
        std::fs::write(d.join("Docs").join("a.txt"), "contenu identique").unwrap();
        std::fs::write(d.join("Docs").join("b.txt"), "contenu identique").unwrap();
        for nom in ["node_modules", ".git", "bin", "obj", "target"] {
            std::fs::create_dir_all(d.join(nom)).unwrap();
            std::fs::write(d.join(nom).join("x.txt"), "contenu identique").unwrap();
        }
        let cache = d.join("cache.txt");
        std::fs::write(&cache, "contenu identique").unwrap();
        // Sous charge (suite complète en parallèle), `attrib` peut réussir sans que l'attribut soit posé à temps :
        // on ne retient que le cas où le fichier est réellement caché (défaut intermittent vu les 01/12).
        let _ = std::process::Command::new("attrib").arg("+H").arg(&cache).output();
        let ok = std::fs::metadata(&cache).is_ok_and(|m| {
            use std::os::windows::fs::MetadataExt;
            m.file_attributes() & 0x2 != 0
        });
        let r = chercher_lots(&d.to_string_lossy(), &|| false).unwrap();
        let mut chemins: Vec<String> = r.lots.iter().flatten().map(|(c, _, _)| c.clone()).collect();
        chemins.sort();
        let chemins: Vec<String> = if ok { chemins } else { chemins.into_iter().filter(|c| !c.ends_with("cache.txt")).collect() };
        assert_eq!(chemins.len(), 2, "seuls Docs\\a.txt et Docs\\b.txt : {chemins:?}");
        assert!(chemins.iter().all(|c| c.contains("Docs")), "{chemins:?}");
        if !ok {
            eprintln!("attrib indisponible : le fichier caché n'a pas pu être posé");
        }
        // La vue DOUBLONS (non prudente) voit tout
        let tout = chercher_lots_avec(&d.to_string_lossy(), MAX_FICHIERS, false, &|| false).unwrap();
        assert!(tout.lots.iter().flatten().count() >= 7, "la recherche non prudente garde les dossiers de build");
        assert!(est_dossier_de_build("Node_Modules") && !est_dossier_de_build("Documents"));
        let _ = std::process::Command::new("attrib").arg("-H").arg(&cache).output();
        let _ = std::fs::remove_dir_all(&d);
    }

    /// QFN2-d : la coupure du parcours est annoncée, et le bilan ne prétend plus être complet
    #[test]
    fn chercher_annonce_la_coupure_du_parcours() {
        let _s = SERIE.lock().unwrap_or_else(|e| e.into_inner());
        let d = dossier_d_essai("coupure");
        for i in 0..5 {
            std::fs::write(d.join(format!("f{i}.txt")), "meme contenu").unwrap();
        }
        let v = chercher_avec(&d.to_string_lossy(), 2).unwrap();
        assert!(resume(&v).contains("ANALYSE PARTIELLE (DOSSIER COUPÉ À"), "{}", resume(&v));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn texte_des_omissions() {
        assert_eq!(texte_omissions(false, 0, 0), "");
        assert_eq!(texte_omissions(false, 2, 1), " · ANALYSE PARTIELLE (2 EN LIGNE SEULEMENT IGNORÉS, 1 ILLISIBLES IGNORÉS)");
    }

    #[test]
    fn un_lot_de_plus_d_un_go_est_non_verifie_et_pas_supprimable() {
        let verifie = format!("2 × 1,0 Mo · 1,0 Mo À GAGNER");
        let non = format!("2 × 2,0 Go · 2,0 Go À GAGNER{MARQUE_NON_VERIFIE}");
        assert!(!titre_non_verifie(&verifie));
        assert!(titre_non_verifie(&non));
    }

    #[test]
    fn la_marque_est_celle_de_la_construction_des_titres() {
        // Les titres sont construits avec la même constante : si on la change, `est_non_verifie` suit
        assert!(MARQUE_NON_VERIFIE.contains("NON VÉRIFIÉ"));
        assert!(MAX_COMPLET == 1 << 30, "le seuil de vérification complète est 1 Go");
    }
}
