// E12–E15 (lectures seulement) : le rapport « où est passé mon espace ». Il compare ce que le disque dit utiliser à ce que
// l'analyse a compté, puis chiffre ce qui explique l'écart ou pèse lourd : hibernation, fichier d'échange, points de
// restauration et magasin de composants (chiffres de `admin`, s'ils ont été lus), caches de développement (cargo, npm,
// gradle…), disques virtuels `.vhdx` (Docker, WSL) et caches de navigateurs.
// RIEN n'est supprimé, compacté ni purgé ici : le rapport nomme, mesure et dit quoi faire ; les actions destructrices
// (prune Docker, compactage d'un `.vhdx`, vidage de caches) restent à la main de l'auteur, hors de ce module.
// Les tailles de dossiers viennent de l'index (jamais un parcours du disque) : un dossier non indexé est « non mesuré ».
// Le rapport se fabrique dans un fil de fond ; la fenêtre le reçoit par `WM_RAPPORT` et l'écrit dans le dossier des exports.

use super::admin::{Issue, Mesures};
use std::sync::Mutex;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};

/// La fenêtre reçoit ce message quand un fil de fond a fini (`prendre()` livre le résultat)
pub const WM_RAPPORT: u32 = WM_APP + 65;

/// Ce qu'un fil de fond livre à la fenêtre
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Livraison {
    /// Rapport fabriqué : le texte complet et la ligne de résumé pour le sous-titre
    Rapport { texte: String, resume: String },
    /// Issue du lancement élevé (touche M) ; le rapport suivant utilisera ces chiffres
    Admin(Issue),
    /// Bilan d'un outil de la page OUTILS, déjà mis en phrase
    Outil(String),
    /// Message de la barre d'état (`erreur` : en rouge), pour un fil de fond qui n'a rien à voir avec la page ESPACE
    /// (rapport de support)
    Annonce { texte: String, erreur: bool },
    /// Comparaison de deux fichiers texte finie (ZR-01) : le `.diff` est écrit, la fenêtre l'ouvre dans l'aperçu
    Comparaison { dossier: String, fichier: String },
}

/// File des livraisons : deux fils (rapport, lecture élevée) peuvent finir à peu près ensemble, aucune ne doit se perdre
static LIVRAISON: Mutex<std::collections::VecDeque<Livraison>> = Mutex::new(std::collections::VecDeque::new());
/// Vrai tant qu une lecture élevée est en cours (pas deux invites UAC ni deux processus qui écrivent en même temps)
pub(super) static ADMIN_EN_COURS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// Dernières mesures lues par le processus élevé, gardées pour les rapports suivants de cette session
static MESURES: Mutex<Option<Mesures>> = Mutex::new(None);

pub fn prendre() -> Option<Livraison> {
    LIVRAISON.lock().unwrap_or_else(|e| e.into_inner()).pop_front()
}

pub fn retenir(m: Mesures) {
    *MESURES.lock().unwrap_or_else(|e| e.into_inner()) = Some(m);
}

pub(crate) fn livrer(hwnd: isize, l: Livraison) {
    LIVRAISON.lock().unwrap_or_else(|e| e.into_inner()).push_back(l);
    // SAFETY : PostMessageW est appelable depuis n'importe quel fil ; si la fenêtre a disparu, l'appel échoue sans effet.
    unsafe {
        let _ = PostMessageW(HWND(hwnd as *mut _), WM_RAPPORT, WPARAM(0), LPARAM(0));
    }
}

/// Une ligne du rapport : un libellé, une taille (`None` = non mesuré) et le conseil quand il y en a un
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Poste {
    pub libelle: String,
    pub octets: Option<u64>,
    pub conseil: &'static str,
}

/// Écart entre l'utilisé du lecteur et ce que l'analyse a compté (jamais négatif ; `None` si l'un des deux manque)
pub fn ecart(utilise: Option<u64>, analyse: Option<u64>) -> Option<u64> {
    Some(utilise?.saturating_sub(analyse?))
}

/// Caches de développement : (libellé, variable d'environnement, sous-chemin). Lecture seule.
const CACHES_DEV: &[(&str, &str, &str)] = &[
    ("Registre cargo", "USERPROFILE", ".cargo\\registry"),
    ("Dépôts git de cargo", "USERPROFILE", ".cargo\\git"),
    ("Chaînes d'outils Rust (rustup)", "USERPROFILE", ".rustup"),
    ("Cache gradle", "USERPROFILE", ".gradle"),
    ("Dépôt Maven", "USERPROFILE", ".m2\\repository"),
    ("Paquets NuGet", "USERPROFILE", ".nuget\\packages"),
    ("Cache npm", "LOCALAPPDATA", "npm-cache"),
    ("Cache pip", "LOCALAPPDATA", "pip\\Cache"),
];

