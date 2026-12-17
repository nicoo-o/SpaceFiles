// Migration des données de l'ancien dossier `NothingExplorer` vers `SpaceFiles` (phase 1e, étape 1).
// Les chemins sont des paramètres : le moteur ne touche jamais au profil Windows tout seul, il se teste sur des
// dossiers temporaires. Règle d'or : l'ancien dossier n'est jamais modifié (copie, jamais déplacement), et le
// nouveau n'apparaît qu'une fois la copie finie (copie dans « .migration » puis renommage) : une coupure en milieu
// de copie ne laisse jamais un dossier à moitié rempli.

use std::path::{Path, PathBuf};
use std::time::Instant;

use windows::core::HSTRING;
use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_ABANDONED, WAIT_OBJECT_0};
use windows::Win32::System::Threading::{CreateMutexW, ReleaseMutex, WaitForSingleObject};

/// Nom du fichier laissé dans le nouveau dossier pour dire d'où viennent les données
pub const FICHIER_TRACE: &str = "migre-depuis-nothingexplorer.txt";

#[derive(Debug, PartialEq, Eq)]
pub enum Resultat {
    /// Le nouveau dossier existe déjà : rien n'a été touché
    DejaFait,
    /// Pas d'ancien dossier (installation neuve) : rien à copier
    RienAMigrer,
    /// Tout a été copié
    Complete { fichiers: u64, octets: u64 },
    /// Le nouveau dossier est créé mais certains fichiers n'ont pas pu être copiés (verrouillés, accès refusé)
    Partielle { fichiers: u64, octets: u64, echecs: Vec<String> },
    /// La copie ou le renommage final a échoué : pas de nouveau dossier, reprise au lancement suivant
    Echec(String),
}

impl Resultat {
    /// Une phrase pour le journal
    pub fn resume(&self) -> String {
        match self {
            Resultat::DejaFait => "deja fait (le nouveau dossier existe)".into(),
            Resultat::RienAMigrer => "rien a migrer (pas d'ancien dossier)".into(),
            Resultat::Complete { fichiers, octets } => format!("complete : {fichiers} fichiers, {octets} octets"),
            Resultat::Partielle { fichiers, octets, echecs } => {
                format!("partielle : {fichiers} fichiers, {octets} octets, {} en echec ({})", echecs.len(), echecs.join(" | "))
            }
            Resultat::Echec(e) => format!("echec : {e}"),
        }
    }

    pub fn est_grave(&self) -> bool {
        matches!(self, Resultat::Echec(_) | Resultat::Partielle { .. })
    }
}

/// Ce que compte une copie : réussites, échecs (à retenter au lancement suivant) et entrées volontairement ignorées
#[derive(Default)]
struct Bilan {
    fichiers: u64,
    octets: u64,
    echecs: Vec<String>,
    /// Liens symboliques et jonctions : jamais suivis, ni copiés (S1-13), signalés dans la trace sans compter comme échec
    /// (les retenter à chaque lancement n'y changerait rien)
    ignores: Vec<String>,
}

/// Copie un fichier puis le force sur le disque : sans `sync_all`, une coupure de courant juste après le renommage final laissait
/// des fichiers vides, et le dossier « déjà fait » les gardait pour toujours (S1-11).
fn copier_et_synchroniser(de: &Path, vers: &Path) -> std::io::Result<u64> {
    let n = std::fs::copy(de, vers)?;
    // Ouverture en écriture pour pouvoir synchroniser : si elle est refusée (copie en lecture seule), la copie reste valable
    if let Ok(f) = std::fs::OpenOptions::new().write(true).open(vers) {
        f.sync_all()?;
    }
    Ok(n)
}

/// Copie récursive de `src` vers `dst` de ce qui manque à l'arrivée : un fichier déjà présent n'est jamais touché (les réglages ont
/// pu évoluer dans le nouveau dossier depuis une première migration partielle). Un fichier ou dossier illisible est compté dans
/// `echecs` sans arrêter la copie ; un lien symbolique ou une jonction est ignoré (suivre une jonction copierait un autre disque,
/// ou bouclerait).
fn copier_arbre(src: &Path, dst: &Path, bilan: &mut Bilan) {
    if let Err(e) = std::fs::create_dir_all(dst) {
        bilan.echecs.push(format!("{} ({e})", dst.display()));
        return;
    }
    let entrees = match std::fs::read_dir(src) {
        Ok(r) => r,
        Err(e) => {
            bilan.echecs.push(format!("{} ({e})", src.display()));
            return;
        }
    };
    for entree in entrees {
        let entree = match entree {
            Ok(e) => e,
            Err(e) => {
                bilan.echecs.push(format!("{} ({e})", src.display()));
                continue;
            }
        };
        let (de, vers) = (entree.path(), dst.join(entree.file_name()));
        match entree.file_type() {
            Ok(t) if t.is_symlink() => bilan.ignores.push(format!("{} (lien symbolique ou jonction, non suivi)", de.display())),
            Ok(t) if t.is_dir() => copier_arbre(&de, &vers, bilan),
            // `symlink_metadata` : un lien pendant à l'arrivée compte aussi comme « déjà présent »
            Ok(_) if std::fs::symlink_metadata(&vers).is_ok() => {}
            Ok(_) => match copier_et_synchroniser(&de, &vers) {
                Ok(n) => {
                    bilan.fichiers += 1;
                    bilan.octets += n;
                }
                Err(e) => {
                    // Un fichier verrouillé laisse parfois un fichier vide à l'arrivée : on ne garde pas de moitié de fichier
                    let _ = std::fs::remove_file(&vers);
                    bilan.echecs.push(format!("{} ({e})", de.display()));
                }
            },
            Err(e) => bilan.echecs.push(format!("{} ({e})", de.display())),
        }
    }
}

