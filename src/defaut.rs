// SpaceFiles comme explorateur par défaut : Win+E, double-clic sur un dossier, « Ouvrir le dossier »
// des autres applications. Uniquement dans HKEY_CURRENT_USER (pas besoin d'être administrateur),
// réversible en un clic : on ajoute notre commande et on la rend « par défaut », sans toucher à celles de Windows.

use windows::core::{HSTRING, PCWSTR};
use windows::Win32::Foundation::{ERROR_MORE_DATA, ERROR_SUCCESS, WIN32_ERROR};
use windows::Win32::System::Registry::*;
use windows::Win32::UI::Shell::{SHChangeNotify, SHCNE_ASSOCCHANGED, SHCNF_IDLIST};

const VERBE: &str = "SpaceFiles";
const LIBELLE_VERBE: &str = "Ouvrir dans SpaceFiles";
/// Nom des mêmes entrées avant le renommage : reprises puis retirées par `migrer_anciennes_entrees`
const VERBE_ANCIEN: &str = "NothingExplorer";
/// Nom de l'exe d'avant : une ancienne entrée n'est retirée que si sa commande lance cet exe
const EXE_ANCIEN: &str = "nothing-explorer.exe";
/// Dossiers ordinaires, disques, et tous les dossiers du Shell
const CLASSES: [&str; 3] = ["Folder", "Directory", "Drive"];
/// Essai précédent pour Win+E (objet « Explorateur de fichiers » copié dans HKCU), retiré s'il est de nous
const ANCIEN_WIN_E: &str = r"Software\Classes\CLSID\{52205fd8-5dfb-447d-801a-d0b52f2e83e1}";

/// `SPACEFILES_SANS_REGISTRE=1` : ni lecture ni écriture des entrées de SpaceFiles dans le registre. Sert aux
/// lancements d'essai (tools/, vérifications) pour ne jamais toucher au vrai HKCU de l'utilisateur.
fn sans_registre_depuis(valeur: Option<&std::ffi::OsStr>) -> bool {
    valeur.is_some_and(|v| v == "1")
}

pub(crate) fn sans_registre() -> bool {
    sans_registre_depuis(std::env::var_os("SPACEFILES_SANS_REGISTRE").as_deref())
}

fn ecrire_valeur(cle: &str, nom: &str, valeur: &str) -> bool {
    if sans_registre() {
        return false;
    }
    // SAFETY : `h` est une clé ouverte par `RegCreateKeyExW` et fermée sur tous les chemins (échec de création : rien à fermer ;
    // sinon `RegCloseKey` après l'écriture). `octets` couvre exactement `w.len() * 2` octets du `Vec<u16>` `w`, vivant jusqu'à la
    // fin du bloc, zéro final compris (REG_SZ l'exige) ; un `u16` se relit en octets sans contrainte d'alignement.
    unsafe {
        let mut h = HKEY::default();
        if RegCreateKeyExW(HKEY_CURRENT_USER, &HSTRING::from(cle), 0, None, REG_OPTION_NON_VOLATILE, KEY_WRITE, None, &mut h, None) != ERROR_SUCCESS {
            return false;
        }
        let w: Vec<u16> = valeur.encode_utf16().chain(std::iter::once(0)).collect();
        let octets = std::slice::from_raw_parts(w.as_ptr() as *const u8, w.len() * 2);
        let ok = RegSetValueExW(h, &HSTRING::from(nom), 0, REG_SZ, Some(octets)) == ERROR_SUCCESS;
        let _ = RegCloseKey(h);
        ok
    }
}

/// Valeur par défaut d'une clé (créée au besoin)
fn ecrire(cle: &str, valeur: &str) -> bool {
    ecrire_valeur(cle, "", valeur)
}

/// Valeur d'une clé de HKEY_CURRENT_USER ("" : la valeur par défaut)
pub fn lire_valeur(cle: &str, nom: &str) -> Option<String> {
    let (cle, nom) = (HSTRING::from(cle), HSTRING::from(nom));
    lire_avec_retaille(|buf, taille| unsafe {
        // SAFETY : `buf` est un tampon vivant de `*taille` octets ; `RegGetValueW` n'écrit pas au-delà et met `taille` à jour
        RegGetValueW(HKEY_CURRENT_USER, &cle, &nom, RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr() as *mut _), Some(taille))
    })
}