const CACHES_NAVIGATEURS: &[(&str, &str, &str)] = &[
    ("Cache de Chrome", "LOCALAPPDATA", "Google\\Chrome\\User Data\\Default\\Cache"),
    ("Cache d'Edge", "LOCALAPPDATA", "Microsoft\\Edge\\User Data\\Default\\Cache"),
    ("Profils Firefox (dont cache)", "LOCALAPPDATA", "Mozilla\\Firefox\\Profiles"),
];

const DISQUES_VIRTUELS: &[(&str, &str, &str)] = &[
    ("Docker (données)", "LOCALAPPDATA", "Docker\\wsl\\disk\\docker_data.vhdx"),
    ("Docker (ancien emplacement)", "LOCALAPPDATA", "Docker\\wsl\\data\\ext4.vhdx"),
];

fn chemin_de(var: &str, sous: &str) -> Option<String> {
    let base = std::env::var(var).ok()?;
    Some(format!("{}\\{}", base.trim_end_matches('\\'), sous))
}

fn taille_dossier(var: &str, sous: &str) -> Option<u64> {
    crate::index::taille_dossier(&chemin_de(var, sous)?)
}

fn taille_fichier(chemin: impl AsRef<std::path::Path>) -> Option<u64> {
    std::fs::metadata(chemin).ok().filter(|m| m.is_file()).map(|m| m.len())
}

/// Distributions WSL : `%LOCALAPPDATA%\Packages\*\LocalState\ext4.vhdx` (lecture du dossier, une `metadata` par paquet)
fn disques_wsl() -> Vec<Poste> {
    let Some(dossier) = chemin_de("LOCALAPPDATA", "Packages") else { return Vec::new() };
    let Ok(lecture) = std::fs::read_dir(dossier) else { return Vec::new() };
    let mut v = Vec::new();
    for e in lecture.flatten() {
        let f = e.path().join("LocalState").join("ext4.vhdx");
        if let Some(t) = taille_fichier(&f) {
            let nom = e.file_name().to_string_lossy().split('_').next().unwrap_or("WSL").to_string();
            v.push(Poste { libelle: format!("WSL : {nom}"), octets: Some(t), conseil: "Un .vhdx ne rétrécit pas seul : compactage possible (Optimize-VHD ou diskpart), à lancer à la main" });
        }
    }
    v
}

/// Les postes mesurés (fil de fond). `admin` : ce que le processus élevé a lu, s'il a tourné.
pub fn mesurer_postes(admin: Option<&Mesures>) -> Vec<Poste> {
    let lecteur = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into());
    let mut v = Vec::new();
    let hiber = admin.and_then(|m| m.hibernation).or_else(|| taille_fichier(&format!("{lecteur}\\hiberfil.sys")));
    v.push(Poste { libelle: "Hibernation (hiberfil.sys)".into(), octets: hiber, conseil: "Réductible ou supprimable par `powercfg /h /type reduced` ou `/h off` (perd le démarrage rapide ou l'hibernation) : à décider" });
    v.push(Poste { libelle: "Fichier d'échange (pagefile.sys)".into(), octets: taille_fichier(&format!("{lecteur}\\pagefile.sys")), conseil: "Géré par Windows ; à ne réduire que par les réglages système" });
    v.push(Poste { libelle: "Fichier d'échange des applis (swapfile.sys)".into(), octets: taille_fichier(&format!("{lecteur}\\swapfile.sys")), conseil: "Géré par Windows" });
    v.push(Poste { libelle: "Points de restauration".into(), octets: admin.and_then(|m| m.restauration), conseil: "Réductible dans Protection du système ; non mesuré sans l'administrateur (touche M)" });
    v.push(Poste { libelle: "Magasin de composants Windows (WinSxS)".into(), octets: admin.and_then(|m| m.composants), conseil: "`DISM /Online /Cleanup-Image /StartComponentCleanup` le réduit sans casser Windows ; jamais de suppression à la main" });
    for (l, var, sous) in CACHES_DEV {
        v.push(Poste { libelle: (*l).into(), octets: taille_dossier(var, sous), conseil: "Se reconstitue au prochain téléchargement" });
    }
    for (l, var, sous) in DISQUES_VIRTUELS {
        if let Some(c) = chemin_de(var, sous) {
            if let Some(t) = taille_fichier(&c) {
                v.push(Poste { libelle: (*l).into(), octets: Some(t), conseil: "Un .vhdx ne rétrécit pas seul : `docker system prune` puis compactage, à lancer à la main" });
            }
        }
    }
    v.extend(disques_wsl());
    for (l, var, sous) in CACHES_NAVIGATEURS {
        v.push(Poste { libelle: (*l).into(), octets: taille_dossier(var, sous), conseil: "Vidable depuis le navigateur ; ne touche ni mots de passe ni favoris" });
    }
    v
}

