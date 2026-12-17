// Écriture atomique d'un fichier de données : l'unique chemin par lequel réglages, index, étiquettes, historique et
// protocole écrivent. Avant : chaque module avait sa variante (temporaire à nom fixe, sans `sync_all`, `rename` non vérifié).

use std::path::Path;

/// Essais de renommage de `ecrire` (voir le commentaire du renommage)
const PAUSES_MAX: u32 = 16;

/// Écrit `octets` dans `cible` : fichier temporaire à côté (nom unique : deux écrivains, par exemple le résident et une
/// fenêtre, ne se marchent pas dessus), forcé sur le disque, puis renommé sur la cible. Après une coupure de courant,
/// le fichier est l'ancien ou le nouveau, jamais un fichier vide ou tronqué. Crée le dossier parent au besoin.
///
/// Pas de synchronisation du dossier parent après le renommage (QF2-a, décision) : sous Windows il n'y a pas d'équivalent sûr du
/// `fsync` de dossier. `FlushFileBuffers` sur un dossier exige une poignée ouverte en écriture avec `FILE_FLAG_BACKUP_SEMANTICS`,
/// souvent refusée (accès refusé) à un utilisateur non administrateur ; `MOVEFILE_WRITE_THROUGH` ne garantit le vidage que
/// pour un déplacement par copie, pas pour un renommage sur le même volume. NTFS journalise le renommage (métadonnées) : le
/// pire cas après une coupure de courant est l'ancien fichier, complet grâce au `sync_all` fait avant. Non mesuré par une
/// vraie coupure.
pub(crate) fn ecrire(cible: &Path, octets: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    use std::sync::atomic::{AtomicU32, Ordering};
    static N: AtomicU32 = AtomicU32::new(0);
    if let Some(d) = cible.parent() {
        std::fs::create_dir_all(d)?;
    }
    let nom = cible.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let tmp = cible.with_file_name(format!("{nom}.{}.{}.tmp", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
    let ecrit = std::fs::File::create(&tmp).and_then(|mut f| {
        f.write_all(octets)?;
        f.sync_all()
    });
    if let Err(e) = ecrit {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    // Le renommage sur un fichier que quelqu'un lit à cet instant (autre fil, Hub, antivirus, indexation) peut être refusé
    // un court instant. N1 : 20 essais de 10 ms (200 ms au plus) pouvaient s'épuiser sous charge et perdre l'écriture ;
    // l'attente croît maintenant (5 ms, doublée jusqu'à 100 ms) pour environ 1,2 s au plus, ce qui ne pèse que sur le cas
    // d'échec : un renommage qui réussit du premier coup n'attend pas.
    let mut dernier = Ok(());
    let mut pause = 5u64;
    for essai in 0..PAUSES_MAX {
        dernier = std::fs::rename(&tmp, cible);
        if dernier.is_ok() {
            return Ok(());
        }
        if essai + 1 < PAUSES_MAX {
            std::thread::sleep(std::time::Duration::from_millis(pause));
            pause = (pause * 2).min(100);
        }
    }
    let _ = std::fs::remove_file(&tmp);
    dernier
}

/// Le nom est-il exactement celui d'un temporaire d'`ecrire` : `<nom>.<pid>.<n>.tmp`, pid et n en chiffres ? Un `.tmp` qui
/// n'a pas cette forme n'est pas à nous : on n'y touche pas.
fn est_temporaire_d_ecrire(nom: &str) -> bool {
    let Some(sans) = nom.strip_suffix(".tmp") else { return false };
    let mut morceaux = sans.rsplitn(3, '.');
    let chiffres = |s: &str| !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit());
    matches!((morceaux.next(), morceaux.next(), morceaux.next()), (Some(n), Some(pid), Some(base)) if chiffres(n) && chiffres(pid) && !base.is_empty())
}

/// Supprime dans `dossier` (sans descendre) les temporaires d'`ecrire` laissés par une fermeture brutale entre la création
/// et le renommage, s'ils sont plus vieux que `age_min` : un plus récent peut être en cours d'écriture par un autre processus.
/// Rend le nombre supprimé (QRC2-a).
pub(crate) fn nettoyer_orphelins(dossier: &Path, age_min: std::time::Duration) -> usize {
    let Ok(entrees) = std::fs::read_dir(dossier) else { return 0 };
    let mut n = 0;
    for e in entrees.flatten() {
        let nom = e.file_name().to_string_lossy().into_owned();
        if !est_temporaire_d_ecrire(&nom) {
            continue;
        }
        let Ok(m) = e.metadata() else { continue };
        let vieux = m.modified().ok().and_then(|t| t.elapsed().ok()).is_some_and(|age| age >= age_min);
        if m.is_file() && vieux && std::fs::remove_file(e.path()).is_ok() {
            n += 1;
        }
    }
    n
}

/// Au démarrage : balaie les dossiers de données de l'application (`%APPDATA%\SpaceFiles`, `%LOCALAPPDATA%\SpaceFiles`, ou le
/// dossier portable) et leurs sous-dossiers directs, des temporaires de plus d'une heure. Dans un fil : le démarrage n'attend pas.
pub(crate) fn nettoyer_au_demarrage() {
    std::thread::spawn(|| {
        let une_heure = std::time::Duration::from_secs(3600);
        for local in [false, true] {
            let Some(racine) = crate::reglages::dossier_donnees(local) else { continue };
            nettoyer_orphelins(&racine, une_heure);
            if let Ok(sous) = std::fs::read_dir(&racine) {
                for d in sous.flatten().filter(|d| d.file_type().is_ok_and(|t| t.is_dir())) {
                    nettoyer_orphelins(&d.path(), une_heure);
                }
            }
        }
    });
}

/// Comme [`ecrire`], mais un échec va au journal au lieu d'être avalé : une donnée qui ne s'enregistre plus
/// (disque plein, dossier verrouillé) doit laisser une trace, sinon l'utilisateur la perd sans le savoir.
pub(crate) fn ecrire_journalise(cible: &Path, octets: &[u8], module: &str) {
    if let Err(e) = ecrire(cible, octets) {
        crate::journal::ecrire(crate::journal::Niveau::Erreur, module, &format!("ecriture impossible de {} : {e}", cible.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()));
    }
}

/// Première ligne d'un fichier texte de données : `#format=N` (A-02). Les anciennes versions l'ignorent (ni `|` ni date).
pub(crate) fn en_tete_format(version: u32) -> String {
    format!("#format={version}\r\n")
}

/// Version annoncée par la première ligne ; `None` pour un fichier d'avant l'en-tête (version 0, toujours lisible)
pub(crate) fn format_du_texte(texte: &str) -> Option<u32> {
    texte.trim_start_matches('\u{feff}').lines().next()?.trim().strip_prefix("#format=")?.trim().parse().ok()
}

/// Le fichier déjà sur disque vient-il d'une version plus récente que `connue` ? Alors on ne l'écrase pas : une version
/// future a pu changer le format, et réécrire en perdrait le contenu. Trace au journal, sans chemin.
pub(crate) fn plus_recent_que_connu(cible: &Path, connue: u32, module: &str) -> bool {
    let Ok(octets) = std::fs::read(cible) else { return false };
    match format_du_texte(&String::from_utf8_lossy(&octets)) {
        Some(v) if v > connue => {
            crate::journal::ecrire(crate::journal::Niveau::Erreur, module, &format!("format {v} plus récent que {connue} : données non enregistrées, mettre SpaceFiles à jour"));
            true
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// N1 : une cible tenue ouverte (sans partage de suppression) pendant 400 ms, au-delà des anciens 200 ms d'attente :
    /// l'écriture doit aboutir une fois le lecteur parti, sans rien perdre ni laisser de `.tmp`
    #[test]
    fn ecrire_attend_un_lecteur_qui_tient_la_cible_plus_de_200_ms() {
        use std::os::windows::fs::OpenOptionsExt;
        let d = std::env::temp_dir().join(format!("atomique-verrou-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let cible = d.join("donnees.json");
        std::fs::write(&cible, b"ancien").unwrap();
        // FILE_SHARE_READ seul : ni écriture, ni suppression, ni renommage par-dessus tant que la poignée est ouverte
        let tenue = std::fs::OpenOptions::new().read(true).share_mode(1).open(&cible).unwrap();
        let lacher = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(400));
            drop(tenue);
        });
        let debut = std::time::Instant::now();
        let r = ecrire(&cible, b"nouveau");
        let _ = lacher.join();
        assert!(r.is_ok(), "l'écriture aurait dû attendre : {r:?}");
        assert!(debut.elapsed() >= std::time::Duration::from_millis(300), "la cible était bien tenue");
        assert_eq!(std::fs::read(&cible).unwrap(), b"nouveau");
        let restes = std::fs::read_dir(&d).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().ends_with(".tmp")).count();
        assert_eq!(restes, 0);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn en_tete_de_format_se_relit() {
        assert_eq!(format_du_texte(&en_tete_format(1)), Some(1));
        assert_eq!(format_du_texte("\u{feff}#format=7\nx"), Some(7));
        assert_eq!(format_du_texte("1|c:\\a\n"), None);
        assert_eq!(format_du_texte(""), None);
        assert_eq!(format_du_texte("#format=abc"), None);
    }

    #[test]
    fn nettoyage_des_orphelins_ne_touche_que_les_temporaires_a_nous_et_vieux() {
        assert!(est_temporaire_d_ecrire("reglages.toml.1234.0.tmp"));
        assert!(est_temporaire_d_ecrire("a.b.c.12.345.tmp"));
        for non in ["reglages.toml", "x.tmp", "x.1.tmp", "x.a.1.tmp", "x.1.b.tmp", ".1.2.tmp", "x.1.2.tmp.bak", "x.1.2.TMPX"] {
            assert!(!est_temporaire_d_ecrire(non), "{non}");
        }
        let d = dossier("orphelins");
        std::fs::create_dir_all(&d).unwrap();
        for nom in ["reglages.toml.10.0.tmp", "notes.tmp", "index.bin.11.2.tmp", "garde.txt"] {
            std::fs::write(d.join(nom), "x").unwrap();
        }
        // Trop récents : rien n'est supprimé (un autre processus peut être en train d'écrire)
        assert_eq!(nettoyer_orphelins(&d, std::time::Duration::from_secs(3600)), 0);
        // Âge minimal nul : seuls les deux temporaires de la forme exacte partent
        assert_eq!(nettoyer_orphelins(&d, std::time::Duration::ZERO), 2);
        assert!(d.join("notes.tmp").exists() && d.join("garde.txt").exists());
        assert!(!d.join("reglages.toml.10.0.tmp").exists() && !d.join("index.bin.11.2.tmp").exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    fn dossier(nom: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("atomique-{nom}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn cree_le_dossier_et_remplace_sans_residu() {
        let d = dossier("remplace");
        let f = d.join("sous").join("x.bin");
        assert!(ecrire(&f, b"un").is_ok());
        assert!(ecrire(&f, b"deux").is_ok());
        assert_eq!(std::fs::read(&f).unwrap(), b"deux");
        let restes = std::fs::read_dir(d.join("sous")).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().ends_with(".tmp")).count();
        assert_eq!(restes, 0, "un temporaire est reste");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn contenu_vide_et_octets_quelconques() {
        let d = dossier("octets");
        let f = d.join("v.bin");
        let tout: Vec<u8> = (0..=255u8).collect();
        assert!(ecrire(&f, &tout).is_ok());
        assert_eq!(std::fs::read(&f).unwrap(), tout);
        assert!(ecrire(&f, b"").is_ok());
        assert_eq!(std::fs::read(&f).unwrap().len(), 0);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn echec_sans_residu_quand_la_cible_est_un_dossier() {
        let d = dossier("echec");
        let cible = d.join("cible");
        std::fs::create_dir_all(&cible).unwrap();
        assert!(ecrire(&cible, b"x").is_err(), "remplacer un dossier doit échouer");
        let restes = std::fs::read_dir(&d).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().ends_with(".tmp")).count();
        assert_eq!(restes, 0, "un temporaire est reste apres l'echec");
        assert!(cible.is_dir(), "la cible d'origine doit rester intacte");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn ecrivains_simultanes_ne_se_marchent_pas_dessus() {
        let d = dossier("concurrent");
        let f = d.join("c.txt");
        let fils: Vec<_> = (0..8)
            .map(|i| {
                let f = f.clone();
                std::thread::spawn(move || {
                    for _ in 0..20 {
                        let _ = ecrire(&f, format!("ecrivain-{i}").as_bytes());
                    }
                })
            })
            .collect();
        for h in fils {
            h.join().unwrap();
        }
        let lu = std::fs::read_to_string(&f).unwrap();
        assert!(lu.starts_with("ecrivain-") && lu.len() == "ecrivain-0".len(), "contenu mélangé : {lu}");
        let _ = std::fs::remove_dir_all(&d);
    }
}
