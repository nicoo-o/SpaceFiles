// Déclencheurs automatiques de la page AUTOMATIQUE (S4) : seuil de remplissage du disque, planning, inactivité. Ils ne font
// jamais que PRÉPARER un aperçu (dans un fil de fond à basse priorité), signalé « Aperçu prêt · 8 installateurs · 3,2 Go » : rien
// ne part à la Corbeille sans le clic de l'utilisateur. Seule exception, désactivée par défaut : « caches seuls », où les
// modèles de la liste blanche de NETTOYAGE effacés directement (jamais la Corbeille Windows) partent sans clic, par
// `nettoyage::supprimer`, seulement pour le seuil et le planning (jamais pour l'inactivité).
//
// Ce fichier tient la décision (`decider`, fonction pure testée sans fenêtre ni disque), les mesures du système (plein écran,
// inactivité, durée depuis le démarrage, remplissage), l'aperçu préparé (`Pret`, gardé en mémoire 30 minutes), « Tout nettoyer »
// (toutes les règles activées, un seul écran de confirmation, bilan avant / après) et la lecture du journal. La minuterie qui
// appelle `decider` (une seule, 5 minutes, détruite sans déclencheur actif) est dans `minuteries/`.

use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use windows::core::{w, PWSTR};
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, WAIT_ABANDONED, WAIT_OBJECT_0, WPARAM};
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE};
use windows::Win32::System::RemoteDesktop::{WTSFreeMemory, WTSQuerySessionInformationW, WTSSessionInfo, WTSINFOW, WTS_CURRENT_SERVER_HANDLE, WTS_CURRENT_SESSION};
use windows::Win32::System::SystemInformation::GetTickCount64;
use windows::Win32::System::Threading::{CreateMutexW, GetCurrentThread, ReleaseMutex, SetThreadPriority, WaitForSingleObject, THREAD_PRIORITY_BELOW_NORMAL};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
use windows::Win32::UI::Shell::SHQueryUserNotificationState;
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};

use super::automatique;
use super::nettoyage::{self, Categorie, Mode};
use super::regles::{self, pluriel, Apercu, BilanRegle, Candidat, Contexte, Declencheur, Params, Regle};
use crate::journal_historique::Entree;
use crate::reglages::Reglages;

/// Message posté quand un aperçu préparé par un déclencheur (ou par « Tout nettoyer ») est prêt ; `prendre_livraison` le lit
pub const WM_TOUT_PRET: u32 = WM_APP + 72;
/// Message posté quand « Tout nettoyer » a fini ; le bilan se prend avec `prendre_bilan_tout`
pub const WM_TOUT_FINI: u32 = WM_APP + 73;

/// Période de la minuterie des déclencheurs (ms) : la seule, lente, et détruite quand aucun déclencheur n'est actif
pub const PERIODE_MS: u32 = 5 * 60 * 1000;
/// Inactivité qui déclenche la préparation d'un aperçu (secondes)
pub const INACTIVITE_S: u64 = 10 * 60;
/// Délai minimal entre deux préparations automatiques du seuil ou de l'inactivité dans ce processus (secondes) : un disque qui
/// reste plein après le nettoyage ne relance pas un aperçu toutes les cinq minutes
pub const INTERVALLE_AUTO_S: u64 = 6 * 3600;
/// Durée de vie d'un aperçu préparé (secondes) : au-delà, il est recalculé plutôt que montré périmé
pub const VALIDITE_PRET_S: u64 = 30 * 60;
const JOUR_S: u64 = 86_400;
/// « Ouverture de session » : la session Windows doit avoir moins de 30 minutes (secondes)
pub const SESSION_UPTIME_S: u64 = 30 * 60;

/// Remplissages proposés (%) : ← → les parcourent
pub const SEUILS_PCT: [u32; 6] = [70, 75, 80, 85, 90, 95];

/// Libellés du planning, dans l'ordre de la valeur écrite (0 = désactivé)
pub const PLANNINGS: [&str; 4] = ["DÉSACTIVÉ", "CHAQUE SEMAINE", "CHAQUE MOIS", "À L'OUVERTURE DE SESSION"];

/// Seuil voisin dans `SEUILS_PCT` (borné aux extrémités)
pub fn seuil_pct_voisin(pct: u32, haut: bool) -> u32 {
    if haut {
        SEUILS_PCT.iter().copied().find(|&s| s > pct).unwrap_or(SEUILS_PCT[SEUILS_PCT.len() - 1])
    } else {
        SEUILS_PCT.iter().rev().copied().find(|&s| s < pct).unwrap_or(SEUILS_PCT[0])
    }
}

// ───────────────────────── Réglages ─────────────────────────

/// Réglages des déclencheurs, tels que la page les montre. Tous désactivés par défaut.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Config {
    pub seuil: bool,
    pub seuil_pct: u32,
    /// 0 désactivé, 1 semaine, 2 mois, 3 ouverture de session
    pub planning: u32,
    /// Date (secondes Unix) de la dernière préparation du planning ; 0 = jamais
    pub derniere: u64,
    pub inactivite: bool,
    pub caches_auto: bool,
}

impl Config {
    pub fn depuis(r: &Reglages) -> Self {
        Self {
            seuil: r.declencheur_seuil,
            seuil_pct: r.declencheur_seuil_pct.clamp(SEUILS_PCT[0], SEUILS_PCT[SEUILS_PCT.len() - 1]),
            planning: r.declencheur_planning.min(3),
            derniere: r.declencheur_derniere,
            inactivite: r.declencheur_inactivite,
            caches_auto: r.caches_auto,
        }
    }

    /// Écrit les réglages de la page ; la date de dernière exécution n'est jamais écrite d'ici (la page en garde une copie
    /// qui peut être périmée) mais par `marquer_planning`
    pub fn ecrire_dans(&self, r: &mut Reglages) {
        r.declencheur_seuil = self.seuil;
        r.declencheur_seuil_pct = self.seuil_pct.clamp(SEUILS_PCT[0], SEUILS_PCT[SEUILS_PCT.len() - 1]);
        r.declencheur_planning = self.planning.min(3);
        r.declencheur_inactivite = self.inactivite;
        r.caches_auto = self.caches_auto;
    }

    /// Un déclencheur au moins est actif : la minuterie n'existe que dans ce cas
    pub fn actif(&self) -> bool {
        self.seuil || self.planning != 0 || self.inactivite
    }

    /// Libellé de la ligne du planning
    pub fn planning_libelle(&self) -> &'static str {
        PLANNINGS[self.planning.min(3) as usize]
    }
}

// ───────────────────────── Décision ─────────────────────────

/// Ce que le système dit à l'instant du tick ; tout est injectable pour tester `decider` sans fenêtre
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Mesure {
    /// Secondes Unix
    pub maintenant: u64,
    /// Remplissage du lecteur système (%), `None` si illisible
    pub pct_disque: Option<u8>,
    /// Secondes depuis l'ouverture de la session Windows (heure de connexion), pas depuis le démarrage du PC
    pub session_s: u64,
    /// Secondes depuis la dernière touche ou le dernier mouvement (lue sans rien injecter)
    pub inactif_s: u64,
    pub plein_ecran: bool,
    /// Une suppression ou une application de règle tourne : un déclencheur tombant ici est ignoré
    pub occupe: bool,
    /// Un aperçu préparé attend déjà le clic
    pub pret_present: bool,
    pub preparation_en_cours: bool,
    /// Secondes depuis la dernière préparation automatique dans ce processus ; `None` si aucune
    pub depuis_derniere_auto_s: Option<u64>,
    /// « Ouverture de session » déjà servie dans ce processus
    pub session_faite: bool,
}

/// Le planning est-il échu ? Une seule exécution : la date de dernière exécution passe à maintenant, jamais de rattrapage
pub fn planning_du(c: &Config, m: &Mesure) -> bool {
    let ecoule = m.maintenant.saturating_sub(c.derniere);
    match c.planning {
        1 => ecoule >= 7 * JOUR_S,
        2 => ecoule >= 30 * JOUR_S,
        // Une fois au plus par jour, et seulement tout au début de la session Windows
        3 => !m.session_faite && m.session_s <= SESSION_UPTIME_S && ecoule >= 20 * 3600,
        _ => false,
    }
}