fn t(o: Option<u64>) -> String {
    o.map_or("non mesuré".to_string(), crate::systeme::taille)
}

/// Le texte du rapport (partie pure : testée sans disque). `utilise` : octets utilisés sur le lecteur système ;
/// `analyse` : octets que l'analyse y a comptés.
pub fn formater(lecteur: &str, utilise: Option<u64>, analyse: Option<u64>, postes: &[Poste]) -> String {
    let mut s = String::new();
    s.push_str(&format!("SpaceFiles : où est passé l'espace de {lecteur}\n\n"));
    s.push_str(&format!("Utilisé d'après Windows : {}\n", t(utilise)));
    s.push_str(&format!("Compté par l'analyse    : {}\n", t(analyse)));
    s.push_str(&format!("Écart non expliqué      : {}\n", t(ecart(utilise, analyse))));
    s.push_str("\nPostes qui pèsent (lecture seule, rien n'est supprimé) :\n");
    let mut tries: Vec<&Poste> = postes.iter().collect();
    crate::tri::trier_par(&mut tries, |a, b| b.octets.unwrap_or(0).cmp(&a.octets.unwrap_or(0)).then_with(|| a.libelle.cmp(&b.libelle)));
    for p in tries {
        s.push_str(&format!("- {} : {}\n    {}\n", p.libelle, t(p.octets), p.conseil));
    }
    s.push_str("\nUn poste « non mesuré » n'est pas à 0 : il n'a pas pu être lu (dossier absent, non indexé, ou administrateur non demandé).\n");
    s
}

/// Ligne de résumé : le plus gros poste mesuré
pub fn resume(postes: &[Poste]) -> String {
    match postes.iter().filter_map(|p| p.octets.map(|o| (o, &p.libelle))).max_by_key(|(o, _)| *o) {
        Some((o, nom)) => format!("Plus gros poste : {nom}, {}", crate::systeme::taille(o)),
        None => "Aucun poste mesuré".into(),
    }
}

/// Lance la fabrication du rapport (fil de fond). `analyse` : total compté de l'arbre de la page ANALYSE, s'il existe.
pub fn lancer_rapport(hwnd: HWND, analyse: Option<u64>) {
    let h = hwnd.0 as isize;
    let _ = std::thread::Builder::new().name("rapport".into()).spawn(move || {
        let admin = *MESURES.lock().unwrap_or_else(|e| e.into_inner());
        let lecteur = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into());
        let utilise = crate::eco::disque::espace_du_lecteur(&format!("{lecteur}\\")).map(|(total, libre)| total.saturating_sub(libre));
        let postes = mesurer_postes(admin.as_ref());
        livrer(h, Livraison::Rapport { texte: formater(&lecteur, utilise, analyse, &postes), resume: resume(&postes) });
    });
}

/// Lance la lecture élevée (fil de fond, UAC à l'écran) ; la fenêtre reçoit `WM_RAPPORT` avec l'issue
pub fn lancer_admin(hwnd: HWND) {
    use std::sync::atomic::Ordering;
    let h = hwnd.0 as isize;
    if ADMIN_EN_COURS.swap(true, Ordering::AcqRel) {
        livrer(h, Livraison::Admin(Issue::Echec("une lecture est déjà en cours".into())));
        return;
    }
    let parti = std::thread::Builder::new().name("admin".into()).spawn(move || {
        let issue = super::admin::lancer_eleve(super::admin::Admin::LectureSysteme, h);
        super::admin::liberer_drapeau_admin();
        if let Issue::Fait(m) = &issue {
            retenir(*m);
        }
        livrer(h, Livraison::Admin(issue));
    });
    if parti.is_err() {
        ADMIN_EN_COURS.store(false, Ordering::Release);
    }
}

