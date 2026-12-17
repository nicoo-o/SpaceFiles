// Lecture rapide des dossiers et des disques, et tri

use std::cmp::Ordering;
use std::sync::atomic::{AtomicU64, Ordering as AtomicOrdering};
use std::sync::Arc;

use windows::core::PCWSTR;
use windows::Win32::Foundation::GetLastError;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::UI::Shell::StrCmpLogicalW;

/// Où se trouve l'explorateur : la liste des disques, un dossier, les résultats d'une recherche,
/// les partages d'un serveur, ou la page des réglages
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Emplacement {
    CePC,
    /// Chemin Windows : `C:\` pour une racine, `C:\Users\utilisateur` sinon (sans `\` final), `\\serveur\partage\…`
    Dossier(String),
    /// Recherche de `motif` dans `racine` et tous ses sous-dossiers
    Recherche { racine: String, motif: String },
    /// Partages d'un serveur réseau (nom ou adresse, sans `\\`)
    Serveur(String),
    Reglages,
    /// Intérieur d'une archive (zip, 7z, rar…) : `interne` = `dossier/sous-dossier`, vide à la racine
    Archive { fichier: String, interne: String },
    /// Recherche dans tout le PC, par l'index (E17)
    Globale { motif: String },
    /// Groupe créé par l'utilisateur (groupes.rs) : ses éléments, d'où qu'ils viennent
    Groupe(String),
    /// Fichiers et dossiers ouverts récemment (ceux que Windows retient), regroupés par date
    Recents,
    /// Contenu de la Corbeille de l'utilisateur (corbeille.rs), le plus récemment supprimé d'abord
    Corbeille,
    /// Éléments du Panneau de configuration (panneau.rs)
    Panneau,
    /// Dossier d'un serveur SFTP (lecture seule) : `hote` = « utilisateur@serveur:port », `chemin` = « /a/b »
    Sftp { hote: String, chemin: String },
    /// Fichiers identiques sous ce dossier (doublons.rs), en sections par lot
    Doublons(String),
    /// Fichiers vides, dossiers vides et raccourcis cassés sous ce dossier (orphelins.rs)
    Orphelins(String),
    /// Page ESPACE (espace/) : où est passé l'espace disque, lu dans l'index enregistré
    Espace,
}

/// Recherche en cours : une recherche plus récente arrête les précédentes
static RECHERCHE: AtomicU64 = AtomicU64::new(0);
/// Au-delà, on arrête : la liste reste utilisable
const MAX_RESULTATS: usize = 20_000;

/// `\\?\Volume{GUID}` ou `\\?\Volume{GUID}\` : la racine d'un volume sans lettre (rien après l'accolade fermante)
pub(crate) fn est_racine_volume(c: &str) -> bool {
    let Some(reste) = c.strip_prefix("\\\\?\\Volume{") else { return false };
    match reste.split_once('}') {
        Some((guid, apres)) => !guid.is_empty() && !guid.contains('\\') && (apres.is_empty() || apres == "\\"),
        None => false,
    }
}

impl Emplacement {
    /// Fonction expérimentale que demande cet emplacement (serveur SFTP, adresse WebDAV), s'il y en a une
    pub fn experimentale(&self) -> Option<crate::reglages::Experimentale> {
        match self {
            Emplacement::Sftp { .. } => Some(crate::reglages::Experimentale::Sftp),
            Emplacement::Dossier(c) => crate::reglages::genre_adresse(c),
            Emplacement::Serveur(h) => crate::reglages::genre_adresse(&format!("\\\\{h}")),
            _ => None,
        }
    }

    /// `?motif` : une recherche enregistrée (« ? » ne peut pas figurer dans un chemin Windows), épinglée comme un dossier
    pub fn dossier(chemin: &str) -> Self {
        // Le réglage n'est lu que pour une adresse sftp:// : les autres chemins ne touchent pas aux réglages
        let sftp_permis = crate::reglages::genre_adresse(chemin) != Some(crate::reglages::Experimentale::Sftp) || crate::reglages::experimental();
        Self::dossier_avec(chemin, sftp_permis)
    }

    /// Comme `dossier`, avec le réglage donné. `sftp_permis` faux : `sftp://…` n'est plus reconnu comme un serveur,
    /// il devient un dossier introuvable (les épingles, récents et onglets mémorisés restent inertes, sans effacement).
    pub fn dossier_avec(chemin: &str, sftp_permis: bool) -> Self {
        if let Some(e) = chemin.trim().strip_prefix("shell:").and_then(dossier_shell) {
            return e;
        }
        if let Some(motif) = chemin.strip_prefix('?') {
            return Emplacement::Globale { motif: motif.to_string() };
        }
        if let Some((hote, chemin)) = crate::sftp::decouper(chemin).filter(|_| sftp_permis) {
            return Emplacement::Sftp { hote, chemin };
        }
        let mut c = chemin.trim().replace('/', "\\");
        while c.len() > 3 && c.ends_with('\\') {
            c.pop();
        }
        // N2 : la racine `\\?\Volume{GUID}\` perd son statut de dossier sans son `\` final (`is_dir` et `exists` répondent faux)
        if est_racine_volume(&c) {
            c.push('\\');
            return Emplacement::Dossier(c);
        }
        if c.len() == 2 && c.ends_with(':') {
            c.push('\\');
        }
        // `\\serveur` seul : la liste de ses partages
        if let Some(hote) = c.strip_prefix("\\\\") {
            if !hote.is_empty() && !hote.contains('\\') {
                return Emplacement::Serveur(hote.to_string());
            }
        }
        Emplacement::Dossier(c)
    }

    /// Une page pleine fenêtre (Réglages, ESPACE) : ni liste, ni terminal, ni aperçu, ni barre d'actions
    pub fn est_page(&self) -> bool {
        matches!(self, Emplacement::Reglages | Emplacement::Espace)
    }

    pub fn parent(&self) -> Option<Emplacement> {
        match self {
            Emplacement::CePC | Emplacement::Reglages => None,
            Emplacement::Espace => Some(Emplacement::CePC),
            Emplacement::Globale { .. } => Some(Emplacement::CePC),
            Emplacement::Groupe(_) | Emplacement::Recents | Emplacement::Corbeille | Emplacement::Panneau => None,
            Emplacement::Doublons(r) | Emplacement::Orphelins(r) => Some(Emplacement::dossier(r)),
            Emplacement::Sftp { hote, chemin } => {
                (chemin != "/").then(|| Emplacement::Sftp { hote: hote.clone(), chemin: crate::sftp::normaliser(chemin.rsplit_once('/').map_or("/", |x| x.0)) })
            }
            Emplacement::Archive { fichier, interne } => Some(match interne.rsplit_once('/') {
                Some((p, _)) => Emplacement::Archive { fichier: fichier.clone(), interne: p.to_string() },
                None if !interne.is_empty() => Emplacement::Archive { fichier: fichier.clone(), interne: String::new() },
                None => Emplacement::dossier(dossier_de(fichier)),
            }),
            Emplacement::Serveur(_) => Some(Emplacement::CePC),
            Emplacement::Recherche { racine, .. } => Some(Emplacement::dossier(racine)),
            Emplacement::Dossier(c) => {
                // N3 : la racine d'un volume sans lettre est à CE PC (sinon `\\?` devenait un faux serveur « ? »)
                if c.len() <= 3 || est_racine_volume(c) {
                    return Some(Emplacement::CePC);
                }
                let i = c.rfind('\\')?;
                // `\\serveur\partage` remonte au serveur (dossier() reconnaît `\\serveur`)
                Some(Emplacement::dossier(&c[..i.max(2)]))
            }
        }
    }

    /// Nom du dernier élément du chemin (pour resélectionner un dossier en remontant)
    pub fn nom(&self) -> Option<&str> {
        match self {
            Emplacement::Dossier(c) if c.len() > 3 && !est_racine_volume(c) => c.rsplit('\\').next(),
            // En sortant d'une archive, c'est elle qui est resélectionnée
            Emplacement::Archive { fichier, interne } if interne.is_empty() => fichier.rsplit('\\').next(),
            Emplacement::Archive { interne, .. } => interne.rsplit('/').next(),
            Emplacement::Sftp { chemin, .. } if chemin.len() > 1 => chemin.rsplit('/').next(),
            _ => None,
        }
    }

    /// Libellé court (onglets)
    pub fn titre(&self) -> String {
        match self {
            Emplacement::CePC => "CE PC".into(),
            Emplacement::Reglages => "RÉGLAGES".into(),
            Emplacement::Espace => crate::espace::NOM_CAPITALES.into(),
            Emplacement::Serveur(h) => nom_hote(h),
            Emplacement::Recherche { motif, .. } => format!("« {} »", motif.to_uppercase()),
            Emplacement::Globale { motif } => format!("PC « {} »", motif.to_uppercase()),
            Emplacement::Groupe(n) => n.clone(),
            Emplacement::Recents => "RÉCENTS".into(),
            Emplacement::Corbeille => "CORBEILLE".into(),
            Emplacement::Panneau => "PANNEAU DE CONFIGURATION".into(),
            Emplacement::Doublons(r) => format!("DOUBLONS · {}", nom_affiche(r).to_uppercase()),
            Emplacement::Orphelins(r) => format!("ORPHELINS · {}", nom_affiche(r).to_uppercase()),
            Emplacement::Sftp { hote, .. } => self.nom().map(str::to_uppercase).unwrap_or_else(|| hote.to_uppercase()),
            Emplacement::Archive { .. } => self.nom().unwrap_or("ARCHIVE").to_uppercase(),
            Emplacement::Dossier(c) => match crate::systeme::nom_dossier_connu(c) {
                Some(n) => n.to_string(),
                None => self.nom().unwrap_or(c.trim_end_matches('\\')).to_uppercase(),
            },
        }
    }

    pub fn enfant(&self, e: &Entree) -> Emplacement {
        match (&e.genre, self) {
            (Genre::Disque { racine, .. }, _) => Emplacement::dossier(racine),
            (_, Emplacement::Sftp { hote, chemin }) => Emplacement::Sftp { hote: hote.clone(), chemin: crate::sftp::joindre(chemin, &e.nom) },
            (_, Emplacement::Archive { fichier, interne }) => Emplacement::Archive {
                fichier: fichier.clone(),
                interne: if interne.is_empty() { e.nom.clone() } else { format!("{interne}/{}", e.nom) },
            },
            (_, _) if e.parent.is_some() => Emplacement::dossier(&joindre(e.parent.as_deref().unwrap_or(""), &e.nom)),
            (_, Emplacement::Dossier(c)) if c.ends_with('\\') => Emplacement::dossier(&format!("{c}{}", e.nom)),
            (_, Emplacement::Dossier(c)) => Emplacement::dossier(&format!("{c}\\{}", e.nom)),
            (_, _) => self.clone(),
        }
    }