/// QIN-05 : une commande de verbe ou une valeur Run de plus de 512 caractères (chemin d'installation très long) était lue
/// comme absente. `lire` remplit le tampon et rend en `taille` les octets nécessaires ; sur `ERROR_MORE_DATA` on
/// redemande avec cette taille (deux fois au plus : la valeur peut grandir entre deux appels).
fn lire_avec_retaille(mut lire: impl FnMut(&mut [u16], &mut u32) -> WIN32_ERROR) -> Option<String> {
    let mut buf = vec![0u16; 512];
    for _ in 0..3 {
        let mut taille = (buf.len() * 2) as u32;
        let r = lire(&mut buf, &mut taille);
        if r == ERROR_MORE_DATA {
            // Taille annoncée en octets ; une unité de plus pour le zéro final, au cas où le registre ne l'aurait pas compté
            buf = vec![0u16; (taille as usize).div_ceil(2) + 1];
            continue;
        }
        if r != ERROR_SUCCESS {
            return None;
        }
        let n = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        return Some(String::from_utf16_lossy(&buf[..n]));
    }
    None
}

/// Lecture d'une entrée de SpaceFiles (verbes, Run) : soumise à `SPACEFILES_SANS_REGISTRE`, contrairement à
/// `lire_valeur`, qui sert aussi à lire un réglage système
fn lire_nos(cle: &str, nom: &str) -> Option<String> {
    if sans_registre() {
        return None;
    }
    lire_valeur(cle, nom)
}

fn lire(cle: &str) -> Option<String> {
    lire_nos(cle, "")
}

fn supprimer_valeur(cle: &str, nom: &str) {
    if sans_registre() {
        return;
    }
    unsafe {
        let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, &HSTRING::from(cle), &HSTRING::from(nom));
    }
}

fn supprimer_arbre(cle: &str) {
    if sans_registre() {
        return;
    }
    unsafe {
        let _ = RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(cle));
    }
}

// ── Win+E : résident lancé avec la session (clé Run de HKCU), voir raccourci.rs ──

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const RESIDENT: &str = "SpaceFilesWinE";
const RESIDENT_ANCIEN: &str = "NothingExplorerWinE";

pub fn win_e_actif() -> bool {
    lire_nos(RUN, RESIDENT).is_some() || lire_nos(RUN, RESIDENT_ANCIEN).is_some()
}

/// Win+E ouvre SpaceFiles : le résident démarre maintenant et à chaque ouverture de session
pub fn activer_win_e() -> bool {
    let Ok(exe) = std::env::current_exe() else { return false };
    migrer_anciennes_entrees();
    let ok = ecrire_valeur(RUN, RESIDENT, &format!("\"{}\" --resident", exe.display()));
    if ok {
        crate::raccourci::demarrer();
    }
    ok
}

/// Retour à Windows : la clé Run disparaît et le résident se ferme
pub fn desactiver_win_e() {
    migrer_anciennes_entrees();
    supprimer_valeur(RUN, RESIDENT);
    crate::raccourci::arreter();
}

pub fn est_actif() -> bool {
    // L'ancien nom compte aussi tant que la reprise n'a pas eu lieu (elle se fait au lancement, en arrière-plan)
    matches!(lire(r"Software\Classes\Folder\shell").as_deref(), Some(VERBE) | Some(VERBE_ANCIEN))
}

/// Forme de commande écrite par `installer.ps1` et `activer` : la valeur Run lance le résident, un verbe reçoit le dossier
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum FormeCommande {
    /// `"<exe>" --resident`
    Resident,
    /// `"<exe>" "%1"`
    Verbe,
}

impl FormeCommande {
    fn suffixe(self) -> &'static str {
        match self {
            FormeCommande::Resident => " --resident",
            FormeCommande::Verbe => r#" "%1""#,
        }
    }
}

/// Nom de l'exe installé (`installer.ps1`) : une commande vers un autre exe n'est pas la nôtre et n'est jamais touchée
const EXE_INSTALLE: &str = "spacefiles.exe";

/// Le chemin entre guillemets d'une commande de la forme exacte `"<chemin>spacefiles.exe"<suffixe>`, sinon `None`
/// (autre programme, ancienne forme, valeur modifiée à la main : on n'y touche pas).
fn chemin_de_commande(commande: &str, forme: FormeCommande) -> Option<&str> {
    let chemin = commande.trim().strip_prefix('"')?.strip_suffix(forme.suffixe())?.strip_suffix('"')?;
    let nom = chemin.rsplit(['\\', '/']).next()?;
    nom.eq_ignore_ascii_case(EXE_INSTALLE).then_some(chemin)
}