/// « ACTIVER / DÉSACTIVER LES RAPPORTS DE PLANTAGE » : écrit la clé WER dans HKLM par le processus élevé (fil de fond, UAC à l'écran).
/// Le bilan arrive par `WM_RAPPORT` comme celui d'un outil. En mode essai (`SPACEFILES_SANS_REGISTRE`), rien n'est lancé.
pub fn lancer_rapports_plantage(hwnd: HWND, activer: bool) {
    use super::admin::Admin;
    use std::sync::atomic::Ordering;
    let h = hwnd.0 as isize;
    if crate::defaut::sans_registre() {
        livrer(h, Livraison::Annonce { texte: "RAPPORTS DE PLANTAGE : MODE ESSAI, REGISTRE NON TOUCHE".into(), erreur: false });
        return;
    }
    if ADMIN_EN_COURS.swap(true, Ordering::AcqRel) {
        livrer(h, Livraison::Annonce { texte: "UN AUTRE OUTIL EST DÉJÀ EN COURS".into(), erreur: true });
        return;
    }
    let parti = std::thread::Builder::new().name("plantages".into()).spawn(move || {
        let issue = super::admin::lancer_eleve(if activer { Admin::ActiverRapportsPlantage } else { Admin::DesactiverRapportsPlantage }, h);
        super::admin::liberer_drapeau_admin();
        // QC7-02 : la phrase va en barre d'état (la commande vient souvent de la palette, la page OUTILS n'est alors pas
        // affichée) ; un refus de l'UAC ou un échec du registre y apparaît donc en erreur
        let erreur = !matches!(issue, super::admin::Issue::Fait(_));
        livrer(h, Livraison::Annonce { texte: crate::plantages::bilan(activer, &issue), erreur });
    });
    if parti.is_err() {
        ADMIN_EN_COURS.store(false, Ordering::Release);
        livrer(h, Livraison::Annonce { texte: "LE FIL DE L'OUTIL N'A PAS PU DÉMARRER".into(), erreur: true });
    }
}

/// Le bilan d'un outil élevé, en une phrase. `avant` / `apres` : taille mesurée par nous (compactage), sinon `None`.
pub fn bilan_outil(o: super::outils::Outil, issue: &Issue, avant: Option<u64>, apres: Option<u64>) -> String {
    use super::outils::Outil;
    let nom = o.libelle();
    match issue {
        Issue::Refuse => format!("{nom} : demande Windows refusée, rien n'a été fait"),
        Issue::Echec(m) => format!("{nom} : échec ({m})"),
        Issue::Fait(m) => match o {
            Outil::Composants => format!("Composants Windows nettoyés · magasin réel : {}", t(m.composants)),
            Outil::Restauration => format!("Points de restauration réduits · utilisé : {}", t(m.restauration)),
            Outil::Vhdx => match (avant, apres) {
                (Some(a), Some(b)) if b <= a => format!("Disques virtuels compactés · {} rendus ({} → {})", crate::systeme::taille(a - b), crate::systeme::taille(a), crate::systeme::taille(b)),
                _ => "Disques virtuels compactés · taille non comparable".to_string(),
            },
            Outil::Docker => format!("{nom} : fait"),
        },
    }
}

/// Garde les chiffres que l'outil a relus (sans effacer ceux des autres lectures) pour les rapports suivants
fn fusionner(m: &Mesures) {
    let mut g = MESURES.lock().unwrap_or_else(|e| e.into_inner());
    let mut cur = g.unwrap_or_default();
    cur.restauration = m.restauration.or(cur.restauration);
    cur.composants = m.composants.or(cur.composants);
    *g = Some(cur);
}