/// Texte de la trace laissée dans le nouveau dossier ; `echecs_notes` en relit la ligne « Fichiers en echec »
fn texte_trace(entete: &str, ancien: &Path, libelle_fichiers: &str, libelle_octets: &str, bilan: &Bilan) -> String {
    let mut trace = format!(
        "{entete}\r\nAncien chemin : {}\r\n{libelle_fichiers} : {}\r\n{libelle_octets} : {}\r\nFichiers en echec : {}\r\n",
        ancien.display(),
        bilan.fichiers,
        bilan.octets,
        bilan.echecs.len()
    );
    for e in &bilan.echecs {
        trace.push_str(&format!("  {e}\r\n"));
    }
    if !bilan.ignores.is_empty() {
        trace.push_str(&format!("Liens ignores : {}\r\n", bilan.ignores.len()));
        for e in &bilan.ignores {
            trace.push_str(&format!("  {e}\r\n"));
        }
    }
    trace
}

fn resultat_de(bilan: Bilan) -> Resultat {
    if bilan.echecs.is_empty() {
        Resultat::Complete { fichiers: bilan.fichiers, octets: bilan.octets }
    } else {
        Resultat::Partielle { fichiers: bilan.fichiers, octets: bilan.octets, echecs: bilan.echecs }
    }
}

/// Copie `ancien` vers `nouveau` si `nouveau` n'existe pas encore. N'écrit jamais dans `ancien`.
pub fn migrer(ancien: &Path, nouveau: &Path) -> Resultat {
    migrer_avec_date(ancien, nouveau, &crate::journal::horodatage())
}

/// Nombre de fichiers en échec noté dans la trace du nouveau dossier (`None` : trace absente ou illisible)
fn echecs_notes(nouveau: &Path) -> Option<u64> {
    let texte = std::fs::read_to_string(nouveau.join(FICHIER_TRACE)).ok()?;
    texte.lines().find_map(|l| l.trim().strip_prefix("Fichiers en echec :")?.trim().parse::<u64>().ok())
}

/// Vrai si le dossier n'a aucune entrée (ou n'est pas lisible : alors rien à conclure, on dit « pas vide »)
fn est_vide(dossier: &Path) -> bool {
    std::fs::read_dir(dossier).is_ok_and(|mut r| r.next().is_none())
}

/// Nombre maximal de reprises d'une migration partielle : au-delà, un fichier qui résiste (verrou permanent, droits) n'est plus
/// retenté à chaque lancement, la trace dit « Abandon »
const REPRISES_MAX: u64 = 3;

/// Nombre de reprises déjà faites, noté dans la trace (« Reprises : N ») ; 0 si absent
fn reprises_notees(nouveau: &Path) -> u64 {
    let Ok(texte) = std::fs::read_to_string(nouveau.join(FICHIER_TRACE)) else { return 0 };
    texte.lines().find_map(|l| l.trim().strip_prefix("Reprises :")?.trim().parse::<u64>().ok()).unwrap_or(0)
}

/// Chemins listés sous « Fichiers en echec » dans la trace (lignes « <deux espaces><chemin> (<erreur>) »). Le chemin lui-même
/// peut contenir « ( » : on prend la première coupure qui donne un chemin existant dans l'ancien dossier (ou, pour un échec
/// de création côté arrivée, dans le nouveau, rapporté à son équivalent de l'ancien).
fn chemins_en_echec(ancien: &Path, nouveau: &Path) -> Vec<PathBuf> {
    let Ok(texte) = std::fs::read_to_string(nouveau.join(FICHIER_TRACE)) else { return Vec::new() };
    let mut sortie = Vec::new();
    let mut dans_la_liste = false;
    for ligne in texte.lines() {
        if ligne.trim_start().starts_with("Fichiers en echec :") && !ligne.starts_with("  ") {
            dans_la_liste = true;
            continue;
        }
        if !dans_la_liste {
            continue;
        }
        let Some(corps) = ligne.strip_prefix("  ") else {
            dans_la_liste = false;
            continue;
        };
        let coupures = corps.match_indices(" (").map(|(i, _)| i).chain(std::iter::once(corps.len()));
        for fin in coupures {
            let p = PathBuf::from(&corps[..fin]);
            let source = if p.starts_with(ancien) {
                p
            } else if let Ok(rel) = p.strip_prefix(nouveau) {
                ancien.join(rel)
            } else {
                continue;
            };
            if std::fs::symlink_metadata(&source).is_ok() {
                sortie.push(source);
                break;
            }
        }
    }
    sortie
}