/// Chemin sans le préfixe `\\?\` (rendu par `canonicalize`), en minuscules pour une comparaison insensible à la casse
fn normaliser(chemin: &std::path::Path) -> String {
    let s = chemin.to_string_lossy();
    let s = s.strip_prefix(r"\\?\").unwrap_or(&s);
    // Un chemin réseau canonisé s'écrit `\\?\UNC\serveur\…`
    let s = match s.strip_prefix(r"UNC\") {
        Some(reste) => format!(r"\\{reste}"),
        None => s.to_string(),
    };
    s.replace('/', "\\").trim_end_matches('\\').to_lowercase()
}

/// Deux chemins désignent-ils le même fichier ? Comparés canonisés (liens, `..`, noms courts 8.3) ; si l'un des deux ne se
/// canonise pas (fichier disparu : le cas même du repointage), repli sur la comparaison du texte, sans casse.
fn meme_chemin(a: &std::path::Path, b: &std::path::Path) -> bool {
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(a), Ok(b)) => normaliser(&a) == normaliser(&b),
        _ => normaliser(a) == normaliser(b),
    }
}

/// Dossier où `installer.ps1` copie l'exe : `%LOCALAPPDATA%\Programs\SpaceFiles`
fn dossier_installation() -> Option<std::path::PathBuf> {
    let local = std::env::var_os("LOCALAPPDATA")?;
    Some(std::path::PathBuf::from(local).join("Programs").join("SpaceFiles"))
}

/// Cet exe est-il celui que l'installeur pose, c'est-à-dire exactement `<dossier_installe>\spacefiles.exe` ? Un exe de
/// développement (`target\release`), un exe dans Téléchargements ou dans un sous-dossier ne doit pas voler les entrées de l'exe
/// installé. Pure : le dossier est un paramètre (testable sans toucher au profil).
fn est_exe_installe(exe: &std::path::Path, dossier_installe: &std::path::Path) -> bool {
    let nom_ok = exe.file_name().is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case(EXE_INSTALLE));
    nom_ok && exe.parent().is_some_and(|p| meme_chemin(p, dossier_installe))
}

/// QC7-03 : la commande réécrite si une entrée qui EXISTE DÉJÀ doit suivre l'exe courant, sinon `None`. Réparée seulement si la
/// commande est de notre forme, qu'elle ne vise pas déjà l'exe courant, et que son exe a disparu (`existe` faux) ou que l'exe
/// courant est l'exe installé (un déplacement d'installation). Jamais d'entrée créée ici : l'appelant ne passe que des valeurs lues.
fn commande_reparee(actuelle: &str, forme: FormeCommande, exe_courant: &std::path::Path, courant_installe: bool, existe: impl Fn(&std::path::Path) -> bool) -> Option<String> {
    let chemin = chemin_de_commande(actuelle, forme)?;
    if meme_chemin(std::path::Path::new(chemin), exe_courant) {
        return None;
    }
    if existe(std::path::Path::new(chemin)) && !courant_installe {
        return None;
    }
    Some(format!("\"{}\"{}", exe_courant.display(), forme.suffixe()))
}

/// Annonce accordée au nombre d'entrées réparées
fn annonce_reparation(n: usize) -> String {
    if n == 1 {
        "1 ENTRÉE WINDOWS REPOINTÉE VERS CET EXE".to_string()
    } else {
        format!("{n} ENTRÉES WINDOWS REPOINTÉES VERS CET EXE")
    }
}

/// Texte à montrer en barre d'état par la première fenêtre qui le peut (le repointage se fait dans un fil, avant la fenêtre)
static ANNONCE_REPARATION: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

/// Rend une fois l'annonce d'un repointage fait au lancement
pub(crate) fn prendre_annonce() -> Option<String> {
    ANNONCE_REPARATION.lock().unwrap_or_else(|e| e.into_inner()).take()
}