    /// Segments du fil d'Ariane : texte affiché et emplacement visé
    pub fn segments(&self) -> Vec<(String, Emplacement)> {
        let chemin = match self {
            Emplacement::Dossier(c) => Some(c),
            Emplacement::Recherche { racine, .. } => Some(racine),
            Emplacement::Serveur(h) => return vec![(nom_hote(h), self.clone())],
            Emplacement::Reglages => return vec![("RÉGLAGES".into(), Emplacement::Reglages)],
            Emplacement::Espace => return vec![(crate::espace::NOM_CAPITALES.into(), Emplacement::Espace)],
            Emplacement::Groupe(n) => return vec![("GROUPES".into(), self.clone()), (n.clone(), self.clone())],
            Emplacement::Recents => return vec![("RÉCENTS".into(), self.clone())],
            Emplacement::Corbeille => return vec![("CORBEILLE".into(), self.clone())],
            Emplacement::Panneau => return vec![("PANNEAU DE CONFIGURATION".into(), self.clone())],
            Emplacement::Doublons(r) => return vec![(nom_affiche(r).to_uppercase(), Emplacement::dossier(r)), ("DOUBLONS".into(), self.clone())],
            Emplacement::Orphelins(r) => return vec![(nom_affiche(r).to_uppercase(), Emplacement::dossier(r)), ("ORPHELINS".into(), self.clone())],
            Emplacement::Sftp { hote, chemin } => {
                let mut v = vec![(hote.to_uppercase(), Emplacement::Sftp { hote: hote.clone(), chemin: "/".into() })];
                let mut cumul = String::new();
                for m in chemin.split('/').filter(|m| !m.is_empty()) {
                    cumul = format!("{cumul}/{m}");
                    v.push((m.to_uppercase(), Emplacement::Sftp { hote: hote.clone(), chemin: cumul.clone() }));
                }
                return v;
            }
            Emplacement::Globale { motif } => return vec![("CE PC".into(), Emplacement::CePC), (format!("« {} »", motif.to_uppercase()), self.clone())],
            Emplacement::Archive { fichier, interne } => {
                // Le dossier de l'archive, l'archive, puis ses dossiers internes
                let racine = Emplacement::Archive { fichier: fichier.clone(), interne: String::new() };
                let mut v = Emplacement::dossier(dossier_de(fichier)).segments();
                v.push((fichier.rsplit('\\').next().unwrap_or(fichier).to_uppercase(), racine));
                let mut cumul = String::new();
                for m in interne.split('/').filter(|m| !m.is_empty()) {
                    cumul = if cumul.is_empty() { m.to_string() } else { format!("{cumul}/{m}") };
                    v.push((m.to_uppercase(), Emplacement::Archive { fichier: fichier.clone(), interne: cumul.clone() }));
                }
                return v;
            }
            Emplacement::CePC => None,
        };
        // Chemin réseau : le serveur, puis le partage et les dossiers
        if let Some(reste) = chemin.and_then(|c| c.strip_prefix("\\\\")) {
            let mut morceaux = reste.split('\\').filter(|m| !m.is_empty());
            let hote = morceaux.next().unwrap_or_default();
            let mut v = vec![(nom_hote(hote), Emplacement::Serveur(hote.to_string()))];
            let mut cumul = format!("\\\\{hote}");
            for m in morceaux {
                cumul = format!("{cumul}\\{m}");
                v.push((m.to_uppercase(), Emplacement::dossier(&cumul)));
            }
            if let Emplacement::Recherche { motif, .. } = self {
                v.push((format!("« {} »", motif.to_uppercase()), self.clone()));
            }
            return v;
        }
        let mut v = vec![("CE PC".to_string(), Emplacement::CePC)];
        if let Some(c) = chemin {
            let mut cumul = String::new();
            for morceau in c.split('\\').filter(|m| !m.is_empty()) {
                if cumul.is_empty() {
                    cumul = format!("{morceau}\\");
                } else if cumul.ends_with('\\') {
                    cumul.push_str(morceau);
                } else {
                    cumul = format!("{cumul}\\{morceau}");
                }
                let nom = crate::systeme::nom_dossier_connu(&cumul).map_or_else(|| morceau.to_uppercase(), str::to_string);
                v.push((nom, Emplacement::dossier(&cumul)));
            }
        }
        if let Emplacement::Recherche { motif, .. } = self {
            v.push((format!("« {} »", motif.to_uppercase()), self.clone()));
        }
        v
    }
}

/// Nom d'un serveur pour l'affichage : `cloud.exemple.fr@SSL` (WebDAV) devient `CLOUD.EXEMPLE.FR`
pub fn nom_hote(h: &str) -> String {
    h.split('@').next().unwrap_or(h).to_uppercase()
}

pub fn joindre(dossier: &str, nom: &str) -> String {
    if dossier.ends_with('\\') {
        format!("{dossier}{nom}")
    } else {
        format!("{dossier}\\{nom}")
    }
}

#[derive(Clone, Debug)]
pub enum Genre {
    Dossier,
    Fichier,
    /// `fs` : « NTFS », « exFAT », « FAT32 », « ReFS »… (vide si illisible) ; `indispo` : l'espace n'a pas pu être lu (lecteur
    /// réseau déconnecté, lecteur vide)
    Disque { racine: String, libre: u64, total: u64, fs: String, indispo: bool },
}

/// Fichier d'un dossier synchronisé (OneDrive, Google Drive en mode dossier, Dropbox…)
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Nuage {
    /// Fichier ordinaire
    #[default]
    Aucun,
    /// Seulement en ligne : téléchargé à l'ouverture
    EnLigne,
    /// Présent sur le PC (peut être libéré)
    Local,
    /// « Toujours garder sur cet appareil »
    Epingle,
}

impl Nuage {
    /// Mot d'état en casse normale (maquette v6 : les mots d'état sont en Segoe, pas en capitales)
    pub fn libelle(self) -> &'static str {
        match self {
            Nuage::Aucun => "",
            Nuage::EnLigne => "En ligne seulement",
            Nuage::Local => "Sur ce PC",
            Nuage::Epingle => "Toujours sur ce PC",
        }
    }
}

/// Taille en casse normale pour un mot d'état (« 28 Go ») : `systeme::taille` rend des capitales (« 28,0 GO ») pour les colonnes
fn taille_normale(o: u64) -> String {
    let t = crate::systeme::taille(o);
    let (nombre, unite) = t.split_once(' ').unwrap_or((&t, ""));
    let nombre = nombre.strip_suffix(",0").unwrap_or(nombre);
    let unite = match unite {
        "O" => "o",
        "KO" => "Ko",
        "MO" => "Mo",
        "GO" => "Go",
        "TO" => "To",
        autre => autre,
    };
    format!("{nombre} {unite}")
}

/// Mot d'état d'un disque dans la liste de Ce PC, en casse normale. Presque plein : « Presque plein · 28 Go libres » si `tient`
/// l'accepte, sinon « Presque plein », sinon « Plein ». `tient` mesure un texte dans la colonne (Segoe 12).
pub fn etiquette_disque(presque_plein: bool, partage: bool, libre: u64, tient: &dyn Fn(&str) -> bool) -> String {
    if !presque_plein {
        return if partage { "Partage" } else { "Disque" }.to_string();
    }
    let long = format!("Presque plein · {} libres", taille_normale(libre));
    if tient(&long) {
        long
    } else if tient("Presque plein") {
        "Presque plein".to_string()
    } else {
        "Plein".to_string()
    }
}

/// Place d'un disque dans la carte du volet, en casse normale : « 181 Go libres sur 476 Go » (maquette v6)
pub fn libres_sur(libre: u64, total: u64) -> String {
    format!("{} libres sur {}", taille_normale(libre), taille_normale(total))
}

const ATTR_EPINGLE: u32 = 0x0008_0000; // FILE_ATTRIBUTE_PINNED
const ATTR_RAPPEL_OUVERTURE: u32 = 0x0004_0000; // FILE_ATTRIBUTE_RECALL_ON_OPEN
const ATTR_RAPPEL_ACCES: u32 = 0x0040_0000; // FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS
const ATTR_HORS_LIGNE: u32 = 0x0000_1000; // FILE_ATTRIBUTE_OFFLINE

/// Étiquettes de point d'analyse des fichiers cloud : IO_REPARSE_TAG_CLOUD, CLOUD_1 … CLOUD_F
fn etiquette_cloud(tag: u32) -> bool {
    tag & 0xFFFF_0FFF == 0x9000_001A
}

fn etat_nuage(attr: u32, tag: u32) -> Nuage {
    let point = attr & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0;
    if attr & ATTR_EPINGLE != 0 {
        Nuage::Epingle
    } else if attr & (ATTR_RAPPEL_ACCES | ATTR_RAPPEL_OUVERTURE | ATTR_HORS_LIGNE) != 0 {
        Nuage::EnLigne
    } else if point && etiquette_cloud(tag) {
        Nuage::Local
    } else {
        Nuage::Aucun
    }
}

/// État cloud d'un fichier d'après ses attributs seuls (sans l'étiquette de point d'analyse, que seul le listage d'un dossier
/// lit : « Sur ce PC » n'est pas reconnu ici, « En ligne seulement » et « Toujours sur ce PC » le sont). Point d'entrée unique
/// des vues transversales (Résultats, Récents, Groupes, Corbeille, Conflit) : leurs `Entree` venaient de `entree_fichier`
/// avec `Nuage::Aucun`, ce qui rendait inopérantes les gardes « en ligne » (aperçu, signature, vignettes) — QFS6-b.
pub fn nuage_de_attributs(attr: u32) -> Nuage {
    etat_nuage(attr, 0)
}

/// Comme `nuage_de_attributs`, en lisant les attributs du chemin (sans suivre un lien, sans lire le contenu : cela ne
/// déclenche aucun téléchargement). Chemin illisible : `Aucun`.
pub fn nuage_du_chemin(chemin: &str) -> Nuage {
    use std::os::windows::fs::MetadataExt;
    std::fs::symlink_metadata(chemin).map_or(Nuage::Aucun, |m| nuage_de_attributs(m.file_attributes()))
}

#[derive(Clone, Debug)]
pub struct Entree {
    pub nom: String,
    /// Nom en UTF-16 terminé par 0 : pour le tri naturel et l'affichage sans conversion
    pub nom_w: Vec<u16>,
    pub genre: Genre,
    pub taille: u64,
    /// Date de modification (FILETIME, en centaines de nanosecondes)
    pub modif: u64,
    /// Date d'arrivée dans le dossier (création : téléchargement, copie, extraction)
    pub ajout: u64,
    /// Extension en majuscules, sans le point
    pub ext: String,
    pub cache: bool,
    /// Dossier de l'élément, pour les résultats de recherche (sinon c'est le dossier ouvert)
    pub parent: Option<Arc<str>>,
    /// Jonction ou lien symbolique : la recherche n'y entre pas (évite les boucles)
    pub lien: bool,
    pub nuage: Nuage,
    /// Dimensions, durée, auteur : lus en arrière-plan quand ces colonnes sont montrées
    pub meta: Option<Arc<Meta>>,
}

/// Propriétés lues dans le fichier (images, vidéos, musique, documents)
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Meta {
    pub largeur: u32,
    pub hauteur: u32,
    /// Durée en centaines de nanosecondes
    pub duree: u64,
    pub auteur: String,
    /// Domaine d'où vient le fichier (flux Zone.Identifier), ou « INTERNET » ; vide sinon (V7)
    pub origine: String,
    /// Signataire d'un exécutable, « NON SIGNÉ » ou « INVALIDE » ; vide pour les autres fichiers (V7)
    pub signature: String,
}

impl Meta {
    pub fn dimensions(&self) -> String {
        if self.largeur == 0 { String::new() } else { format!("{} × {}", self.largeur, self.hauteur) }
    }

    pub fn duree_texte(&self) -> String {
        let s = self.duree / 10_000_000;
        match s {
            0 => String::new(),
            s if s >= 3600 => format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60),
            s => format!("{}:{:02}", s / 60, s % 60),
        }
    }
}

impl Entree {
    pub fn est_conteneur(&self) -> bool {
        !matches!(self.genre, Genre::Fichier)
    }

    /// Dernier changement : modifié ou arrivé dans le dossier (un vieux fichier tout juste téléchargé est récent)
    pub fn recente(&self) -> u64 {
        self.modif.max(self.ajout)
    }

    /// Date de la colonne DATE, selon le choix fait sur l'en-tête
    pub fn date_colonne(&self) -> u64 {
        match crate::reglages::date_montree() {
            1 => self.modif,
            2 if self.ajout > 0 => self.ajout,
            _ => self.recente(),
        }
    }
}

/// Regrouper l'affichage (comme Files) : sections repliables avec leur nombre d'éléments
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Regroupement {
    Aucun,
    Date,
    Type,
    Taille,
    Nom,
    Groupe,
    /// Quarantaine (Z1) : venus d'Internet, puis programmes non signés, puis le reste
    Origine,
    /// Lots de fichiers identiques (vue des doublons seulement)
    Doublon,
}

impl Regroupement {
    pub const TOUS: [Regroupement; 7] = [Regroupement::Aucun, Regroupement::Date, Regroupement::Type, Regroupement::Taille, Regroupement::Nom, Regroupement::Groupe, Regroupement::Origine];

    pub fn libelle(self) -> &'static str {
        match self {
            Regroupement::Aucun => "SANS REGROUPEMENT",
            Regroupement::Date => "DATE",
            Regroupement::Type => "TYPE",
            Regroupement::Taille => "TAILLE",
            Regroupement::Nom => "NOM (LETTRE)",
            Regroupement::Groupe => "GROUPE",
            Regroupement::Origine => "ORIGINE (INTERNET, NON SIGNÉ)",
            Regroupement::Doublon => "DOUBLONS",
        }
    }

    pub fn lettre(self) -> char {
        match self {
            Regroupement::Aucun => '-',
            Regroupement::Date => 'D',
            Regroupement::Type => 'T',
            Regroupement::Taille => 'S',
            Regroupement::Nom => 'N',
            Regroupement::Groupe => 'G',
            Regroupement::Origine => 'O',
            Regroupement::Doublon => 'X',
        }
    }

    pub fn depuis(c: char) -> Regroupement {
        Regroupement::TOUS.into_iter().find(|r| r.lettre() == c).unwrap_or(Regroupement::Aucun)
    }
}