/// Quel déclencheur doit préparer un aperçu maintenant ? `None` : aucun. Jamais en plein écran, jamais pendant une opération
/// de fichiers, jamais si un aperçu attend déjà ou se prépare. Priorité : seuil, planning, inactivité.
pub fn decider(c: &Config, m: &Mesure) -> Option<Declencheur> {
    if !c.actif() || m.plein_ecran || m.occupe || m.pret_present || m.preparation_en_cours {
        return None;
    }
    let calme = m.depuis_derniere_auto_s.map_or(true, |s| s >= INTERVALLE_AUTO_S);
    if c.seuil && calme && m.pct_disque.is_some_and(|p| crate::eco::disque::doit_alerter(p, c.seuil_pct)) {
        return Some(Declencheur::Seuil);
    }
    if planning_du(c, m) {
        return Some(Declencheur::Planning);
    }
    if c.inactivite && calme && m.inactif_s >= INACTIVITE_S {
        return Some(Declencheur::Inactivite);
    }
    None
}

/// Les caches « sans clic » ne partent que pour le seuil et le planning : l'inactivité ne fait que préparer un aperçu
pub fn efface_les_caches(d: Declencheur) -> bool {
    matches!(d, Declencheur::Seuil | Declencheur::Planning)
}

// ───────────────────────── Mesures du système ─────────────────────────

/// Valeurs de `SHQueryUserNotificationState` qui disent « une application plein écran ou une présentation » : occupé (2),
/// application Direct3D plein écran (3), mode présentation (4), application UWP plein écran `QUNS_APP` (7)
pub fn etat_plein_ecran(code: i32) -> bool {
    matches!(code, 2..=4 | 7)
}

/// Un plein écran est-il affiché ? En cas d'échec de l'appel on suppose que oui : mieux vaut ne rien préparer que gêner.
pub fn plein_ecran_actif() -> bool {
    // SAFETY: SHQueryUserNotificationState n'a aucun paramètre et ne garde aucune référence
    match unsafe { SHQueryUserNotificationState() } {
        Ok(e) => etat_plein_ecran(e.0),
        Err(_) => true,
    }
}

/// Secondes d'inactivité depuis le tick `dernier` (32 bits, comme `LASTINPUTINFO`), à l'instant `maintenant` (tick 32 bits)
pub fn inactivite_depuis(maintenant: u32, dernier: u32) -> u64 {
    u64::from(maintenant.wrapping_sub(dernier)) / 1000
}