/// Retente seulement `chemins` (sources dans l'ancien dossier) vers leur place dans `nouveau`, sans rien écraser
fn copier_chemins(ancien: &Path, nouveau: &Path, chemins: &[PathBuf], bilan: &mut Bilan) {
    for source in chemins {
        let Ok(rel) = source.strip_prefix(ancien) else { continue };
        let vers = nouveau.join(rel);
        let Ok(meta) = std::fs::symlink_metadata(source) else { continue };
        if meta.file_type().is_symlink() {
            continue;
        }
        if meta.is_dir() {
            copier_arbre(source, &vers, bilan);
        } else if std::fs::symlink_metadata(&vers).is_err() {
            if let Some(parent) = vers.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            match copier_et_synchroniser(source, &vers) {
                Ok(n) => {
                    bilan.fichiers += 1;
                    bilan.octets += n;
                }
                Err(e) => {
                    let _ = std::fs::remove_file(&vers);
                    bilan.echecs.push(format!("{} ({e})", source.display()));
                }
            }
        }
    }
}

/// Reprise d'une migration partielle : sans elle, le dossier final existant faisait répondre « déjà fait » pour toujours
/// et les fichiers verrouillés la première fois n'arrivaient jamais (S1-01). Ne retente que les chemins notés en échec dans la
/// trace : recopier tout l'arbre faisait revenir des fichiers supprimés exprès depuis. Sans trace (dossier vide), tout l'arbre
/// est copié. Ne touche jamais à l'ancien dossier.
fn reprendre_echecs(ancien: &Path, nouveau: &Path, date: &str) -> Resultat {
    let mut bilan = Bilan::default();
    let avait_une_trace = nouveau.join(FICHIER_TRACE).exists();
    let reprises = reprises_notees(nouveau) + 1;
    if avait_une_trace {
        copier_chemins(ancien, nouveau, &chemins_en_echec(ancien, nouveau), &mut bilan);
    } else {
        copier_arbre(ancien, nouveau, &mut bilan);
    }
    let mut trace = texte_trace(
        &format!("Reprise des fichiers en echec le {date}"),
        ancien,
        "Fichiers copies a la reprise",
        "Octets copies a la reprise",
        &bilan,
    );
    trace.push_str(&format!("Reprises : {reprises}\r\n"));
    if !bilan.echecs.is_empty() && reprises >= REPRISES_MAX {
        trace.push_str(&format!("Abandon : {REPRISES_MAX} reprises sans succes, plus de nouvelle tentative\r\n"));
    }
    let _ = std::fs::write(nouveau.join(FICHIER_TRACE), trace);
    resultat_de(bilan)
}

/// Met en place le dossier temporaire fini. Si `nouveau` est apparu entre-temps (une autre instance qui a abandonné l'attente du
/// verrou y a écrit son journal), le renommage échoue : on fusionne sans rien écraser (la trace passe aussi, si elle manque)
/// puis on supprime le temporaire, au lieu de le jeter et de laisser un dossier non vide sans trace.
fn installer_temporaire(temporaire: &Path, nouveau: &Path) -> Result<(), String> {
    match std::fs::rename(temporaire, nouveau) {
        Ok(()) => Ok(()),
        Err(e) if nouveau.exists() => {
            let mut fusion = Bilan::default();
            copier_arbre(temporaire, nouveau, &mut fusion);
            if !fusion.echecs.is_empty() {
                // Le temporaire est gardé : la fusion n'est pas finie, et la trace (copiée en dernier ou non) reste à refaire
                return Err(format!("renommage impossible ({e}), fusion incomplete : {}", fusion.echecs.join(" | ")));
            }
            let _ = std::fs::remove_dir_all(temporaire);
            Ok(())
        }
        Err(e) => {
            let _ = std::fs::remove_dir_all(temporaire);
            Err(format!("renommage impossible ({e})"))
        }
    }
}

