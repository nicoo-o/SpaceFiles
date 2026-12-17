// Règles de nettoyage (S3) : logique pure de la page AUTOMATIQUE. Quatre règles (installateurs déjà installés,
// Téléchargements anciens, doublons, caches sûrs) : chacune produit un APERÇU (chemin, taille, raison) puis, sur geste
// explicite, s'applique. Rien ici ne se déclenche seul. Toute suppression de fichier franchit `garde_chemin` (descendant
// exact de la racine, aucun lien sur la chaîne, nom sain) puis revérifie la règle juste avant l'effacement, et passe par
// la Corbeille. Les caches reprennent les modèles de `nettoyage.rs` sans en ajouter (leur application reste `supprimer`).

use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use super::nettoyage::{composants, descendant_strict, Categorie, Mode, Racines, ATTRIBUT_REPARSE, INTERDITS};
use crate::telechargements::{ressemble_a, Reference};

const JOUR: u64 = 86_400;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Regle {
    Installateurs,
    Anciens,
    Doublons,
    Caches,
}

impl Regle {
    pub const TOUTES: [Regle; 4] = [Regle::Installateurs, Regle::Anciens, Regle::Doublons, Regle::Caches];

    pub fn libelle(self) -> &'static str {
        match self {
            Regle::Installateurs => "INSTALLATEURS DÉJÀ INSTALLÉS",
            Regle::Anciens => "TÉLÉCHARGEMENTS ANCIENS",
            Regle::Doublons => "DOUBLONS",
            Regle::Caches => "CACHES SÛRS",
        }
    }

    /// Identifiant écrit dans le journal : sans accent, comme toute valeur écrite sur disque
    pub fn id(self) -> &'static str {
        match self {
            Regle::Installateurs => "INSTALLATEURS",
            Regle::Anciens => "ANCIENS",
            Regle::Doublons => "DOUBLONS",
            Regle::Caches => "CACHES",
        }
    }

    /// Les deux règles qui ont un seuil en jours
    pub fn a_un_seuil(self) -> bool {
        matches!(self, Regle::Installateurs | Regle::Anciens)
    }

    /// La règle qu'un identifiant du journal désigne (`id` à l'envers)
    pub fn depuis_id(id: &str) -> Option<Regle> {
        Regle::TOUTES.into_iter().find(|r| r.id() == id)
    }
}

/// Ce qui a lancé un nettoyage ou la préparation de son aperçu (S4). Seul `Manuel` vient d'un geste ; les trois autres ne
/// préparent qu'un aperçu, sauf les caches « sans clic » qui passent par `nettoyage::supprimer`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Declencheur {
    Manuel,
    Seuil,
    Planning,
    Inactivite,
}

impl Declencheur {
    /// Valeur écrite dans le journal : sans accent, comme toute valeur écrite sur disque
    pub fn code(self) -> &'static str {
        match self {
            Declencheur::Manuel => "MANUEL",
            Declencheur::Seuil => "SEUIL",
            Declencheur::Planning => "PLANNING",
            Declencheur::Inactivite => "INACTIVITE",
        }
    }

    pub fn depuis_code(code: &str) -> Option<Declencheur> {
        [Declencheur::Manuel, Declencheur::Seuil, Declencheur::Planning, Declencheur::Inactivite].into_iter().find(|d| d.code() == code)
    }

    /// Libellé montré à l'écran (capitales accentuées)
    pub fn libelle(self) -> &'static str {
        match self {
            Declencheur::Inactivite => "INACTIVITÉ",
            autre => autre.code(),
        }
    }
}

/// Réglages d'une règle, tels que la page les montre
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Params {
    pub active: bool,
    pub jours: u64,
    /// Dossier à analyser (doublons seulement)
    pub dossier: Option<PathBuf>,
}

/// Dossiers de l'utilisateur : lus par les API du Shell, injectables pour tester sur un faux profil
#[derive(Clone, Debug, Default)]
pub struct Contexte {
    pub racines: Racines,
    pub telechargements: Option<PathBuf>,
    /// Les autres dossiers connus de l'utilisateur (nom affiché, chemin) : Téléchargements ne doit ni les égaler ni les contenir
    pub connus: Vec<(String, PathBuf)>,
    /// Remplace le test « ce volume a-t-il une Corbeille ? » (`volume_sans_corbeille`) : seulement pour les tests
    pub sans_corbeille: Option<fn(&Path) -> bool>,
}

impl Contexte {
    pub fn systeme() -> Self {
        use windows::Win32::UI::Shell::{FOLDERID_Desktop, FOLDERID_Documents, FOLDERID_Music, FOLDERID_Pictures, FOLDERID_Videos};
        // Mode essai seulement (SPACEFILES_SANS_REGISTRE=1) : un faux profil jetable remplace le vrai, pour les captures
        if crate::defaut::sans_registre() {
            if let Some(p) = std::env::var_os("SPACEFILES_ESSAI_PROFIL").map(PathBuf::from) {
                let local = p.join("AppData").join("Local");
                return Self {
                    telechargements: Some(p.join("Downloads")),
                    racines: Racines { temp: Some(local.join("Temp")), local: Some(local), profil: Some(p) },
                    ..Self::default()
                };
            }
        }
        let mut connus: Vec<(String, PathBuf)> = [
            ("Documents", &FOLDERID_Documents),
            ("Bureau", &FOLDERID_Desktop),
            ("Images", &FOLDERID_Pictures),
            ("Musique", &FOLDERID_Music),
            ("Vidéos", &FOLDERID_Videos),
        ]
        .into_iter()
        .filter_map(|(nom, id)| crate::systeme::dossier_connu(id).map(|c| (nom.to_string(), PathBuf::from(c))))
        .collect();
        for var in ["OneDrive", "OneDriveConsumer", "OneDriveCommercial"] {
            if let Some(v) = std::env::var_os(var).filter(|v| !v.is_empty()) {
                connus.push(("OneDrive".into(), PathBuf::from(v)));
            }
        }
        Self { racines: Racines::systeme(), telechargements: crate::systeme::chemin_telechargements().map(PathBuf::from), connus, sans_corbeille: None }
    }
}

/// Pluriel français : `1 fichier`, `2 fichiers` (0 reste au singulier)
pub fn pluriel(n: u64, un: &str, plusieurs: &str) -> String {
    format!("{n} {}", if n > 1 { plusieurs } else { un })
}

/// Le type de volume (`GetDriveTypeW`) porte-t-il une Corbeille ? Seul un disque fixe (3) en a une fiable : réseau (4),
/// amovible (2), RAM, inconnu : l'effacement y serait définitif. Un partage `\\serveur\partage` est refusé sans appel système.
pub fn genre_sans_corbeille(genre: u32) -> bool {
    genre != 3
}