/// Secondes depuis la dernière entrée de l'utilisateur ; 0 si Windows ne répond pas (donc jamais « inactif » à tort)
pub fn inactivite_s() -> u64 {
    let mut li = LASTINPUTINFO { cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    // SAFETY: `li` est une variable locale dont `cbSize` est renseigné, comme l'exige l'API ; lecture seule de l'état du bureau
    let ok = unsafe { GetLastInputInfo(&mut li).as_bool() };
    // SAFETY: GetTickCount64 n'a aucun paramètre
    let tick = unsafe { GetTickCount64() };
    if ok { inactivite_depuis(tick as u32, li.dwTime) } else { 0 }
}

/// Secondes entre l'instant Unix `logon_100ns` (heure de connexion, 100 ns depuis 1601) et `maintenant` (secondes Unix)
pub fn session_depuis(logon_100ns: i64, maintenant: u64) -> Option<u64> {
    const ECART_1601_1970_S: i64 = 11_644_473_600;
    let logon = logon_100ns / 10_000_000 - ECART_1601_1970_S;
    (logon > 0).then(|| maintenant.saturating_sub(logon as u64))
}

/// Heure de connexion de la session Windows courante (100 ns depuis 1601), `None` si Windows ne la donne pas
fn heure_de_connexion() -> Option<i64> {
    let mut tampon = PWSTR::null();
    let mut octets = 0u32;
    // SAFETY: `tampon` et `octets` sont des variables locales valides ; Windows y écrit un bloc qu'il alloue
    unsafe { WTSQuerySessionInformationW(WTS_CURRENT_SERVER_HANDLE, WTS_CURRENT_SESSION, WTSSessionInfo, &mut tampon, &mut octets).ok()? };
    if tampon.is_null() {
        return None;
    }
    let lu = if octets as usize >= std::mem::size_of::<WTSINFOW>() {
        // SAFETY: pour la classe WTSSessionInfo le bloc est une structure WTSINFOW d'au moins `octets` octets (vérifié ci-dessus) ;
        // lecture non alignée par prudence, avant de rendre le bloc
        Some(unsafe { std::ptr::read_unaligned(tampon.0 as *const WTSINFOW) }.LogonTime)
    } else {
        None
    };
    // SAFETY: `tampon` vient de WTSQuerySessionInformationW et n'est plus lu après cet appel
    unsafe { WTSFreeMemory(tampon.0 as *mut _) };
    lu.filter(|t| *t > 0)
}

/// Secondes depuis l'ouverture de la session Windows ; à défaut (appel refusé), depuis le démarrage du PC, qui n'est jamais
/// plus court
pub fn session_s() -> u64 {
    if let Some(s) = heure_de_connexion().and_then(|t| session_depuis(t, maintenant_s())) {
        return s;
    }
    // SAFETY: GetTickCount64 n'a aucun paramètre
    (unsafe { GetTickCount64() }) / 1000
}

fn lecteur_systeme() -> String {
    std::env::var("SystemDrive").ok().and_then(|s| crate::eco::disque::lecteur_de(&s)).unwrap_or_else(|| "C:".into())
}

/// (total, libre) du lecteur système, en octets
pub fn espace_systeme() -> Option<(u64, u64)> {
    crate::eco::disque::espace_du_lecteur(&format!("{}\\", lecteur_systeme()))
}

/// Remplissage du lecteur système (%)
pub fn pct_systeme() -> Option<u8> {
    espace_systeme().and_then(|(t, l)| crate::eco::disque::pourcent_utilise(t, l))
}

pub fn maintenant_s() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

static PREPARATION_EN_COURS: AtomicBool = AtomicBool::new(false);
static DERNIERE_AUTO: AtomicU64 = AtomicU64::new(0);
static SESSION_FAITE: AtomicBool = AtomicBool::new(false);
static PRET: Mutex<Option<Pret>> = Mutex::new(None);

/// Les mesures prises à l'instant (fil d'interface, quelques appels système très courts)
pub fn mesurer() -> Mesure {
    let maintenant = maintenant_s();
    // Le plus récent de ce processus et du disque : un autre SpaceFiles a pu préparer depuis (délai de 6 h entre processus)
    let derniere = DERNIERE_AUTO.load(Ordering::Acquire).max(crate::reglages::declencheur_depart_relu());
    Mesure {
        maintenant,
        pct_disque: pct_systeme(),
        session_s: session_s(),
        inactif_s: inactivite_s(),
        plein_ecran: plein_ecran_actif(),
        occupe: nettoyage::suppression_en_cours() || automatique::application_en_cours() || crate::app::operations_actives() > 0,
        pret_present: pret_present(maintenant),
        preparation_en_cours: PREPARATION_EN_COURS.load(Ordering::Acquire),
        depuis_derniere_auto_s: (derniere != 0).then(|| maintenant.saturating_sub(derniere)),
        session_faite: SESSION_FAITE.load(Ordering::Acquire),
    }
}

/// Prend note qu'un déclencheur automatique vient de partir (délai de 6 h, planning) : en mémoire, et dans les réglages pour
/// que le délai tienne aussi après un redémarrage et entre deux processus. Aucun rattrapage : une seule date, maintenant.
pub fn noter_depart(d: Declencheur, maintenant: u64) {
    DERNIERE_AUTO.store(maintenant, Ordering::Release);
    if d == Declencheur::Planning {
        SESSION_FAITE.store(true, Ordering::Release);
    }
    crate::reglages::modifier(|r| {
        r.declencheur_depart = maintenant;
        if d == Declencheur::Planning {
            r.declencheur_derniere = maintenant;
        }
    });
}

/// Verrou entre processus (mutex nommé `Local\SpaceFiles.Declencheurs`) : deux SpaceFiles ne préparent ni n'effacent des caches
/// en même temps. Jamais bloquant : si un autre le tient, `essayer` rend `None` et le déclencheur passe son tour.
pub struct VerrouDeclencheurs(windows::Win32::Foundation::HANDLE);

impl VerrouDeclencheurs {
    pub fn essayer() -> Option<Self> {
        // SAFETY: nom constant terminé par zéro ; le handle rendu est à nous et fermé dans `Drop` (ou ci-dessous en cas de refus)
        let h = unsafe { CreateMutexW(None, false, w!("Local\\SpaceFiles.Declencheurs")) }.ok()?;
        // SAFETY: `h` est un handle de mutex valide ; attente de 0 ms : on ne bloque jamais
        let r = unsafe { WaitForSingleObject(h, 0) };
        if r == WAIT_OBJECT_0 || r == WAIT_ABANDONED {
            // Le mutex appartient maintenant à ce fil : `Drop` doit tourner sur le même fil (c'est le cas : le verrou vit dans le fil)
            Some(Self(h))
        } else {
            // SAFETY: `h` est valide et n'a pas été remis
            unsafe {
                let _ = CloseHandle(h);
            }
            None
        }
    }
}

impl Drop for VerrouDeclencheurs {
    fn drop(&mut self) {
        // SAFETY: le handle est valide, le mutex est tenu par ce fil (acquis dans `essayer`, jamais déplacé hors du fil)
        unsafe {
            let _ = ReleaseMutex(self.0);
            let _ = CloseHandle(self.0);
        }
    }
}

// ───────────────────────── Aperçu préparé ─────────────────────────

/// Une règle de l'aperçu préparé : ses réglages d'alors et ce qu'elle proposait
#[derive(Clone, Debug)]
pub struct Partie {
    pub regle: Regle,
    pub params: Params,
    pub apercu: Apercu,
}

impl Partie {
    /// (éléments proposés, octets) : les fichiers sauf l'exemplaire gardé d'un lot, ou les éléments de cache
    pub fn totaux(&self) -> (u64, u64) {
        if self.regle == Regle::Caches {
            self.apercu.total_caches()
        } else {
            self.apercu.candidats.iter().filter(|c| !c.garde).fold((0, 0), |(n, o), c| (n + 1, o + c.octets))
        }
    }
}

/// L'aperçu de toutes les règles activées, prêt à être confirmé
#[derive(Clone, Debug)]
pub struct Pret {
    pub declencheur: Declencheur,
    pub parties: Vec<Partie>,
    /// Règles qui n'ont pas pu être calculées (dossier de doublons absent, Téléchargements introuvable…), une phrase chacune
    pub notes: Vec<String>,
    /// Secondes Unix de la préparation
    pub quand: u64,
}

impl Pret {
    /// (éléments, octets) de tout ce que « Tout nettoyer » prendrait
    pub fn totaux(&self) -> (u64, u64) {
        self.parties.iter().map(Partie::totaux).fold((0, 0), |(n, o), (a, b)| (n + a, o + b))
    }

    pub fn est_vide(&self) -> bool {
        self.totaux().0 == 0
    }

    /// Le texte du signal : « Aperçu prêt · 8 installateurs · 3,2 Go ». Avec une seule règle non vide elle est nommée.
    pub fn resume(&self) -> String {
        let (n, o) = self.totaux();
        let non_vides: Vec<&Partie> = self.parties.iter().filter(|p| p.totaux().0 > 0).collect();
        let quoi = match non_vides.as_slice() {
            [p] => match p.regle {
                Regle::Installateurs => pluriel(n, "installateur", "installateurs"),
                Regle::Anciens => pluriel(n, "téléchargement ancien", "téléchargements anciens"),
                Regle::Doublons => pluriel(n, "doublon", "doublons"),
                Regle::Caches => pluriel(n, "élément de cache", "éléments de cache"),
            },
            _ => pluriel(n, "élément", "éléments"),
        };
        format!("Aperçu prêt · {quoi} · {}", crate::systeme::taille(o))
    }

    /// Une ligne par règle pour l'écran de confirmation : (nom, détail)
    pub fn lignes(&self) -> Vec<(String, String)> {
        self.parties
            .iter()
            .map(|p| {
                let (n, o) = p.totaux();
                let unite = if p.regle == Regle::Caches { pluriel(n, "élément", "éléments") } else { pluriel(n, "fichier", "fichiers") };
                // Les fichiers vont à la Corbeille ; les caches DIRECT s'effacent sans retour : l'écran le dit avant le clic
                let mut t = format!("{unite} · {}", crate::systeme::taille(o));
                if p.regle == Regle::Caches {
                    let direct = p.apercu.caches.iter().filter(|c| c.mode == Mode::Direct).count();
                    if direct > 0 {
                        t.push_str(&format!(" · {} en effacement direct", direct));
                    }
                }
                (p.regle.libelle().to_string(), t)
            })
            .collect()
    }

    /// Cette copie prête à appliquer : tout est coché, sauf l'exemplaire gardé d'un lot de doublons (jamais effacé) et les
    /// installateurs (règle de S3 : jamais sans cochage explicite, donc jamais par « Tout nettoyer »)
    pub fn tout_coche(&self) -> Self {
        let mut p = self.clone();
        for partie in &mut p.parties {
            let installateurs = partie.regle == Regle::Installateurs;
            for c in &mut partie.apercu.candidats {
                c.coche = !c.garde && !installateurs;
            }
        }
        p
    }

    /// Ce que montre l'écran de « Tout nettoyer » : sans la règle INSTALLATEURS, qui exige un cochage explicite (page de la règle)
    pub fn pour_tout(&self) -> Self {
        let mut p = self.clone();
        let avant = p.parties.len();
        p.parties.retain(|x| x.regle != Regle::Installateurs);
        if p.parties.len() < avant {
            p.notes.push(format!("{} : à cocher dans sa page, jamais par Tout nettoyer", Regle::Installateurs.libelle()));
        }
        p
    }

    /// Cette copie alignée sur les réglages d'aujourd'hui : les règles désactivées depuis la préparation (ou devenues sans
    /// dossier) disparaissent, les autres reprennent leurs paramètres courants
    pub fn avec_reglages(&self, params: &[Params; 4]) -> Self {
        let mut p = self.clone();
        p.parties.retain_mut(|x| {
            let Some(k) = Regle::TOUTES.iter().position(|r| *r == x.regle) else { return false };
            let courant = &params[k];
            x.params = courant.clone();
            courant.active && (x.regle != Regle::Doublons || courant.dossier.is_some())
        });
        p
    }

    /// Vrai si l'aperçu a dépassé sa durée de vie
    pub fn perime(&self, maintenant: u64) -> bool {
        maintenant.saturating_sub(self.quand) > VALIDITE_PRET_S
    }
}

/// Un aperçu préparé par un déclencheur attend-il le clic ? Un aperçu périmé est jeté.
pub fn pret_present(maintenant: u64) -> bool {
    let mut p = PRET.lock().unwrap_or_else(|e| e.into_inner());
    if p.as_ref().is_some_and(|x| x.perime(maintenant)) {
        *p = None;
    }
    p.is_some()
}

/// Copie de l'aperçu préparé qui attend le clic
pub fn pret_courant() -> Option<Pret> {
    let maintenant = maintenant_s();
    pret_present(maintenant);
    PRET.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Résumé du signal quand un aperçu attend le clic (bandeau de la page)
pub fn bandeau() -> Option<String> {
    let maintenant = maintenant_s();
    let mut p = PRET.lock().unwrap_or_else(|e| e.into_inner());
    if p.as_ref().is_some_and(|x| x.perime(maintenant)) {
        *p = None;
    }
    // Le résumé seul : la page se redessine souvent, le `Pret` (listes de fichiers) ne se copie pas pour cela
    p.as_ref().map(Pret::resume)
}

/// Jette l'aperçu préparé (nettoyage fait, ou règles changées)
pub fn vider_pret() {
    *PRET.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// Calcule l'aperçu de chaque règle activée. `refs` donne les programmes à rapprocher des installateurs. Une règle qui ne peut
/// pas se calculer est notée sans arrêter les autres ; seul l'arrêt demandé (`arret`) abandonne le tout.
pub fn preparer(
    ctx: &Contexte,
    params: &[Params; 4],
    refs: &dyn Fn(Regle) -> Vec<crate::telechargements::Reference>,
    maintenant: SystemTime,
    arret: &dyn Fn() -> bool,
    declencheur: Declencheur,
) -> Result<Pret, String> {
    let mut pret = Pret { declencheur, parties: Vec::new(), notes: Vec::new(), quand: maintenant.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs()) };
    for (k, r) in Regle::TOUTES.into_iter().enumerate() {
        let p = &params[k];
        if !p.active {
            continue;
        }
        if r == Regle::Doublons && p.dossier.is_none() {
            pret.notes.push(format!("{} : aucun dossier choisi", r.libelle()));
            continue;
        }
        match regles::apercu(r, ctx, p, &refs(r), maintenant, arret) {
            Ok(a) => pret.parties.push(Partie { regle: r, params: p.clone(), apercu: a }),
            Err(_) if arret() => return Err("Aperçu arrêté".into()),
            Err(m) => pret.notes.push(format!("{} : {m}", r.libelle())),
        }
    }
    if pret.parties.is_empty() && pret.notes.is_empty() {
        return Err("Aucune règle n'est activée · ESPACE en active une".into());
    }
    Ok(pret)
}

/// « Caches seuls » : efface sans clic les caches de la liste blanche dont le mode est DIRECT (jamais la Corbeille Windows, ni
/// ce qui va à la Corbeille), par `nettoyage::supprimer`. Ce qui reste reste dans l'aperçu. `None` si rien n'était à effacer.
pub fn caches_sans_clic(pret: &mut Pret, ctx: &Contexte, maintenant: SystemTime, d: Declencheur) -> Option<BilanRegle> {
    let partie = pret.parties.iter_mut().find(|p| p.regle == Regle::Caches)?;
    let (direct, reste): (Vec<Categorie>, Vec<Categorie>) = std::mem::take(&mut partie.apercu.caches).into_iter().partition(|c| c.mode == Mode::Direct);
    partie.apercu.caches = reste;
    if direct.is_empty() {
        return None;
    }
    // Le mode DIRECT n'envoie rien à la Corbeille : les deux autres fonctions ne servent pas ici
    let b = nettoyage::supprimer(&direct, &ctx.racines, maintenant, &|_| false, &|| false, &|| None);
    Some(BilanRegle::depuis_caches(&b, d))
}

// ───────────────────────── Fils de fond ─────────────────────────

/// Ce que la fenêtre reçoit à `WM_TOUT_PRET`
#[derive(Debug)]
pub enum Livraison {
    /// Aperçu demandé par le bouton « Tout nettoyer » : numéro de la demande et résultat
    Manuel(u64, Result<Pret, String>),
    /// Aperçu préparé par un déclencheur et gardé en mémoire : texte du signal
    Auto(String),
}

static LIVRAISON: Mutex<Option<Livraison>> = Mutex::new(None);

pub fn prendre_livraison() -> Option<Livraison> {
    LIVRAISON.lock().unwrap_or_else(|e| e.into_inner()).take()
}

fn basse_priorite() {
    // SAFETY: `SetThreadPriority` agit sur le pseudo-handle du fil courant, toujours valide
    unsafe {
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL);
    }
}

/// Corps de la préparation, sans fil ni fenêtre (testable sur un faux profil) : l'aperçu de toutes les règles activées, puis,
/// pour le seuil et le planning avec « caches seuls », l'effacement direct des caches DIRECT (jamais la Corbeille, jamais rien
/// d'autre). `reserver` / `liberer` encadrent l'exécution unique (`automatique::reserver_application`). Rend l'aperçu et le bilan
/// des caches effacés, que l'appelant journalise.
#[allow(clippy::too_many_arguments)]
pub fn executer_preparation(
    ctx: &Contexte,
    params: &[Params; 4],
    d: Declencheur,
    caches_auto: bool,
    maintenant: SystemTime,
    arret: &dyn Fn() -> bool,
    refs: &dyn Fn(Regle) -> Vec<crate::telechargements::Reference>,
    reserver: &dyn Fn() -> bool,
    liberer: &dyn Fn(),
) -> (Result<Pret, String>, Option<BilanRegle>) {
    let mut r = preparer(ctx, params, refs, maintenant, arret, d);
    let mut bilan = None;
    if let Ok(pret) = r.as_mut() {
        if caches_auto && efface_les_caches(d) && params[3].active && reserver() {
            bilan = caches_sans_clic(pret, ctx, maintenant, d);
            liberer();
        }
    }
    (r, bilan)
}

/// Prépare l'aperçu de toutes les règles activées dans un fil à basse priorité. `generation` : `Some` pour une demande de la
/// page (coupée quand la page est quittée), `None` pour un déclencheur (jamais coupé par un changement de page). Faux si une
/// préparation ou une suppression tourne déjà, ou si le fil n'a pas pu démarrer. Un déclencheur prend en plus le verrou
/// entre processus : si un autre SpaceFiles prépare, il passe son tour.
pub fn lancer_preparation(hwnd: HWND, d: Declencheur, params: [Params; 4], caches_auto: bool, generation: Option<u64>) -> bool {
    if nettoyage::suppression_en_cours() || PREPARATION_EN_COURS.swap(true, Ordering::AcqRel) {
        return false;
    }
    let h = hwnd.0 as isize;
    let demarre = std::thread::Builder::new()
        .name("declencheur-apercu".into())
        .spawn(move || {
            basse_priorite();
            // Verrou tenu pendant toute la préparation et les caches sans clic (relâché à la fin du fil)
            let verrou = if generation.is_none() { VerrouDeclencheurs::essayer() } else { None };
            let livraison = if generation.is_none() && verrou.is_none() {
                None
            } else {
                let arret = move || generation.is_some_and(|g| automatique::generation_courante() != g);
                let (r, bilan) = executer_preparation(
                    &Contexte::systeme(),
                    &params,
                    d,
                    caches_auto,
                    SystemTime::now(),
                    &arret,
                    &automatique::lire_references,
                    &automatique::reserver_application,
                    &automatique::liberer_application,
                );
                if let Some(b) = bilan {
                    regles::journaliser(&b);
                }
                let g = generation.unwrap_or(0);
                match r {
                    Ok(pret) if generation.is_some() => Some(Livraison::Manuel(g, Ok(pret))),
                    Err(m) if generation.is_some() => Some(Livraison::Manuel(g, Err(m))),
                    // Un déclencheur ne signale que ce qui vaut un clic : un aperçu vide ne dérange personne
                    Ok(pret) if !pret.est_vide() => {
                        let texte = pret.resume();
                        *PRET.lock().unwrap_or_else(|e| e.into_inner()) = Some(pret);
                        Some(Livraison::Auto(texte))
                    }
                    _ => None,
                }
            };
            drop(verrou);
            // La livraison est posée AVANT d'abaisser le drapeau : tant que `PREPARATION_EN_COURS` est levé, aucune autre
            // préparation ne démarre, donc aucune ne peut remplacer cet emplacement avant que la fenêtre l'ait repris
            let a_livrer = livraison.is_some();
            if let Some(l) = livraison {
                *LIVRAISON.lock().unwrap_or_else(|e| e.into_inner()) = Some(l);
            }
            PREPARATION_EN_COURS.store(false, Ordering::Release);
            if a_livrer {
                // SAFETY: PostMessageW est sûr depuis n'importe quel fil et échoue sans effet si la fenêtre n'existe plus
                unsafe {
                    let _ = PostMessageW(HWND(h as *mut _), WM_TOUT_PRET, WPARAM(0), LPARAM(0));
                }
            }
        })
        .is_ok();
    if !demarre {
        PREPARATION_EN_COURS.store(false, Ordering::Release);
    }
    demarre
}

// ───────────────────────── Tout nettoyer ─────────────────────────

/// Résultat de « Tout nettoyer » : le bilan de chaque règle et l'espace libre du lecteur système avant et après
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BilanTout {
    pub declencheur: Declencheur,
    pub libre_avant: Option<u64>,
    pub libre_apres: Option<u64>,
    pub regles: Vec<BilanRegle>,
}

impl BilanTout {
    pub fn supprimes(&self) -> u64 {
        self.regles.iter().map(|b| b.supprimes).sum()
    }

    pub fn octets(&self) -> u64 {
        self.regles.iter().map(|b| b.octets).sum()
    }

    /// Titre du bilan : l'espace libre avant et après, tel que Windows le mesure
    pub fn entete(&self) -> String {
        match (self.libre_avant, self.libre_apres) {
            (Some(a), Some(p)) => format!("Espace libre : avant {} · après {}", crate::systeme::taille(a), crate::systeme::taille(p)),
            _ => "Espace libre : non mesuré".into(),
        }
    }

    /// Une ligne par règle : (nom, supprimés · ignorés · refusés · taille), le motif en plus quand il y en a un.
    pub fn lignes(&self) -> Vec<(String, String)> {
        self.regles
            .iter()
            .map(|b| {
                let ignores = b.ignores() - b.refuses;
                let mut t = format!(
                    "{} · {} · {} · {}",
                    pluriel(b.supprimes, "supprimé", "supprimés"),
                    pluriel(ignores, "ignoré", "ignorés"),
                    pluriel(b.refuses, "refusé", "refusés"),
                    crate::systeme::taille(b.octets)
                );
                if let Some(m) = &b.motif {
                    t.push_str(&format!(" · {m}"));
                }
                (b.regle.libelle().to_string(), t)
            })
            .collect()
    }
}

/// Applique l'aperçu préparé, règle par règle (`regles::appliquer`, ou `nettoyage::supprimer` pour les caches). Rien ne
/// s'arrête sur une erreur : ce qui ne part pas est compté. `libre` mesure l'espace libre ; `corbeille` envoie un fichier à la
/// Corbeille (injectables : un test ne touche ni au vrai disque ni à la vraie Corbeille).
pub fn appliquer_tout(
    pret: &Pret,
    ctx: &Contexte,
    refs: &dyn Fn(Regle) -> Vec<crate::telechargements::Reference>,
    maintenant: SystemTime,
    d: Declencheur,
    libre: &dyn Fn() -> Option<u64>,
    corbeille: &dyn Fn(&Path) -> bool,
) -> BilanTout {
    let libre_avant = libre();
    let pret = pret.tout_coche();
    let mut regles_faites = Vec::new();
    for p in &pret.parties {
        let mut b = if p.regle == Regle::Caches {
            let b = nettoyage::supprimer(&p.apercu.caches, &ctx.racines, maintenant, corbeille, &|| false, &|| None);
            BilanRegle::depuis_caches(&b, d)
        } else {
            let candidats: Vec<Candidat> = p.apercu.candidats.clone();
            regles::appliquer(p.regle, ctx, &p.params, &refs(p.regle), &candidats, maintenant, corbeille)
        };
        b.declencheur = d;
        regles_faites.push(b);
    }
    BilanTout { declencheur: d, libre_avant, libre_apres: libre(), regles: regles_faites }
}

static BILAN_TOUT: Mutex<Option<BilanTout>> = Mutex::new(None);

/// Lance « Tout nettoyer » dans un fil à basse priorité (COM en STA : `IFileOperation`). Faux si une suppression ou une
/// application tourne déjà (une seule exécution à la fois) ou si le fil n'a pas pu démarrer. Chaque bilan de règle est écrit
/// au journal par le fil ; la fenêtre reçoit `WM_TOUT_FINI`.
pub fn lancer_tout(hwnd: HWND, pret: Pret) -> bool {
    let d = pret.declencheur;
    if nettoyage::suppression_en_cours() || !automatique::reserver_application() {
        return false;
    }
    let h = hwnd.0 as isize;
    let demarre = std::thread::Builder::new()
        .name("tout-nettoyer".into())
        .spawn(move || {
            let fenetre = HWND(h as *mut _);
            basse_priorite();
            // SAFETY: appelé une fois sur ce fil, avant tout usage de COM ; `CoUninitialize` ci-dessous n'est appelé que si
            // l'initialisation a réussi (appels appariés sur le même fil)
            let com = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE).is_ok() };
            let ctx = Contexte::systeme();
            let b = if com {
                appliquer_tout(&pret, &ctx, &automatique::lire_references, SystemTime::now(), d, &|| espace_systeme().map(|(_, l)| l), &|p| {
                    // SAFETY: `vers_corbeille` exige un fil où COM est initialisé (garanti : `com` est vrai) ; `fenetre` est
                    // valide ou périmée sans conséquence (le paramètre est ignoré)
                    unsafe { nettoyage::vers_corbeille(fenetre, p) }
                })
            } else {
                // Sans COM, rien ne part : chaque règle est refusée avec son motif
                let regles_refusees = pret
                    .tout_coche()
                    .parties
                    .iter()
                    .map(|p| BilanRegle::refuse_tout(p.regle, &p.apercu.candidats, "Windows n'a pas pu préparer la Corbeille · fermez puis rouvrez SpaceFiles et réessayez"))
                    .collect();
                BilanTout { declencheur: d, libre_avant: None, libre_apres: None, regles: regles_refusees }
            };
            for r in &b.regles {
                regles::journaliser(r);
            }
            *BILAN_TOUT.lock().unwrap_or_else(|e| e.into_inner()) = Some(b);
            if com {
                // SAFETY: apparié au `CoInitializeEx` réussi plus haut ; aucun objet COM ne survit à `appliquer_tout`
                unsafe { CoUninitialize() };
            }
            // SAFETY: PostMessageW est sûr depuis n'importe quel fil et échoue sans effet si la fenêtre n'existe plus
            unsafe {
                let _ = PostMessageW(fenetre, WM_TOUT_FINI, WPARAM(0), LPARAM(0));
            }
        })
        .is_ok();
    if !demarre {
        automatique::liberer_application();
    }
    demarre
}