/// Quarantaine : l'origine et la signature viennent des propriétés lues en fond, d'où « ANALYSE EN COURS » au début
fn section_origine(e: &Entree) -> (u32, String) {
    if e.est_conteneur() {
        return (3, "DOSSIERS".into());
    }
    // Un fichier seulement en ligne n'est jamais lu (le lire le téléchargerait)
    if e.nuage == Nuage::EnLigne {
        return (2, "LE RESTE".into());
    }
    match e.meta.as_deref() {
        None => (4, "ANALYSE EN COURS".into()),
        Some(m) if !m.origine.is_empty() => (0, "VENU D'INTERNET".into()),
        Some(m) if matches!(m.signature.as_str(), "NON SIGNÉ" | "SIGNATURE INVALIDE" | "NON VÉRIFIÉ") => (1, "PROGRAMMES À VÉRIFIER".into()),
        Some(_) => (2, "LE RESTE".into()),
    }
}

/// Section d'un élément : (ordre, titre) — les sections sont rangées par ordre puis par titre
pub fn section(e: &Entree, mode: Regroupement, chemin: &str) -> (u32, String) {
    let conteneur = e.est_conteneur();
    match mode {
        Regroupement::Aucun => (0, String::new()),
        Regroupement::Doublon => crate::doublons::section(e),
        Regroupement::Date => {
            let t = crate::systeme::tranche_date(e.date_colonne());
            (t, crate::systeme::TRANCHES_DATE[t as usize].to_string())
        }
        Regroupement::Type if conteneur => (0, "DOSSIERS".into()),
        Regroupement::Type => (1, crate::icones::nom_type(e).to_uppercase()),
        Regroupement::Taille if conteneur => (0, "DOSSIERS".into()),
        Regroupement::Taille => {
            const KO: u64 = 1024;
            match e.taille {
                0 => (1, "VIDES".into()),
                t if t < 16 * KO => (2, "MINUSCULES · MOINS DE 16 KO".into()),
                t if t < KO * KO => (3, "PETITS · MOINS DE 1 MO".into()),
                t if t < 128 * KO * KO => (4, "MOYENS · MOINS DE 128 MO".into()),
                t if t < KO * KO * KO => (5, "GRANDS · MOINS DE 1 GO".into()),
                _ => (6, "ÉNORMES · PLUS DE 1 GO".into()),
            }
        }
        Regroupement::Nom => {
            let c = e.nom.chars().find(|c| c.is_alphanumeric()).map_or('#', |c| {
                match c.to_uppercase().next().unwrap_or(c) {
                    'À' | 'Â' | 'Ä' | 'Á' => 'A',
                    'É' | 'È' | 'Ê' | 'Ë' => 'E',
                    'Î' | 'Ï' | 'Í' => 'I',
                    'Ô' | 'Ö' | 'Ó' => 'O',
                    'Ù' | 'Û' | 'Ü' | 'Ú' => 'U',
                    'Ç' => 'C',
                    x => x,
                }
            });
            if c.is_ascii_digit() {
                (0, "0-9".into())
            } else if c.is_ascii_uppercase() {
                (1 + c as u32, c.to_string())
            } else if c.is_alphabetic() {
                // Grec, cyrillique, CJK… : une section par lettre initiale plutôt que tout dans « # » (QFN8-k) ; après Z, par
                // point de code
                (1_000 + c as u32, c.to_string())
            } else {
                // Ni chiffre ni lettre (symboles, noms sans caractère alphanumérique) : toujours en dernier
                (u32::MAX, "#".into())
            }
        }
        Regroupement::Origine => section_origine(e),
        Regroupement::Groupe => {
            let complet = match &e.parent {
                Some(p) => joindre(p, &e.nom),
                None => joindre(chemin, &e.nom),
            };
            match crate::groupes::de(&complet).into_iter().next() {
                Some(g) => (0, g),
                None => (1, "SANS GROUPE".into()),
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Colonne {
    Nom,
    Date,
    Type,
    Taille,
    Dimensions,
    Duree,
    Auteur,
    Origine,
    Signature,
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Lit un emplacement. Appelée hors du fil de l'interface.
pub fn lire(emp: &Emplacement, caches: bool) -> Result<Vec<Entree>, String> {
    match emp {
        Emplacement::CePC => Ok(lire_disques()),
        Emplacement::Dossier(c) => {
            let mut v = Vec::with_capacity(256);
            parcourir(c, caches, |e| v.push(e))?;
            Ok(v)
        }
        Emplacement::Recherche { racine, motif } => Ok(rechercher(racine, motif, caches)),
        Emplacement::Serveur(h) => crate::stockages::partages(h),
        Emplacement::Reglages | Emplacement::Espace => Ok(Vec::new()),
        Emplacement::Archive { fichier, interne } => crate::archive::lire(fichier, interne),
        Emplacement::Globale { motif } => crate::index::chercher_en_attendant(motif),
        Emplacement::Groupe(n) => Ok(crate::groupes::lire(n)),
        Emplacement::Recents => Ok(crate::systeme::recents()),
        Emplacement::Corbeille => Ok(crate::corbeille::lire()),
        Emplacement::Panneau => crate::panneau::lire(),
        Emplacement::Doublons(r) => crate::doublons::chercher(r),
        Emplacement::Orphelins(r) => crate::orphelins::chercher(r, None),
        Emplacement::Sftp { hote, chemin } => crate::sftp::lire(hote, chemin),
    }
}

/// Dossier qui contient ce fichier : `C:\a\b.zip` → `C:\a`, `C:\b.zip` → `C:\`
pub fn dossier_de(fichier: &str) -> &str {
    match fichier.rsplit_once('\\') {
        Some((d, _)) if d.len() == 2 && d.ends_with(':') => &fichier[..3],
        Some((d, _)) => d,
        None => fichier,
    }
}

/// Nom d'un dossier pour en nommer une archive : `C:\Users\nico` → `nico`, `D:\` → `D`
/// Dossiers « shell: » les plus utiles, ouverts comme des dossiers ordinaires (le reste reste confié à l'Explorateur)
pub fn dossier_shell(nom: &str) -> Option<Emplacement> {
    let var = |v: &str| std::env::var(v).ok();
    let (appdata, profil, donnees) = (var("APPDATA")?, var("USERPROFILE")?, var("ProgramData")?);
    let menu = format!(r"{appdata}\Microsoft\Windows\Start Menu");
    let chemin = match nom.trim().to_lowercase().as_str() {
        "recyclebinfolder" => return Some(Emplacement::Corbeille),
        "controlpanelfolder" => return Some(Emplacement::Panneau),
        "startup" => format!(r"{menu}\Programs\Startup"),
        "common startup" => format!(r"{donnees}\Microsoft\Windows\Start Menu\Programs\StartUp"),
        "start menu" => menu,
        "programs" => format!(r"{menu}\Programs"),
        "sendto" => format!(r"{appdata}\Microsoft\Windows\SendTo"),
        "recent" => format!(r"{appdata}\Microsoft\Windows\Recent"),
        "templates" => format!(r"{appdata}\Microsoft\Windows\Templates"),
        "appdata" => appdata,
        "local appdata" => var("LOCALAPPDATA")?,
        "common appdata" => donnees,
        "profile" => profil,
        "personal" => format!(r"{profil}\Documents"),
        "my pictures" => format!(r"{profil}\Pictures"),
        "my music" => format!(r"{profil}\Music"),
        "my video" => format!(r"{profil}\Videos"),
        "desktop" => format!(r"{profil}\Desktop"),
        "downloads" => format!(r"{profil}\Downloads"),
        "fonts" => format!(r"{}\Fonts", var("WINDIR")?),
        _ => return None,
    };
    Some(Emplacement::Dossier(chemin))
}

/// Décode `%XX` et `+` d'un morceau d'adresse
fn decoder_url(s: &str) -> String {
    let o = s.as_bytes();
    let mut v = Vec::with_capacity(o.len());
    let mut i = 0;
    while i < o.len() {
        let hex = if o[i] == b'%' { s.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok()) } else { None };
        match o[i] {
            b'%' if hex.is_some() => {
                v.push(hex.unwrap_or(b'%'));
                i += 3;
            }
            b'+' => {
                v.push(b' ');
                i += 1;
            }
            c => {
                v.push(c);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&v).into_owned()
}

/// Alias de protocole d'avant le renommage, toujours reconnu (des liens existants le portent)
const PROTOCOLE_ANCIEN: &str = "nothingexplorer";
const PROTOCOLE: &str = "spacefiles";

/// Adresse `spacefiles://open?path=…`, `…/search?q=…` ou `…/group?name=…` (ou la même avec l'alias
/// `nothingexplorer://`) : où aller, et l'élément à choisir.
/// Navigation seule : une adresse venue d'une page web ne lance ni n'efface jamais rien.
pub fn emplacement_depuis_url(url: &str) -> Option<(Emplacement, Option<String>)> {
    let url = url.trim();
    let longueur = [PROTOCOLE, PROTOCOLE_ANCIEN].into_iter().find(|n| url.get(..n.len()).is_some_and(|p| p.eq_ignore_ascii_case(n)))?.len();
    let reste = &url[longueur..];
    let reste = reste.strip_prefix(':')?.trim_start_matches('/');
    // Forme courte : spacefiles://C:\chemin
    if crate::outils::lettre_lecteur(reste).is_some() {
        return Some((Emplacement::dossier(&decoder_url(reste)), None));
    }
    let (action, requete) = reste.split_once('?').unwrap_or((reste, ""));
    let champ = |nom: &str| requete.split('&').find_map(|p| p.strip_prefix(nom)?.strip_prefix('=')).map(decoder_url).filter(|v| !v.is_empty());
    match action.trim_end_matches('/') {
        "open" => {
            let p = champ("path")?;
            // Un fichier : son dossier s'ouvre et il est choisi
            if std::path::Path::new(&p).is_file() {
                let nom = p.rsplit('\\').next().map(str::to_string);
                return Some((Emplacement::dossier(dossier_de(&p)), nom));
            }
            Some((Emplacement::dossier(&p), None))
        }
        "search" => Some((Emplacement::Globale { motif: champ("q")? }, None)),
        "group" => Some((Emplacement::Groupe(champ("name")?), None)),
        // Cible de l'alerte `disk.low` (E16) : ouvre la page ESPACE, qui ne lance aucune analyse ni suppression d'elle-même
        "espace" => Some((Emplacement::Espace, None)),
        _ => None,
    }
}

pub fn nom_affiche(d: &str) -> String {
    if let Some(motif) = d.strip_prefix('?') {
        return format!("« {motif} »");
    }
    let t = d.trim_end_matches('\\');
    t.rsplit('\\').next().unwrap_or(t).trim_end_matches(':').to_string()
}

/// Nom d'un lieu du volet en casse de phrase (lot 7, D-3 : le contenu se lit en Segoe, les capitales sont réservées aux repères).
/// Les lieux système sont stockés en capitales (`PERSONNEL`, `DISQUE LOCAL (C:)`) : seul un nom entièrement en capitales et d'au moins
/// 5 lettres est converti, un nom tapé par l'auteur (`NAS`, `Photos`) reste tel quel. La lettre d'un lecteur, `(C:)`, reste en majuscule.
pub fn casse_phrase(nom: &str) -> String {
    let lettres = nom.chars().filter(|c| c.is_alphabetic()).count();
    if lettres < 5 || nom.chars().any(|c| c.is_lowercase()) {
        return nom.to_string();
    }
    let tab: Vec<char> = nom.chars().collect();
    let mut sortie = String::with_capacity(nom.len());
    let mut debut = true;
    for (i, &c) in tab.iter().enumerate() {
        let lecteur = c.is_alphabetic() && i > 0 && tab[i - 1] == '(' && tab.get(i + 1) == Some(&':');
        if lecteur {
            sortie.extend(c.to_uppercase());
        } else if debut && c.is_alphabetic() {
            sortie.extend(c.to_uppercase());
            debut = false;
        } else {
            sortie.extend(c.to_lowercase());
        }
    }
    sortie
}

/// Taille de tout ce que contient un dossier (vue « tailles »). S'arrête dès que `continuer` devient faux.
pub fn taille_totale(chemin: &str, continuer: &dyn Fn() -> bool) -> u64 {
    let mut total = 0u64;
    let mut a_lire = vec![chemin.to_string()];
    while let Some(d) = a_lire.pop() {
        if !continuer() {
            break;
        }
        let _ = parcourir(&d, true, |e| match e.genre {
            Genre::Dossier if !e.lien => a_lire.push(joindre(&d, &e.nom)),
            Genre::Fichier => total += e.taille,
            _ => {}
        });
    }
    total
}

/// Élément sans dossier réel (intérieur d'une archive, résultat de l'index)
pub fn entree_fichier(nom: &str, taille: u64, modif: u64, dossier: bool) -> Entree {
    let ext = if dossier { String::new() } else { nom.rfind('.').filter(|&i| i > 0).map(|i| nom[i + 1..].to_uppercase()).unwrap_or_default() };
    Entree {
        nom_w: wide(nom),
        nom: nom.to_string(),
        genre: if dossier { Genre::Dossier } else { Genre::Fichier },
        taille,
        modif,
        ajout: modif,
        ext,
        cache: false,
        parent: None,
        lien: false,
        nuage: Nuage::Aucun,
        meta: None,
    }
}

/// Dossier (partage d'un serveur, dossier cloud…) tel qu'il apparaît dans une liste
pub fn entree_dossier(nom: &str, parent: &str) -> Entree {
    Entree {
        nom_w: wide(nom),
        nom: nom.to_string(),
        genre: Genre::Dossier,
        taille: 0,
        modif: 0,
        ajout: 0,
        ext: String::new(),
        cache: false,
        parent: Some(Arc::from(parent)),
        lien: false,
        nuage: Nuage::Aucun,
        meta: None,
    }
}

// ── Filtre tapé dans un dossier (lot 14) : `parseQ` / `matchQ` de la maquette ──

/// Une lettre sans accent ni majuscule, lettre pour lettre. Ne suffit pas seule pour comparer ou surligner : les ligatures (`œ`) et
/// les marques combinantes changent le nombre de lettres ; le surlignage passe par `plier_avec_origine`, qui garde les positions.
fn normaliser_car(c: char) -> char {
    let m = c.to_lowercase().next().unwrap_or(c);
    match m {
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' => 'a',
        'ç' => 'c',
        'è' | 'é' | 'ê' | 'ë' => 'e',
        'ì' | 'í' | 'î' | 'ï' => 'i',
        'ñ' => 'n',
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' => 'o',
        'ù' | 'ú' | 'û' | 'ü' => 'u',
        'ý' | 'ÿ' => 'y',
        autre => autre,
    }
}

/// Marque combinante (accent séparé du `e` dans un nom en NFD : Mac, ZIP, NAS) : sans effet sur la recherche (S3-10)
pub(crate) fn est_marque_combinante(c: char) -> bool {
    ('\u{0300}'..='\u{036F}').contains(&c)
}

/// Ajoute à `sortie` la forme pliée de `c` : ligatures et lettres barrées en lettres simples (`œ` → `oe`), marques combinantes
/// supprimées, le reste comme `normaliser_car`. Contrairement à lui, une lettre peut donner zéro ou deux lettres.
fn plier_car(c: char, sortie: &mut Vec<char>) {
    if est_marque_combinante(c) {
        return;
    }
    match c.to_lowercase().next().unwrap_or(c) {
        'œ' => sortie.extend(['o', 'e']),
        'æ' => sortie.extend(['a', 'e']),
        'ß' => sortie.extend(['s', 's']),
        'ø' => sortie.push('o'),
        'ł' => sortie.push('l'),
        'đ' => sortie.push('d'),
        _ => sortie.push(normaliser_car(c)),
    }
}

/// Texte plié et, pour chaque lettre pliée, l'indice de la lettre du nom d'où elle vient (le surlignage s'y reporte)
pub(crate) fn plier_avec_origine(s: &str) -> (Vec<char>, Vec<usize>) {
    let (mut z, mut origine) = (Vec::new(), Vec::new());
    for (i, c) in s.chars().enumerate() {
        let avant = z.len();
        plier_car(c, &mut z);
        origine.extend(std::iter::repeat(i).take(z.len() - avant));
    }
    (z, origine)
}

/// Texte sans accent ni casse (`nz` de la maquette), ligatures dépliées et marques combinantes retirées
pub fn normaliser(s: &str) -> String {
    plier_avec_origine(s).0.into_iter().collect()
}

/// Une condition du filtre autre qu'un mot du nom
#[derive(Clone, Debug, PartialEq)]
pub enum Critere {
    /// `ext:pdf`, `ext:pdf,docx` ou `*.pdf` : extensions en minuscules, sans point (les dossiers n'en ont pas)
    Extensions(Vec<String>),
    /// `taille>10mo` : strictement plus gros que ce nombre d'octets (les dossiers n'ont pas de taille)
    TailleMin(f64),
    /// `taille<2go` : strictement plus petit
    TailleMax(f64),
    /// `modif:2026` : l'année est dans la date de modification affichée
    Annee(u32),
    /// `modif:7` ou `modif:7j` : modifié dans les N derniers jours (comme la recherche dans tout le PC, `index.rs`)
    Jours(u64),
    /// `etiquette:2` : porte l'étiquette N (1 à 3 carrés). Elle dépend du chemin complet, que `accepte` n'a pas : voir `Filtre::etiquette`.
    Etiquette(u8),
    /// `depuis:AAAA-MM-JJ` et `avant:AAAA-MM-JJ` (N2), en FILETIME
    Depuis(u64),
    Avant(u64),
}

/// Filtre analysé : des mots (sans accent ni casse) qui doivent tous être dans le nom, et des critères
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Filtre {
    pub mots: Vec<String>,
    pub criteres: Vec<Critere>,
}

/// `10mo`, `1,5go`, `200k`, `3` (Mo par défaut, comme la maquette) → octets. Base 1024, comme l'affichage des tailles et `index.rs`.
fn octets_du_filtre(s: &str) -> Option<f64> {
    let fin = s.find(|c: char| !(c.is_ascii_digit() || c == '.' || c == ',')).unwrap_or(s.len());
    if fin == 0 {
        return None;
    }
    let n: f64 = s[..fin].replace(',', ".").parse().ok()?;
    let mult = match &s[fin..] {
        "" | "m" | "mo" => 1024.0 * 1024.0,
        "o" => 1.0,
        "k" | "ko" => 1024.0,
        "g" | "go" => 1024.0 * 1024.0 * 1024.0,
        "t" | "to" => 1024f64.powi(4),
        _ => return None,
    };
    Some(n * mult)
}

/// Analyse le filtre. Un jeton qui finit par `:`, `<` ou `>` est en cours de frappe : ignoré. Un jeton qui ressemble à un critère
/// mais n'en est pas un (`taille>abc`, `modif:2026x`) reste un mot, comme dans la maquette.
pub fn analyser_filtre(texte: &str) -> Filtre {
    let mut f = Filtre::default();
    for jeton in texte.split_whitespace() {
        if jeton.ends_with([':', '<', '>']) {
            continue;
        }
        let bas = jeton.to_lowercase();
        let extensions = |liste: &str| -> Option<Vec<String>> {
            let v: Vec<String> = liste.split([',', ';']).map(|x| x.trim_start_matches('.').to_string()).filter(|x| !x.is_empty()).collect();
            (!v.is_empty() && v.iter().all(|x| x.chars().all(|c| c.is_alphanumeric() || c == '_'))).then_some(v)
        };
        let critere = if let Some(e) = bas.strip_prefix("ext:") {
            extensions(e).map(Critere::Extensions)
        } else if let Some(e) = bas.strip_prefix("*.") {
            extensions(e).map(Critere::Extensions)
        } else if let Some(v) = bas.strip_prefix("taille>") {
            octets_du_filtre(v).map(Critere::TailleMin)
        } else if let Some(v) = bas.strip_prefix("taille<") {
            octets_du_filtre(v).map(Critere::TailleMax)
        } else if let Some(v) = bas.strip_prefix("depuis:") {
            crate::langage::filetime_du_jeton(v).map(Critere::Depuis)
        } else if let Some(v) = bas.strip_prefix("avant:") {
            crate::langage::filetime_du_jeton(v).map(Critere::Avant)
        } else if let Some(v) = bas.strip_prefix("etiquette:") {
            v.parse::<u8>().ok().filter(|n| (1..=crate::etiquettes::MAX).contains(n)).map(Critere::Etiquette)
        } else if let Some(v) = bas.strip_prefix("modif:") {
            let chiffres = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_digit());
            if chiffres(v) && v.len() == 4 {
                v.parse().ok().map(Critere::Annee)
            } else {
                let n = v.strip_suffix(['j', 'd']).unwrap_or(v);
                (chiffres(n) && n.len() <= 3).then(|| n.parse().ok().map(Critere::Jours)).flatten()
            }
        } else {
            None
        };
        match critere {
            Some(c) => f.criteres.push(c),
            None => f.mots.push(normaliser(jeton)),
        }
    }
    f
}

impl Filtre {
    pub fn est_vide(&self) -> bool {
        self.mots.is_empty() && self.criteres.is_empty()
    }

    /// Étiquette demandée par `etiquette:N`, s'il y en a une : à tester avec le chemin complet de l'entrée (`accepte` ne le connaît pas)
    pub fn etiquette(&self) -> Option<u8> {
        self.criteres.iter().find_map(|c| if let Critere::Etiquette(n) = c { Some(*n) } else { None })
    }

    /// L'entrée passe-t-elle le filtre ? `maintenant` (FILETIME) sert à `modif:N`.
    pub fn accepte(&self, e: &Entree, maintenant: u64) -> bool {
        if !self.mots.is_empty() {
            let nom = normaliser(&e.nom);
            if !self.mots.iter().all(|m| nom.contains(m.as_str())) {
                return false;
            }
        }
        self.criteres.iter().all(|c| match c {
            Critere::Extensions(v) => {
                !e.est_conteneur() && e.nom.rsplit_once('.').is_some_and(|(avant, ext)| !avant.is_empty() && v.iter().any(|x| x.eq_ignore_ascii_case(ext)))
            }
            Critere::TailleMin(n) => !e.est_conteneur() && e.taille as f64 > *n,
            Critere::TailleMax(n) => !e.est_conteneur() && (e.taille as f64) < *n,
            Critere::Annee(a) => crate::systeme::date(e.modif).contains(&format!("/{a}")),
            Critere::Jours(j) => e.modif >= maintenant.saturating_sub(j * 864_000_000_000),
            // Décidé à part, avec le chemin complet
            Critere::Etiquette(_) => true,
            Critere::Depuis(d) => e.modif >= *d,
            Critere::Avant(a) => e.modif < *a,
        })
    }
}

/// Plages (début, fin exclue, en lettres) du nom que le filtre fait correspondre, à souligner : chaque mot partout où il est, sans
/// accent ni casse ; deux plages qui se touchent ou se chevauchent n'en font qu'une (`hi` de la maquette). Les jetons `ext:`,
/// `taille>`, `modif:` et `*.pdf` ne sont pas des mots du nom : jamais soulignés.
pub fn plages_correspondance(nom: &str, filtre: &str) -> Vec<(usize, usize)> {
    let mots = analyser_filtre(filtre).mots;
    if mots.is_empty() {
        return Vec::new();
    }
    let (z, origine) = plier_avec_origine(nom);
    let nom_car: Vec<char> = nom.chars().collect();
    let mut marque = vec![false; nom_car.len()];
    for m in &mots {
        let t: Vec<char> = m.chars().collect();
        if t.is_empty() || t.len() > z.len() {
            continue;
        }
        let mut i = 0;
        while i + t.len() <= z.len() {
            if z[i..i + t.len()] == t[..] {
                origine[i..i + t.len()].iter().for_each(|&o| marque[o] = true);
                i += t.len();
            } else {
                i += 1;
            }
        }
    }
    // L'accent séparé suit sa lettre : il est souligné avec elle (sinon la plage se couperait au milieu d'un `é` en NFD)
    for i in 1..marque.len() {
        if marque[i - 1] && est_marque_combinante(nom_car[i]) {
            marque[i] = true;
        }
    }
    let mut plages = Vec::new();
    let mut debut = None;
    for (i, &m) in marque.iter().enumerate() {
        match (m, debut) {
            (true, None) => debut = Some(i),
            (false, Some(d)) => {
                plages.push((d, i));
                debut = None;
            }
            _ => {}
        }
    }
    if let Some(d) = debut {
        plages.push((d, marque.len()));
    }
    plages
}

/// Cherche dans tous les sous-dossiers, en largeur (les résultats proches d'abord)
fn rechercher(racine: &str, motif: &str, caches: bool) -> Vec<Entree> {
    let numero = RECHERCHE.fetch_add(1, AtomicOrdering::SeqCst) + 1;
    let filtre = analyser_filtre(motif);
    // N2 : une phrase comprise (`langage.rs`) ajoute les éléments que ses filtres retiennent à ceux que leur nom retient, qui
    // passent devant. Pas dans le filtre en direct, où l'on tape des noms
    let phrase = crate::langage::comprendre(motif).map(|t| analyser_filtre(&t));
    let maintenant = crate::systeme::maintenant();
    let (mut resultats, mut par_filtres) = (Vec::new(), Vec::new());
    let mut a_lire = std::collections::VecDeque::from([racine.to_string()]);
    while let Some(dossier) = a_lire.pop_front() {
        // Une recherche plus récente a commencé : celle-ci ne sert plus
        if RECHERCHE.load(AtomicOrdering::Relaxed) != numero || resultats.len() >= MAX_RESULTATS {
            break;
        }
        let parent: Arc<str> = Arc::from(dossier.as_str());
        let _ = parcourir(&dossier, caches, |mut e| {
            if matches!(e.genre, Genre::Dossier) && !e.lien {
                a_lire.push_back(joindre(&dossier, &e.nom));
            }
            if filtre.accepte(&e, maintenant) && filtre.etiquette().is_none_or(|n| crate::etiquettes::de(&joindre(&dossier, &e.nom)) == Some(n)) {
                e.parent = Some(parent.clone());
                resultats.push(e);
            } else if par_filtres.len() < MAX_RESULTATS && phrase.as_ref().is_some_and(|p| p.accepte(&e, maintenant)) {
                e.parent = Some(parent.clone());
                par_filtres.push(e);
            }
        });
    }
    par_filtres.truncate(MAX_RESULTATS.saturating_sub(resultats.len()));
    resultats.append(&mut par_filtres);
    resultats
}

/// Lit le contenu d'un dossier, élément par élément
fn parcourir(chemin: &str, caches: bool, mut recevoir: impl FnMut(Entree)) -> Result<(), String> {
    // Nom de dossier finissant par un espace ou un point : sans préfixe `\\?\`, Win32 listerait le voisin sans ce caractère (S3-03)
    let chemin = crate::operations::chemin_sur(chemin);
    // Dès 248 caractères le dossier (plus `\*`) dépasse MAX_PATH : le manifeste n'y suffit pas sans LongPathsEnabled=1,
    // le préfixe `\\?\` (UNC compris) marche toujours. `avec_prefixe_long` ne touche pas un chemin déjà préfixé.
    let chemin = if chemin.chars().count() >= 248 { crate::operations::avec_prefixe_long(&chemin) } else { chemin };
    let chemin = chemin.as_str();
    let motif = if chemin.ends_with('\\') { format!("{chemin}*") } else { format!("{chemin}\\*") };
    let motif_w = wide(&motif);
    unsafe {
        let mut d = WIN32_FIND_DATAW::default();
        // FindExInfoBasic saute le nom court 8.3 ; LARGE_FETCH lit par gros blocs
        let h = FindFirstFileExW(
            PCWSTR(motif_w.as_ptr()),
            FindExInfoBasic,
            &mut d as *mut _ as *mut _,
            FindExSearchNameMatch,
            None,
            FIND_FIRST_EX_LARGE_FETCH,
        );
        let h = match h {
            Ok(h) => h,
            Err(_) => {
                let e = GetLastError();
                return Err(message_code_liste(e.0));
            }
        };
        loop {
            let len = d.cFileName.iter().position(|&c| c == 0).unwrap_or(d.cFileName.len());
            let nom_u = &d.cFileName[..len];
            let special = nom_u == [b'.' as u16] || nom_u == [b'.' as u16, b'.' as u16];
            let attr = d.dwFileAttributes;
            let cache = attr & (FILE_ATTRIBUTE_HIDDEN.0 | FILE_ATTRIBUTE_SYSTEM.0) != 0;
            if !special && (caches || !cache) {
                let nom = String::from_utf16_lossy(nom_u);
                let dossier = attr & FILE_ATTRIBUTE_DIRECTORY.0 != 0;
                let ext = if dossier {
                    String::new()
                } else {
                    nom.rfind('.').filter(|&i| i > 0).map(|i| nom[i + 1..].to_uppercase()).unwrap_or_default()
                };
                let mut nom_w = nom_u.to_vec();
                nom_w.push(0);
                recevoir(Entree {
                    nom,
                    nom_w,
                    genre: if dossier { Genre::Dossier } else { Genre::Fichier },
                    taille: if dossier { 0 } else { ((d.nFileSizeHigh as u64) << 32) | d.nFileSizeLow as u64 },
                    modif: ((d.ftLastWriteTime.dwHighDateTime as u64) << 32) | d.ftLastWriteTime.dwLowDateTime as u64,
                    ajout: ((d.ftCreationTime.dwHighDateTime as u64) << 32) | d.ftCreationTime.dwLowDateTime as u64,
                    ext,
                    cache,
                    parent: None,
                    // Les dossiers OneDrive sont aussi des points d'analyse : ce ne sont pas des liens
                    lien: attr & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0 && !etiquette_cloud(d.dwReserved0),
                    nuage: etat_nuage(attr, d.dwReserved0),
                    meta: None,
                });
            }
            if FindNextFileW(h, &mut d).is_err() {
                break;
            }
        }
        let _ = FindClose(h);
    }
    Ok(())
}

/// Un volume vu par `FindFirstVolumeW` : déjà dans la liste (il a une lettre), monté dans un dossier, ou sans aucun chemin
#[derive(Debug, PartialEq, Eq)]
enum Montage {
    /// Un de ses chemins est une lettre (`X:\`) : `GetLogicalDriveStringsW` l'a déjà donné
    DejaListe,
    /// Monté dans un dossier NTFS : ce dossier est sa racine
    Dossier(String),
    /// Ni lettre ni dossier (partition sans lettre, VHDX monté sans lettre)
    SansChemin,
}

/// Racine d'une lettre de lecteur : `X:\`
fn est_racine_lettre(chemin: &str) -> bool {
    let b = chemin.as_bytes();
    b.len() == 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && b[2] == b'\\'
}

/// Où montrer un volume dans CE PC, d'après ses chemins (sans doublon avec les lettres déjà listées)
fn montage_du_volume(chemins: &[String]) -> Montage {
    if chemins.iter().any(|c| est_racine_lettre(c)) {
        return Montage::DejaListe;
    }
    match chemins.iter().find(|c| !c.is_empty()) {
        Some(c) => Montage::Dossier(c.clone()),
        None => Montage::SansChemin,
    }
}

/// Les partitions système (EFI, récupération) n'ont pas de chemin et font moins de 2 Go : on ne les montre pas dans CE PC
const PETIT_VOLUME_SANS_CHEMIN: u64 = 2 << 30;

/// Un volume sans chemin est montré seulement s'il est lisible et assez gros pour ne pas être une partition système
fn volume_sans_chemin_a_montrer(lisible: bool, total: u64) -> bool {
    lisible && total >= PETIT_VOLUME_SANS_CHEMIN
}

/// Pendant sa vie, ce fil n'affiche plus la boîte système « Insérez un disque dans le lecteur X: » (`SEM_FAILCRITICALERRORS`) quand on
/// sonde un lecteur amovible vide ou un lecteur réseau absent : l'appel échoue simplement. L'ancien mode du fil est rétabli à la
/// fin (le mode est propre au fil : on ne touche à aucun autre).
struct SansBoiteDisque(u32);

// `SetThreadErrorMode` (kernel32) déclarée ici : son module du crate `windows` demande une fonctionnalité de plus (taille de
// l'exe), alors que la fonction existe depuis Windows 7 dans kernel32, déjà liée.
#[link(name = "kernel32")]
extern "system" {
    fn SetThreadErrorMode(nouveau: u32, ancien: *mut u32) -> i32;
    fn SetErrorMode(mode: u32) -> u32;
    fn GetErrorMode() -> u32;
}

/// ZR-03 : même garde au niveau du processus, posée une fois au début de `main()`. `SansBoiteDisque` ne protège que le fil de lecture ;
/// or le fil d'interface sonde aussi des chemins quelconques (`is_dir` au démarrage sur un onglet sauvé, lecteur de cartes vide ou
/// réseau absent) et ouvrirait la boîte modale « Insérez un disque ». Les processus lancés ensuite héritent de ce mode (ils n'affichent
/// pas non plus cette boîte), ce qui est voulu.
pub fn sans_boite_disque_pour_le_processus() {
    const SEM_FAILCRITICALERRORS: u32 = 1;
    // SAFETY : appels sans pointeur qui ne lisent ni n'écrivent que le mode d'erreur du processus ; on garde les autres drapeaux déjà posés.
    unsafe {
        let actuel = GetErrorMode();
        SetErrorMode(actuel | SEM_FAILCRITICALERRORS);
    }
}

/// Le mode d'erreur du processus porte-t-il `SEM_FAILCRITICALERRORS` ?
#[cfg(test)]
pub fn processus_sans_boite_disque() -> bool {
    // SAFETY : lecture seule du mode d'erreur du processus, sans pointeur.
    unsafe { GetErrorMode() & 1 == 1 }
}

impl SansBoiteDisque {
    fn nouveau() -> Self {
        const SEM_FAILCRITICALERRORS: u32 = 1;
        let mut ancien = 0u32;
        // SAFETY : `ancien` est une sortie locale valide pour un u32 ; l'appel ne touche que l'état du fil courant. Un échec laisse
        // le mode inchangé, et `Drop` rétablit alors 0 (le mode par défaut du fil : sans danger).
        unsafe { SetThreadErrorMode(SEM_FAILCRITICALERRORS, &mut ancien) };
        SansBoiteDisque(ancien)
    }
}

impl Drop for SansBoiteDisque {
    fn drop(&mut self) {
        // SAFETY : rétablit la valeur lue à la création, sur le même fil (la garde vit dans une fonction, elle ne change pas de fil) ;
        // le pointeur de l'ancien mode est facultatif (nul).
        unsafe { SetThreadErrorMode(self.0, std::ptr::null_mut()) };
    }
}

/// Étiquette, système de fichiers (« NTFS », « exFAT », « FAT32 », « ReFS ») et réussite de la lecture d'une racine
fn lire_volume(racine: &[u16]) -> (String, String, bool) {
    let _sans_boite = SansBoiteDisque::nouveau();
    let mut etiquette = [0u16; 128];
    let mut fs = [0u16; 32];
    // SAFETY : `racine` se termine par 0 ; les tampons sont à nous et leur taille est celle passée à l'appel
    let ok = unsafe { GetVolumeInformationW(PCWSTR(racine.as_ptr()), Some(&mut etiquette), None, None, None, Some(&mut fs)).is_ok() };
    let texte = |t: &[u16]| String::from_utf16_lossy(&t[..t.iter().position(|&c| c == 0).unwrap_or(t.len())]);
    (texte(&etiquette), texte(&fs), ok)
}

/// Système de fichiers du volume qui contient ce chemin (dossier de destination : racine, partage ou dossier de montage)
pub fn nom_systeme_fichiers(chemin: &str) -> Option<String> {
    let w = wide(chemin);
    let mut racine = [0u16; 1024];
    // SAFETY : `w` se termine par 0 ; `racine` est un tampon à nous dont la taille est passée à l'appel
    unsafe { GetVolumePathNameW(PCWSTR(w.as_ptr()), &mut racine).ok()? };
    let n = racine.iter().position(|&c| c == 0)?;
    let mut r = racine[..n].to_vec();
    r.push(0);
    let (_, fs, ok) = lire_volume(&r);
    (ok && !fs.is_empty()).then_some(fs)
}

/// Entrée de CE PC pour une racine (lettre, dossier de montage ou `\\?\Volume{…}\`) ; `affiche` : ce qui suit l'étiquette
fn entree_disque(racine_s: String, affiche: &str) -> Entree {
    let _sans_boite = SansBoiteDisque::nouveau();
    let racine_w = wide(&racine_s);
    let (mut etiquette, fs, _) = lire_volume(&racine_w);
    if etiquette.is_empty() {
        // SAFETY : `racine_w` se termine par 0
        etiquette = match unsafe { GetDriveTypeW(PCWSTR(racine_w.as_ptr())) } {
            2 => "AMOVIBLE".into(),
            4 => "RÉSEAU".into(),
            5 => "CD".into(),
            _ => "DISQUE LOCAL".into(),
        };
    }
    let (mut libre, mut total) = (0u64, 0u64);
    // Échec (lecteur réseau déconnecté, lecteur de CD vide) : « indisponible » plutôt que 0 octet (QFS4-a)
    // SAFETY : `racine_w` se termine par 0 ; les deux sorties sont des variables locales
    let indispo = unsafe { GetDiskFreeSpaceExW(PCWSTR(racine_w.as_ptr()), Some(&mut libre), Some(&mut total), None).is_err() };
    let nom = format!("{} ({affiche})", etiquette.to_uppercase());
    Entree {
        nom_w: wide(&nom),
        nom,
        genre: Genre::Disque { racine: racine_s, libre, total, fs, indispo },
        taille: total,
        modif: 0,
        ajout: 0,
        ext: String::new(),
        cache: false,
        parent: None,
        lien: false,
        nuage: Nuage::Aucun,
        meta: None,
    }
}

/// Volumes sans lettre ou montés dans un dossier (QFS5-a) : `FindFirstVolumeW` puis les chemins de chaque volume
fn volumes_sans_lettre() -> Vec<Entree> {
    let mut v = Vec::new();
    let mut nom = [0u16; 261];
    // SAFETY : `nom` est un tampon à nous ; la poignée est fermée par `FindVolumeClose` avant de sortir
    let Ok(h) = (unsafe { FindFirstVolumeW(&mut nom) }) else { return v };
    loop {
        let n = nom.iter().position(|&c| c == 0).unwrap_or(0);
        let guid = String::from_utf16_lossy(&nom[..n]);
        if let Some(e) = entree_volume(&guid) {
            v.push(e);
        }
        nom.fill(0);
        // SAFETY : `h` vient de `FindFirstVolumeW` et n'est pas encore fermée
        if unsafe { FindNextVolumeW(h, &mut nom) }.is_err() {
            break;
        }
    }
    // SAFETY : `h` n'est plus utilisée après
    let _ = unsafe { FindVolumeClose(h) };
    v
}

/// Chemins de montage d'un volume (`\\?\Volume{…}\`) : lettres et dossiers
pub(crate) fn chemins_du_volume(guid_w: &[u16]) -> Vec<String> {
    let mut buf = vec![0u16; 1024];
    let mut n = 0u32;
    // SAFETY : `guid_w` se termine par 0 ; `buf` est un tampon à nous, `n` reçoit la taille nécessaire si elle ne suffit pas
    let mut r = unsafe { GetVolumePathNamesForVolumeNameW(PCWSTR(guid_w.as_ptr()), Some(&mut buf), &mut n) };
    if r.is_err() && n as usize > buf.len() && n < 1 << 20 {
        buf = vec![0u16; n as usize];
        // SAFETY : même invariant, avec le tampon agrandi
        r = unsafe { GetVolumePathNamesForVolumeNameW(PCWSTR(guid_w.as_ptr()), Some(&mut buf), &mut n) };
    }
    if r.is_err() {
        return Vec::new();
    }
    buf.split(|&c| c == 0).filter(|s| !s.is_empty()).map(String::from_utf16_lossy).collect()
}

fn entree_volume(guid: &str) -> Option<Entree> {
    let guid_w = wide(guid);
    match montage_du_volume(&chemins_du_volume(&guid_w)) {
        Montage::DejaListe => None,
        Montage::Dossier(c) => {
            let affiche = c.trim_end_matches('\\').to_string();
            Some(entree_disque(c, &affiche))
        }
        Montage::SansChemin => {
            let e = entree_disque(guid.to_string(), "SANS LETTRE");
            let Genre::Disque { total, indispo, .. } = &e.genre else { return None };
            volume_sans_chemin_a_montrer(!*indispo, *total).then_some(e)
        }
    }
}

fn lire_disques() -> Vec<Entree> {
    let mut v = Vec::new();
    let mut buf = [0u16; 512];
    // SAFETY : le tampon est à nous et sa taille est celle passée à l'appel
    let n = unsafe { GetLogicalDriveStringsW(Some(&mut buf)) } as usize;
    for racine in buf[..n.min(buf.len())].split(|&c| c == 0).filter(|s| !s.is_empty()) {
        let racine_s = String::from_utf16_lossy(racine);
        let lettre = racine_s.trim_end_matches('\\').to_string();
        v.push(entree_disque(racine_s, &lettre));
    }
    v.extend(volumes_sans_lettre());
    v
}

fn cmp_noms(a: &Entree, b: &Entree) -> Ordering {
    unsafe { StrCmpLogicalW(PCWSTR(a.nom_w.as_ptr()), PCWSTR(b.nom_w.as_ptr())).cmp(&0) }
}

/// Compare une valeur des propriétés ; les éléments sans valeur vont à la fin quel que soit le sens
fn cmp_meta(a: &Entree, b: &Entree, croissant: bool, f: impl Fn(&Meta) -> u64) -> Ordering {
    let (x, y) = (a.meta.as_deref().map(&f).unwrap_or(0), b.meta.as_deref().map(&f).unwrap_or(0));
    // Résultat final (non inversé par `trier`) : sans valeur, à la fin dans les deux sens
    match (x == 0, y == 0) {
        (true, false) => Ordering::Greater,
        (false, true) => Ordering::Less,
        // Seule la valeur suit le sens ; le départage par nom reste croissant (QFN8-j)
        _ => if croissant { x.cmp(&y) } else { y.cmp(&x) }.then_with(|| cmp_noms(a, b)),
    }
}

/// Compare un texte des propriétés dans le sens demandé ; sans valeur : à la fin dans les deux sens
fn cmp_texte(a: &Entree, b: &Entree, croissant: bool, f: impl Fn(&Meta) -> &str) -> Ordering {
    let (x, y) = (a.meta.as_deref().map_or("", &f), b.meta.as_deref().map_or("", &f));
    match (x.is_empty(), y.is_empty()) {
        (true, false) => if croissant { Ordering::Greater } else { Ordering::Less },
        (false, true) => if croissant { Ordering::Less } else { Ordering::Greater },
        _ => {
            let o = x.to_lowercase().cmp(&y.to_lowercase());
            // Le départage par nom reste croissant dans les deux sens (QFN8-j)
            (if croissant { o } else { o.reverse() }).then_with(|| cmp_noms(a, b))
        }
    }
}

/// Dossiers d'abord (comme l'Explorateur) sauf si `melange`, puis la colonne choisie, puis le nom.
/// La date est la plus récente entre modification et arrivée dans le dossier.
pub fn trier(v: &mut [Entree], col: Colonne, croissant: bool, melange: bool) {
    v.sort_by(|a, b| {
        let conteneurs = b.est_conteneur().cmp(&a.est_conteneur());
        if conteneurs != Ordering::Equal && !melange {
            return conteneurs;
        }
        // Seule la colonne principale suit le sens ; le départage par nom reste croissant, comme dans l'Explorateur
        // (inverser tout renversait aussi l'ordre des noms égaux en taille, date ou type : QFN8-j)
        let sens = |o: Ordering| if croissant { o } else { o.reverse() };
        match col {
            Colonne::Nom => sens(cmp_noms(a, b)),
            Colonne::Date => sens(a.date_colonne().cmp(&b.date_colonne())).then_with(|| cmp_noms(a, b)),
            Colonne::Type => sens(a.ext.cmp(&b.ext)).then_with(|| cmp_noms(a, b)),
            Colonne::Taille => sens(a.taille.cmp(&b.taille)).then_with(|| cmp_noms(a, b)),
            // Sans valeur : à la fin dans les deux sens
            Colonne::Dimensions => cmp_meta(a, b, croissant, |m| m.largeur as u64 * m.hauteur as u64),
            Colonne::Duree => cmp_meta(a, b, croissant, |m| m.duree),
            Colonne::Auteur => cmp_texte(a, b, croissant, |m| &m.auteur),
            Colonne::Origine => cmp_texte(a, b, croissant, |m| &m.origine),
            Colonne::Signature => cmp_texte(a, b, croissant, |m| &m.signature),
        }
    });
}

#[cfg(test)]
mod tests {
    /// S9-01 : un `%` mal formé (`%zz`, `%4`, `%` final, `%é`) reste tel quel, sans plantage ; `%41` et `+` se décodent
    #[test]
    fn decoder_url_garde_les_pourcents_mal_formes() {
        assert_eq!(super::decoder_url("a%41+b"), "aA b");
        assert_eq!(super::decoder_url("%zz"), "%zz");
        assert_eq!(super::decoder_url("%4"), "%4");
        assert_eq!(super::decoder_url("fin%"), "fin%");
        assert_eq!(super::decoder_url("%é"), "%é");
    }

    /// S3-03 : lister `piege ` (espace final) donne le contenu de `piege `, pas celui du voisin `piege`
    #[test]
    fn parcourir_un_dossier_a_espace_final_liste_le_bon_dossier() {
        let base = std::env::temp_dir().join(format!("ne-s303-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        let racine = base.to_string_lossy().to_string();
        // Seul le préfixe `\\?\` permet de créer et de nommer le dossier à espace final
        let avec = crate::operations::avec_prefixe_long(&format!("{racine}\\piege "));
        let sans = format!("{racine}\\piege");
        std::fs::create_dir_all(&avec).unwrap();
        std::fs::create_dir_all(&sans).unwrap();
        std::fs::write(format!("{avec}\\dans-avec.txt"), b"a").unwrap();
        std::fs::write(format!("{sans}\\dans-sans.txt"), b"s").unwrap();

        let mut noms = Vec::new();
        let r = super::parcourir(&format!("{racine}\\piege "), true, |e| noms.push(e.nom.clone()));
        assert!(r.is_ok(), "{r:?}");
        assert_eq!(noms, ["dans-avec.txt"]);

        let mut noms = Vec::new();
        assert!(super::parcourir(&sans, true, |e| noms.push(e.nom.clone())).is_ok());
        assert_eq!(noms, ["dans-sans.txt"]);
        // Nettoyage par le même chemin préfixé
        let _ = std::fs::remove_dir_all(&avec);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn zr03_le_processus_n_ouvre_plus_la_boite_insere_un_disque() {
        super::sans_boite_disque_pour_le_processus();
        assert!(super::processus_sans_boite_disque());
    }

    use super::*;

    const VOL: &str = "\\\\?\\Volume{12345678-1234-1234-1234-123456789abc}";

    #[test]
    fn la_racine_d_un_volume_sans_lettre_garde_son_antislash_final() {
        let racine = format!("{VOL}\\");
        for saisie in [racine.clone(), VOL.to_string(), format!("{VOL}\\\\")] {
            assert_eq!(Emplacement::dossier_avec(&saisie, false), Emplacement::Dossier(racine.clone()), "saisie {saisie:?}");
        }
        // un sous-dossier, lui, ne garde pas de `\` final
        assert_eq!(Emplacement::dossier_avec(&format!("{racine}Windows\\"), false), Emplacement::Dossier(format!("{racine}Windows")));
    }

    #[test]
    fn le_parent_de_la_racine_d_un_volume_sans_lettre_est_ce_pc() {
        let racine = Emplacement::dossier_avec(VOL, false);
        assert_eq!(racine.parent(), Some(Emplacement::CePC));
        assert_eq!(racine.nom(), None);
        // le parent d'un sous-dossier est la racine, avec son `\` final
        let sous = Emplacement::dossier_avec(&format!("{VOL}\\Windows"), false);
        assert_eq!(sous.parent(), Some(racine));
        assert_eq!(sous.nom(), Some("Windows"));
        // jamais un faux serveur « ? »
        assert!(!matches!(Emplacement::dossier_avec(VOL, false).parent(), Some(Emplacement::Serveur(_))));
    }

    #[test]
    fn est_racine_volume_ne_reconnait_que_la_racine() {
        assert!(est_racine_volume(VOL));
        assert!(est_racine_volume(&format!("{VOL}\\")));
        assert!(!est_racine_volume(&format!("{VOL}\\Windows")));
        assert!(!est_racine_volume("C:\\"));
        assert!(!est_racine_volume("\\\\?\\Volume{}"));
        assert!(!est_racine_volume("\\\\?\\Volume{abc"));
    }

    /// Octets de tas d'une entrée de liste : la structure, plus la capacité de ses tampons (noms, extension)
    fn octets_entree(e: &Entree) -> usize {
        std::mem::size_of::<Entree>() + e.nom.capacity() + e.nom_w.capacity() * 2 + e.ext.capacity()
    }

    /// R53 (mémoire de la fenêtre : 82,13 Mo à 10 000 éléments pour un budget de 80 Mo). Le coût fixe (~76 Mo) n'est pas ici, mais la part
    /// qui grandit avec la liste l'est : une entrée qui grossit (un champ, une chaîne en double) fait monter les 10 000 éléments du budget.
    /// Déterministe : une taille de structure et des capacités, aucun chronomètre ni lecture de la mémoire du processus.
    #[test]
    fn r53_dix_mille_entrees_restent_sous_le_budget_de_liste() {
        // Taille de la structure mesurée à 200 octets (26/11/2026) : elle ne doit pas grossir sans décision
        assert!(std::mem::size_of::<Entree>() <= 200, "Entree pèse {} octets : chaque champ ajouté coûte 10 000 fois sa taille", std::mem::size_of::<Entree>());
        let total: usize = (0..10_000u64).map(|i| octets_entree(&entree_fichier(&format!("Rapport-trimestriel-{i:05}.pdf"), i * 1024, i, false))).sum();
        // Mesuré : 3 280 000 octets (328 par entrée) avec ces noms de 29 caractères. Budget de la liste : 3,5 Mo pour 10 000 éléments, sur les 80 Mo
        // du processus entier
        eprintln!("R53 : Entree = {} octets, 10 000 entrées = {total} octets", std::mem::size_of::<Entree>());
        assert!(total <= 3_670_016, "10 000 entrées pèsent {total} octets (budget 3 670 016 octets)");
    }

    /// R53 : une entrée n'emporte pas les propriétés lues en arrière-plan (`meta`) ni le dossier parent tant qu'on ne les a pas demandés
    /// (une liste ordinaire n'en a pas besoin), et ses tampons n'ont pas de capacité en trop.
    #[test]
    fn r53_une_entree_neuve_ne_porte_ni_meta_ni_parent_ni_capacite_inutile() {
        let e = entree_fichier("photo.jpg", 10, 1, false);
        assert!(e.meta.is_none() && e.parent.is_none());
        assert_eq!(e.nom.capacity(), e.nom.len(), "le nom ne garde pas de capacité inutilisée");
        assert!(e.nom_w.capacity() <= e.nom_w.len() + 1, "le nom UTF-16 ne garde pas de capacité inutilisée");
        assert_eq!(e.ext, "JPG");
    }

    #[test]
    fn volume_avec_lettre_deja_liste_sinon_dossier_ou_sans_chemin() {
        let v = |l: &[&str]| l.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(montage_du_volume(&v(&["D:\\"])), Montage::DejaListe);
        // Lettre et dossier : la lettre a déjà été listée, pas de doublon
        assert_eq!(montage_du_volume(&v(&["C:\\mnt\\data\\", "E:\\"])), Montage::DejaListe);
        assert_eq!(montage_du_volume(&v(&["C:\\mnt\\data\\"])), Montage::Dossier("C:\\mnt\\data\\".into()));
        assert_eq!(montage_du_volume(&v(&[])), Montage::SansChemin);
        assert!(!est_racine_lettre("C:\\mnt\\"));
        assert!(est_racine_lettre("z:\\"));
    }

    #[test]
    fn volume_sans_chemin_trop_petit_ou_illisible_est_cache() {
        assert!(!volume_sans_chemin_a_montrer(true, 260 << 20), "partition EFI");
        assert!(!volume_sans_chemin_a_montrer(true, 1 << 30), "partition de récupération");
        assert!(!volume_sans_chemin_a_montrer(false, 500 << 30));
        assert!(volume_sans_chemin_a_montrer(true, 100 << 30));
    }

    #[test]
    fn disques_lus_sans_doublon_de_racine() {
        let d = lire_disques();
        assert!(!d.is_empty());
        let mut racines: Vec<String> = d.iter().filter_map(|e| if let Genre::Disque { racine, .. } = &e.genre { Some(racine.to_lowercase()) } else { None }).collect();
        let n = racines.len();
        racines.sort();
        racines.dedup();
        assert_eq!(racines.len(), n);
    }

    #[test]
    fn casse_phrase_ne_touche_que_les_noms_systeme_en_capitales() {
        assert_eq!(casse_phrase("PERSONNEL"), "Personnel");
        assert_eq!(casse_phrase("TÉLÉCHARGEMENTS"), "Téléchargements");
        assert_eq!(casse_phrase("DISQUE LOCAL (C:)"), "Disque local (C:)");
        assert_eq!(casse_phrase("NAS"), "NAS", "sigle court : inchangé");
        assert_eq!(casse_phrase("Mes photos"), "Mes photos", "nom tapé par l'auteur : inchangé");
        assert_eq!(casse_phrase("iPhone de Léa"), "iPhone de Léa");
    }

    #[test]
    fn disque_presque_plein_dit_les_go_libres_en_casse_normale() {
        let go = 1024u64 * 1024 * 1024;
        assert_eq!(etiquette_disque(true, false, 28 * go, &|_| true), "Presque plein · 28 Go libres");
        assert_eq!(etiquette_disque(true, false, 28 * go + go / 2, &|_| true), "Presque plein · 28,5 Go libres");
        // Colonne étroite : on perd d'abord les Go, puis le mot « presque »
        assert_eq!(etiquette_disque(true, false, 28 * go, &|t| t == "Presque plein"), "Presque plein");
        assert_eq!(etiquette_disque(true, false, 28 * go, &|_| false), "Plein");
        assert_eq!(etiquette_disque(false, false, 28 * go, &|_| true), "Disque");
        assert_eq!(etiquette_disque(false, true, 28 * go, &|_| true), "Partage");
    }

    #[test]
    fn etats_cloud_en_casse_normale() {
        assert_eq!(Nuage::EnLigne.libelle(), "En ligne seulement");
        assert_eq!(Nuage::Local.libelle(), "Sur ce PC");
        assert_eq!(Nuage::Epingle.libelle(), "Toujours sur ce PC");
        assert_eq!(Nuage::Aucun.libelle(), "");
    }

    #[test]
    fn carte_de_disque_du_volet_en_casse_normale() {
        let go = 1024u64 * 1024 * 1024;
        assert_eq!(libres_sur(181 * go, 476 * go), "181 Go libres sur 476 Go");
        assert_eq!(libres_sur(28 * go + go / 2, 100 * go), "28,5 Go libres sur 100 Go");
    }

    #[test]
    fn filtre_etiquette_un_a_trois() {
        assert_eq!(analyser_filtre("etiquette:2").criteres, [Critere::Etiquette(2)]);
        assert_eq!(analyser_filtre("rapport ETIQUETTE:3").etiquette(), Some(3));
        assert_eq!(analyser_filtre("rapport ETIQUETTE:3").mots, ["rapport"]);
        // Hors de 1 à 3, ou en cours de frappe : un mot, ou rien (comme les autres critères)
        assert_eq!(analyser_filtre("etiquette:4").mots, ["etiquette:4"]);
        assert!(analyser_filtre("etiquette:").est_vide());
        assert_eq!(analyser_filtre("etiquette:0").etiquette(), None);
        // `accepte` ne voit pas le chemin : il laisse passer, c'est l'appelant qui teste l'étiquette
        let f = analyser_filtre("etiquette:1");
        assert!(f.accepte(&avec("a.txt", 1, 1), 2));
    }

    const MO: u64 = 1024 * 1024;
    const JOUR: u64 = 864_000_000_000;

    fn avec(nom: &str, taille: u64, modif: u64) -> Entree {
        Entree { nom: nom.into(), nom_w: wide(nom), genre: Genre::Fichier, taille, modif, ajout: 0, ext: String::new(), cache: false, parent: None, lien: false, nuage: Nuage::Aucun, meta: None }
    }

    fn passe(filtre: &str, e: &Entree) -> bool {
        analyser_filtre(filtre).accepte(e, crate::systeme::filetime(2026, 11, 8, 12, 0))
    }

    /// N2 : la recherche en sous-dossiers comprend la phrase ; le filtre en direct reste littéral
    #[test]
    fn phrase_en_langage_simple() {
        let d = std::env::temp_dir().join(format!("sf-phrase-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("petit.pdf"), b"x").unwrap();
        std::fs::write(d.join("notes.txt"), b"x").unwrap();
        let noms: Vec<String> = rechercher(d.to_str().unwrap(), "petit pdf de la semaine", false).iter().map(|e| e.nom.to_string()).collect();
        assert_eq!(noms, ["petit.pdf"]);
        let _ = std::fs::remove_dir_all(&d);
        assert_eq!(analyser_filtre("gros pdf avant 2024").criteres, []);
    }

    #[test]
    fn la_phrase_s_ajoute_a_la_recherche_par_nom() {
        let d = std::env::temp_dir().join(format!("sf-union-{}", std::process::id()));
        std::fs::create_dir_all(d.join("Photos 2024")).unwrap();
        // 15/03/2024 et 15/06/2023, midi ou minuit UTC : loin d'un changement d'année quel que soit le fuseau
        let (mars, juin) = (1_710_460_800, 1_686_787_200);
        for (nom, secondes) in [("img.jpg", mars), ("releve mars 2024.pdf", juin), ("vieux.jpg", juin)] {
            let f = std::fs::File::create(d.join(nom)).unwrap();
            f.set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(secondes)).unwrap();
        }
        let noms = |motif: &str| rechercher(d.to_str().unwrap(), motif, false).iter().map(|e| e.nom.to_string()).collect::<Vec<_>>();
        assert_eq!(noms("photos 2024"), ["Photos 2024", "img.jpg"]);
        assert_eq!(noms("mars 2024"), ["releve mars 2024.pdf", "img.jpg"]);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn filtre_ext_mots_et_jetons_incomplets() {
        let f = analyser_filtre("Contrat ext:PDF");
        assert_eq!(f, Filtre { mots: vec!["contrat".into()], criteres: vec![Critere::Extensions(vec!["pdf".into()])] });
        assert!(passe("ext:pdf", &avec("Contrat-bail.PDF", 1, 0)));
        assert!(!passe("ext:pdf", &avec("notes.docx", 1, 0)));
        assert!(passe("ext:pdf,docx", &avec("notes.docx", 1, 0)));
        assert!(passe("*.md", &avec("PLAN.md", 1, 0)));
        // Un dossier n'a pas d'extension, un fichier caché « .pdf » non plus
        let mut dossier = avec("archives.pdf", 0, 0);
        dossier.genre = Genre::Dossier;
        assert!(!passe("ext:pdf", &dossier));
        assert!(!passe("ext:pdf", &avec(".pdf", 1, 0)));
        // Mots : sans accent ni casse, tous requis
        assert!(passe("ETE cafe", &avec("Été au Café.txt", 1, 0)));
        assert!(!passe("ete thé", &avec("Été au Café.txt", 1, 0)));
        // Jeton en cours de frappe : ignoré (`ext:`, `taille>`, `taille<`, `modif:`)
        for incomplet in ["ext:", "taille>", "taille<", "modif:", "ext: taille> modif:"] {
            assert!(analyser_filtre(incomplet).est_vide(), "{incomplet}");
            assert!(passe(incomplet, &avec("n'importe quoi", 1, 0)), "{incomplet}");
        }
        // Un jeton qui ressemble à un critère sans en être un reste un mot
        assert_eq!(analyser_filtre("taille>abc").mots, ["taille>abc"]);
        assert_eq!(analyser_filtre("modif:2026x").mots, ["modif:2026x"]);
    }

    #[test]
    fn filtre_taille_unites_et_virgule() {
        let t = |filtre: &str, taille: u64| passe(filtre, &avec("a.bin", taille, 0));
        // Mo par défaut ; strictement plus grand / plus petit
        assert!(t("taille>10", 11 * MO) && !t("taille>10", 10 * MO) && !t("taille>10", 9 * MO));
        assert!(t("taille>10mo", 11 * MO) && !t("taille>10mo", 5 * MO));
        assert!(t("taille<2go", 1024 * MO) && !t("taille<2go", 3 * 1024 * MO));
        assert!(t("TAILLE>1,5go", 2 * 1024 * MO) && !t("taille>1,5go", 1024 * MO));
        assert!(t("taille>1.5Go", 2 * 1024 * MO));
        assert!(t("taille<500ko", 100 * 1024) && !t("taille<500ko", MO));
        assert!(t("taille>1k", 2048) && t("taille<10o", 9));
        // Bornes cumulées
        assert!(t("taille>1mo taille<3mo", 2 * MO) && !t("taille>1mo taille<3mo", 4 * MO));
        // Un dossier n'a pas de taille
        let mut dossier = avec("d", 0, 0);
        dossier.genre = Genre::Dossier;
        assert!(!passe("taille<1mo", &dossier));
        // Unité inconnue : un mot, rien ne passe
        assert!(!t("taille>10xx", 99 * MO));
    }

    #[test]
    fn filtre_modif_annee_et_jours() {
        let maintenant = crate::systeme::filetime(2026, 11, 8, 12, 0);
        let de = |annee, mois, jour| avec("a.txt", 1, crate::systeme::filetime(annee, mois, jour, 14, 3));
        assert_eq!(analyser_filtre("modif:2026").criteres, [Critere::Annee(2026)]);
        assert!(passe("modif:2026", &de(2026, 3, 1)));
        assert!(!passe("modif:2026", &de(2025, 12, 31)));
        // Un à trois chiffres : les N derniers jours, comme `index.rs`
        assert_eq!(analyser_filtre("modif:7").criteres, [Critere::Jours(7)]);
        assert_eq!(analyser_filtre("modif:30j").criteres, [Critere::Jours(30)]);
        assert!(analyser_filtre("modif:20260").criteres.is_empty());
        assert!(Filtre { criteres: vec![Critere::Jours(7)], ..Filtre::default() }.accepte(&avec("a", 1, maintenant - 6 * JOUR), maintenant));
        assert!(!Filtre { criteres: vec![Critere::Jours(7)], ..Filtre::default() }.accepte(&avec("a", 1, maintenant - 8 * JOUR), maintenant));
    }

    #[test]
    fn pliage_nfd_et_ligatures() {
        assert_eq!(normaliser("e\u{301}cole"), "ecole");
        assert_eq!(normaliser("\u{c9}COLE"), "ecole");
        assert_eq!(normaliser("Œuvre"), "oeuvre");
        assert_eq!(normaliser("Æsir ß Łódź Øl"), "aesir ss lodź ol");
        assert_eq!(analyser_filtre("ecole oeuvre").mots, ["ecole", "oeuvre"]);
        assert_eq!(plages_correspondance("e\u{301}cole", "ecole"), [(0, 6)]);
        assert_eq!(plages_correspondance("Œuvre", "oeuvre"), [(0, 5)]);
    }

    #[test]
    fn plages_de_surlignage() {
        // Un mot partout où il est, accents et casse ignorés (positions en lettres)
        assert_eq!(plages_correspondance("Café café", "CAFE"), [(0, 4), (5, 9)]);
        assert_eq!(plages_correspondance("budget-2026.xlsx", "bud 26"), [(0, 3), (9, 11)]);
        // Plusieurs mots qui se chevauchent ou se touchent : une seule plage
        assert_eq!(plages_correspondance("contrat-bail.pdf", "contr trat"), [(0, 7)]);
        assert_eq!(plages_correspondance("abcd", "ab cd"), [(0, 4)]);
        // Rien à souligner
        assert!(plages_correspondance("contrat.pdf", "").is_empty());
        assert!(plages_correspondance("contrat.pdf", "zzz").is_empty());
        // Les critères ne sont pas des mots du nom : `ext:pdf` ne souligne pas « pdf »
        assert!(plages_correspondance("contrat.pdf", "ext:pdf").is_empty());
        assert!(plages_correspondance("contrat.pdf", "*.pdf taille>1mo modif:2026").is_empty());
        assert_eq!(plages_correspondance("contrat.pdf", "ext:pdf con"), [(0, 3)]);
        // Lettres, pas octets : « é » compte pour une lettre
        assert_eq!(plages_correspondance("été-plan", "plan"), [(4, 8)]);
    }

    use std::sync::Arc;

    fn fichier(nom: &str, meta: Option<Meta>) -> Entree {
        Entree { nom: nom.into(), nom_w: wide(nom), genre: Genre::Fichier, taille: 1, modif: 0, ajout: 0, ext: String::new(), cache: false, parent: None, lien: false, nuage: Nuage::Aucun, meta: meta.map(Arc::new) }
    }

    #[test]
    fn les_sections_de_nom_separent_les_autres_alphabets() {
        let s = |nom: &str| section(&fichier(nom, None), Regroupement::Nom, "");
        assert_eq!(s("été.txt").1, "E");
        assert_eq!(s("7z.exe").1, "0-9");
        assert_eq!(s("Ωmega.txt").1, "Ω");
        assert_eq!(s("привет.txt").1, "П");
        assert_ne!(s("Ωmega.txt"), s("привет.txt"));
        // Les autres alphabets passent après Z et « # » (aucun caractère alphanumérique) reste le dernier
        assert!(s("zèbre.txt") < s("Ωmega.txt") && s("Ωmega.txt") < s("---"));
        assert_eq!(s("---").1, "#");
    }

    #[test]
    fn le_tri_decroissant_garde_le_depart_par_nom_croissant() {
        // Même taille : seul le nom les sépare, et il doit rester croissant dans les deux sens (QFN8-j)
        let mut petit = fichier("a.txt", None);
        petit.taille = 1;
        let mut gros_b = fichier("b.txt", None);
        gros_b.taille = 9;
        let mut gros_c = fichier("c.txt", None);
        gros_c.taille = 9;
        let mut v = vec![petit, gros_c, gros_b];
        trier(&mut v, Colonne::Taille, false, false);
        let noms: Vec<&str> = v.iter().map(|e| e.nom.as_str()).collect();
        assert_eq!(noms, ["b.txt", "c.txt", "a.txt"]);
        trier(&mut v, Colonne::Taille, true, false);
        let noms: Vec<&str> = v.iter().map(|e| e.nom.as_str()).collect();
        assert_eq!(noms, ["a.txt", "b.txt", "c.txt"]);
    }

    #[test]
    fn adresses_spacefiles_et_alias() {
        for p in ["spacefiles", "nothingexplorer"] {
            let (e, nom) = emplacement_depuis_url(&format!("{p}://open?path=C%3A%5CUsers%5Cutilisateur")).unwrap();
            assert_eq!(e, Emplacement::dossier(r"C:\Users\utilisateur"));
            assert_eq!(nom, None);
            assert_eq!(emplacement_depuis_url(&format!("{}:search?q=ext%3Apdf+facture", p.to_uppercase())).unwrap().0, Emplacement::Globale { motif: "ext:pdf facture".into() });
            assert_eq!(emplacement_depuis_url(&format!("{p}://group?name=Projet")).unwrap().0, Emplacement::Groupe("Projet".into()));
            assert_eq!(emplacement_depuis_url(&format!("{p}://espace")).unwrap().0, Emplacement::Espace);
            assert!(emplacement_depuis_url(&format!("{p}://delete?path=C%3A%5C")).is_none());
            assert!(emplacement_depuis_url(&format!("{p}://open")).is_none());
            assert_eq!(emplacement_depuis_url(&format!(r"{p}://C:\Users\utilisateur")).unwrap().0, Emplacement::dossier(r"C:\Users\utilisateur"));
        }
        assert!(emplacement_depuis_url("spacefile://open?path=C%3A%5C").is_none());
        assert!(emplacement_depuis_url("https://exemple.org").is_none());
    }

    /// La section se lit « SANTÉ DU PC » dans l'onglet et le fil d'Ariane ; son adresse, elle, ne change pas
    #[test]
    fn la_section_sante_du_pc_dans_l_onglet_et_le_fil() {
        assert_eq!(Emplacement::Espace.titre(), "SANTÉ DU PC");
        assert_eq!(Emplacement::Espace.segments(), vec![("SANTÉ DU PC".to_string(), Emplacement::Espace)]);
        assert_eq!(crate::espace::NOM.to_uppercase(), crate::espace::NOM_CAPITALES);
        assert_eq!(emplacement_depuis_url("spacefiles://espace").unwrap().0, Emplacement::Espace);
    }

    #[test]
    fn dossiers_shell() {
        assert_eq!(Emplacement::dossier("shell:RecycleBinFolder"), Emplacement::Corbeille);
        assert!(matches!(Emplacement::dossier("shell:Startup"), Emplacement::Dossier(c) if c.ends_with(r"Start Menu\Programs\Startup")));
        assert!(dossier_shell("inconnu").is_none());
    }

    #[test]
    fn recherche_epinglee() {
        assert_eq!(Emplacement::dossier("?ext:pdf modif:7"), Emplacement::Globale { motif: "ext:pdf modif:7".into() });
        assert_eq!(nom_affiche("?ext:pdf"), "« ext:pdf »");
        assert_eq!(Emplacement::dossier(r"C:\projets"), Emplacement::Dossier(r"C:\projets".into()));
    }

    #[test]
    fn sftp_ferme_ou_ouvert_selon_le_reglage() {
        use crate::reglages::Experimentale;
        // Réglage vrai : comme avant le gel
        let e = Emplacement::dossier_avec("sftp://nico@serveur/home/nico", true);
        assert_eq!(e, Emplacement::Sftp { hote: "nico@serveur".into(), chemin: "/home/nico".into() });
        assert_eq!(e.experimentale(), Some(Experimentale::Sftp));
        // Réglage faux : plus un serveur, un chemin inerte qui reste identifié comme expérimental (refusé par `naviguer`)
        let ferme = Emplacement::dossier_avec("sftp://nico@serveur/home/nico", false);
        assert!(matches!(ferme, Emplacement::Dossier(_)), "{ferme:?}");
        assert_eq!(ferme.experimentale(), Some(Experimentale::Sftp));
        // Les chemins ordinaires et les partages SMB ne dépendent pas du réglage
        for c in [r"C:\projets", r"\\nas\Media", r"G:\Mon Drive"] {
            assert_eq!(Emplacement::dossier_avec(c, false), Emplacement::dossier_avec(c, true), "{c}");
            assert_eq!(Emplacement::dossier_avec(c, false).experimentale(), None, "{c}");
        }
        assert_eq!(Emplacement::dossier_avec(r"\\nas", false), Emplacement::Serveur("nas".into()));
    }

    #[test]
    fn webdav_reconnu_comme_experimental() {
        use crate::reglages::Experimentale;
        assert_eq!(Emplacement::dossier_avec(r"\\cloud.fr@SSL\remote.php\dav", false).experimentale(), Some(Experimentale::WebDav));
        assert_eq!(Emplacement::dossier_avec(r"\\cloud.fr@SSL", true).experimentale(), Some(Experimentale::WebDav));
        assert_eq!(Emplacement::Corbeille.experimentale(), None);
    }

    #[test]
    fn quarantaine() {
        let sec = |e: &Entree| section_origine(e).1;
        assert_eq!(sec(&fichier("a", None)), "ANALYSE EN COURS");
        assert_eq!(sec(&fichier("a", Some(Meta { origine: "exemple.org".into(), signature: "NON SIGNÉ".into(), ..Meta::default() }))), "VENU D'INTERNET");
        assert_eq!(sec(&fichier("a.exe", Some(Meta { signature: "NON SIGNÉ".into(), ..Meta::default() }))), "PROGRAMMES À VÉRIFIER");
        assert_eq!(sec(&fichier("a.exe", Some(Meta { signature: "NON VÉRIFIÉ".into(), ..Meta::default() }))), "PROGRAMMES À VÉRIFIER");
        assert_eq!(sec(&fichier("a.exe", Some(Meta { signature: "EDITEUR".into(), ..Meta::default() }))), "LE RESTE");
        assert_eq!(sec(&fichier("a.txt", Some(Meta::default()))), "LE RESTE");
        assert_eq!(Regroupement::depuis('O'), Regroupement::Origine);
    }
}
/// Message affiché quand la lecture d'un dossier échoue (code Win32). Les codes réseau (« \\serveur\partage » injoignable) ont leur
/// propre texte : « ERREUR 53 » ne disait rien à l'utilisateur (audit du 14/11).
pub(crate) fn message_code_liste(code: u32) -> String {
    match code {
        5 => "ACCÈS REFUSÉ".into(),
        2 | 3 => "DOSSIER INTROUVABLE".into(),
        21 => "LECTEUR NON PRÊT".into(),
        53 => "SERVEUR INTROUVABLE SUR LE RÉSEAU".into(),
        67 => "PARTAGE INTROUVABLE SUR LE SERVEUR".into(),
        64 | 59 | 121 | 1231 => "RÉSEAU INDISPONIBLE".into(),
        86 | 1219 | 1326 => "IDENTIFIANTS REFUSÉS PAR LE SERVEUR".into(),
        n => format!("ERREUR {n}"),
    }
}

#[cfg(test)]
mod tests_message_code {
    use super::message_code_liste;

    #[test]
    fn les_codes_reseau_ont_un_texte_clair() {
        assert_eq!(message_code_liste(53), "SERVEUR INTROUVABLE SUR LE RÉSEAU");
        assert_eq!(message_code_liste(67), "PARTAGE INTROUVABLE SUR LE SERVEUR");
        assert_eq!(message_code_liste(1326), "IDENTIFIANTS REFUSÉS PAR LE SERVEUR");
    }

    #[test]
    fn les_codes_locaux_gardent_leur_texte_et_l_inconnu_garde_son_numero() {
        assert_eq!(message_code_liste(5), "ACCÈS REFUSÉ");
        assert_eq!(message_code_liste(3), "DOSSIER INTROUVABLE");
        assert_eq!(message_code_liste(9999), "ERREUR 9999");
    }
}