fn migrer_avec_date(ancien: &Path, nouveau: &Path, date: &str) -> Resultat {
    if nouveau.exists() {
        // Trace absente, illisible ou à 0 échec, ou ancien dossier disparu : rien à reprendre. Exception (S1-13) : un nouveau
        // dossier vide sans aucune trace (créé à la main ou par un essai avorté) ne prouve pas que la migration a eu lieu.
        // Après `REPRISES_MAX` reprises sans succès, on arrête de retenter.
        let a_reprendre = (echecs_notes(nouveau).is_some_and(|n| n > 0) && reprises_notees(nouveau) < REPRISES_MAX)
            || (!nouveau.join(FICHIER_TRACE).exists() && est_vide(nouveau) && !est_vide(ancien));
        if a_reprendre && ancien.is_dir() {
            return reprendre_echecs(ancien, nouveau, date);
        }
        return Resultat::DejaFait;
    }
    if !ancien.is_dir() {
        return Resultat::RienAMigrer;
    }
    let mut temporaire = nouveau.as_os_str().to_owned();
    temporaire.push(".migration");
    let temporaire = PathBuf::from(temporaire);
    // Un « .migration » trouvé ici vient d'une copie interrompue : on repart de zéro. Sûr grâce au verrou de `migrer_profil` :
    // une autre instance en train de copier ne se fait plus supprimer son dossier temporaire sous les pieds (S1-10).
    if temporaire.exists() {
        if let Err(e) = std::fs::remove_dir_all(&temporaire) {
            return Resultat::Echec(format!("ancien dossier temporaire non supprimable ({e})"));
        }
    }
    let mut bilan = Bilan::default();
    copier_arbre(ancien, &temporaire, &mut bilan);
    if !temporaire.is_dir() {
        // Jamais de message vide (S1-12) : `echecs` peut l'être si `create_dir_all` n'a rien signalé d'autre
        return Resultat::Echec(if bilan.echecs.is_empty() {
            format!("dossier temporaire {} non cree", temporaire.display())
        } else {
            bilan.echecs.join(" | ")
        });
    }
    let trace = texte_trace(&format!("Donnees copiees depuis l'ancien dossier le {date}"), ancien, "Fichiers copies", "Octets copies", &bilan);
    let _ = std::fs::write(temporaire.join(FICHIER_TRACE), trace);
    if let Err(e) = installer_temporaire(&temporaire, nouveau) {
        return Resultat::Echec(e);
    }
    resultat_de(bilan)
}

/// Verrou nommé du processus : tenu pendant toute la migration, relâché par `Drop` sur le fil qui l'a pris (un mutex Windows
/// appartient à son fil)
struct Verrou(HANDLE);

impl Drop for Verrou {
    fn drop(&mut self) {
        // SAFETY : `self.0` est le handle créé par `prendre_verrou`, jamais copié ; `ReleaseMutex` est appelé sur le fil
        // propriétaire (le verrou ne quitte pas son fil : `HANDLE` n'est pas `Send`).
        unsafe {
            let _ = ReleaseMutex(self.0);
            let _ = CloseHandle(self.0);
        }
    }
}

/// Prend le mutex `nom`, en attendant au plus `attente_ms`. `None` : une autre instance le tient encore (ou erreur système).
/// Un mutex abandonné (l'autre instance est morte en le tenant) est repris : son `.migration` éventuel sera refait.
fn prendre_verrou(nom: &str, attente_ms: u32) -> Option<Verrou> {
    let nom = HSTRING::from(nom);
    // SAFETY : `nom` vit pendant l'appel ; le handle rendu est soit enveloppé dans `Verrou` (fermé par `Drop`), soit fermé ici.
    unsafe {
        let h = CreateMutexW(None, false, &nom).ok()?;
        let r = WaitForSingleObject(h, attente_ms);
        if r == WAIT_OBJECT_0 || r == WAIT_ABANDONED {
            Some(Verrou(h))
        } else {
            let _ = CloseHandle(h);
            None
        }
    }
}

/// Nom du mutex de migration (par session) et attente maximale de la seconde instance : une copie normale est bien plus courte,
/// au-delà on passe son tour (la migration se refera au lancement suivant) plutôt que de bloquer l'ouverture de la fenêtre
const NOM_VERROU: &str = "Local\\SpaceFilesMigration";
const ATTENTE_VERROU_MS: u32 = 10_000;

/// Migre chaque base dans l'ordre donné ; `journaliser` est appelé tout de suite après chaque migration qui a fait quelque chose
/// (S1-13 : un plantage entre les deux migrations ne perd plus la trace de la première)
fn migrer_bases(bases: &[(&str, PathBuf)], ancien_nom: &str, nouveau_nom: &str, mut journaliser: impl FnMut(&str, &Resultat, u128)) {
    for (variable, base) in bases {
        let debut = Instant::now();
        let r = migrer(&base.join(ancien_nom), &base.join(nouveau_nom));
        // Rien d'écrit dans le journal quand il n'y avait rien à faire : sinon un dossier SpaceFiles serait créé pour rien
        if r == Resultat::DejaFait || r == Resultat::RienAMigrer {
            continue;
        }
        journaliser(variable, &r, debut.elapsed().as_millis());
    }
}