/// Reprend le bilan de « Tout nettoyer », baisse le drapeau « en cours » et jette l'aperçu préparé (il est périmé)
pub fn prendre_bilan_tout() -> Option<BilanTout> {
    let b = BILAN_TOUT.lock().unwrap_or_else(|e| e.into_inner()).take();
    automatique::liberer_application();
    nettoyage::rearmer_fermeture();
    vider_pret();
    b
}

// ───────────────────────── Journal ─────────────────────────

/// Une ligne du journal consultable
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LigneJournal {
    pub quand: String,
    pub regle: Regle,
    pub declencheur: Declencheur,
    /// Fichiers et taille, tels que le bilan les a écrits
    pub detail: String,
}

/// Nombre d'entrées montrées par la page
pub const JOURNAL_LIGNES: usize = 20;

/// Les `n` dernières entrées de nettoyage des règles dans l'historique (plus récent d'abord). Format du libellé écrit sur disque :
/// `Nettoyage · Regle ANCIENS · SEUIL` (sans accent) ; une entrée de S3 sans déclencheur est un geste manuel.
pub fn lignes_journal(entrees: &[Entree], n: usize) -> Vec<LigneJournal> {
    entrees
        .iter()
        .filter_map(|e| {
            let mut parties = e.libelle.split(" · ");
            if parties.next()? != "Nettoyage" {
                return None;
            }
            let regle = Regle::depuis_id(parties.next()?.strip_prefix("Regle ")?)?;
            let declencheur = parties.next().and_then(Declencheur::depuis_code).unwrap_or(Declencheur::Manuel);
            Some(LigneJournal { quand: e.quand.clone(), regle, declencheur, detail: e.detail.clone() })
        })
        .take(n)
        .collect()
}