/// Racine du volume d'un chemin (`C:\`) ; `None` pour tout autre préfixe (partage réseau `\\serveur\partage`, périphérique) :
/// ceux-là n'ont pas de Corbeille fiable
fn racine_du_volume(chemin: &Path) -> Option<String> {
    use std::path::{Component, Prefix};
    match chemin.components().next()? {
        Component::Prefix(p) => match p.kind() {
            Prefix::Disk(l) | Prefix::VerbatimDisk(l) => Some(format!(r"{}:\", (l as char).to_ascii_uppercase())),
            _ => None,
        },
        _ => None,
    }
}

/// Vrai si le volume du chemin n'a pas de Corbeille (réseau, amovible) ou n'a pas pu être identifié : on n'y efface rien
pub fn volume_sans_corbeille(chemin: &Path) -> bool {
    let Some(racine) = racine_du_volume(chemin) else { return true };
    let h = windows::core::HSTRING::from(racine);
    // SAFETY: `GetDriveTypeW` lit une chaîne large terminée par zéro (le HSTRING en est une) et ne touche pas au réseau
    genre_sans_corbeille(unsafe { windows::Win32::Storage::FileSystem::GetDriveTypeW(&h) })
}

const MESSAGE_SANS_CORBEILLE: &str = "Disque réseau ou amovible, sans Corbeille · rien n'est supprimé, choisissez un dossier du PC";

fn sans_corbeille(ctx: &Contexte, racine: &Path) -> bool {
    match ctx.sans_corbeille {
        Some(f) => f(racine),
        None => volume_sans_corbeille(racine),
    }
}

/// Un élément proposé par une règle (un fichier)
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Candidat {
    pub chemin: PathBuf,
    pub octets: u64,
    /// Date effective vue à l'aperçu (voir `date_effective`) : si elle change, le fichier est ignoré à l'application
    pub modifie: SystemTime,
    /// Pourquoi il est proposé, en une phrase
    pub raison: String,
    /// Rang du lot de doublons
    pub lot: Option<usize>,
    /// Exemplaire de doublons à garder : jamais effacé
    pub garde: bool,
    /// Sera mis à la Corbeille par « TOUT METTRE À LA CORBEILLE »
    pub coche: bool,
}

/// Fichier lu dans un dossier, avant sélection
#[derive(Clone, Debug)]
pub struct Fichier {
    pub chemin: PathBuf,
    pub octets: u64,
    pub date: SystemTime,
}

/// Date retenue pour l'âge : la plus récente de la modification et de la création. Jamais la date d'accès (peu
/// fiable) ; une copie récente d'un vieux fichier garde sa date de création récente, donc n'est pas « ancienne ».
pub fn date_effective(m: &std::fs::Metadata) -> SystemTime {
    let a = m.modified().unwrap_or(SystemTime::UNIX_EPOCH);
    let b = m.created().unwrap_or(SystemTime::UNIX_EPOCH);
    a.max(b)
}

/// Le fichier a-t-il au moins `jours` jours ? Une date dans le futur n'est jamais assez vieille.
pub fn assez_vieux(date: SystemTime, maintenant: SystemTime, jours: u64) -> bool {
    maintenant.duration_since(date).is_ok_and(|d| d >= Duration::from_secs(jours.saturating_mul(JOUR)))
}

pub fn age_jours(date: SystemTime, maintenant: SystemTime) -> u64 {
    maintenant.duration_since(date).map_or(0, |d| d.as_secs() / JOUR)
}

fn jours_texte(n: u64) -> String {
    format!("{n} {}", if n > 1 { "jours" } else { "jour" })
}

/// Le mot au singulier ou au pluriel selon `n` (le nombre est écrit à part)
pub fn accord<'a>(n: u64, un: &'a str, plusieurs: &'a str) -> &'a str {
    if n > 1 {
        plusieurs
    } else {
        un
    }
}

/// `.exe`, `.msi` ou `.msix`
pub fn est_installateur(chemin: &Path) -> bool {
    chemin.extension().and_then(|e| e.to_str()).is_some_and(|e| ["exe", "msi", "msix"].iter().any(|x| e.eq_ignore_ascii_case(x)))
}

fn nom_fichier(chemin: &Path) -> String {
    chemin.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

/// Fichiers (premier niveau seulement) d'un dossier : ni liens, ni sous-dossiers
pub fn lister_fichiers(dossier: &Path) -> Vec<Fichier> {
    let Ok(it) = std::fs::read_dir(dossier) else { return Vec::new() };
    it.flatten()
        .filter_map(|e| {
            // `DirEntry::metadata` ne suit pas les liens sous Windows
            let m = e.metadata().ok()?;
            (m.is_file() && m.file_attributes() & ATTRIBUT_REPARSE == 0).then(|| Fichier { chemin: e.path(), octets: m.len(), date: date_effective(&m) })
        })
        .collect()
}

/// Règle 1 : installateurs dont le programme figure dans PROGRAMMES, plus vieux que `jours`. Cases décochées : une
/// proposition, jamais une application sans cochage explicite.
pub fn selectionner_installateurs(fichiers: &[Fichier], refs: &[Reference], jours: u64, maintenant: SystemTime) -> Vec<Candidat> {
    let mut v: Vec<Candidat> = fichiers
        .iter()
        .filter(|f| est_installateur(&f.chemin) && assez_vieux(f.date, maintenant, jours))
        .filter_map(|f| {
            let k = ressemble_a(&nom_fichier(&f.chemin), refs)?;
            let raison = format!("ressemble à {} installé (d'après le nom, sans preuve) · modifié il y a {}", refs[k].nom, jours_texte(age_jours(f.date, maintenant)));
            Some(Candidat { chemin: f.chemin.clone(), octets: f.octets, modifie: f.date, raison, lot: None, garde: false, coche: false })
        })
        .collect();
    crate::tri::trier_par(&mut v, |a, b| b.octets.cmp(&a.octets).then_with(|| a.chemin.cmp(&b.chemin)));
    v
}

/// Règle 2 : fichiers de Téléchargements plus vieux que `jours`, quelle que soit leur sorte
pub fn selectionner_anciens(fichiers: &[Fichier], jours: u64, maintenant: SystemTime) -> Vec<Candidat> {
    let mut v: Vec<Candidat> = fichiers
        .iter()
        .filter(|f| assez_vieux(f.date, maintenant, jours))
        .map(|f| Candidat {
            chemin: f.chemin.clone(),
            octets: f.octets,
            modifie: f.date,
            raison: format!("modifié il y a {}, {}, dans Téléchargements", jours_texte(age_jours(f.date, maintenant)), crate::systeme::taille(f.octets)),
            lot: None,
            garde: false,
            coche: true,
        })
        .collect();
    crate::tri::trier_par(&mut v, |a, b| b.octets.cmp(&a.octets).then_with(|| a.chemin.cmp(&b.chemin)));
    v
}

/// Téléchargements, lu par l'API du profil : valide seulement s'il est sous le profil, sans lien sur sa chaîne. Sinon la
/// règle se désactive et dit pourquoi (message court avec l'action à faire).
pub fn dossier_telechargements(ctx: &Contexte) -> Result<PathBuf, String> {
    let Some(profil) = ctx.racines.profil.as_deref() else { return Err("Profil introuvable · règle désactivée".into()) };
    let Some(dl) = ctx.telechargements.as_deref() else { return Err("Dossier Téléchargements introuvable · règle désactivée".into()) };
    if !descendant_strict(dl, profil) {
        return Err("Téléchargements est redirigé hors du profil · règle désactivée, rien n'est touché".into());
    }
    if dl.ancestors().filter(|a| descendant_strict(a, profil)).any(|a| std::fs::symlink_metadata(a).is_ok_and(|m| m.file_attributes() & ATTRIBUT_REPARSE != 0)) {
        return Err("Téléchargements passe par un lien · règle désactivée, rien n'est touché".into());
    }
    if !std::fs::symlink_metadata(dl).is_ok_and(|m| m.is_dir()) {
        return Err("Dossier Téléchargements absent · règle désactivée".into());
    }
    // Un Téléchargements confondu avec Documents (ou contenant le Bureau, OneDrive…) ferait proposer ces fichiers-là
    if let Some(dc) = composants(&sans_prefixe_verbatim(dl)) {
        for (nom, autre) in &ctx.connus {
            let Some(ac) = composants(&sans_prefixe_verbatim(autre)) else { continue };
            if ac.len() >= dc.len() && ac[..dc.len()] == dc[..] {
                return Err(format!("Téléchargements est confondu avec {nom} (ou le contient) · règle désactivée, remettez-le à son emplacement par défaut"));
            }
        }
    }
    if sans_corbeille(ctx, dl) {
        return Err(MESSAGE_SANS_CORBEILLE.into());
    }
    Ok(dl.to_path_buf())
}

/// Chemin sans le préfixe `\\?\` que `canonicalize` ajoute (les comparaisons se font sur des chemins ordinaires)
fn sans_prefixe_verbatim(p: &Path) -> PathBuf {
    let s = p.to_string_lossy();
    match s.strip_prefix(r"\\?\") {
        Some(r) if !r.starts_with("UNC\\") => PathBuf::from(r),
        _ => p.to_path_buf(),
    }
}

/// Refus d'après les seuls composants d'un chemin (lexical) : disque entier, dossier système, `C:\Users`, `C:\ProgramData`,
/// racine du profil, `AppData` du profil. `profils` : le profil tel que Windows le donne et sa forme résolue.
fn refus_lexical(d: &Path, profils: &[PathBuf]) -> Option<String> {
    let Some(c) = composants(d) else { return Some("Dossier invalide · choisissez-en un autre".into()) };
    // Préfixe, séparateur racine, puis au moins un dossier : « D:\ » seul serait tout le disque
    if c.len() < 3 {
        return Some("Choisissez un dossier précis, pas un disque entier".into());
    }
    if c.iter().any(|n| INTERDITS.contains(&n.as_str())) || c[2] == "programdata" {
        return Some("Dossier système refusé · choisissez un de vos dossiers".into());
    }
    // `C:\Users` et `C:\Users\<nom>` : tous les profils, ou le profil entier
    const PROFIL: &str = "Profil entier refusé · choisissez un sous-dossier (Documents, Images…)";
    if c.len() <= 4 && c[2] == "users" {
        return Some(PROFIL.into());
    }
    for p in profils {
        let Some(pc) = composants(p) else { continue };
        if c == pc {
            return Some(PROFIL.into());
        }
        let mut appdata = pc;
        appdata.push("appdata".into());
        if c.len() >= appdata.len() && c[..appdata.len()] == appdata[..] {
            return Some("AppData refusé (données des programmes) · choisissez un de vos dossiers".into());
        }
    }
    None
}

/// Le dossier choisi pour les doublons est-il acceptable ? Pas une racine de disque, pas un dossier système, pas le profil
/// entier ni `AppData` / `ProgramData`, pas un lien. Le chemin est aussi résolu (`canonicalize`) : un chemin qui passe par un
/// lien et atterrit dans un dossier refusé est refusé. `profil` : dossier personnel (`FOLDERID_Profile`).
pub fn racine_doublons_valide(d: &Path, profil: Option<&Path>) -> Result<(), String> {
    let mut profils: Vec<PathBuf> = profil.into_iter().map(Path::to_path_buf).collect();
    if let Some(r) = profil.and_then(|p| std::fs::canonicalize(p).ok()) {
        profils.push(sans_prefixe_verbatim(&r));
    }
    if let Some(m) = refus_lexical(d, &profils) {
        return Err(m);
    }
    match std::fs::symlink_metadata(d) {
        Ok(m) if m.is_dir() && m.file_attributes() & ATTRIBUT_REPARSE == 0 => {}
        Ok(_) => return Err("Ce dossier est un lien ou un fichier · choisissez un dossier réel".into()),
        Err(_) => return Err("Dossier introuvable · choisissez-en un autre".into()),
    }
    // Chemin résolu : les liens intermédiaires, les noms courts (`PROGRA~1`) et la casse sont démêlés avant le contrôle
    match std::fs::canonicalize(d) {
        Ok(r) => match refus_lexical(&sans_prefixe_verbatim(&r), &profils) {
            Some(m) => Err(m),
            None => Ok(()),
        },
        Err(_) => Err("Dossier illisible · choisissez-en un autre".into()),
    }
}

// ───────────────────────── Doublons ─────────────────────────

/// Un exemplaire d'un lot de doublons
#[derive(Clone, Debug)]
pub struct Membre {
    pub chemin: PathBuf,
    pub octets: u64,
    pub date: SystemTime,
}

/// Dossiers où l'on reçoit des fichiers sans les ranger : leurs exemplaires ne sont gardés qu'à défaut d'autre
fn peu_range(chemin: &Path) -> bool {
    const VRAC: [&str; 8] = ["downloads", "téléchargements", "telechargements", "desktop", "bureau", "$recycle.bin", "corbeille", "recycler"];
    composants(chemin).is_some_and(|c| c.iter().any(|n| VRAC.contains(&n.as_str())))
}

/// Le fichier est-il dans un dossier de compilation ou de dépendances (`bin`, `obj`, `target`, `node_modules`, `.git`) ?
/// Seuls les dossiers comptent, pas le nom du fichier.
fn dans_dossier_de_build(chemin: &Path) -> bool {
    composants(chemin).is_some_and(|c| c.iter().rev().skip(1).any(|n| crate::doublons::est_dossier_de_build(n)))
}

/// Exemplaire à garder : celui du dossier le plus « rangé ». Classement : (0) jamais un dossier de compilation ou de
/// dépendances de préférence à un dossier ordinaire ; (1) hors Téléchargements, Bureau et Corbeille ;
/// (2) profondeur la plus grande (dossier le plus spécifique) ; (3) à égalité, chemin le plus court ; (4) à égalité, le plus
/// récent. Jamais « le plus ancien » d'office. Rend l'indice dans `membres` (lot non vide).
pub fn indice_exemplaire(membres: &[Membre]) -> usize {
    membres
        .iter()
        .enumerate()
        .max_by_key(|(_, m)| {
            let c = composants(&m.chemin).unwrap_or_default();
            (!dans_dossier_de_build(&m.chemin), !peu_range(&m.chemin), c.len(),std::cmp::Reverse(m.chemin.as_os_str().len()), m.date, std::cmp::Reverse(m.chemin.to_string_lossy().to_lowercase()))
        })
        .map_or(0, |(i, _)| i)
}

/// Candidats de tous les lots : chaque exemplaire est listé (tous les emplacements), celui à garder est marqué
pub fn candidats_doublons(lots: &[Vec<Membre>]) -> Vec<Candidat> {
    let mut v = Vec::new();
    for (k, lot) in lots.iter().enumerate() {
        if lot.len() < 2 {
            continue;
        }
        let g = indice_exemplaire(lot);
        let gardee = &lot[g];
        let profondeur = composants(&gardee.chemin).map_or(0, |c| c.len());
        for (i, m) in lot.iter().enumerate() {
            let (raison, garde) = if i == g {
                (format!("GARDÉ · exemplaire du dossier le plus rangé (profondeur {profondeur})"), true)
            } else {
                (format!("copie identique de {} · exemplaire gardé : celui du dossier le plus rangé", gardee.chemin.display()), false)
            };
            v.push(Candidat { chemin: m.chemin.clone(), octets: m.octets, modifie: m.date, raison, lot: Some(k), garde, coche: !garde });
        }
    }
    v
}

/// Lots de doublons sous `dossier` (SHA-256 complet), plus les notes (lots non vérifiés écartés, analyse partielle)
fn lots_doublons(dossier: &Path, arret: &dyn Fn() -> bool) -> Result<(Vec<Vec<Membre>>, Vec<String>), String> {
    let r = crate::doublons::chercher_lots(&dossier.to_string_lossy(), arret)?;
    let mut notes = Vec::new();
    let mut ecartes = 0;
    let mut lots = Vec::new();
    for lot in r.lots {
        // Un lot de plus de 1 Go n'est rapproché que par une empreinte partielle : rien ne prouve qu'il est identique
        if r.non_verifies.contains(&lot[0].0) {
            ecartes += 1;
            continue;
        }
        let membres: Vec<Membre> = lot
            .iter()
            .filter_map(|(c, _, _)| {
                let m = std::fs::symlink_metadata(c).ok()?;
                (m.is_file() && m.file_attributes() & ATTRIBUT_REPARSE == 0).then(|| Membre { chemin: PathBuf::from(c), octets: m.len(), date: date_effective(&m) })
            })
            .collect();
        if membres.len() > 1 {
            lots.push(membres);
        }
    }
    crate::tri::trier_par_cle(&mut lots, |l| std::cmp::Reverse(l[0].octets * (l.len() as u64 - 1)));
    if ecartes > 0 {
        notes.push(format!("{ecartes} {} de plus de 1 Go non vérifié (SHA-256 impossible) : ignoré", if ecartes > 1 { "lots" } else { "lot" }));
    }
    if !r.omissions.is_empty() {
        notes.push(r.omissions.trim_start_matches(" · ").to_string());
    }
    Ok((lots, notes))
}

// ───────────────────────── Aperçu ─────────────────────────

/// Ce qu'une règle proposerait, calculé sans rien toucher
#[derive(Clone, Debug, Default)]
pub struct Apercu {
    pub candidats: Vec<Candidat>,
    /// Caches sûrs mesurés (règle 4) : appliqués par `nettoyage::supprimer`
    pub caches: Vec<Categorie>,
    /// Remarques à montrer sous la liste
    pub notes: Vec<String>,
}

impl Apercu {
    /// Candidats cochés (ceux que « TOUT METTRE À LA CORBEILLE » prendrait) : (nombre, octets)
    pub fn coches(&self) -> (u64, u64) {
        self.candidats.iter().filter(|c| c.coche && !c.garde).fold((0, 0), |(n, o), c| (n + 1, o + c.octets))
    }

    /// Total proposé par les caches : (éléments, octets)
    pub fn total_caches(&self) -> (u64, u64) {
        self.caches.iter().fold((0, 0), |(n, o), c| (n + c.elements, o + c.octets))
    }
}

/// Calcule l'aperçu d'une règle. Tourne dans un fil de fond (jamais sur le fil d'interface) ; `arret` l'interrompt.
/// Une règle désactivée ne calcule rien.
pub fn apercu(regle: Regle, ctx: &Contexte, params: &Params, refs: &[Reference], maintenant: SystemTime, arret: &dyn Fn() -> bool) -> Result<Apercu, String> {
    if !params.active {
        return Err("Règle désactivée · activez-la (Espace) puis relancez l'aperçu".into());
    }
    let mut a = Apercu::default();
    match regle {
        Regle::Installateurs => {
            let dl = dossier_telechargements(ctx)?;
            a.candidats = selectionner_installateurs(&lister_fichiers(&dl), refs, params.jours, maintenant);
            if refs.is_empty() {
                a.notes.push("Aucun programme lu dans PROGRAMMES : rien à rapprocher".into());
            }
        }
        Regle::Anciens => {
            let dl = dossier_telechargements(ctx)?;
            a.candidats = selectionner_anciens(&lister_fichiers(&dl), params.jours, maintenant);
        }
        Regle::Doublons => {
            let Some(d) = params.dossier.as_deref() else { return Err("Choisissez d'abord le dossier à analyser (touche D)".into()) };
            racine_doublons_valide(d, ctx.racines.profil.as_deref())?;
            if sans_corbeille(ctx, d) {
                return Err(MESSAGE_SANS_CORBEILLE.into());
            }
            let (lots, notes) = lots_doublons(d, arret)?;
            a.candidats = candidats_doublons(&lots);
            a.notes = notes;
        }
        Regle::Caches => {
            // Sans la Corbeille Windows : son vidage est définitif, la règle ne propose que ce qui part sans retour impossible
            a.caches = super::nettoyage::mesurer_tout(&ctx.racines, maintenant, || None).into_iter().filter(|c| c.mode != Mode::Definitif).collect();
        }
    }
    if arret() {
        return Err("Aperçu arrêté".into());
    }
    Ok(a)
}

// ───────────────────────── Application ─────────────────────────

/// Sort d'un fichier devant la porte
#[derive(Debug, PartialEq, Eq)]
enum Sort {
    /// Disparu ou changé depuis la dernière vérification (compté parmi les modifiés)
    Absent,
    Verrouille,
    Refuse,
    /// Dernière vérification passée : on peut envoyer à la Corbeille
    Ok,
    /// Le témoin d'un lot de doublons n'est plus valide
    TemoinPerdu,
}

/// Dernier contrôle avant la Corbeille : la porte est repassée sur le candidat et sur le témoin, et le candidat doit encore
/// avoir la taille et la date vues à la première porte (`meta`).
fn reverifier(racine: &Path, c: &Candidat, enfant_direct: bool, meta: &std::fs::Metadata, temoin: Option<&Candidat>) -> Sort {
    match garde_chemin(racine, &c.chemin, enfant_direct) {
        Ok(m) if m.len() == meta.len() && date_effective(&m) == date_effective(meta) => {}
        Ok(_) | Err(Sort::Absent) => return Sort::Absent,
        Err(autre) => return autre,
    }
    if temoin.is_some_and(|t| garde_chemin(racine, &t.chemin, false).is_err()) {
        return Sort::TemoinPerdu;
    }
    Sort::Ok
}

/// La porte de tout fichier effacé par S3. `racine` est le dossier de la règle ; `enfant_direct` impose un fichier du
/// premier niveau (Téléchargements), sinon tout descendant (doublons). Refuse : hors racine, `..`, nom qui désignerait un
/// autre élément (point ou espace final, flux `:`), lien sur la chaîne d'ancêtres jusqu'à la racine, lien ou dossier au bout.
fn garde_chemin(racine: &Path, chemin: &Path, enfant_direct: bool) -> Result<std::fs::Metadata, Sort> {
    if !descendant_strict(chemin, racine) {
        return Err(Sort::Refuse);
    }
    if enfant_direct && chemin.parent().map(composants) != Some(composants(racine)) {
        return Err(Sort::Refuse);
    }
    let nom = nom_fichier(chemin);
    if nom.is_empty() || nom.ends_with('.') || nom.ends_with(' ') || nom.contains(':') {
        return Err(Sort::Refuse);
    }
    // Chaîne d'ancêtres de la racine (comprise) jusqu'au dossier du fichier : une jonction intermédiaire ferait sortir de la racine
    let rac = composants(racine);
    for a in chemin.ancestors().skip(1) {
        if descendant_strict(a, racine) || composants(a) == rac {
            match std::fs::symlink_metadata(a) {
                Ok(m) if m.file_attributes() & ATTRIBUT_REPARSE != 0 || !m.is_dir() => return Err(Sort::Refuse),
                Ok(_) => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Err(Sort::Absent),
                Err(_) => return Err(Sort::Verrouille),
            }
        }
    }
    match std::fs::symlink_metadata(chemin) {
        Ok(m) if m.file_attributes() & ATTRIBUT_REPARSE != 0 || !m.is_file() => Err(Sort::Refuse),
        Ok(m) => Ok(m),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Err(Sort::Absent),
        Err(_) => Err(Sort::Verrouille),
    }
}

/// Résultat d'une application : tout ce qui n'est pas parti est compté, jamais une erreur
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BilanRegle {
    pub regle: Regle,
    pub supprimes: u64,
    pub octets: u64,
    /// Verrouillés ou illisibles : ignorés
    pub verrouilles: u64,
    /// Modifiés depuis l'aperçu (taille ou date) : ignorés
    pub modifies: u64,
    /// Plus proposés par la règle au moment d'effacer (devenus récents, programme plus installé, copie différente) : ignorés
    pub hors_regle: u64,
    /// Refusés par la porte (hors racine, lien, règle désactivée, dernier exemplaire)
    pub refuses: u64,
    /// Pourquoi tout a été refusé, quand c'est le cas
    pub motif: Option<String>,
    /// Ce qui a lancé le nettoyage (S4) ; écrit au journal
    pub declencheur: Declencheur,
}

impl BilanRegle {
    pub(super) fn nouveau(regle: Regle) -> Self {
        Self { regle, supprimes: 0, octets: 0, verrouilles: 0, modifies: 0, hors_regle: 0, refuses: 0, motif: None, declencheur: Declencheur::Manuel }
    }

    /// Bilan d'un nettoyage de caches (`nettoyage::supprimer`) rangé dans la forme des règles, pour le journal et le bilan de S4
    pub fn depuis_caches(b: &super::nettoyage::Bilan, declencheur: Declencheur) -> Self {
        let mut r = Self::nouveau(Regle::Caches);
        r.supprimes = b.supprimes();
        r.octets = b.octets_liberes() + b.octets_corbeille();
        r.verrouilles = b.categories.iter().map(|c| c.en_usage).sum();
        r.refuses = b.categories.iter().map(|c| c.refuses).sum();
        r.declencheur = declencheur;
        r
    }

    pub fn ignores(&self) -> u64 {
        self.verrouilles + self.modifies + self.hors_regle + self.refuses
    }

    pub(super) fn resume(&self) -> String {
        // Les caches ne sont pas des fichiers choisis un à un : « éléments », et pas toujours à la Corbeille
        let mut p = vec![if self.regle == Regle::Caches {
            format!("{} nettoyés", pluriel(self.supprimes, "élément", "éléments"))
        } else {
            format!("{} à la Corbeille", pluriel(self.supprimes, "fichier", "fichiers"))
        }];
        if self.octets > 0 {
            p.push(crate::systeme::taille(self.octets));
        }
        if self.verrouilles > 0 {
            p.push(format!("{} {} {}", self.verrouilles, accord(self.verrouilles, "verrouillé", "verrouillés"), accord(self.verrouilles, "ignoré", "ignorés")));
        }
        if self.modifies > 0 {
            p.push(format!("{} {} depuis l'aperçu {}", self.modifies, accord(self.modifies, "modifié", "modifiés"), accord(self.modifies, "ignoré", "ignorés")));
        }
        if self.hors_regle > 0 {
            p.push(format!(
                "{} {} par la règle, {}",
                self.hors_regle,
                accord(self.hors_regle, "plus proposé", "plus proposés"),
                accord(self.hors_regle, "ignoré", "ignorés")
            ));
        }
        if self.refuses > 0 {
            p.push(format!("{} {}", self.refuses, accord(self.refuses, "refusé", "refusés")));
        }
        p.join(" · ")
    }

    /// Bilan d'une application qui n'a pas pu partir : tout est refusé, avec le motif
    pub fn refuse_tout(regle: Regle, candidats: &[Candidat], motif: &str) -> Self {
        let mut b = Self::nouveau(regle);
        b.refuses = candidats.iter().filter(|c| c.coche).count() as u64;
        b.motif = Some(motif.to_string());
        b
    }

    /// Phrase montrée sur la page
    pub fn message(&self) -> String {
        if let Some(m) = &self.motif {
            return format!("Rien supprimé · {m}");
        }
        if self.supprimes == 0 && self.ignores() == 0 {
            return "Rien à supprimer".into();
        }
        format!("{} terminé · {}", self.regle.libelle(), self.resume())
    }

    /// Entrée du journal : (action, détail). L'action ne porte aucun accent (valeur écrite sur disque).
    pub fn journal(&self) -> (String, String) {
        (format!("Nettoyage · Regle {} · {}", self.regle.id(), self.declencheur.code()), self.resume())
    }
}

/// Écrit le bilan dans le journal des suppressions de NETTOYAGE (journal CSV et historique des opérations)
pub fn journaliser(b: &BilanRegle) {
    let (titre, detail) = b.journal();
    crate::journal::operation(&titre, &detail);
    let id = crate::journal_historique::enregistrer(&titre, &detail);
    crate::journal_historique::marquer(id, crate::journal_historique::Etat::Passe);
}

/// Applique une règle de fichiers (1 à 3) aux candidats cochés. `corbeille` envoie un fichier à la Corbeille (injectable :
/// un test ne touche jamais à la vraie). Chaque fichier repasse par la porte et sa règle est recalculée juste avant. Les
/// caches ne passent pas ici (`nettoyage::supprimer`).
pub fn appliquer(regle: Regle, ctx: &Contexte, params: &Params, refs: &[Reference], candidats: &[Candidat], maintenant: SystemTime, corbeille: &dyn Fn(&Path) -> bool) -> BilanRegle {
    let mut b = BilanRegle::nouveau(regle);
    let demandes = candidats.iter().filter(|c| c.coche).count() as u64;
    if regle == Regle::Caches {
        b.refuses = demandes;
        b.motif = Some("les caches s'effacent par NETTOYAGE".into());
        return b;
    }
    if !params.active {
        b.refuses = demandes;
        b.motif = Some("règle désactivée · activez-la d'abord".into());
        return b;
    }
    let racine = match regle {
        Regle::Doublons => match params
            .dossier
            .as_deref()
            .ok_or_else(|| "aucun dossier choisi".to_string())
            .and_then(|d| racine_doublons_valide(d, ctx.racines.profil.as_deref()).map(|()| d.to_path_buf()))
            .and_then(|d| if sans_corbeille(ctx, &d) { Err(MESSAGE_SANS_CORBEILLE.to_string()) } else { Ok(d) })
        {
            Ok(d) => d,
            Err(m) => {
                b.refuses = demandes;
                b.motif = Some(m);
                return b;
            }
        },
        _ => match dossier_telechargements(ctx) {
            Ok(d) => d,
            Err(m) => {
                b.refuses = demandes;
                b.motif = Some(m);
                return b;
            }
        },
    };
    // Refus dur : un lot dont tous les exemplaires seraient cochés perdrait son dernier exemplaire. Rien du lot ne part.
    let mut lots_refuses = std::collections::HashSet::new();
    if regle == Regle::Doublons {
        let rangs: std::collections::HashSet<usize> = candidats.iter().filter_map(|c| c.lot).collect();
        for k in rangs {
            let membres: Vec<&Candidat> = candidats.iter().filter(|c| c.lot == Some(k)).collect();
            if membres.len() < 2 || membres.iter().all(|c| c.coche) {
                lots_refuses.insert(k);
            }
        }
    }
    let seuil_atteint = |c: &Candidat, meta: &std::fs::Metadata| -> bool {
        match regle {
            Regle::Installateurs => est_installateur(&c.chemin) && assez_vieux(date_effective(meta), maintenant, params.jours) && ressemble_a(&nom_fichier(&c.chemin), refs).is_some(),
            Regle::Anciens => assez_vieux(date_effective(meta), maintenant, params.jours),
            _ => true,
        }
    };
    for c in candidats.iter().filter(|c| c.coche) {
        // L'exemplaire à garder n'est jamais effacé, même coché par erreur ; un lot complet non plus
        if c.garde || c.lot.is_some_and(|k| lots_refuses.contains(&k)) {
            b.refuses += 1;
            continue;
        }
        let meta = match garde_chemin(&racine, &c.chemin, regle != Regle::Doublons) {
            Ok(m) => m,
            Err(Sort::Absent) => continue,
            Err(Sort::Verrouille) => {
                b.verrouilles += 1;
                continue;
            }
            Err(_) => {
                b.refuses += 1;
                continue;
            }
        };
        // Modifié depuis l'aperçu : la liste montrée n'est plus celle du disque
        if meta.len() != c.octets || date_effective(&meta) != c.modifie {
            b.modifies += 1;
            continue;
        }
        if !seuil_atteint(c, &meta) {
            b.hors_regle += 1;
            continue;
        }
        let temoin = if regle == Regle::Doublons {
            match temoin_identique(&racine, candidats, c) {
                Some(t) => Some(t),
                None => {
                    b.hors_regle += 1;
                    continue;
                }
            }
        } else {
            None
        };
        // Le hachage a pris du temps : un lien ou un autre fichier a pu prendre la place du candidat ou du témoin. La porte
        // est repassée juste avant l'envoi, et le fichier doit encore être celui de l'aperçu.
        match reverifier(&racine, c, regle != Regle::Doublons, &meta, temoin) {
            Sort::Absent => {
                b.modifies += 1;
                continue;
            }
            Sort::Verrouille => {
                b.verrouilles += 1;
                continue;
            }
            Sort::Refuse => {
                b.refuses += 1;
                continue;
            }
            Sort::Ok => {}
            Sort::TemoinPerdu => {
                b.hors_regle += 1;
                continue;
            }
        }
        let _ = corbeille(&c.chemin);
        // Compté comme supprimé quand le chemin a disparu, pas quand une fonction l'a dit
        if std::fs::symlink_metadata(&c.chemin).is_err() {
            b.supprimes += 1;
            b.octets += meta.len();
        } else {
            b.verrouilles += 1;
        }
    }
    b
}

/// Doublons : un autre exemplaire du lot, non coché, existe encore (même porte) et a exactement le même SHA-256 que le
/// fichier à effacer. Sans cela on n'efface pas : l'aperçu a pu vieillir.
fn temoin_identique<'a>(racine: &Path, candidats: &'a [Candidat], c: &Candidat) -> Option<&'a Candidat> {
    let h = crate::outils::empreinte(&c.chemin.to_string_lossy()).ok()?;
    candidats
        .iter()
        .filter(|t| t.lot == c.lot && !t.coche && t.chemin != c.chemin)
        .find(|t| garde_chemin(racine, &t.chemin, false).is_ok() && crate::outils::empreinte(&t.chemin.to_string_lossy()).ok().as_deref() == Some(h.as_str()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    /// Faux profil dans un dossier temporaire : jamais de vraie donnée touchée
    struct Faux {
        base: PathBuf,
        ctx: Contexte,
    }

    impl Faux {
        fn nouveau(nom: &str) -> Self {
            let base = std::env::temp_dir().join(format!("sf-regles-{}-{nom}", std::process::id()));
            let _ = fs::remove_dir_all(&base);
            let profil = base.join("Users").join("test");
            let dl = profil.join("Downloads");
            fs::create_dir_all(&dl).unwrap();
            let ctx = Contexte { racines: Racines { profil: Some(profil), local: None, temp: None }, telechargements: Some(dl), ..Contexte::default() };
            Self { base, ctx }
        }
        fn dl(&self) -> PathBuf {
            self.ctx.telechargements.clone().unwrap()
        }
    }

    impl Drop for Faux {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.base);
        }
    }

    /// « Maintenant » 200 jours plus tard : les fichiers créés à l'instant paraissent vieux de 200 jours
    fn plus_tard() -> SystemTime {
        SystemTime::now() + Duration::from_secs(200 * JOUR)
    }

    fn params(jours: u64) -> Params {
        Params { active: true, jours, dossier: None }
    }

    fn corbeille_test(p: &Path) -> bool {
        fs::remove_file(p).is_ok()
    }

    fn candidat(chemin: &Path, coche: bool) -> Candidat {
        let m = fs::symlink_metadata(chemin).unwrap();
        Candidat { chemin: chemin.to_path_buf(), octets: m.len(), modifie: date_effective(&m), raison: String::new(), lot: None, garde: false, coche }
    }

    fn refs_vlc() -> Vec<Reference> {
        vec![Reference::nouvelle("VLC media player", "3.0.20")]
    }

    fn membre(chemin: &str, jour: u64) -> Membre {
        Membre { chemin: PathBuf::from(chemin), octets: 10, date: SystemTime::UNIX_EPOCH + Duration::from_secs(jour * JOUR) }
    }

    // ── choix de l'exemplaire (fonction pure) ──

    #[test]
    fn exemplaire_le_plus_profond_hors_vrac() {
        let lot = vec![membre(r"C:\Users\a\Downloads\Photos\2020\Vacances\img.jpg", 1), membre(r"C:\Users\a\Pictures\2020\img.jpg", 2), membre(r"C:\Users\a\Desktop\img.jpg", 3)];
        // Le plus profond est dans Downloads, mais Téléchargements ne compte jamais comme « rangé » : Pictures gagne
        assert_eq!(indice_exemplaire(&lot), 1);
    }

    #[test]
    fn exemplaire_a_defaut_le_vrac_le_plus_profond() {
        let lot = vec![membre(r"C:\Users\a\Downloads\x.jpg", 1), membre(r"C:\Users\a\Downloads\Anciens\x.jpg", 1)];
        assert_eq!(indice_exemplaire(&lot), 1);
    }

    #[test]
    fn exemplaire_egalite_de_profondeur_prend_le_chemin_le_plus_court() {
        let lot = vec![membre(r"C:\Users\a\Documents\Photos\img.jpg", 9), membre(r"C:\Users\a\Documents\Pic\img.jpg", 1)];
        assert_eq!(indice_exemplaire(&lot), 1, "même profondeur : le plus court, même s'il est plus ancien");
    }

    #[test]
    fn exemplaire_egalite_totale_prend_le_plus_recent() {
        let lot = vec![membre(r"C:\Users\a\Docs\Aa\img.jpg", 1), membre(r"C:\Users\a\Docs\Bb\img.jpg", 50)];
        assert_eq!(indice_exemplaire(&lot), 1);
        let lot = vec![membre(r"C:\Users\a\Docs\Aa\img.jpg", 50), membre(r"C:\Users\a\Docs\Bb\img.jpg", 1)];
        assert_eq!(indice_exemplaire(&lot), 0);
    }

    #[test]
    fn candidats_doublons_listent_tous_les_emplacements_et_gardent_un() {
        let lots = vec![vec![membre(r"C:\Users\a\Downloads\x.jpg", 1), membre(r"C:\Users\a\Pictures\x.jpg", 1), membre(r"C:\Users\a\Bureau\x.jpg", 1)]];
        let c = candidats_doublons(&lots);
        assert_eq!(c.len(), 3, "tous les emplacements sont montrés");
        assert_eq!(c.iter().filter(|x| x.garde).count(), 1);
        let g = c.iter().find(|x| x.garde).unwrap();
        assert!(g.chemin.to_string_lossy().contains("Pictures") && !g.coche);
        assert!(c.iter().filter(|x| !x.garde).all(|x| x.coche && x.raison.contains("le plus rangé")));
    }

    // ── sélection, raisons ──

    fn fichier(nom: &str, octets: u64, jours: u64, maintenant: SystemTime) -> Fichier {
        Fichier { chemin: PathBuf::from(format!(r"C:\Users\test\Downloads\{nom}")), octets, date: maintenant - Duration::from_secs(jours * JOUR) }
    }

    #[test]
    fn installateurs_seulement_les_trois_extensions_anciens_et_reconnus() {
        let now = SystemTime::now();
        let fichiers = vec![
            fichier("vlc-3.0.20-win64.exe", 40, 30, now),
            fichier("vlc-3.0.20-win64.msi", 40, 30, now),
            fichier("vlc-3.0.20.zip", 40, 30, now),
            fichier("vlc-3.0.20-win64.msix", 40, 3, now),
            fichier("inconnu-setup.exe", 40, 30, now),
            fichier("vlc-9.9.9-win64.exe", 40, 30, now),
        ];
        let v = selectionner_installateurs(&fichiers, &refs_vlc(), 14, now);
        let noms: Vec<String> = v.iter().map(|c| nom_fichier(&c.chemin)).collect();
        assert_eq!(v.len(), 2, "{noms:?} : ni le .zip, ni le récent, ni l'inconnu, ni la version plus récente que l'installée");
        assert!(v.iter().all(|c| !c.coche), "décochés au départ");
        assert!(v[0].raison.contains("ressemble à VLC media player installé") && v[0].raison.contains("sans preuve"), "{}", v[0].raison);
    }

    #[test]
    fn anciens_raison_avec_age_taille_et_lieu_sans_date_d_acces() {
        let now = SystemTime::now();
        let v = selectionner_anciens(&[fichier("gros.iso", 212 * 1024 * 1024, 143, now), fichier("neuf.txt", 5, 10, now)], 60, now);
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].raison, "modifié il y a 143 jours, 212 MO, dans Téléchargements");
    }

    #[test]
    fn seuil_exact_et_date_future() {
        let now = SystemTime::now();
        assert!(assez_vieux(now - Duration::from_secs(14 * JOUR), now, 14));
        assert!(!assez_vieux(now - Duration::from_secs(14 * JOUR - 1), now, 14));
        assert!(!assez_vieux(now + Duration::from_secs(5), now, 1), "une date future n'est jamais vieille");
    }

    // ── Téléchargements redirigé, racine de doublons ──

    #[test]
    fn telechargements_redirige_hors_du_profil_desactive_la_regle() {
        let f = Faux::nouveau("redirige");
        let dehors = f.base.join("AutreDisque").join("Downloads");
        fs::create_dir_all(&dehors).unwrap();
        fs::write(dehors.join("vlc-3.0.20-win64.exe"), "x").unwrap();
        let ctx = Contexte { telechargements: Some(dehors.clone()), ..f.ctx.clone() };
        let e = dossier_telechargements(&ctx).unwrap_err();
        assert!(e.contains("hors du profil") && e.contains("désactivée"), "{e}");
        assert!(apercu(Regle::Anciens, &ctx, &params(1), &[], plus_tard(), &|| false).is_err());
        // Même un candidat coché de l'ancien aperçu est refusé : rien ne part
        let c = candidat(&dehors.join("vlc-3.0.20-win64.exe"), true);
        let b = appliquer(Regle::Anciens, &ctx, &params(1), &[], &[c], plus_tard(), &corbeille_test);
        assert_eq!((b.supprimes, b.refuses), (0, 1));
        assert!(dehors.join("vlc-3.0.20-win64.exe").exists());
    }

    #[test]
    fn racine_de_doublons_refuse_disque_entier_systeme_et_lien() {
        assert!(racine_doublons_valide(Path::new(r"D:\"), None).is_err(), "un disque entier");
        assert!(racine_doublons_valide(Path::new(r"C:\Windows\System32"), None).is_err());
        assert!(racine_doublons_valide(Path::new(r"C:\Program Files\X"), None).is_err());
        assert!(racine_doublons_valide(Path::new(r"C:\Users\a\..\b"), None).is_err());
        let f = Faux::nouveau("racine");
        assert!(racine_doublons_valide(&f.dl(), None).is_ok());
    }

    #[test]
    fn racine_de_doublons_refuse_profil_appdata_programdata_et_users() {
        let f = Faux::nouveau("racine-profil");
        let profil = f.ctx.racines.profil.clone().unwrap();
        let local = profil.join("AppData").join("Local").join("Programmes");
        fs::create_dir_all(&local).unwrap();
        // La racine même du profil
        let e = racine_doublons_valide(&profil, Some(&profil)).unwrap_err();
        assert!(e.contains("Profil entier"), "{e}");
        // AppData et tout ce qu'il contient
        assert!(racine_doublons_valide(&profil.join("AppData"), Some(&profil)).unwrap_err().contains("AppData"));
        assert!(racine_doublons_valide(&local, Some(&profil)).unwrap_err().contains("AppData"));
        // Un dossier ordinaire du même profil reste permis
        fs::create_dir_all(profil.join("Documents")).unwrap();
        assert!(racine_doublons_valide(&profil.join("Documents"), Some(&profil)).is_ok());
        // `C:\Users`, un profil quelconque et `C:\ProgramData` (refusés avant tout accès au disque)
        assert!(racine_doublons_valide(Path::new(r"C:\Users"), None).unwrap_err().contains("Profil entier"));
        assert!(racine_doublons_valide(Path::new(r"C:\Users\quelquun"), None).is_err());
        assert!(racine_doublons_valide(Path::new(r"C:\ProgramData"), None).unwrap_err().contains("système"));
        assert!(racine_doublons_valide(Path::new(r"C:\ProgramData\Microsoft"), None).is_err());
    }

    #[test]
    fn racine_de_doublons_est_controlee_apres_resolution_des_liens() {
        let f = Faux::nouveau("racine-resolue");
        let profil = f.ctx.racines.profil.clone().unwrap();
        let appdata = profil.join("AppData").join("Roaming");
        fs::create_dir_all(&appdata).unwrap();
        // Un dossier d'apparence ordinaire (`Documents\lien\sous`) qui passe par une jonction vers AppData
        let docs = f.base.join("Documents");
        fs::create_dir_all(&docs).unwrap();
        let lien = docs.join("lien");
        let ok = std::process::Command::new("cmd").args(["/c", "mklink", "/J"]).arg(&lien).arg(&appdata).output().is_ok_and(|o| o.status.success());
        if !ok {
            eprintln!("mklink indisponible : test de résolution non exécuté");
            return;
        }
        fs::create_dir_all(appdata.join("Sous")).unwrap();
        let via = lien.join("Sous");
        assert!(refus_lexical(&via, &[profil.clone()]).is_none(), "d'apparence ordinaire, le contrôle lexical seul ne le voit pas");
        let e = racine_doublons_valide(&via, Some(&profil)).unwrap_err();
        assert!(e.contains("AppData"), "{e}");
        fs::remove_dir(&lien).unwrap();
    }

    #[test]
    fn les_dossiers_de_build_ne_sont_jamais_gardes_de_preference() {
        // Le dossier de build est plus profond, mais un dossier ordinaire gagne toujours
        let lot = vec![membre(r"C:\Users\a\Projet\target\debug\deps\x.rlib", 9), membre(r"C:\Users\a\Documents\x.rlib", 1)];
        assert_eq!(indice_exemplaire(&lot), 1);
        for nom in ["bin", "obj", "target", "node_modules", ".git"] {
            let lot = vec![membre(&format!(r"C:\Users\a\Projet\{nom}\a\b\c\d\x.dat"), 9), membre(r"C:\Users\a\Docs\x.dat", 1), membre(r"C:\Users\a\Downloads\x.dat", 1)];
            let g = indice_exemplaire(&lot);
            assert_ne!(g, 0, "{nom}");
        }
        // Avec un exemplaire en Téléchargements (vrac) et un en build, le vrac passe devant le build
        let lot = vec![membre(r"C:\Users\a\Projet\node_modules\x.dat", 1), membre(r"C:\Users\a\Downloads\x.dat", 1)];
        assert_eq!(indice_exemplaire(&lot), 1);
        // Tout est en build : il faut bien en garder un
        let lot = vec![membre(r"C:\p\bin\x.dat", 1), membre(r"C:\p\obj\x.dat", 2)];
        assert!(indice_exemplaire(&lot) < 2);
        // Le nom du fichier ne compte pas : un fichier nommé « bin » dans un dossier ordinaire n'est pas en build
        assert!(!dans_dossier_de_build(Path::new(r"C:\Users\a\Docs\bin")));
        assert!(dans_dossier_de_build(Path::new(r"C:\Users\a\Docs\bin\x")));
    }

    #[test]
    fn volume_sans_corbeille_reseau_amovible_et_inconnu() {
        assert!(genre_sans_corbeille(4), "réseau");
        assert!(genre_sans_corbeille(2), "amovible");
        assert!(genre_sans_corbeille(0) && genre_sans_corbeille(1) && genre_sans_corbeille(6));
        assert!(!genre_sans_corbeille(3), "disque fixe");
        assert!(volume_sans_corbeille(Path::new(r"\\serveur-inexistant\partage\dossier")), "UNC : réseau");
        assert_eq!(racine_du_volume(Path::new(r"d:\x\y")).as_deref(), Some(r"D:\"));
        assert_eq!(racine_du_volume(Path::new(r"\\srv\part\x")), None, "partage réseau : jamais de Corbeille");
    }

    fn toujours_sans_corbeille(_: &Path) -> bool {
        true
    }

    #[test]
    fn volume_sans_corbeille_refuse_apercu_et_application_sans_rien_effacer() {
        let f = Faux::nouveau("sans-corbeille");
        let ctx = Contexte { sans_corbeille: Some(toujours_sans_corbeille), ..f.ctx.clone() };
        let p = f.dl().join("vieux.iso");
        fs::write(&p, "x").unwrap();
        let c = candidat(&p, true);
        // Téléchargements
        let e = apercu(Regle::Anciens, &ctx, &params(1), &[], plus_tard(), &|| false).unwrap_err();
        assert!(e.contains("sans Corbeille"), "{e}");
        let b = appliquer(Regle::Anciens, &ctx, &params(1), &[], &[c], plus_tard(), &corbeille_test);
        assert_eq!((b.supprimes, b.refuses), (0, 1));
        assert!(b.message().contains("sans Corbeille") && p.exists());
        // Doublons
        let racine = f.base.join("Documents");
        fs::create_dir_all(racine.join("Aa").join("Bb")).unwrap();
        fs::create_dir_all(racine.join("Cc")).unwrap();
        fs::write(racine.join("Aa").join("Bb").join("a.txt"), "identique").unwrap();
        fs::write(racine.join("Cc").join("a.txt"), "identique").unwrap();
        let pd = Params { active: true, jours: 1, dossier: Some(racine.clone()) };
        let bon = apercu(Regle::Doublons, &f.ctx, &pd, &[], SystemTime::now(), &|| false).unwrap();
        assert!(apercu(Regle::Doublons, &ctx, &pd, &[], SystemTime::now(), &|| false).unwrap_err().contains("sans Corbeille"));
        let b = appliquer(Regle::Doublons, &ctx, &pd, &[], &bon.candidats, SystemTime::now(), &corbeille_test);
        assert_eq!(b.supprimes, 0);
        assert!(racine.join("Cc").join("a.txt").exists() && racine.join("Aa").join("Bb").join("a.txt").exists());
    }

    #[test]
    fn telechargements_confondu_avec_un_autre_dossier_connu_desactive_la_regle() {
        let f = Faux::nouveau("confondu");
        let profil = f.ctx.racines.profil.clone().unwrap();
        // Égal à Documents
        let docs = profil.join("Documents");
        fs::create_dir_all(&docs).unwrap();
        let ctx = Contexte { telechargements: Some(docs.clone()), connus: vec![("Documents".into(), docs.clone())], ..f.ctx.clone() };
        let e = dossier_telechargements(&ctx).unwrap_err();
        assert!(e.contains("confondu avec Documents") && e.contains("remettez"), "{e}");
        // Contient le Bureau et OneDrive
        let ctx = Contexte { connus: vec![("Bureau".into(), f.dl().join("Desktop"))], ..f.ctx.clone() };
        assert!(dossier_telechargements(&ctx).unwrap_err().contains("Bureau"));
        // L'application refuse aussi un ancien aperçu
        fs::write(docs.join("rapport.pdf"), "x").unwrap();
        let ctx = Contexte { telechargements: Some(docs.clone()), connus: vec![("Documents".into(), docs.clone())], ..f.ctx.clone() };
        let c = candidat(&docs.join("rapport.pdf"), true);
        let b = appliquer(Regle::Anciens, &ctx, &params(1), &[], &[c], plus_tard(), &corbeille_test);
        assert_eq!((b.supprimes, b.refuses), (0, 1));
        assert!(docs.join("rapport.pdf").exists());
        // Un Téléchargements normal reste accepté quand les autres dossiers sont ailleurs
        let ctx = Contexte { connus: vec![("Documents".into(), docs)], ..f.ctx.clone() };
        assert!(dossier_telechargements(&ctx).is_ok());
    }

    #[test]
    fn derniere_verification_avant_la_corbeille() {
        let f = Faux::nouveau("reverif");
        let (a, b_) = (f.dl().join("Aa"), f.dl().join("Bb"));
        fs::create_dir_all(&a).unwrap();
        fs::create_dir_all(&b_).unwrap();
        fs::write(a.join("x.txt"), "identique").unwrap();
        fs::write(b_.join("x.txt"), "identique").unwrap();
        let (c, t) = (candidat(&a.join("x.txt"), true), candidat(&b_.join("x.txt"), false));
        let meta = fs::symlink_metadata(&c.chemin).unwrap();
        assert_eq!(reverifier(&f.dl(), &c, false, &meta, Some(&t)), Sort::Ok);
        // Le témoin disparaît (ou devient un lien) après le hachage : rien ne part
        fs::remove_file(b_.join("x.txt")).unwrap();
        assert_eq!(reverifier(&f.dl(), &c, false, &meta, Some(&t)), Sort::TemoinPerdu);
        // Le candidat change de taille après le hachage : traité comme modifié
        fs::write(&c.chemin, "tout autre contenu, plus long").unwrap();
        assert_eq!(reverifier(&f.dl(), &c, false, &meta, None), Sort::Absent);
        // Le candidat est remplacé par un dossier : refusé par la porte
        fs::remove_file(&c.chemin).unwrap();
        fs::create_dir_all(&c.chemin).unwrap();
        assert_eq!(reverifier(&f.dl(), &c, false, &meta, None), Sort::Refuse);
    }

    #[test]
    fn pluriels_du_bilan_sans_forme_entre_parentheses() {
        let mut b = BilanRegle::nouveau(Regle::Anciens);
        b.supprimes = 1;
        b.verrouilles = 1;
        b.modifies = 1;
        b.hors_regle = 1;
        b.refuses = 1;
        let m = b.message();
        assert!(!m.contains("(s)"), "{m}");
        assert_eq!(m, "TÉLÉCHARGEMENTS ANCIENS terminé · 1 fichier à la Corbeille · 1 verrouillé ignoré · 1 modifié depuis l'aperçu ignoré · 1 plus proposé par la règle, ignoré · 1 refusé");
        b.supprimes = 3;
        b.verrouilles = 2;
        b.modifies = 2;
        b.hors_regle = 2;
        b.refuses = 2;
        let m = b.message();
        assert!(!m.contains("(s)") && m.contains("3 fichiers") && m.contains("2 verrouillés ignorés") && m.contains("2 plus proposés par la règle, ignorés") && m.contains("2 refusés"), "{m}");
    }

    // ── refus à l'application ──

    #[test]
    fn refus_chemin_hors_racine() {
        let f = Faux::nouveau("hors");
        let dehors = f.base.join("ailleurs.exe");
        fs::write(&dehors, "x").unwrap();
        let c = candidat(&dehors, true);
        let b = appliquer(Regle::Anciens, &f.ctx, &params(1), &[], &[c], plus_tard(), &corbeille_test);
        assert_eq!((b.supprimes, b.refuses), (0, 1));
        assert!(dehors.exists());
        // Remontée par `..` : refusée aussi
        let piege = f.dl().join("..").join("..").join("..").join("ailleurs.exe");
        let mut c = candidat(&dehors, true);
        c.chemin = piege;
        let b = appliquer(Regle::Anciens, &f.ctx, &params(1), &[], &[c], plus_tard(), &corbeille_test);
        assert_eq!(b.supprimes, 0);
        assert!(dehors.exists());
        // Un sous-dossier de Téléchargements n'est pas un enfant direct (règles 1 et 2)
        fs::create_dir_all(f.dl().join("sous")).unwrap();
        fs::write(f.dl().join("sous").join("a.exe"), "x").unwrap();
        let c = candidat(&f.dl().join("sous").join("a.exe"), true);
        let b = appliquer(Regle::Anciens, &f.ctx, &params(1), &[], &[c], plus_tard(), &corbeille_test);
        assert_eq!((b.supprimes, b.refuses), (0, 1));
        assert!(f.dl().join("sous").join("a.exe").exists());
    }

    #[test]
    fn refus_fichier_plus_recent_que_le_seuil() {
        let f = Faux::nouveau("recent");
        let p = f.dl().join("vlc-3.0.20-win64.exe");
        fs::write(&p, "x").unwrap();
        let c = candidat(&p, true);
        // Maintenant : le fichier a quelques millisecondes, seuil 14 jours
        let b = appliquer(Regle::Installateurs, &f.ctx, &params(14), &refs_vlc(), &[c.clone()], SystemTime::now(), &corbeille_test);
        assert_eq!((b.supprimes, b.hors_regle), (0, 1));
        assert!(p.exists());
        let b = appliquer(Regle::Anciens, &f.ctx, &params(60), &[], &[c], SystemTime::now(), &corbeille_test);
        assert_eq!((b.supprimes, b.hors_regle), (0, 1));
        assert!(p.exists());
    }

    #[test]
    fn refus_jonction_piegee() {
        let f = Faux::nouveau("jonction");
        let cible = f.base.join("cible");
        fs::create_dir_all(&cible).unwrap();
        fs::write(cible.join("precieux.exe"), "x").unwrap();
        let lien = f.dl().join("lien");
        let ok = std::process::Command::new("cmd").args(["/c", "mklink", "/J"]).arg(&lien).arg(&cible).output().is_ok_and(|o| o.status.success());
        if !ok {
            eprintln!("mklink indisponible : test de jonction non exécuté");
            return;
        }
        // Un fichier vu par la jonction, ou la jonction elle-même, comme candidats
        let mut via = candidat(&cible.join("precieux.exe"), true);
        via.chemin = lien.join("precieux.exe");
        let mut jonction = candidat(&cible.join("precieux.exe"), true);
        jonction.chemin = lien.clone();
        for r in [Regle::Anciens, Regle::Installateurs] {
            let b = appliquer(r, &f.ctx, &params(1), &refs_vlc(), &[via.clone(), jonction.clone()], plus_tard(), &corbeille_test);
            assert_eq!(b.supprimes, 0, "{r:?}");
        }
        // Doublons : racine contenant une jonction, un candidat qui la traverse
        let racine = f.dl();
        let p = Params { active: true, jours: 1, dossier: Some(racine.clone()) };
        let mut c = candidat(&cible.join("precieux.exe"), true);
        c.chemin = lien.join("precieux.exe");
        c.lot = Some(0);
        let mut autre = candidat(&cible.join("precieux.exe"), false);
        autre.lot = Some(0);
        autre.garde = true;
        let b = appliquer(Regle::Doublons, &f.ctx, &p, &[], &[c, autre], plus_tard(), &corbeille_test);
        assert_eq!(b.supprimes, 0);
        assert!(cible.join("precieux.exe").exists(), "la cible de la jonction est intacte");
        std::fs::remove_dir(&lien).unwrap();
    }

    #[test]
    fn refus_dur_du_dernier_exemplaire_d_un_lot() {
        let f = Faux::nouveau("dernier");
        let (a, b_) = (f.dl().join("Aa"), f.dl().join("Bb"));
        fs::create_dir_all(&a).unwrap();
        fs::create_dir_all(&b_).unwrap();
        fs::write(a.join("x.txt"), "meme contenu").unwrap();
        fs::write(b_.join("x.txt"), "meme contenu").unwrap();
        let p = Params { active: true, jours: 1, dossier: Some(f.dl()) };
        let mut c1 = candidat(&a.join("x.txt"), true);
        let mut c2 = candidat(&b_.join("x.txt"), true);
        c1.lot = Some(0);
        c2.lot = Some(0);
        // Tous les exemplaires cochés, même sans exemplaire marqué « gardé » : refus de tout le lot
        let b = appliquer(Regle::Doublons, &f.ctx, &p, &[], &[c1.clone(), c2.clone()], plus_tard(), &corbeille_test);
        assert_eq!((b.supprimes, b.refuses), (0, 2));
        assert!(a.join("x.txt").exists() && b_.join("x.txt").exists());
        // Exemplaire gardé coché par erreur avec la copie : refus aussi
        c1.garde = true;
        let b = appliquer(Regle::Doublons, &f.ctx, &p, &[], &[c1, c2], plus_tard(), &corbeille_test);
        assert_eq!(b.supprimes, 0);
        assert!(a.join("x.txt").exists() && b_.join("x.txt").exists());
        // Un lot d'un seul exemplaire n'est jamais effaçable
        let mut seul = candidat(&a.join("x.txt"), true);
        seul.lot = Some(3);
        let b = appliquer(Regle::Doublons, &f.ctx, &p, &[], &[seul], plus_tard(), &corbeille_test);
        assert_eq!(b.supprimes, 0);
        assert!(a.join("x.txt").exists());
    }

    #[test]
    fn refus_regle_desactivee() {
        let f = Faux::nouveau("desactivee");
        let p = f.dl().join("vieux.iso");
        fs::write(&p, "x").unwrap();
        let c = candidat(&p, true);
        let off = Params { active: false, jours: 1, dossier: None };
        let b = appliquer(Regle::Anciens, &f.ctx, &off, &[], &[c], plus_tard(), &corbeille_test);
        assert_eq!((b.supprimes, b.refuses), (0, 1));
        assert!(b.message().contains("désactivée"), "{}", b.message());
        assert!(p.exists());
        assert!(apercu(Regle::Anciens, &f.ctx, &off, &[], plus_tard(), &|| false).is_err());
    }

    // ── chemins qui marchent ──

    #[test]
    fn anciens_applique_seulement_les_coches_et_les_anciens() {
        let f = Faux::nouveau("anciens");
        let (vieux, garde) = (f.dl().join("vieux.iso"), f.dl().join("decoche.iso"));
        fs::write(&vieux, "123456").unwrap();
        fs::write(&garde, "x").unwrap();
        let a = apercu(Regle::Anciens, &f.ctx, &params(60), &[], plus_tard(), &|| false).unwrap();
        assert_eq!(a.candidats.len(), 2);
        let mut cands = a.candidats.clone();
        cands.iter_mut().find(|c| c.chemin == garde).unwrap().coche = false;
        let b = appliquer(Regle::Anciens, &f.ctx, &params(60), &[], &cands, plus_tard(), &corbeille_test);
        assert_eq!((b.supprimes, b.octets), (1, 6));
        assert!(!vieux.exists() && garde.exists());
        assert!(Regle::TOUTES.iter().all(|r| r.id().is_ascii()), "l'identifiant écrit au journal ne porte aucun accent");
        assert_eq!(b.journal().0, "Nettoyage · Regle ANCIENS · MANUEL", "même préfixe que le journal de NETTOYAGE, puis le déclencheur");
    }

    #[test]
    fn installateurs_jamais_sans_cochage() {
        let f = Faux::nouveau("install");
        let p = f.dl().join("vlc-3.0.20-win64.exe");
        fs::write(&p, "x").unwrap();
        let a = apercu(Regle::Installateurs, &f.ctx, &params(14), &refs_vlc(), plus_tard(), &|| false).unwrap();
        assert_eq!(a.candidats.len(), 1);
        assert_eq!(a.coches(), (0, 0), "décochés au départ");
        let b = appliquer(Regle::Installateurs, &f.ctx, &params(14), &refs_vlc(), &a.candidats, plus_tard(), &corbeille_test);
        assert_eq!(b.supprimes, 0);
        assert!(p.exists());
        let mut cands = a.candidats;
        cands[0].coche = true;
        let b = appliquer(Regle::Installateurs, &f.ctx, &params(14), &refs_vlc(), &cands, plus_tard(), &corbeille_test);
        assert_eq!(b.supprimes, 1);
        assert!(!p.exists());
        // Programme disparu de PROGRAMMES entre-temps : plus proposé, ignoré
        fs::write(&p, "x").unwrap();
        let mut c = candidat(&p, true);
        c.coche = true;
        let b = appliquer(Regle::Installateurs, &f.ctx, &params(14), &[], &[c], plus_tard(), &corbeille_test);
        assert_eq!((b.supprimes, b.hors_regle), (0, 1));
        assert!(p.exists());
    }

    #[test]
    fn fichier_modifie_depuis_l_apercu_est_ignore_et_compte() {
        let f = Faux::nouveau("modifie");
        let p = f.dl().join("vieux.iso");
        fs::write(&p, "court").unwrap();
        let a = apercu(Regle::Anciens, &f.ctx, &params(60), &[], plus_tard(), &|| false).unwrap();
        fs::write(&p, "beaucoup plus long qu'à l'aperçu").unwrap();
        let b = appliquer(Regle::Anciens, &f.ctx, &params(60), &[], &a.candidats, plus_tard(), &corbeille_test);
        assert_eq!((b.supprimes, b.modifies), (0, 1));
        assert!(p.exists());
    }

    #[test]
    fn doublons_apercu_et_application_gardent_l_exemplaire_range() {
        let f = Faux::nouveau("doublons");
        let racine = f.base.join("Documents");
        let (rangé, vrac) = (racine.join("Photos").join("2020"), racine.join("Vrac"));
        fs::create_dir_all(&rangé).unwrap();
        fs::create_dir_all(&vrac).unwrap();
        fs::write(rangé.join("a.txt"), "contenu identique").unwrap();
        fs::write(vrac.join("copie.txt"), "contenu identique").unwrap();
        fs::write(vrac.join("seul.txt"), "contenu unique").unwrap();
        let p = Params { active: true, jours: 1, dossier: Some(racine.clone()) };
        let a = apercu(Regle::Doublons, &f.ctx, &p, &[], SystemTime::now(), &|| false).unwrap();
        assert_eq!(a.candidats.len(), 2, "les deux emplacements du lot, pas le fichier unique");
        assert_eq!(a.coches().0, 1);
        let gardee = a.candidats.iter().find(|c| c.garde).unwrap();
        assert_eq!(gardee.chemin, rangé.join("a.txt"), "le dossier le plus profond est gardé");
        let b = appliquer(Regle::Doublons, &f.ctx, &p, &[], &a.candidats, SystemTime::now(), &corbeille_test);
        assert_eq!(b.supprimes, 1);
        assert!(rangé.join("a.txt").exists() && !vrac.join("copie.txt").exists() && vrac.join("seul.txt").exists());
    }

    #[test]
    fn doublons_copie_devenue_differente_n_est_pas_effacee() {
        let f = Faux::nouveau("diff");
        let racine = f.base.join("Documents");
        let (x, y) = (racine.join("Aa").join("Bb"), racine.join("Cc"));
        fs::create_dir_all(&x).unwrap();
        fs::create_dir_all(&y).unwrap();
        fs::write(x.join("a.txt"), "contenu identique").unwrap();
        fs::write(y.join("a.txt"), "contenu identique").unwrap();
        let p = Params { active: true, jours: 1, dossier: Some(racine) };
        let a = apercu(Regle::Doublons, &f.ctx, &p, &[], SystemTime::now(), &|| false).unwrap();
        // Même taille, contenu différent : le SHA-256 recalculé juste avant l'effacement ne correspond plus au témoin
        fs::write(y.join("a.txt"), "contenu different").unwrap();
        let b = appliquer(Regle::Doublons, &f.ctx, &p, &[], &a.candidats, SystemTime::now(), &corbeille_test);
        assert_eq!(b.supprimes, 0);
        assert!(x.join("a.txt").exists() && y.join("a.txt").exists());
    }

    #[test]
    fn caches_apercu_reutilise_les_modeles_sans_la_corbeille_windows() {
        let f = Faux::nouveau("caches");
        let a = apercu(Regle::Caches, &f.ctx, &params(1), &[], SystemTime::now(), &|| false).unwrap();
        assert!(a.candidats.is_empty());
        assert!(a.caches.iter().all(|c| c.mode != Mode::Definitif));
        let b = appliquer(Regle::Caches, &f.ctx, &params(1), &[], &[], SystemTime::now(), &corbeille_test);
        assert_eq!(b.supprimes, 0);
    }

    #[test]
    fn bilan_message_et_journal() {
        let mut b = BilanRegle::nouveau(Regle::Doublons);
        assert_eq!(b.message(), "Rien à supprimer");
        b.supprimes = 2;
        b.octets = 2048;
        b.modifies = 1;
        assert_eq!(b.message(), "DOUBLONS terminé · 2 fichiers à la Corbeille · 2,0 KO · 1 modifié depuis l'aperçu ignoré");
        assert_eq!(b.journal().0, "Nettoyage · Regle DOUBLONS · MANUEL");
    }
}