/// Appel de `main` : migre `%LOCALAPPDATA%` puis `%APPDATA%` (jamais le mode portable) et journalise chaque résultat avec le
/// temps passé. À appeler avant toute lecture de réglages. Un verrou nommé empêche la fenêtre et le résident de migrer en même
/// temps (S1-10) ; si l'autre instance ne finit pas en 10 s, on laisse la migration au lancement suivant.
pub fn migrer_profil() {
    if crate::reglages::dossier_portable().is_some() {
        return;
    }
    let Some(_verrou) = prendre_verrou(NOM_VERROU, ATTENTE_VERROU_MS) else { return };
    // %LOCALAPPDATA% d'abord : le journal vit dans %LOCALAPPDATA%\SpaceFiles, et l'écrire avant cette migration créerait le
    // dossier et la ferait voir « déjà fait ». Une fois elle faite, le journal peut s'écrire tout de suite, avant la migration
    // de %APPDATA% (qui ne touche pas à ce dossier).
    let bases: Vec<(&str, PathBuf)> =
        ["LOCALAPPDATA", "APPDATA"].into_iter().filter_map(|v| std::env::var_os(v).map(|b| (v, PathBuf::from(b)))).collect();
    migrer_bases(&bases, crate::reglages::ANCIEN_NOM_DONNEES, crate::reglages::NOM_DONNEES, |variable, r, ms| {
        let niveau = if r.est_grave() { crate::journal::Niveau::Erreur } else { crate::journal::Niveau::Info };
        crate::journal::ecrire(niveau, "migration", &format!("{variable} : {} en {ms} ms", r.resume()));
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;
    use std::os::windows::fs::OpenOptionsExt;

    /// Dossier temporaire unique, supprimé à la fin du test par `Drop`
    struct Temp(PathBuf);
    impl Temp {
        fn new(nom: &str) -> Temp {
            let d = std::env::temp_dir().join(format!("ne-migration-{nom}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&d);
            std::fs::create_dir_all(&d).unwrap();
            Temp(d)
        }
    }
    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// Faux ancien dossier avec sous-dossiers, accents et espaces
    fn fabriquer(ancien: &Path) {
        std::fs::create_dir_all(ancien.join("sous dossier").join("é profond")).unwrap();
        std::fs::write(ancien.join("reglages.toml"), "fond_vivant = true\r\ntheme = \"nuit\"\r\n").unwrap();
        std::fs::write(ancien.join("operations.csv"), "\u{feff}DATE;ACTION;DETAIL\r\n").unwrap();
        std::fs::write(ancien.join("sous dossier").join("réglage été.txt"), "accentué").unwrap();
        std::fs::write(ancien.join("sous dossier").join("é profond").join("data.bin"), (0..=255u8).collect::<Vec<_>>()).unwrap();
        std::fs::write(ancien.join("vide.txt"), "").unwrap();
    }

    /// chemin relatif -> (octets, date de modification) de tout l'arbre
    fn empreinte(racine: &Path) -> BTreeMap<String, (u64, std::time::SystemTime)> {
        fn rec(d: &Path, racine: &Path, m: &mut BTreeMap<String, (u64, std::time::SystemTime)>) {
            for e in std::fs::read_dir(d).unwrap() {
                let p = e.unwrap().path();
                let meta = std::fs::metadata(&p).unwrap();
                let rel = p.strip_prefix(racine).unwrap().to_string_lossy().into_owned();
                if meta.is_dir() {
                    m.insert(rel, (0, meta.modified().unwrap()));
                    rec(&p, racine, m);
                } else {
                    m.insert(rel, (meta.len(), meta.modified().unwrap()));
                }
            }
        }
        let mut m = BTreeMap::new();
        rec(racine, racine, &mut m);
        m
    }

    #[test]
    fn copie_complete_identique_et_ancien_intact() {
        let t = Temp::new("complete");
        let (ancien, nouveau) = (t.0.join("NothingExplorer"), t.0.join("SpaceFiles"));
        fabriquer(&ancien);
        let avant = empreinte(&ancien);
        let r = migrer_avec_date(&ancien, &nouveau, "2026-11-01 10:00:00");
        assert_eq!(r, Resultat::Complete { fichiers: 5, octets: 36 + 23 + 9 + 256 });
        // Octet pour octet
        for (rel, (taille, _)) in &avant {
            let (a, n) = (ancien.join(rel), nouveau.join(rel));
            if a.is_file() {
                assert_eq!(std::fs::read(&a).unwrap(), std::fs::read(&n).unwrap(), "{rel}");
                assert_eq!(*taille, std::fs::metadata(&n).unwrap().len());
            } else {
                assert!(n.is_dir(), "{rel}");
            }
        }
        assert!(nouveau.join(FICHIER_TRACE).is_file());
        let trace = std::fs::read_to_string(nouveau.join(FICHIER_TRACE)).unwrap();
        assert!(trace.contains("2026-11-01 10:00:00") && trace.contains("Fichiers copies : 5"), "{trace}");
        // Ancien : mêmes fichiers, tailles et dates
        assert_eq!(avant, empreinte(&ancien));
        // Pas de dossier temporaire oublié
        assert!(!t.0.join("SpaceFiles.migration").exists());
    }

    #[test]
    fn ne_jamais_ecraser_un_nouveau_dossier() {
        let t = Temp::new("ecrase");
        let (ancien, nouveau) = (t.0.join("NothingExplorer"), t.0.join("SpaceFiles"));
        fabriquer(&ancien);
        std::fs::create_dir_all(&nouveau).unwrap();
        std::fs::write(nouveau.join("reglages.toml"), "neuf").unwrap();
        assert_eq!(migrer(&ancien, &nouveau), Resultat::DejaFait);
        assert_eq!(std::fs::read_to_string(nouveau.join("reglages.toml")).unwrap(), "neuf");
        assert!(!nouveau.join("operations.csv").exists());
    }

    #[test]
    fn ancien_absent_rien_a_faire() {
        let t = Temp::new("absent");
        let nouveau = t.0.join("SpaceFiles");
        assert_eq!(migrer(&t.0.join("NothingExplorer"), &nouveau), Resultat::RienAMigrer);
        assert!(!nouveau.exists() && !t.0.join("SpaceFiles.migration").exists());
    }

    #[test]
    fn idempotence() {
        let t = Temp::new("idem");
        let (ancien, nouveau) = (t.0.join("NothingExplorer"), t.0.join("SpaceFiles"));
        fabriquer(&ancien);
        assert!(matches!(migrer(&ancien, &nouveau), Resultat::Complete { .. }));
        // Un fichier ajouté après coup dans le nouveau dossier survit au deuxième appel
        std::fs::write(nouveau.join("ajout.txt"), "x").unwrap();
        assert_eq!(migrer(&ancien, &nouveau), Resultat::DejaFait);
        assert!(nouveau.join("ajout.txt").is_file());
    }

    #[test]
    fn reprise_apres_migration_interrompue() {
        let t = Temp::new("reprise");
        let (ancien, nouveau) = (t.0.join("NothingExplorer"), t.0.join("SpaceFiles"));
        fabriquer(&ancien);
        // Reste d'une copie coupée : un fichier à moitié écrit et un fichier qui n'existe pas dans l'ancien
        let reste = t.0.join("SpaceFiles.migration");
        std::fs::create_dir_all(&reste).unwrap();
        std::fs::write(reste.join("reglages.toml"), "fond_v").unwrap();
        std::fs::write(reste.join("intrus.txt"), "x").unwrap();
        assert!(matches!(migrer(&ancien, &nouveau), Resultat::Complete { .. }));
        assert_eq!(
            std::fs::read(ancien.join("reglages.toml")).unwrap(),
            std::fs::read(nouveau.join("reglages.toml")).unwrap()
        );
        assert!(!nouveau.join("intrus.txt").exists());
        assert!(!reste.exists());
    }

    #[test]
    fn fichier_verrouille_copie_partielle() {
        let t = Temp::new("verrou");
        let (ancien, nouveau) = (t.0.join("NothingExplorer"), t.0.join("SpaceFiles"));
        fabriquer(&ancien);
        // Handle ouvert sans aucun partage : toute autre ouverture échoue (violation de partage)
        let _verrou = std::fs::OpenOptions::new().read(true).write(true).share_mode(0).open(ancien.join("operations.csv")).unwrap();
        let r = migrer(&ancien, &nouveau);
        match r {
            Resultat::Partielle { fichiers, echecs, .. } => {
                assert_eq!(fichiers, 4);
                assert_eq!(echecs.len(), 1);
                assert!(echecs[0].contains("operations.csv"), "{echecs:?}");
            }
            autre => panic!("attendu Partielle, obtenu {autre:?}"),
        }
        assert!(nouveau.join("reglages.toml").is_file());
        assert!(!nouveau.join("operations.csv").exists());
        let trace = std::fs::read_to_string(nouveau.join(FICHIER_TRACE)).unwrap();
        assert!(trace.contains("Fichiers en echec : 1") && trace.contains("operations.csv"), "{trace}");
        // L'ancien fichier verrouillé est toujours là
        assert!(ancien.join("operations.csv").is_file());
    }

    #[test]
    fn reprise_des_fichiers_en_echec_sans_rien_ecraser() {
        let t = Temp::new("reprise-echecs");
        let (ancien, nouveau) = (t.0.join("NothingExplorer"), t.0.join("SpaceFiles"));
        fabriquer(&ancien);
        let verrou = std::fs::OpenOptions::new().read(true).write(true).share_mode(0).open(ancien.join("operations.csv")).unwrap();
        assert!(matches!(migrer(&ancien, &nouveau), Resultat::Partielle { .. }));
        assert!(!nouveau.join("operations.csv").exists());
        // Encore verrouillé : la reprise échoue de nouveau, sans rien casser
        assert!(matches!(migrer(&ancien, &nouveau), Resultat::Partielle { fichiers: 0, .. }));
        // Les réglages ont évolué dans le nouveau dossier : ils ne doivent pas être écrasés
        std::fs::write(nouveau.join("reglages.toml"), "modifie").unwrap();
        drop(verrou);
        let avant = empreinte(&ancien);
        assert_eq!(migrer(&ancien, &nouveau), Resultat::Complete { fichiers: 1, octets: 23 });
        assert_eq!(std::fs::read(ancien.join("operations.csv")).unwrap(), std::fs::read(nouveau.join("operations.csv")).unwrap());
        assert_eq!(std::fs::read_to_string(nouveau.join("reglages.toml")).unwrap(), "modifie");
        assert_eq!(echecs_notes(&nouveau), Some(0));
        assert_eq!(avant, empreinte(&ancien), "l'ancien dossier n'est pas touché");
        // Plus rien à reprendre
        assert_eq!(migrer(&ancien, &nouveau), Resultat::DejaFait);
    }

    #[test]
    fn trace_illisible_ou_sans_echec_reste_deja_fait() {
        let t = Temp::new("trace-muette");
        let (ancien, nouveau) = (t.0.join("NothingExplorer"), t.0.join("SpaceFiles"));
        fabriquer(&ancien);
        std::fs::create_dir_all(&nouveau).unwrap();
        // Dossier vide sans trace et ancien plein (S1-13) : reprise, plus « déjà fait »
        assert!(matches!(migrer(&ancien, &nouveau), Resultat::Complete { fichiers: 5, .. }));
        assert!(nouveau.join("operations.csv").is_file());
        std::fs::remove_file(nouveau.join("operations.csv")).unwrap();
        assert_eq!(migrer(&ancien, &nouveau), Resultat::DejaFait, "avec une trace, plus de reprise");
        std::fs::write(nouveau.join(FICHIER_TRACE), "n'importe quoi").unwrap();
        assert_eq!(migrer(&ancien, &nouveau), Resultat::DejaFait);
        std::fs::write(nouveau.join(FICHIER_TRACE), "Fichiers en echec : 0\r\n").unwrap();
        assert_eq!(migrer(&ancien, &nouveau), Resultat::DejaFait);
        assert!(!nouveau.join("operations.csv").exists());
    }

    #[test]
    fn nouveau_vide_sans_trace_et_ancien_vide_reste_deja_fait() {
        let t = Temp::new("deux-vides");
        let (ancien, nouveau) = (t.0.join("NothingExplorer"), t.0.join("SpaceFiles"));
        std::fs::create_dir_all(&ancien).unwrap();
        std::fs::create_dir_all(&nouveau).unwrap();
        assert_eq!(migrer(&ancien, &nouveau), Resultat::DejaFait);
        assert!(!nouveau.join(FICHIER_TRACE).exists());
    }

    /// S1-13 : un lien symbolique n'est pas copié comme un fichier, il est signalé dans la trace sans compter comme échec.
    /// Créer un lien exige un privilège (mode développeur) : sans lui, le test s'arrête sans rien prouver et le dit.
    #[test]
    fn lien_symbolique_ignore_et_signale() {
        let t = Temp::new("lien");
        let (ancien, nouveau) = (t.0.join("NothingExplorer"), t.0.join("SpaceFiles"));
        fabriquer(&ancien);
        if std::os::windows::fs::symlink_file(ancien.join("reglages.toml"), ancien.join("lien.toml")).is_err() {
            eprintln!("lien_symbolique_ignore_et_signale : création de lien refusée (privilège), non vérifié");
            return;
        }
        assert_eq!(migrer(&ancien, &nouveau), Resultat::Complete { fichiers: 5, octets: 36 + 23 + 9 + 256 });
        assert!(!nouveau.join("lien.toml").exists());
        let trace = std::fs::read_to_string(nouveau.join(FICHIER_TRACE)).unwrap();
        assert!(trace.contains("Liens ignores : 1") && trace.contains("lien.toml"), "{trace}");
        assert_eq!(echecs_notes(&nouveau), Some(0));
    }

    #[test]
    fn echec_jamais_sans_message() {
        let t = Temp::new("echec-vide");
        let (ancien, nouveau) = (t.0.join("NothingExplorer"), t.0.join("SpaceFiles"));
        fabriquer(&ancien);
        // `.migration` impossible à créer : un fichier occupe déjà son emplacement sous le nom d'un dossier parent
        std::fs::write(t.0.join("SpaceFiles.migration"), "x").unwrap();
        match migrer(&ancien, &nouveau) {
            Resultat::Echec(m) => assert!(!m.trim().is_empty()),
            Resultat::Complete { .. } | Resultat::Partielle { .. } => {} // le fichier gênant a été remplacé : rien à vérifier
            autre => panic!("{autre:?}"),
        }
    }

    /// S1-10 : le verrou nommé est exclusif entre fils (donc entre processus) et se libère par `Drop`
    #[test]
    fn verrou_de_migration_exclusif() {
        let nom = format!("Local\\SpaceFilesMigrationTest{}", std::process::id());
        let (tx_pris, rx_pris) = std::sync::mpsc::channel();
        let (tx_fin, rx_fin) = std::sync::mpsc::channel::<()>();
        let nom_fil = nom.clone();
        let fil = std::thread::spawn(move || {
            let v = prendre_verrou(&nom_fil, 1000).expect("premier verrou");
            tx_pris.send(()).unwrap();
            rx_fin.recv().unwrap();
            drop(v);
        });
        rx_pris.recv().unwrap();
        assert!(prendre_verrou(&nom, 100).is_none(), "tenu par l'autre fil : on passe son tour après l'attente bornée");
        tx_fin.send(()).unwrap();
        fil.join().unwrap();
        assert!(prendre_verrou(&nom, 1000).is_some(), "relâché : on peut le reprendre");
    }

    /// S1-13 : le journal est écrit tout de suite après chaque migration, avant la suivante (dans `migrer_profil`,
    /// %LOCALAPPDATA% passe en premier car le journal y crée son dossier)
    #[test]
    fn journal_apres_chaque_migration() {
        let t = Temp::new("ordre");
        let (local, roaming) = (t.0.join("local"), t.0.join("roaming"));
        for base in [&local, &roaming] {
            fabriquer(&base.join("NothingExplorer"));
        }
        let mut appels = Vec::new();
        let bases = [("LOCALAPPDATA", local.clone()), ("APPDATA", roaming.clone())];
        migrer_bases(&bases, "NothingExplorer", "SpaceFiles", |variable, r, _| {
            // Comme le vrai journal : il écrit dans le dossier de données de %LOCALAPPDATA%
            std::fs::write(local.join("SpaceFiles").join("journal.txt"), "x").unwrap();
            appels.push((variable.to_string(), matches!(r, Resultat::Complete { .. }), roaming.join("SpaceFiles").exists()));
        });
        assert_eq!(
            appels,
            vec![("LOCALAPPDATA".to_string(), true, false), ("APPDATA".to_string(), true, true)],
            "journal appelé après la première migration, avant que la seconde n'ait commencé"
        );
    }

    /// Une seconde instance a créé le nouveau dossier (journal) pendant la copie : le renommage échoue, on fusionne sans rien
    /// écraser et la trace arrive, au lieu d'un dossier non vide sans trace jugé « déjà fait » pour toujours
    #[test]
    fn renommage_impossible_fusionne_sans_ecraser() {
        let t = Temp::new("fusion");
        let (ancien, nouveau) = (t.0.join("NothingExplorer"), t.0.join("SpaceFiles"));
        let temporaire = t.0.join("SpaceFiles.migration");
        fabriquer(&ancien);
        let mut bilan = Bilan::default();
        copier_arbre(&ancien, &temporaire, &mut bilan);
        std::fs::write(temporaire.join(FICHIER_TRACE), texte_trace("copie", &ancien, "Fichiers copies", "Octets copies", &bilan)).unwrap();
        std::fs::create_dir_all(&nouveau).unwrap();
        std::fs::write(nouveau.join("journal.txt"), "autre instance").unwrap();
        std::fs::write(nouveau.join("reglages.toml"), "neuf").unwrap();
        assert_eq!(installer_temporaire(&temporaire, &nouveau), Ok(()));
        assert!(!temporaire.exists());
        assert_eq!(std::fs::read_to_string(nouveau.join("journal.txt")).unwrap(), "autre instance");
        assert_eq!(std::fs::read_to_string(nouveau.join("reglages.toml")).unwrap(), "neuf");
        assert!(nouveau.join("operations.csv").is_file() && nouveau.join(FICHIER_TRACE).is_file());
        assert_eq!(migrer(&ancien, &nouveau), Resultat::DejaFait);
    }

    /// La reprise ne retente que les fichiers notés en échec : un fichier supprimé exprès depuis ne revient pas
    #[test]
    fn reprise_ne_ressuscite_pas_les_fichiers_supprimes() {
        let t = Temp::new("reprise-ciblee");
        let (ancien, nouveau) = (t.0.join("NothingExplorer"), t.0.join("SpaceFiles"));
        fabriquer(&ancien);
        let verrou = std::fs::OpenOptions::new().read(true).write(true).share_mode(0).open(ancien.join("operations.csv")).unwrap();
        assert!(matches!(migrer(&ancien, &nouveau), Resultat::Partielle { .. }));
        std::fs::remove_file(nouveau.join("reglages.toml")).unwrap();
        drop(verrou);
        assert_eq!(migrer(&ancien, &nouveau), Resultat::Complete { fichiers: 1, octets: 23 });
        assert!(!nouveau.join("reglages.toml").exists(), "supprimé exprès : ne revient pas");
        assert!(nouveau.join("operations.csv").is_file());
    }

    /// Après `REPRISES_MAX` reprises sans succès, la trace dit « Abandon » et plus rien n'est retenté
    #[test]
    fn reprises_plafonnees() {
        let t = Temp::new("reprise-plafond");
        let (ancien, nouveau) = (t.0.join("NothingExplorer"), t.0.join("SpaceFiles"));
        fabriquer(&ancien);
        let _verrou = std::fs::OpenOptions::new().read(true).write(true).share_mode(0).open(ancien.join("operations.csv")).unwrap();
        assert!(matches!(migrer(&ancien, &nouveau), Resultat::Partielle { .. }));
        for n in 1..=REPRISES_MAX {
            assert!(matches!(migrer(&ancien, &nouveau), Resultat::Partielle { fichiers: 0, .. }), "reprise {n}");
            assert_eq!(reprises_notees(&nouveau), n);
        }
        let trace = std::fs::read_to_string(nouveau.join(FICHIER_TRACE)).unwrap();
        assert!(trace.contains("Abandon"), "{trace}");
        assert_eq!(migrer(&ancien, &nouveau), Resultat::DejaFait);
    }

    #[test]
    fn noms_avec_accents_et_espaces() {
        let t = Temp::new("accents espaces");
        let (ancien, nouveau) = (t.0.join("Ancien Données é"), t.0.join("Nouveau Données é"));
        fabriquer(&ancien);
        assert!(matches!(migrer(&ancien, &nouveau), Resultat::Complete { .. }));
        assert_eq!(
            std::fs::read_to_string(nouveau.join("sous dossier").join("réglage été.txt")).unwrap(),
            "accentué"
        );
        assert!(nouveau.join("sous dossier").join("é profond").join("data.bin").is_file());
    }
}