// ───────────────────────── Crochet d'essai ─────────────────────────

/// Mode essai seulement (`SPACEFILES_SANS_REGISTRE=1`) : `SPACEFILES_ESSAI_DECLENCHEUR=seuil|planning|inactivite` prépare tout de
/// suite un aperçu comme si ce déclencheur venait de tomber (captures sans attendre cinq minutes ni remplir un disque)
pub fn essai_declencheur() -> Option<Declencheur> {
    if !crate::defaut::sans_registre() {
        return None;
    }
    let v = std::env::var("SPACEFILES_ESSAI_DECLENCHEUR").ok()?;
    Declencheur::depuis_code(&v.trim().to_ascii_uppercase()).filter(|d| *d != Declencheur::Manuel)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg() -> Config {
        Config { seuil: false, seuil_pct: 90, planning: 0, derniere: 0, inactivite: false, caches_auto: false }
    }

    fn mesure() -> Mesure {
        Mesure { maintenant: 100 * JOUR_S, pct_disque: Some(50), session_s: 10 * 3600, inactif_s: 0, ..Mesure::default() }
    }

    #[test]
    fn rien_n_est_actif_par_defaut_et_aucune_minuterie_sans_declencheur() {
        let c = Config::depuis(&Reglages::default());
        assert!(!c.actif() && !c.caches_auto, "tout est désactivé par défaut");
        assert_eq!(c.seuil_pct, 90);
        let mut m = mesure();
        m.pct_disque = Some(99);
        m.inactif_s = 99_999;
        assert_eq!(decider(&c, &m), None, "sans déclencheur actif, rien ne part même disque plein et PC au repos");
        assert!(Config { seuil: true, ..cfg() }.actif() && Config { planning: 2, ..cfg() }.actif() && Config { inactivite: true, ..cfg() }.actif());
        assert!(!Config { caches_auto: true, ..cfg() }.actif(), "« caches seuls » seul ne justifie pas la minuterie");
    }

    #[test]
    fn le_seuil_se_declenche_a_partir_du_pourcentage() {
        let c = Config { seuil: true, ..cfg() };
        let mut m = mesure();
        m.pct_disque = Some(89);
        assert_eq!(decider(&c, &m), None);
        m.pct_disque = Some(90);
        assert_eq!(decider(&c, &m), Some(Declencheur::Seuil));
        m.pct_disque = None;
        assert_eq!(decider(&c, &m), None, "disque illisible : rien");
        m.pct_disque = Some(97);
        m.depuis_derniere_auto_s = Some(60);
        assert_eq!(decider(&c, &m), None, "pas de rafale : un aperçu vient d'être préparé");
        m.depuis_derniere_auto_s = Some(INTERVALLE_AUTO_S);
        assert_eq!(decider(&c, &m), Some(Declencheur::Seuil));
    }

    #[test]
    fn le_planning_ne_rattrape_jamais_en_rafale() {
        let jour = JOUR_S;
        let mut c = Config { planning: 1, derniere: 100 * jour - 6 * jour, ..cfg() };
        let mut m = mesure();
        assert_eq!(decider(&c, &m), None, "6 jours : pas encore une semaine");
        c.derniere = 100 * jour - 7 * jour;
        assert_eq!(decider(&c, &m), Some(Declencheur::Planning));
        // Plusieurs mois de retard : une seule exécution, la date repart de maintenant
        c.derniere = 0;
        assert_eq!(decider(&c, &m), Some(Declencheur::Planning));
        c.derniere = m.maintenant;
        assert_eq!(decider(&c, &m), None, "juste après l'exécution, plus rien jusqu'à la semaine suivante");
        c.planning = 2;
        c.derniere = 100 * jour - 29 * jour;
        assert_eq!(decider(&c, &m), None);
        c.derniere = 100 * jour - 30 * jour;
        assert_eq!(decider(&c, &m), Some(Declencheur::Planning));
        // Date de dernière exécution dans le futur (horloge reculée) : jamais échue
        c.derniere = m.maintenant + 10 * jour;
        assert_eq!(decider(&c, &m), None);
        // Ouverture de session : seulement au début de la session Windows, une fois
        let c3 = Config { planning: 3, derniere: 0, ..cfg() };
        m.session_s = 5 * 3600;
        assert_eq!(decider(&c3, &m), None, "le PC tourne depuis 5 h : ce n'est pas une ouverture de session");
        m.session_s = 120;
        assert_eq!(decider(&c3, &m), Some(Declencheur::Planning));
        m.session_faite = true;
        assert_eq!(decider(&c3, &m), None, "déjà servie dans ce processus");
        m.session_faite = false;
        let c3b = Config { derniere: m.maintenant - 3600, ..c3 };
        assert_eq!(decider(&c3b, &m), None, "au plus une fois par jour");
    }

    #[test]
    fn l_inactivite_attend_dix_minutes() {
        let c = Config { inactivite: true, ..cfg() };
        let mut m = mesure();
        m.inactif_s = INACTIVITE_S - 1;
        assert_eq!(decider(&c, &m), None);
        m.inactif_s = INACTIVITE_S;
        assert_eq!(decider(&c, &m), Some(Declencheur::Inactivite));
        assert!(!efface_les_caches(Declencheur::Inactivite), "l'inactivité ne fait que préparer un aperçu");
        assert!(efface_les_caches(Declencheur::Seuil) && efface_les_caches(Declencheur::Planning) && !efface_les_caches(Declencheur::Manuel));
    }

    #[test]
    fn jamais_en_plein_ecran_ni_pendant_une_operation_ni_si_un_apercu_attend() {
        let c = Config { seuil: true, planning: 1, inactivite: true, ..cfg() };
        let mut m = mesure();
        m.pct_disque = Some(99);
        m.inactif_s = 99_999;
        assert!(decider(&c, &m).is_some(), "témoin : sans obstacle, ça part");
        let obstacles: [fn(&mut Mesure); 4] = [|m| m.plein_ecran = true, |m| m.occupe = true, |m| m.pret_present = true, |m| m.preparation_en_cours = true];
        for o in obstacles {
            let mut x = m.clone();
            o(&mut x);
            assert_eq!(decider(&c, &x), None, "{x:?}");
        }
    }

    #[test]
    fn priorite_seuil_puis_planning_puis_inactivite() {
        let c = Config { seuil: true, planning: 1, inactivite: true, ..cfg() };
        let mut m = mesure();
        m.pct_disque = Some(95);
        m.inactif_s = 99_999;
        assert_eq!(decider(&c, &m), Some(Declencheur::Seuil));
        m.pct_disque = Some(10);
        assert_eq!(decider(&c, &m), Some(Declencheur::Planning));
        let c2 = Config { planning: 0, ..c };
        assert_eq!(decider(&c2, &m), Some(Declencheur::Inactivite));
    }

    #[test]
    fn les_etats_plein_ecran_et_l_inactivite_se_lisent() {
        for (code, plein) in [(1, false), (2, true), (3, true), (4, true), (5, false), (6, false), (7, true), (0, false), (8, false)] {
            assert_eq!(etat_plein_ecran(code), plein, "état {code}");
        }
        assert_eq!(inactivite_depuis(61_000, 1_000), 60);
        // Heure de connexion 2026-12-01 10:00:00 UTC en 100 ns depuis 1601 ; « maintenant » 5 minutes plus tard
        let logon = (1_796_119_200i64 + 11_644_473_600) * 10_000_000;
        assert_eq!(session_depuis(logon, 1_796_119_200 + 300), Some(300));
        assert_eq!(session_depuis(0, 1_796_119_200), None, "connexion illisible : repli sur le démarrage du PC");
        assert_eq!(Config::depuis(&Reglages { declencheur_seuil_pct: 99, ..Reglages::default() }).seuil_pct, 95, "borné à la liste proposée");
        assert_eq!(Config::depuis(&Reglages { declencheur_seuil_pct: 50, ..Reglages::default() }).seuil_pct, 70);
        assert_eq!(inactivite_depuis(500, u32::MAX - 499), 1, "le tick 32 bits repasse par zéro");
        assert_eq!(seuil_pct_voisin(90, true), 95);
        assert_eq!(seuil_pct_voisin(95, true), 95);
        assert_eq!(seuil_pct_voisin(70, false), 70);
        assert_eq!(seuil_pct_voisin(80, false), 75);
    }

    // ───────── faux profil : jamais de vraie donnée ─────────

    use std::fs;
    use std::path::PathBuf;

    struct Faux {
        base: PathBuf,
        ctx: Contexte,
    }

    impl Faux {
        fn nouveau(nom: &str) -> Self {
            let base = std::env::temp_dir().join(format!("sf-s4-{nom}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&base);
            let dl = base.join("Downloads");
            let local = base.join("AppData").join("Local");
            fs::create_dir_all(&dl).unwrap();
            fs::create_dir_all(local.join("Temp")).unwrap();
            let ctx = Contexte {
                telechargements: Some(dl),
                racines: nettoyage::Racines { profil: Some(base.clone()), temp: Some(local.join("Temp")), local: Some(local) },
                connus: Vec::new(),
                sans_corbeille: Some(|_| false),
            };
            Self { base, ctx }
        }

        fn fichier(&self, rel: &str, octets: usize, age_jours: u64) -> PathBuf {
            let p = self.base.join(rel);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(&p, vec![b'x'; octets]).unwrap();
            let t = SystemTime::now() - std::time::Duration::from_secs(age_jours * JOUR_S);
            fs::File::options().write(true).open(&p).unwrap().set_modified(t).unwrap();
            p
        }
    }

    impl Drop for Faux {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.base);
        }
    }

    fn params_tous(dossier: Option<PathBuf>) -> [Params; 4] {
        [
            Params { active: true, jours: 14, dossier: None },
            Params { active: true, jours: 60, dossier: None },
            Params { active: dossier.is_some(), jours: 0, dossier },
            Params { active: true, jours: 0, dossier: None },
        ]
    }

    /// « Maintenant » des tests : la date de création d'un fichier de test est l'instant présent (non modifiable), donc on
    /// avance l'horloge de 100 jours pour que les fichiers soient « anciens »
    fn plus_tard() -> SystemTime {
        SystemTime::now() + std::time::Duration::from_secs(100 * JOUR_S)
    }

    fn sans_refs(_: Regle) -> Vec<crate::telechargements::Reference> {
        Vec::new()
    }

    #[test]
    fn l_apercu_prepare_toutes_les_regles_activees_sans_rien_effacer() {
        let f = Faux::nouveau("apercu");
        let ancien = f.fichier("Downloads/vieux.zip", 4000, 200);
        let p = params_tous(None);
        let pret = preparer(&f.ctx, &p, &sans_refs, plus_tard(), &|| false, Declencheur::Inactivite).unwrap();
        assert!(pret.parties.iter().any(|x| x.regle == Regle::Anciens && x.totaux() == (1, 4000)), "{:?}", pret.parties.iter().map(|x| (x.regle, x.totaux())).collect::<Vec<_>>());
        assert!(pret.notes.is_empty() || pret.notes.iter().all(|n| !n.is_empty()));
        assert!(ancien.exists(), "préparer ne supprime rien");
        assert_eq!(pret.declencheur, Declencheur::Inactivite);
        assert!(pret.resume().starts_with("Aperçu prêt · 1 téléchargement ancien · "), "{}", pret.resume());
        // Aucune règle activée : rien à préparer, dit en français
        let aucune = [Params { active: false, jours: 14, dossier: None }, Params { active: false, jours: 60, dossier: None }, Params { active: false, jours: 0, dossier: None }, Params { active: false, jours: 0, dossier: None }];
        assert!(preparer(&f.ctx, &aucune, &sans_refs, SystemTime::now(), &|| false, Declencheur::Manuel).is_err());
    }

    #[test]
    fn le_resume_nomme_la_seule_regle_non_vide_sinon_compte_des_elements() {
        let c = |nom: &str| Candidat { chemin: PathBuf::from(nom), octets: 1_000_000, modifie: SystemTime::UNIX_EPOCH, raison: String::new(), lot: None, garde: false, coche: false };
        let partie = |r: Regle, n: usize| Partie { regle: r, params: Params { active: true, jours: 14, dossier: None }, apercu: Apercu { candidats: (0..n).map(|i| c(&format!("f{i}"))).collect(), ..Default::default() } };
        let mut pret = Pret { declencheur: Declencheur::Seuil, parties: vec![partie(Regle::Installateurs, 8), partie(Regle::Anciens, 0)], notes: Vec::new(), quand: 0 };
        assert!(pret.resume().starts_with("Aperçu prêt · 8 installateurs · "), "{}", pret.resume());
        pret.parties[1] = partie(Regle::Anciens, 2);
        assert!(pret.resume().starts_with("Aperçu prêt · 10 éléments · "), "{}", pret.resume());
        assert!(!pret.est_vide());
        assert!(Pret { parties: Vec::new(), ..pret.clone() }.est_vide());
        assert!(!pret.perime(VALIDITE_PRET_S) && pret.perime(VALIDITE_PRET_S + 1));
    }

    #[test]
    fn les_caches_sans_clic_n_effacent_que_le_mode_direct_et_gardent_le_reste() {
        let f = Faux::nouveau("caches");
        // Cas construit à la main : une catégorie DIRECT inconnue (ignorée par la porte, jamais effacée) et une CORBEILLE
        let cat = |id: &'static str, mode: Mode| Categorie { id, libelle: "x", risque: "", mode, octets: 10, fichiers: 1, elements: 1, illisibles: 0, anormal: false, chemins: Vec::new() };
        let mut pret = Pret {
            declencheur: Declencheur::Seuil,
            parties: vec![Partie { regle: Regle::Caches, params: Params { active: true, jours: 0, dossier: None }, apercu: Apercu { caches: vec![cat("inconnu-direct", Mode::Direct), cat("inconnu-corbeille", Mode::Corbeille)], ..Default::default() } }],
            notes: Vec::new(),
            quand: 0,
        };
        let b = caches_sans_clic(&mut pret, &f.ctx, SystemTime::now(), Declencheur::Seuil).expect("une catégorie directe a été traitée");
        assert_eq!(b.declencheur, Declencheur::Seuil);
        assert_eq!(b.regle, Regle::Caches);
        assert_eq!(b.journal().0, "Nettoyage · Regle CACHES · SEUIL");
        let restes = &pret.parties[0].apercu.caches;
        assert_eq!(restes.len(), 1, "la catégorie envoyée à la Corbeille reste proposée, jamais effacée sans clic");
        assert_eq!(restes[0].mode, Mode::Corbeille);
        assert!(caches_sans_clic(&mut pret, &f.ctx, SystemTime::now(), Declencheur::Seuil).is_none(), "plus rien de direct");
    }

    #[test]
    fn tout_nettoyer_applique_regle_par_regle_avec_bilan_avant_apres() {
        let f = Faux::nouveau("tout");
        let v1 = f.fichier("Downloads/ancien1.zip", 5000, 300);
        let v2 = f.fichier("Downloads/ancien2.zip", 7000, 400);
        let p = params_tous(None);
        let pret = preparer(&f.ctx, &p, &sans_refs, plus_tard(), &|| false, Declencheur::Manuel).unwrap();
        // Un fichier change entre l'aperçu et l'application : il est ignoré, jamais effacé
        fs::write(&v2, vec![b'y'; 7001]).unwrap();
        let libres = std::cell::Cell::new(1_000u64);
        let envoyes = std::cell::RefCell::new(Vec::new());
        let b = appliquer_tout(&pret, &f.ctx, &sans_refs, plus_tard(), Declencheur::Manuel, &|| {
            let v = libres.get();
            libres.set(v + 5000);
            Some(v)
        }, &|c| {
            envoyes.borrow_mut().push(c.to_path_buf());
            fs::remove_file(c).is_ok()
        });
        assert_eq!((b.libre_avant, b.libre_apres), (Some(1_000), Some(6_000)));
        assert!(b.entete().starts_with("Espace libre : avant "), "{}", b.entete());
        let anciens = b.regles.iter().find(|r| r.regle == Regle::Anciens).expect("bilan des anciens");
        assert_eq!(anciens.supprimes, 1, "{anciens:?}");
        assert_eq!(anciens.modifies, 1, "le fichier modifié est ignoré");
        assert!(!v1.exists() && v2.exists(), "seul l'ancien intact part");
        assert_eq!(envoyes.borrow().len(), 1);
        let l = b.lignes();
        assert!(l.iter().any(|(n, t)| n == "TÉLÉCHARGEMENTS ANCIENS" && t.starts_with("1 supprimé · 1 ignoré · 0 refusé · ")), "{l:?}");
        assert_eq!(b.supprimes(), 1);
        assert!(b.regles.iter().all(|r| r.declencheur == Declencheur::Manuel));
    }

    #[test]
    fn tout_nettoyer_refuse_si_la_regle_est_desactivee_entre_temps() {
        // Chemin réel : aperçu préparé, règle désactivée depuis, puis `avec_reglages` (ce que fait la page) avant d'appliquer
        let f = Faux::nouveau("refus");
        let v = f.fichier("Downloads/ancien.zip", 5000, 300);
        let mut p = params_tous(None);
        let pret = preparer(&f.ctx, &p, &sans_refs, plus_tard(), &|| false, Declencheur::Manuel).unwrap().pour_tout();
        assert!(pret.parties.iter().any(|x| x.regle == Regle::Anciens));
        p[1].active = false;
        let courant = pret.avec_reglages(&p);
        assert!(courant.parties.iter().all(|x| x.regle != Regle::Anciens), "la règle désactivée disparaît de l'application");
        let b = appliquer_tout(&courant, &f.ctx, &sans_refs, plus_tard(), Declencheur::Manuel, &|| None, &|c| fs::remove_file(c).is_ok());
        assert!(v.exists(), "une règle désactivée n'efface rien");
        assert!(b.regles.iter().all(|r| r.regle != Regle::Anciens));
        assert_eq!(b.entete(), "Espace libre : non mesuré");
        // Les paramètres courants remplacent ceux de l'aperçu (jours, dossier)
        p[1].active = true;
        p[1].jours = 999;
        assert_eq!(pret.avec_reglages(&p).parties.iter().find(|x| x.regle == Regle::Anciens).unwrap().params.jours, 999);
    }

    #[test]
    fn tout_nettoyer_ne_prend_jamais_les_installateurs_sans_cochage_explicite() {
        let f = Faux::nouveau("install");
        let v = f.fichier("Downloads/Setup-1.0.exe", 6000, 300);
        let c = Candidat { chemin: v.clone(), octets: 6000, modifie: SystemTime::UNIX_EPOCH, raison: "installateur".into(), lot: None, garde: false, coche: true };
        let params = Params { active: true, jours: 0, dossier: None };
        let pret = Pret {
            declencheur: Declencheur::Manuel,
            parties: vec![Partie { regle: Regle::Installateurs, params, apercu: Apercu { candidats: vec![c], ..Default::default() } }],
            notes: Vec::new(),
            quand: 0,
        };
        assert!(pret.tout_coche().parties[0].apercu.candidats.iter().all(|c| !c.coche), "jamais coché par Tout nettoyer");
        let ecran = pret.pour_tout();
        assert!(ecran.parties.is_empty() && ecran.est_vide(), "l'écran de confirmation ne les compte pas");
        assert!(ecran.notes.iter().any(|n| n.contains("INSTALLATEURS")), "{:?}", ecran.notes);
        let b = appliquer_tout(&pret, &f.ctx, &sans_refs, plus_tard(), Declencheur::Manuel, &|| None, &|c| fs::remove_file(c).is_ok());
        assert!(v.exists(), "jamais effacé par Tout nettoyer");
        assert_eq!(b.supprimes(), 0);
    }

    #[test]
    fn les_quatre_declencheurs_ne_laissent_partir_sans_clic_que_les_caches_directs() {
        // Vrai modèle de cache DIRECT (shaders DirectX, `Local\D3DSCache`) et un vieux téléchargement, sur un faux profil
        for (d, partent) in [(Declencheur::Seuil, true), (Declencheur::Planning, true), (Declencheur::Inactivite, false), (Declencheur::Manuel, false)] {
            let f = Faux::nouveau(&format!("auto-{}", d.code()));
            let vieux = f.fichier("Downloads/vieux.zip", 4000, 300);
            let cache = f.fichier("AppData/Local/D3DSCache/shader.bin", 2 * 1024 * 1024, 1);
            let p = params_tous(None);
            let reserves = std::cell::Cell::new(0);
            let (r, bilan) = executer_preparation(&f.ctx, &p, d, true, plus_tard(), &|| false, &sans_refs, &|| {
                reserves.set(reserves.get() + 1);
                true
            }, &|| {});
            let pret = r.unwrap();
            assert!(vieux.exists(), "{d:?} : un téléchargement ancien ne part jamais sans clic");
            assert!(pret.parties.iter().any(|x| x.regle == Regle::Anciens && x.totaux().0 == 1), "{d:?} : il reste proposé");
            if partent {
                assert!(!cache.exists(), "{d:?} : le cache direct part sans clic");
                let b = bilan.expect("un bilan des caches");
                assert_eq!((b.regle, b.declencheur), (Regle::Caches, d));
                assert!(b.supprimes >= 1);
                assert_eq!(reserves.get(), 1);
            } else {
                assert!(cache.exists(), "{d:?} : rien d'effacé");
                assert!(bilan.is_none() && reserves.get() == 0);
                assert!(pret.parties.iter().any(|x| x.regle == Regle::Caches && x.totaux().0 > 0), "{d:?} : le cache reste proposé");
            }
        }
        // « Caches seuls » désactivé : rien ne part, même pour le seuil
        let f = Faux::nouveau("auto-off");
        let cache = f.fichier("AppData/Local/D3DSCache/shader.bin", 2 * 1024 * 1024, 1);
        let (_, bilan) = executer_preparation(&f.ctx, &params_tous(None), Declencheur::Seuil, false, plus_tard(), &|| false, &sans_refs, &|| true, &|| {});
        assert!(bilan.is_none() && cache.exists());
        // Application déjà en cours (réservation refusée) : rien ne part non plus
        let (_, bilan) = executer_preparation(&f.ctx, &params_tous(None), Declencheur::Seuil, true, plus_tard(), &|| false, &sans_refs, &|| false, &|| {});
        assert!(bilan.is_none() && cache.exists());
    }

    #[test]
    fn l_ecran_de_confirmation_dit_que_les_caches_directs_sont_effaces_sans_retour() {
        let f = Faux::nouveau("ecran-caches");
        f.fichier("AppData/Local/D3DSCache/shader.bin", 2 * 1024 * 1024, 1);
        let pret = preparer(&f.ctx, &params_tous(None), &sans_refs, plus_tard(), &|| false, Declencheur::Manuel).unwrap();
        let l = pret.lignes();
        assert!(l.iter().any(|(n, t)| n.contains("CACHES") && t.contains("effacement direct")), "{l:?}");
    }

    #[test]
    fn le_journal_garde_vingt_entrees_avec_le_declencheur() {
        use crate::journal_historique::Etat;
        let e = |libelle: &str, detail: &str| Entree { id: 1, quand: "2026-12-01 10:00:00".into(), libelle: libelle.into(), detail: detail.into(), etat: Etat::Passe };
        let mut v = vec![e("Copie · 3 fichiers", "x"), e("Nettoyage · Regle ANCIENS · SEUIL", "4 fichiers à la Corbeille · 1,2 Go"), e("Nettoyage · Regle DOUBLONS", "ancienne entrée de S3")];
        for k in 0..30 {
            v.push(e("Nettoyage · Regle CACHES · PLANNING", &format!("{k} éléments nettoyés")));
        }
        v.push(e("Nettoyage · Regle INCONNUE · SEUIL", "ignorée"));
        let l = lignes_journal(&v, JOURNAL_LIGNES);
        assert_eq!(l.len(), 20);
        assert_eq!((l[0].regle, l[0].declencheur), (Regle::Anciens, Declencheur::Seuil));
        assert_eq!(l[0].detail, "4 fichiers à la Corbeille · 1,2 Go");
        assert_eq!((l[1].regle, l[1].declencheur), (Regle::Doublons, Declencheur::Manuel), "sans code : un geste manuel");
        assert_eq!(l[2].declencheur, Declencheur::Planning);
        assert!(lignes_journal(&v[..1], 20).is_empty(), "les autres entrées du journal ne sont pas des nettoyages");
        for d in [Declencheur::Manuel, Declencheur::Seuil, Declencheur::Planning, Declencheur::Inactivite] {
            assert!(d.code().is_ascii(), "valeur écrite sur disque : sans accent");
            assert_eq!(Declencheur::depuis_code(d.code()), Some(d));
        }
    }
}