/// Lance un outil de la page OUTILS (fil de fond) ; la fenêtre reçoit `WM_RAPPORT` avec le bilan. Un seul à la fois.
pub fn lancer_outil(hwnd: HWND, o: super::outils::Outil) {
    use super::admin::{lancer_eleve, Admin};
    use super::outils::{candidats_vhdx, dossier_local, purger_docker, taille_totale, Outil};
    use std::sync::atomic::Ordering;
    let h = hwnd.0 as isize;
    if ADMIN_EN_COURS.swap(true, Ordering::AcqRel) {
        livrer(h, Livraison::Outil("Un autre outil est déjà en cours".into()));
        return;
    }
    let parti = std::thread::Builder::new().name("outil".into()).spawn(move || {
        let bilan = match o {
            Outil::Docker => purger_docker(),
            Outil::Composants | Outil::Restauration => {
                let issue = lancer_eleve(if o == Outil::Composants { Admin::NettoyageComposants } else { Admin::ReductionRestauration }, h);
                if let Issue::Fait(m) = &issue {
                    fusionner(m);
                }
                bilan_outil(o, &issue, None, None)
            }
            Outil::Vhdx => {
                let fichiers = dossier_local().map(|d| candidats_vhdx(&d)).unwrap_or_default();
                let avant = taille_totale(&fichiers);
                let issue = lancer_eleve(Admin::CompactageVhdx, h);
                let apres = taille_totale(&fichiers);
                bilan_outil(o, &issue, Some(avant), Some(apres))
            }
        };
        super::admin::liberer_drapeau_admin();
        livrer(h, Livraison::Outil(bilan));
    });
    if parti.is_err() {
        ADMIN_EN_COURS.store(false, Ordering::Release);
        livrer(h, Livraison::Outil("Le fil de l'outil n'a pas pu démarrer".into()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(l: &str, o: Option<u64>) -> Poste {
        Poste { libelle: l.into(), octets: o, conseil: "conseil" }
    }

    #[test]
    fn l_ecart_ne_descend_jamais_sous_zero() {
        assert_eq!(ecart(Some(100), Some(60)), Some(40));
        assert_eq!(ecart(Some(60), Some(100)), Some(0));
        assert_eq!(ecart(None, Some(1)), None);
        assert_eq!(ecart(Some(1), None), None);
    }

    #[test]
    fn le_rapport_trie_et_dit_non_mesure_sans_inventer_zero() {
        let r = formater("C:", Some(1000), None, &[p("petit", Some(5)), p("gros", Some(900)), p("inconnu", None)]);
        let (g, pt, i) = (r.find("- gros").unwrap(), r.find("- petit").unwrap(), r.find("- inconnu").unwrap());
        assert!(g < pt && pt < i, "du plus gros au plus petit, le non mesuré en dernier");
        assert!(r.contains("Compté par l'analyse    : non mesuré"));
        assert!(r.contains("Écart non expliqué      : non mesuré"));
        assert!(r.contains("- inconnu : non mesuré"));
        assert!(!r.contains("- inconnu : 0"));
    }

    #[test]
    fn le_resume_nomme_le_plus_gros_poste() {
        assert_eq!(resume(&[]), "Aucun poste mesuré");
        assert_eq!(resume(&[p("a", None)]), "Aucun poste mesuré");
        assert!(resume(&[p("a", Some(1)), p("b", Some(9))]).contains("b"));
    }

    #[test]
    fn les_postes_admin_viennent_du_processus_eleve_seulement() {
        let sans = mesurer_postes(None);
        let rest = sans.iter().find(|x| x.libelle == "Points de restauration").unwrap();
        assert_eq!(rest.octets, None, "sans administrateur : non mesuré");
        let m = Mesures { hibernation: Some(1), restauration: Some(2), composants: Some(3) };
        let avec = mesurer_postes(Some(&m));
        assert_eq!(avec.iter().find(|x| x.libelle == "Points de restauration").unwrap().octets, Some(2));
        assert_eq!(avec.iter().find(|x| x.libelle.starts_with("Magasin de composants")).unwrap().octets, Some(3));
        assert_eq!(avec.iter().find(|x| x.libelle.starts_with("Hibernation")).unwrap().octets, Some(1));
    }

    #[test]
    fn le_bilan_d_un_outil_dit_le_refus_l_echec_et_le_gain() {
        use super::super::outils::Outil;
        assert!(bilan_outil(Outil::Vhdx, &Issue::Refuse, None, None).contains("refusée"));
        assert!(bilan_outil(Outil::Composants, &Issue::Echec("code 4".into()), None, None).contains("échec (code 4)"));
        let fait = Issue::Fait(Mesures::default());
        let b = bilan_outil(Outil::Vhdx, &fait, Some(3 << 30), Some(1 << 30));
        assert!(b.contains("rendus"), "{b}");
        assert!(bilan_outil(Outil::Vhdx, &fait, Some(1), Some(2)).contains("non comparable"), "un disque qui grossit n'est pas un gain");
        assert!(bilan_outil(Outil::Composants, &Issue::Fait(Mesures { composants: Some(5 << 30), ..Default::default() }), None, None).contains("magasin réel"));
    }
}
