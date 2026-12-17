// Idées N, lot 1 (brief docs/prompts/2026-12-12-idees-n1.md) : les règles de « vérifier une empreinte » (N4), des formats de
// « copier le chemin » (N14), de la sélection par motif (N16), de « ouvrir ici dans » (N28) et du temps restant des opérations
// (N55). Ce sont des fonctions pures, testées sans fenêtre ; les rares appels Windows (lecteur réseau, programmes présents)
// sont à côté de la règle qui les emploie. Aucune n'écrit ni ne supprime de fichier.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Instant;

use windows::core::{HSTRING, PWSTR};
use windows::Win32::Storage::FileSystem::GetDriveTypeW;
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

// ───────────────────────── N4 : vérifier une empreinte ─────────────────────────

/// Une ligne « hash », « hash  nom », « hash *nom », « SHA256  HASH  chemin » (Get-FileHash) ou un hash écrit par groupes :
/// l'empreinte (64 chiffres hexadécimaux, en minuscules) et le nom qui la suit, s'il y en a un.
fn ligne_empreinte(ligne: &str) -> Option<(String, String)> {
    let mut mots = ligne.split_whitespace().peekable();
    if mots.peek().is_some_and(|m| m.eq_ignore_ascii_case("sha256") || m.eq_ignore_ascii_case("sha-256")) {
        mots.next();
    }
    let mut h = String::new();
    while h.len() < 64 {
        let mot = mots.next()?;
        let mot = if h.is_empty() { mot.strip_prefix("sha256:").or_else(|| mot.strip_prefix("SHA256:")).unwrap_or(mot) } else { mot };
        if !mot.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        h.push_str(mot);
    }
    if h.len() != 64 {
        return None;
    }
    let reste: Vec<&str> = mots.collect();
    // Un fichier de sommes collé dans le champ de saisie arrive sur une seule ligne : on refuse de prendre la première
    if reste.iter().any(|m| m.len() == 64 && m.bytes().all(|b| b.is_ascii_hexdigit())) {
        return None;
    }
    let nom = reste.join(" ");
    Some((h.to_ascii_lowercase(), nom.trim_start_matches('*').to_string()))
}

/// L'empreinte attendue dans un texte collé ou saisi. Un fichier de sommes (plusieurs lignes) donne la ligne au nom du fichier ;
/// sans elle, une seule empreinte distincte est exigée : en choisir une au hasard donnerait un verdict faux.
pub fn empreinte_attendue(texte: &str, nom: &str) -> Option<String> {
    let trouvees: Vec<(String, String)> = texte.trim_start_matches('\u{feff}').lines().filter_map(ligne_empreinte).collect();
    let au_nom = |n: &str| n.rsplit(['\\', '/']).next().is_some_and(|n| n.to_lowercase() == nom.to_lowercase());
    if let Some((h, _)) = trouvees.iter().find(|(_, n)| au_nom(n)) {
        return Some(h.clone());
    }
    let premiere = trouvees.first()?.0.clone();
    trouvees.iter().all(|(h, _)| *h == premiere).then_some(premiere)
}

/// Le verdict affiché
pub fn verdict(calculee: &str, attendue: &str, nom: &str) -> (String, bool) {
    if calculee.eq_ignore_ascii_case(attendue) {
        (format!("EMPREINTE IDENTIQUE · {nom}"), false)
    } else {
        (format!("EMPREINTE DIFFÉRENTE · {nom} · TÉLÉCHARGEZ-LE À NOUVEAU"), true)
    }
}

// ───────────────────────── N14 : copier le chemin ─────────────────────────