/// QC7-03 / QIN-03 : au lancement, repointe vers l'exe courant les entrées de SpaceFiles qui existent déjà et visent un exe
/// disparu ou déplacé : la valeur Run `SpaceFilesWinE` et le verbe `SpaceFiles` de `Folder`, `Directory` et `Drive`. Sans cela, un
/// dossier d'installation supprimé ou déplacé à la main laisse Win+E et le double-clic sur un dossier sans effet. N'AJOUTE
/// jamais une entrée absente (l'auteur peut l'avoir retirée), ne renomme rien (le Hub lit `SpaceFilesWinE`). Chaque valeur
/// modifiée va au journal (ancienne et nouvelle). Rien avec `SPACEFILES_SANS_REGISTRE=1`.
pub fn reparer_pointages() {
    if sans_registre() {
        return;
    }
    let Ok(exe) = std::env::current_exe() else { return };
    let installe = dossier_installation().is_some_and(|d| est_exe_installe(&exe, &d));
    let mut cibles = vec![(RUN.to_string(), RESIDENT, FormeCommande::Resident)];
    for c in CLASSES {
        // Valeur par défaut (nom vide) de la commande du verbe
        cibles.push((format!(r"Software\Classes\{c}\shell\{VERBE}\command"), "", FormeCommande::Verbe));
    }
    let mut repares = 0;
    for (cle, nom, forme) in cibles {
        // Absente : on ne la crée pas
        let Some(actuelle) = lire_nos(&cle, nom) else { continue };
        let Some(nouvelle) = commande_reparee(&actuelle, forme, &exe, installe, |p| p.exists()) else { continue };
        if ecrire_valeur(&cle, nom, &nouvelle) {
            repares += 1;
            crate::journal::ecrire(
                crate::journal::Niveau::Info,
                "defaut",
                &format!("entrée repointée vers l'exe courant : HKCU\\{cle} [{}] : {actuelle} -> {nouvelle}", if nom.is_empty() { "(par défaut)" } else { nom }),
            );
        } else {
            crate::journal::ecrire(crate::journal::Niveau::Avert, "defaut", &format!("repointage refusé : HKCU\\{cle} [{nom}]"));
        }
    }
    if repares > 0 {
        prevenir();
        *ANNONCE_REPARATION.lock().unwrap_or_else(|e| e.into_inner()) = Some(annonce_reparation(repares));
    }
}

/// Au lancement : reprend les entrées d'avant le renommage, retire l'essai Win+E d'une version précédente
pub fn actualiser() {
    migrer_anciennes_entrees();
    reparer_pointages();
    retirer_ancien_win_e();
    // Résident fermé (exe remplacé, tué…) alors que Win+E est activé : on le relance (il ne tourne qu'une fois)
    if win_e_actif() {
        crate::raccourci::demarrer();
    }
}

/// Valeur « par défaut » d'avant nous, gardée à côté pour que le retour soit exact
const ANCIENNE: &str = "SpaceFilesAncienne";
const ANCIENNE_ANCIEN: &str = "NothingExplorerAncienne";

pub fn activer() -> bool {
    let Ok(exe) = std::env::current_exe() else { return false };
    migrer_anciennes_entrees();
    let commande = format!("\"{}\" \"%1\"", exe.display());
    let mut ok = true;
    for c in CLASSES {
        let base = format!(r"Software\Classes\{c}\shell");
        ok &= ecrire(&format!(r"{base}\{VERBE}"), LIBELLE_VERBE);
        ok &= ecrire(&format!(r"{base}\{VERBE}\command"), &commande);
        // Commande écrite en entier avant de devenir la valeur par défaut : sinon un double-clic ne ferait rien
        if !ok {
            break;
        }
        if let Some(avant) = lire(&base).filter(|v| v != VERBE) {
            ok &= ecrire_valeur(&base, ANCIENNE, &avant);
        }
        ok &= ecrire(&base, VERBE);
    }
    if !ok {
        desactiver();
        return false;
    }
    prevenir();
    true
}

/// Retour exact à Windows : notre commande disparaît, la valeur d'avant revient
pub fn desactiver() {
    migrer_anciennes_entrees();
    for c in CLASSES {
        let base = format!(r"Software\Classes\{c}\shell");
        supprimer_arbre(&format!(r"{base}\{VERBE}"));
        unsafe {
            if lire(&base).as_deref() == Some(VERBE) {
                match lire_valeur(&base, ANCIENNE) {
                    Some(avant) => {
                        ecrire(&base, &avant);
                    }
                    None => {
                        let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, &HSTRING::from(base.as_str()), PCWSTR::null());
                    }
                }
            }
        }
        supprimer_valeur(&base, ANCIENNE);
    }
    retirer_ancien_win_e();
    prevenir();
}

fn retirer_ancien_win_e() {
    let commande = lire(&format!(r"{ANCIEN_WIN_E}\shell\opennewwindow\command")).unwrap_or_default();
    if commande.to_lowercase().contains("nothing-explorer") {
        supprimer_arbre(ANCIEN_WIN_E);
        if !sans_registre() {
            unsafe {
                let _ = RegDeleteKeyW(HKEY_CURRENT_USER, &HSTRING::from(ANCIEN_WIN_E));
            }
        }
    }
}

/// État lu d'une classe (`Folder`, `Directory`, `Drive`) : tout ce que la décision de reprise regarde
#[derive(Debug, Default, Clone, PartialEq)]
struct EtatClasse {
    /// Commande de l'ancien verbe `NothingExplorer` (`None` : il n'existe pas)
    ancien_verbe: Option<String>,
    nouveau_verbe: bool,
    /// Valeur par défaut de `…\shell`
    defaut: Option<String>,
    sauvegarde: Option<String>,
    ancienne_sauvegarde: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
enum ActionClasse {
    CreerVerbe,
    CopierSauvegarde(String),
    DefautVersNouveau,
    SupprimerAncienVerbe,
    SupprimerAncienneSauvegarde,
}

/// Une commande qui lance l'exe d'avant le renommage (jamais l'entrée d'un autre programme)
fn lance_ancien_exe(commande: &str) -> bool {
    let c = commande.trim().trim_start_matches('"');
    let bas = c.to_lowercase();
    let Some(fin) = bas.find(".exe") else { return false };
    let chemin = &bas[..fin + 4];
    chemin.rsplit(['\\', '/']).next() == Some(EXE_ANCIEN)
}

/// Que faire d'une classe à partir de son état, dans l'ordre : la valeur de sauvegarde est copiée et le nouveau
/// verbe créé avant que quoi que ce soit d'ancien disparaisse, jamais d'état sans l'un ni l'autre
fn decider_classe(e: &EtatClasse) -> Vec<ActionClasse> {
    let nous = e.ancien_verbe.as_deref().map(lance_ancien_exe);
    if nous == Some(false) {
        return Vec::new();
    }
    let mut a = Vec::new();
    if let (Some(v), None) = (&e.ancienne_sauvegarde, &e.sauvegarde) {
        a.push(ActionClasse::CopierSauvegarde(v.clone()));
    }
    if nous == Some(true) {
        if !e.nouveau_verbe {
            a.push(ActionClasse::CreerVerbe);
        }
        if e.defaut.as_deref() == Some(VERBE_ANCIEN) {
            a.push(ActionClasse::DefautVersNouveau);
        }
        a.push(ActionClasse::SupprimerAncienVerbe);
    }
    if e.ancienne_sauvegarde.is_some() {
        a.push(ActionClasse::SupprimerAncienneSauvegarde);
    }
    a
}

#[derive(Debug, Clone, PartialEq)]
enum ActionRun {
    CreerNouveau,
    SupprimerAncien,
}

/// Même règle pour la valeur de la clé Run : la nouvelle est créée avant que l'ancienne soit retirée
fn decider_run(ancien: Option<&str>, nouveau: bool) -> Vec<ActionRun> {
    match ancien {
        Some(c) if lance_ancien_exe(c) => {
            let mut a = Vec::new();
            if !nouveau {
                a.push(ActionRun::CreerNouveau);
            }
            a.push(ActionRun::SupprimerAncien);
            a
        }
        _ => Vec::new(),
    }
}

/// Reprend les entrées d'avant le renommage (verbes de dossier, valeur de sauvegarde, valeur Run) vers les nouvelles,
/// sans rien perdre : le « retour exact » de `desactiver` continue de marcher
fn migrer_anciennes_entrees() {
    if sans_registre() {
        return;
    }
    let Ok(exe) = std::env::current_exe() else { return };
    for c in CLASSES {
        let base = format!(r"Software\Classes\{c}\shell");
        let etat = EtatClasse {
            ancien_verbe: lire(&format!(r"{base}\{VERBE_ANCIEN}\command")),
            nouveau_verbe: lire(&format!(r"{base}\{VERBE}\command")).is_some(),
            defaut: lire(&base),
            sauvegarde: lire_nos(&base, ANCIENNE),
            ancienne_sauvegarde: lire_nos(&base, ANCIENNE_ANCIEN),
        };
        for action in decider_classe(&etat) {
            match action {
                ActionClasse::CopierSauvegarde(v) => {
                    ecrire_valeur(&base, ANCIENNE, &v);
                }
                ActionClasse::CreerVerbe => {
                    ecrire(&format!(r"{base}\{VERBE}"), LIBELLE_VERBE);
                    ecrire(&format!(r"{base}\{VERBE}\command"), &format!("\"{}\" \"%1\"", exe.display()));
                }
                ActionClasse::DefautVersNouveau => {
                    ecrire(&base, VERBE);
                }
                ActionClasse::SupprimerAncienVerbe => supprimer_arbre(&format!(r"{base}\{VERBE_ANCIEN}")),
                ActionClasse::SupprimerAncienneSauvegarde => supprimer_valeur(&base, ANCIENNE_ANCIEN),
            }
        }
    }
    let ancien = lire_nos(RUN, RESIDENT_ANCIEN);
    for action in decider_run(ancien.as_deref(), lire_nos(RUN, RESIDENT).is_some()) {
        match action {
            ActionRun::CreerNouveau => {
                ecrire_valeur(RUN, RESIDENT, &format!("\"{}\" --resident", exe.display()));
            }
            ActionRun::SupprimerAncien => supprimer_valeur(RUN, RESIDENT_ANCIEN),
        }
    }
    prevenir();
}

fn prevenir() {
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// QIN-05 : une valeur de 700 caractères (> 512) est relue avec la taille demandée par `ERROR_MORE_DATA`
    #[test]
    fn lecture_du_registre_redemande_la_taille() {
        let longue: String = "ab".repeat(350);
        let w: Vec<u16> = longue.encode_utf16().chain(std::iter::once(0)).collect();
        let mut appels = 0;
        let lu = lire_avec_retaille(|buf, taille| {
            appels += 1;
            if buf.len() < w.len() {
                *taille = (w.len() * 2) as u32;
                return ERROR_MORE_DATA;
            }
            buf[..w.len()].copy_from_slice(&w);
            ERROR_SUCCESS
        });
        assert_eq!(lu.as_deref(), Some(longue.as_str()));
        assert_eq!(appels, 2);
        // Absente : pas de nouvel essai
        assert_eq!(lire_avec_retaille(|_, _| WIN32_ERROR(2)), None);
        // Valeur qui grandit sans cesse : abandon borné, jamais de boucle infinie
        assert_eq!(lire_avec_retaille(|buf, t| { *t = (buf.len() * 4) as u32; ERROR_MORE_DATA }), None);
    }
    use ActionClasse::*;

    const ANCIEN_CMD: &str = r#""C:\Users\x\AppData\Local\Programs\NothingExplorer\nothing-explorer.exe" "%1""#;

    fn etat() -> EtatClasse {
        EtatClasse::default()
    }

    #[test]
    fn rien_d_installe_ne_fait_rien() {
        assert!(decider_classe(&etat()).is_empty());
        assert!(decider_run(None, false).is_empty());
    }

    #[test]
    fn ancien_seul_est_repris_puis_retire() {
        let e = EtatClasse { ancien_verbe: Some(ANCIEN_CMD.into()), defaut: Some("NothingExplorer".into()), ancienne_sauvegarde: Some("none".into()), ..etat() };
        assert_eq!(decider_classe(&e), vec![CopierSauvegarde("none".into()), CreerVerbe, DefautVersNouveau, SupprimerAncienVerbe, SupprimerAncienneSauvegarde]);
    }

    #[test]
    fn ancien_sans_sauvegarde_ni_defaut() {
        let e = EtatClasse { ancien_verbe: Some(ANCIEN_CMD.into()), defaut: Some("autre".into()), ..etat() };
        assert_eq!(decider_classe(&e), vec![CreerVerbe, SupprimerAncienVerbe]);
    }

    #[test]
    fn nouveau_seul_ne_change_rien() {
        let e = EtatClasse { nouveau_verbe: true, defaut: Some("SpaceFiles".into()), sauvegarde: Some("none".into()), ..etat() };
        assert!(decider_classe(&e).is_empty());
        assert!(decider_run(None, true).is_empty());
    }

    #[test]
    fn les_deux_gardent_le_nouveau_et_sa_sauvegarde() {
        let e = EtatClasse { ancien_verbe: Some(ANCIEN_CMD.into()), nouveau_verbe: true, defaut: Some("SpaceFiles".into()), sauvegarde: Some("A".into()), ancienne_sauvegarde: Some("B".into()), ..etat() };
        // la sauvegarde déjà prise par la nouvelle version n'est pas écrasée par l'ancienne
        assert_eq!(decider_classe(&e), vec![SupprimerAncienVerbe, SupprimerAncienneSauvegarde]);
    }

    #[test]
    fn ancien_vers_un_autre_programme_est_laisse() {
        let e = EtatClasse { ancien_verbe: Some(r#""C:\Autre\autre.exe" "%1""#.into()), defaut: Some("NothingExplorer".into()), ancienne_sauvegarde: Some("none".into()), ..etat() };
        assert!(decider_classe(&e).is_empty());
        assert!(decider_run(Some(r#""C:\Autre\autre.exe" --resident"#), false).is_empty());
        // un nom qui ressemble seulement à l'ancien exe n'est pas le sien
        assert!(!lance_ancien_exe(r"C:\x\ancien-nothing-explorer.exe"));
        assert!(!lance_ancien_exe(""));
    }

    #[test]
    fn sauvegarde_ancienne_seule_est_copiee() {
        let e = EtatClasse { ancienne_sauvegarde: Some("none".into()), ..etat() };
        assert_eq!(decider_classe(&e), vec![CopierSauvegarde("none".into()), SupprimerAncienneSauvegarde]);
    }

    #[test]
    fn run_ancien_est_cree_puis_retire() {
        let cmd = r#""C:\P\NothingExplorer\nothing-explorer.exe" --resident"#;
        assert_eq!(decider_run(Some(cmd), false), vec![ActionRun::CreerNouveau, ActionRun::SupprimerAncien]);
        assert_eq!(decider_run(Some(cmd), true), vec![ActionRun::SupprimerAncien]);
        assert!(lance_ancien_exe(r"C:\Program Files\NE\Nothing-Explorer.EXE --resident"));
    }

    const COURANT: &str = r"C:\Users\x\AppData\Local\Programs\SpaceFiles\spacefiles.exe";

    fn reparer(actuelle: &str, forme: FormeCommande, courant: &str, installe: bool, existe: bool) -> Option<String> {
        commande_reparee(actuelle, forme, std::path::Path::new(courant), installe, |_| existe)
    }

    #[test]
    fn exe_disparu_est_repointe_dans_la_meme_forme_que_l_installeur() {
        let run = r#""D:\vieux\spacefiles.exe" --resident"#;
        assert_eq!(reparer(run, FormeCommande::Resident, COURANT, true, false), Some(format!("\"{COURANT}\" --resident")));
        let verbe = r#""D:\vieux\SpaceFiles.EXE" "%1""#;
        assert_eq!(reparer(verbe, FormeCommande::Verbe, COURANT, true, false), Some(format!("\"{COURANT}\" \"%1\"")));
        // Même un exe de développement repointe quand l'ancien exe n'existe plus
        assert!(reparer(run, FormeCommande::Resident, r"C:\dev\target\release\spacefiles.exe", false, false).is_some());
    }

    #[test]
    fn exe_present_et_different_ne_suit_que_l_exe_installe() {
        let run = r#""D:\autre\spacefiles.exe" --resident"#;
        // Une installation déplacée : l'exe courant est l'exe installé, l'ancien existe encore mais n'est plus le bon
        assert!(reparer(run, FormeCommande::Resident, COURANT, true, true).is_some());
        // Un exe lancé depuis `target\` (développement) ne vole pas les entrées de l'exe installé qui existe
        assert_eq!(reparer(run, FormeCommande::Resident, r"C:\dev\target\release\spacefiles.exe", false, true), None);
    }

    #[test]
    fn exe_installe_seulement_dans_le_dossier_de_l_installeur() {
        use std::path::Path;
        let dossier = Path::new(r"C:\Users\Élève Test (1)\AppData\Local\Programs\SpaceFiles");
        let installe = |p: &str| est_exe_installe(Path::new(p), dossier);
        assert!(installe(r"C:\Users\Élève Test (1)\AppData\Local\Programs\SpaceFiles\spacefiles.exe"));
        // Casse et séparateurs
        assert!(installe(r"c:\users\élève test (1)\appdata\local\programs\spacefiles\SpaceFiles.EXE"));
        assert!(installe(r"C:\Users\Élève Test (1)\AppData\Local\Programs\SpaceFiles\\spacefiles.exe"));
        // Refusés : Téléchargements, compilation, sous-dossier, autre nom, ancien dossier
        assert!(!installe(r"C:\Users\Élève Test (1)\Downloads\spacefiles.exe"));
        assert!(!installe(r"C:\dev\target\release\spacefiles.exe"));
        assert!(!installe(r"C:\Users\Élève Test (1)\AppData\Local\Programs\SpaceFiles\sous\spacefiles.exe"));
        assert!(!installe(r"C:\Users\Élève Test (1)\AppData\Local\Programs\SpaceFiles\spacefiles-1a2b.exe"));
        assert!(!installe(r"C:\Users\Élève Test (1)\AppData\Local\Programs\NothingExplorer\spacefiles.exe"));
    }

    #[test]
    fn chemins_canonises_sans_prefixe_et_repli() {
        use std::path::Path;
        assert_eq!(normaliser(Path::new(r"\\?\C:\Dev\X\")), r"c:\dev\x");
        assert_eq!(normaliser(Path::new(r"\\?\UNC\Srv\Part")), r"\\srv\part");
        // Dossier réel : `..` et casse résolus par la canonisation
        let tmp = std::env::temp_dir();
        assert!(meme_chemin(&tmp, &tmp.join("..").join(tmp.file_name().unwrap())));
        // Chemins inexistants : repli sur le texte
        assert!(meme_chemin(Path::new(r"C:\Absent\É\a.exe"), Path::new(r"c:\absent\é\A.EXE")));
        assert!(!meme_chemin(Path::new(r"C:\Absent\a.exe"), Path::new(r"C:\Absent\b.exe")));
    }

    #[test]
    fn annonce_accordee_au_nombre() {
        assert_eq!(annonce_reparation(1), "1 ENTRÉE WINDOWS REPOINTÉE VERS CET EXE");
        assert_eq!(annonce_reparation(3), "3 ENTRÉES WINDOWS REPOINTÉES VERS CET EXE");
    }

    #[test]
    fn entree_deja_juste_ou_pas_de_nous_n_est_pas_touchee() {
        // Déjà sur l'exe courant (casse et séparateurs de lecteur ignorés)
        let juste = format!("\"{}\" --resident", COURANT.to_uppercase());
        assert_eq!(reparer(&juste, FormeCommande::Resident, COURANT, true, true), None);
        // Un autre programme, l'ancien exe, une autre forme, une valeur vide : jamais touchés
        for autre in [r#""C:\Autre\autre.exe" --resident"#, r#""C:\P\nothing-explorer.exe" --resident"#, r#""C:\P\spacefiles.exe" --autre"#, r"C:\P\spacefiles.exe --resident", ""] {
            assert_eq!(reparer(autre, FormeCommande::Resident, COURANT, true, false), None, "{autre}");
        }
        // La forme Verbe n'accepte pas la forme Run, ni l'inverse
        assert_eq!(reparer(r#""D:\v\spacefiles.exe" --resident"#, FormeCommande::Verbe, COURANT, true, false), None);
        assert_eq!(reparer(r#""D:\v\spacefiles.exe" "%1""#, FormeCommande::Resident, COURANT, true, false), None);
    }

    #[test]
    fn chemin_avec_accents_et_espaces_est_repointe() {
        let courant = r"C:\Users\Élève Test (1)\AppData\Local\Programs\SpaceFiles\spacefiles.exe";
        let r = reparer(r#""D:\Ancien dossier é\spacefiles.exe" "%1""#, FormeCommande::Verbe, courant, true, false);
        assert_eq!(r, Some(format!("\"{courant}\" \"%1\"")));
    }

    #[test]
    fn variable_sans_registre() {
        use std::ffi::OsStr;
        assert!(sans_registre_depuis(Some(OsStr::new("1"))));
        assert!(!sans_registre_depuis(Some(OsStr::new("0"))));
        assert!(!sans_registre_depuis(Some(OsStr::new(""))));
        assert!(!sans_registre_depuis(None));
        // Avec la variable posée, aucune lecture n'a lieu, même sur une clé qui existe (réglage système sans
        // rapport avec nous) : c'est ce qui protège le vrai HKCU pendant les lancements d'essai
        std::env::set_var("SPACEFILES_SANS_REGISTRE", "1");
        assert!(sans_registre());
        assert_eq!(lire_nos(r"Control Panel\International", "LocaleName"), None);
        assert!(!est_actif() && !win_e_actif());
        std::env::remove_var("SPACEFILES_SANS_REGISTRE");
    }
}