/// `\\?\C:\x` → `C:\x`, `\\?\UNC\srv\p` → `\\srv\p`
fn sans_prefixe_long(c: &str) -> String {
    match c.strip_prefix(r"\\?\UNC\") {
        Some(r) => format!(r"\\{r}"),
        None => c.strip_prefix(r"\\?\").unwrap_or(c).to_string(),
    }
}

/// `C:\…` : la lettre du lecteur, en majuscule
fn lettre(c: &str) -> Option<char> {
    let o = c.as_bytes();
    (o.len() >= 2 && o[0].is_ascii_alphabetic() && o[1] == b':' && (o.len() == 2 || o[2] == b'\\')).then(|| (o[0] as char).to_ascii_uppercase())
}

/// Encode pour une URL : tout octet UTF-8 hors des caractères non réservés (RFC 3986), `\` devenu `/`
fn encoder_url(c: &str) -> String {
    let mut s = String::with_capacity(c.len());
    for b in c.bytes() {
        match b {
            b'\\' | b'/' => s.push('/'),
            b if b.is_ascii_alphanumeric() || b"-._~".contains(&b) => s.push(b as char),
            b => s.push_str(&format!("%{b:02X}")),
        }
    }
    s
}

/// `C:\a b` → `file:///C:/a%20b` ; `\\srv\p` → `file://srv/p`. Rien pour ce qui n'est pas un chemin Windows (serveur SFTP).
pub fn url_fichier(chemin: &str) -> Option<String> {
    let c = sans_prefixe_long(chemin);
    if let Some(reste) = c.strip_prefix(r"\\") {
        return Some(format!("file://{}", encoder_url(reste)));
    }
    let l = lettre(&c)?;
    let reste = if c.len() == 2 { "/".to_string() } else { encoder_url(&c[2..]) };
    Some(format!("file:///{l}:{reste}"))
}

/// Chemin UNC : tel quel s'il l'est déjà, sinon le partage du lecteur réseau (donné par `partage`) suivi du reste.
/// `None` pour un lecteur local : la commande n'est alors pas proposée.
pub fn chemin_unc(chemin: &str, partage: impl Fn(char) -> Option<String>) -> Option<String> {
    let c = sans_prefixe_long(chemin);
    if c.starts_with(r"\\") {
        return (!c.starts_with(r"\\.\")).then_some(c);
    }
    let racine = partage(lettre(&c)?)?;
    Some(format!("{}{}", racine.trim_end_matches('\\'), &c[2..]))
}

/// Partage d'un lecteur réseau connecté (`Z:` → `\\serveur\partage`). Lecture de la table des connexions, sans accès réseau.
pub fn partage_du_lecteur(l: char) -> Option<String> {
    let local = HSTRING::from(format!("{l}:"));
    let mut tampon = [0u16; 1024];
    let mut n = tampon.len() as u32;
    // SAFETY: `n` est la taille du tampon, qui vit pendant l'appel ; la réponse finit par un 0
    let r = unsafe { windows::Win32::NetworkManagement::WNet::WNetGetConnectionW(&local, PWSTR(tampon.as_mut_ptr()), &mut n) };
    if r.0 != 0 {
        return None;
    }
    let fin = tampon.iter().position(|&c| c == 0)?;
    let s = String::from_utf16_lossy(&tampon[..fin]);
    s.starts_with(r"\\").then_some(s)
}

/// Pour les menus : ce chemin a-t-il une forme UNC ? Sans résoudre le partage.
pub fn unc_possible(chemin: &str) -> bool {
    let c = sans_prefixe_long(chemin);
    if c.starts_with(r"\\") {
        return !c.starts_with(r"\\.\");
    }
    // SAFETY: chaîne terminée par 0, lue pendant l'appel ; 4 = DRIVE_REMOTE
    lettre(&c).is_some_and(|l| unsafe { GetDriveTypeW(&HSTRING::from(format!("{l}:\\"))) } == 4)
}

// ───────────────────────── N16 : sélection par motif ─────────────────────────

/// Rangs des noms retenus par `saisie` : motifs `*` et `?` séparés par `;`, `!` devant un motif pour l'exclure ; des exclusions
/// seules veulent dire « tout sauf ». La casse est ignorée, comme dans Windows. Une saisie sans motif ne retient rien.
pub fn selectionner<'a>(saisie: &str, noms: impl Iterator<Item = &'a str>) -> Vec<usize> {
    let (mut pris, mut exclus) = (Vec::new(), Vec::new());
    for m in saisie.split(';').map(str::trim) {
        let (liste, m) = match m.strip_prefix('!') {
            Some(r) => (&mut exclus, r.trim()),
            None => (&mut pris, m),
        };
        if !m.is_empty() {
            // `*.*` veut dire « tout » sous Windows, noms sans point compris
            liste.push(if m == "*.*" { "*".to_string() } else { m.to_lowercase() });
        }
    }
    if pris.is_empty() && exclus.is_empty() {
        return Vec::new();
    }
    noms.enumerate()
        .filter(|(_, nom)| {
            let nom = nom.to_lowercase();
            let va = |m: &String| crate::espace::filtres::joker(m, &nom);
            (pris.is_empty() || pris.iter().any(va)) && !exclus.iter().any(va)
        })
        .map(|(i, _)| i)
        .collect()
}

// ───────────────────────── N28 : ouvrir ici dans ─────────────────────────

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Programme {
    Terminal,
    PowerShell,
    Wsl,
    Editeur,
}

pub const PROGRAMMES: [Programme; 4] = [Programme::Terminal, Programme::PowerShell, Programme::Wsl, Programme::Editeur];

impl Programme {
    pub fn nom(self) -> &'static str {
        match self {
            Programme::Terminal => "TERMINAL WINDOWS",
            Programme::PowerShell => "POWERSHELL",
            Programme::Wsl => "WSL",
            Programme::Editeur => "VS CODE",
        }
    }
}

fn variable(nom: &str) -> Option<PathBuf> {
    std::env::var_os(nom).filter(|v| !v.is_empty()).map(PathBuf::from)
}

/// `symlink_metadata` et non `metadata` : `wt.exe` est un alias d'exécution (point d'analyse) que `metadata` refuse
fn existe(p: &Path) -> bool {
    std::fs::symlink_metadata(p).is_ok()
}

/// Disque fixe ou en mémoire de ce PC : ni réseau, ni clé, ni CD
pub fn disque_fixe(lettre: u8) -> bool {
    // SAFETY: chaîne terminée par 0, lue pendant l'appel. 3 = DRIVE_FIXED, 6 = DRIVE_RAMDISK
    matches!(unsafe { GetDriveTypeW(&HSTRING::from(format!("{}:\\", lettre as char))) }, 3 | 6)
}

/// `Code.exe`, gardé 30 s : chercher dans tout PATH à chaque lancement et à chaque menu serait répété pour rien
fn editeur() -> Option<PathBuf> {
    static CACHE: Mutex<Option<(Instant, Option<PathBuf>)>> = Mutex::new(None);
    let mut c = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    match &*c {
        Some((quand, v)) if quand.elapsed().as_secs() < 30 && v.as_deref().is_none_or(existe) => v.clone(),
        _ => {
            let v = chercher_editeur();
            *c = Some((Instant::now(), v.clone()));
            v
        }
    }
}

/// Installations habituelles, sinon le dossier au-dessus du `bin\code.cmd` trouvé dans PATH (disques fixes seulement : un
/// serveur absent figerait la palette)
fn chercher_editeur() -> Option<PathBuf> {
    let installes = [("LOCALAPPDATA", r"Programs\Microsoft VS Code\Code.exe"), ("ProgramFiles", r"Microsoft VS Code\Code.exe"), ("ProgramFiles(x86)", r"Microsoft VS Code\Code.exe")];
    installes.iter().filter_map(|(v, s)| Some(variable(v)?.join(s))).find(|p| existe(p)).or_else(|| {
        std::env::split_paths(&std::env::var_os("PATH")?)
            .filter(|d| lettre(&d.to_string_lossy()).is_some_and(|l| disque_fixe(l as u8)) && existe(&d.join("code.cmd")))
            .filter_map(|d| Some(d.parent()?.join("Code.exe")))
            .find(|p| existe(p))
    })
}

/// Une distribution WSL est inscrite (`wsl.exe` seul existe sur des PC sans aucune distribution)
fn distribution_wsl() -> bool {
    use windows::Win32::System::Registry::{RegCloseKey, RegOpenKeyExW, RegQueryInfoKeyW, HKEY, HKEY_CURRENT_USER, KEY_READ};
    if crate::defaut::sans_registre() {
        return false;
    }
    let mut cle = HKEY::default();
    let mut sous_cles = 0u32;
    // SAFETY: la clé ouverte est refermée ici ; `sous_cles` vit pendant l'appel
    unsafe {
        if RegOpenKeyExW(HKEY_CURRENT_USER, &HSTRING::from(r"Software\Microsoft\Windows\CurrentVersion\Lxss"), 0, KEY_READ, &mut cle).0 != 0 {
            return false;
        }
        let r = RegQueryInfoKeyW(cle, PWSTR::null(), None, None, Some(&mut sous_cles), None, None, None, None, None, None, None);
        let _ = RegCloseKey(cle);
        r.0 == 0 && sous_cles > 0
    }
}

/// Chemin complet du programme, s'il est présent. Toujours complet : un nom seul serait d'abord cherché dans le dossier
/// ouvert, où n'importe qui peut poser un faux `powershell.exe`.
pub fn executable(p: Programme) -> Option<PathBuf> {
    match p {
        Programme::Terminal => Some(variable("LOCALAPPDATA")?.join(r"Microsoft\WindowsApps\wt.exe")).filter(|p| existe(p)),
        Programme::PowerShell => Some(variable("SystemRoot")?.join(r"System32\WindowsPowerShell\v1.0\powershell.exe")).filter(|p| existe(p)),
        Programme::Wsl => Some(variable("SystemRoot")?.join(r"System32\wsl.exe")).filter(|p| existe(p) && distribution_wsl()),
        Programme::Editeur => editeur(),
    }
}

/// Programmes présents. Gardés 30 s : la palette se recalcule à chaque touche.
pub fn programmes_presents() -> Vec<Programme> {
    static CACHE: Mutex<Option<(Instant, Vec<Programme>)>> = Mutex::new(None);
    let mut c = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    match &*c {
        Some((quand, v)) if quand.elapsed().as_secs() < 30 => v.clone(),
        _ => {
            let v: Vec<Programme> = PROGRAMMES.into_iter().filter(|p| executable(*p).is_some()).collect();
            *c = Some((Instant::now(), v.clone()));
            v
        }
    }
}

/// Ce que reçoit le programme : (arguments, répertoire de travail). Le nom du dossier n'entre dans les arguments que pour
/// l'éditeur, cité. `wt -d .` et non `wt -d "dossier"` : Windows Terminal lit un `;` comme un séparateur de commandes, même
/// entre guillemets, et `;` est permis dans un nom de dossier.
pub fn lancement(p: Programme, dossier: &str) -> (String, String) {
    let args = match p {
        Programme::Terminal => "-d .".to_string(),
        Programme::PowerShell => "-NoExit".to_string(),
        Programme::Wsl => String::new(),
        Programme::Editeur => crate::outils::argument_cite(dossier),
    };
    (args, dossier.to_string())
}

/// Lance le programme dans ce dossier, sans interpréteur de commandes. Faux s'il est absent ou refuse de démarrer.
pub fn ouvrir(p: Programme, dossier: &str) -> bool {
    let Some(exe) = executable(p) else { return false };
    let (args, repertoire) = lancement(p, dossier);
    // SAFETY: les chaînes vivent jusqu'au retour de l'appel
    let r = unsafe { ShellExecuteW(None, None, &HSTRING::from(exe.as_os_str()), &HSTRING::from(args), &HSTRING::from(repertoire), SW_SHOWNORMAL) };
    r.0 as isize > 32
}

// ───────────────────────── N55 : temps restant ─────────────────────────

/// Durée des mesures gardées : le temps restant suit les dernières secondes, pas la moyenne depuis le début
const FENETRE: f64 = 10.0;
/// En deçà, un débit ne veut rien dire
const RECUL_MIN: f64 = 3.0;

/// Avancements récents d'une opération : (secondes depuis son début, avancement de 0 à 1)
#[derive(Clone, Debug, Default)]
pub struct Estimation {
    mesures: VecDeque<(f64, f32)>,
}

impl Estimation {
    pub fn ajouter(&mut self, t: f64, avancement: f32) {
        // Un avancement qui recule : le total a changé, les anciennes mesures ne valent plus
        if self.mesures.back().is_some_and(|m| avancement < m.1) {
            self.mesures.clear();
        }
        // Au plus une mesure par quart de seconde (la copie en donne des milliers) : la dernière remplace la précédente
        let n = self.mesures.len();
        if n >= 2 && t - self.mesures[n - 2].0 < 0.25 {
            self.mesures.pop_back();
        }
        self.mesures.push_back((t, avancement));
        // On garde une mesure d'avant la fenêtre, pour qu'elle reste entière
        while self.mesures.len() >= 2 && self.mesures[1].0 <= t - FENETRE {
            self.mesures.pop_front();
        }
    }

    /// Pause, conflit, réseau : le temps arrêté ne doit pas compter dans le débit
    pub fn vider(&mut self) {
        self.mesures.clear();
    }

    /// Secondes restantes à l'instant `t` ; `None` tant qu'on n'en sait pas assez
    pub fn restant(&self, t: f64) -> Option<f64> {
        let (debut, fin) = (self.mesures.front()?, self.mesures.back()?);
        let (recul, fait) = (t - debut.0, (fin.1 - debut.1) as f64);
        if recul < RECUL_MIN || fait <= 0.0 || fin.1 >= 1.0 {
            return None;
        }
        Some((1.0 - fin.1 as f64) * recul / fait)
    }
}

/// « ENCORE 40 S », « ENCORE 3 MIN », « ENCORE 1 H 05 » : arrondi vers le haut, sans fausse précision
pub fn texte_restant(secondes: f64) -> String {
    let s = secondes.max(0.0).ceil() as u64;
    match s {
        0..=4 => "MOINS DE 5 S".to_string(),
        5..=55 => format!("ENCORE {} S", s.div_ceil(5) * 5),
        56..=3540 => format!("ENCORE {} MIN", s.div_ceil(60)),
        3541..=86_400 => {
            let m = s.div_ceil(60);
            format!("ENCORE {} H {:02}", m / 60, m % 60)
        }
        _ => "PLUS D'UN JOUR".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const H: &str = "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08";

    #[test]
    fn empreinte_lue_sous_toutes_ses_formes() {
        let maj = H.to_uppercase();
        let groupes: Vec<&str> = (0..8).map(|k| &H[k * 8..k * 8 + 8]).collect();
        for texte in [
            H.to_string(),
            format!("  {maj}  \r\n"),
            format!("{H}  test.iso"),
            format!("{H} *test.iso"),
            format!("sha256:{H}"),
            format!("SHA256          {maj}       C:\\a b\\test.iso"),
            groupes.join(" "),
            format!("SHA256 hash of file x:\r\n{H}\r\nCertUtil: -hashfile command completed successfully."),
            format!("\u{feff}{H}  renomme.iso"),
        ] {
            assert_eq!(empreinte_attendue(&texte, "test.iso").as_deref(), Some(H), "{texte:?}");
        }
        for texte in ["", "bonjour", &H[1..], &format!("{H}0"), &format!("{H}{H}"), "d41d8cd98f00b204e9800998ecf8427e"] {
            assert_eq!(empreinte_attendue(texte, "test.iso"), None, "{texte:?}");
        }
        // Fichier de sommes : la ligne au nom du fichier ; sinon on refuse de deviner
        let autre = "0".repeat(64);
        let sommes = format!("{autre}  a.iso\n{H}  TEST.iso\n");
        assert_eq!(empreinte_attendue(&sommes, "test.iso").as_deref(), Some(H));
        assert_eq!(empreinte_attendue(&sommes, "absent.iso"), None);
        assert_eq!(empreinte_attendue(&sommes.replace('\n', " "), "test.iso"), None);
    }

    #[test]
    fn verdict_identique_ou_differente() {
        assert_eq!(verdict(H, &H.to_uppercase(), "A.ISO"), ("EMPREINTE IDENTIQUE · A.ISO".to_string(), false));
        let (m, erreur) = verdict(H, &"0".repeat(64), "A.ISO");
        assert!(erreur && m.starts_with("EMPREINTE DIFFÉRENTE · A.ISO"), "{m}");
    }

    #[test]
    fn chemin_en_url_file() {
        assert_eq!(url_fichier(r"C:\Users\n\a b\été#1%.txt").as_deref(), Some("file:///C:/Users/n/a%20b/%C3%A9t%C3%A9%231%25.txt"));
        assert_eq!(url_fichier(r"c:\").as_deref(), Some("file:///C:/"));
        assert_eq!(url_fichier(r"\\zima\Media\a?.mkv").as_deref(), Some("file://zima/Media/a%3F.mkv"));
        assert_eq!(url_fichier(r"\\?\C:\long").as_deref(), Some("file:///C:/long"));
        assert_eq!(url_fichier("sftp://hote/x"), None);
    }

    #[test]
    fn chemin_unc_d_un_lecteur_reseau_seulement() {
        let partage = |l: char| (l == 'Z').then(|| r"\\zima\Media\".to_string());
        assert_eq!(chemin_unc(r"z:\Films\a.mkv", partage).as_deref(), Some(r"\\zima\Media\Films\a.mkv"));
        assert_eq!(chemin_unc(r"\\srv\p\x", partage).as_deref(), Some(r"\\srv\p\x"));
        assert_eq!(chemin_unc(r"\\?\UNC\srv\p", partage).as_deref(), Some(r"\\srv\p"));
        for local in [r"C:\x", "sftp://h/x", r"\\.\PhysicalDrive0"] {
            assert_eq!(chemin_unc(local, partage), None, "{local}");
        }
        assert!(unc_possible(r"\\srv\p") && !unc_possible(r"C:\Windows") && !unc_possible("sftp://h/x"));
    }

    #[test]
    fn selection_par_motif() {
        let noms = ["a1.txt", "A2.TXT", "b.jpg", "photo.JPG", "notes", "a12.txt"];
        let pris = |m: &str| selectionner(m, noms.iter().copied()).into_iter().map(|i| noms[i]).collect::<Vec<_>>();
        assert_eq!(pris("*.jpg"), ["b.jpg", "photo.JPG"]);
        assert_eq!(pris("a?.txt"), ["a1.txt", "A2.TXT"]);
        assert_eq!(pris(" *.jpg ; notes "), ["b.jpg", "photo.JPG", "notes"]);
        assert_eq!(pris("!*.txt"), ["b.jpg", "photo.JPG", "notes"], "tout sauf");
        assert_eq!(pris("*.txt;!a1*"), ["A2.TXT"]);
        assert_eq!(pris("!*.txt;!*.jpg"), ["notes"]);
        assert_eq!(pris("*.*").len(), noms.len());
        for vide in ["", " ; ", "!", "*.zip"] {
            assert!(pris(vide).is_empty(), "{vide:?}");
        }
    }

    #[test]
    fn le_dossier_ne_passe_jamais_dans_une_ligne_de_commandes() {
        let dossier = r"C:\a;calc & %PATH% x";
        for p in [Programme::Terminal, Programme::PowerShell, Programme::Wsl] {
            let (args, repertoire) = lancement(p, dossier);
            assert!(!args.contains("calc") && !args.contains(';'), "{p:?} : {args}");
            assert_eq!(repertoire, dossier);
        }
        assert_eq!(lancement(Programme::Editeur, dossier).0, format!("\"{dossier}\""));
        assert_eq!(lancement(Programme::Editeur, r"D:\").0, r#""D:\\""#);
    }

    #[test]
    fn les_programmes_presents_ont_un_chemin_complet() {
        for p in PROGRAMMES {
            if let Some(exe) = executable(p) {
                assert!(exe.is_absolute(), "{p:?} : {exe:?}");
            }
        }
        assert!(executable(Programme::PowerShell).is_some(), "Windows PowerShell est toujours là");
    }

    /// Débit irrégulier : rafales, à-coups et arrêts courts autour de 1 % par seconde
    #[test]
    fn temps_restant_lisse_sur_un_debit_irregulier() {
        let mut e = Estimation::default();
        let rythme = [3.0f32, 0.0, 0.0, 2.0, 0.5, 0.0, 2.5, 0.0, 1.0, 1.0];
        let mut p = 0.0f32;
        let mut avis = Vec::new();
        for s in 0..60 {
            p += rythme[s % rythme.len()] / 100.0;
            let t = (s + 1) as f64;
            e.ajouter(t, p);
            if s >= 20 {
                avis.push((e.restant(t).unwrap(), (1.0 - p) as f64 * 100.0));
            }
        }
        // Sur la fenêtre de 10 s le débit vaut 1 % par seconde : l'estimation reste à 25 % du vrai reste, sans les sauts du débit
        // instantané (0 à 3 % par seconde)
        for (dit, vrai) in &avis {
            assert!((dit - vrai).abs() <= vrai * 0.25 + 2.0, "dit {dit:.0} s, vrai {vrai:.0} s");
        }
    }

    #[test]
    fn temps_restant_suit_les_dernieres_secondes() {
        let mut e = Estimation::default();
        assert_eq!(e.restant(0.0), None);
        e.ajouter(0.0, 0.0);
        e.ajouter(1.0, 0.1);
        assert_eq!(e.restant(1.0), None, "trop peu de recul");
        // 30 s rapides puis lent : seul le lent compte
        let mut e = Estimation::default();
        for s in 0..=30 {
            e.ajouter(s as f64, s as f32 * 0.02);
        }
        for s in 31..=50 {
            e.ajouter(s as f64, 0.6 + (s - 30) as f32 * 0.002);
        }
        let dit = e.restant(50.0).unwrap();
        assert!((dit - 180.0).abs() < 2.0, "{dit}");
        // Un arrêt allonge l'estimation au lieu de la figer
        assert!(e.restant(55.0).unwrap() > dit);
        // Des milliers de mesures ne s'accumulent pas
        for k in 0..10_000 {
            e.ajouter(50.0 + k as f64 * 0.001, 0.64);
        }
        assert!(e.mesures.len() <= 45, "{}", e.mesures.len());
        e.vider();
        assert_eq!(e.restant(100.0), None);
    }

    #[test]
    fn temps_restant_en_mots() {
        for (s, texte) in [(0.0, "MOINS DE 5 S"), (4.2, "ENCORE 5 S"), (41.0, "ENCORE 45 S"), (58.0, "ENCORE 1 MIN"), (61.0, "ENCORE 2 MIN"), (3600.0, "ENCORE 1 H 00"), (3900.0, "ENCORE 1 H 05"), (1e9, "PLUS D'UN JOUR")] {
            assert_eq!(texte_restant(s), texte, "{s}");
        }
    }
}
