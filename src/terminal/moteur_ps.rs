//! Moteur de complétion de PowerShell : un `powershell.exe` caché auquel on demande `TabExpansion2`, le vrai moteur de Tab
//! (cmdlets, modules, paramètres, variables, fonctions, chemins).
//!
//! Décision D-T3 du 20/11/2026, coût mesuré le 21/11/2026 sur le PC de l'auteur : démarrage 0,5 à 0,7 s sans profil (8 s avec le
//! profil de l'auteur, donc `-NoProfile`), premier `TabExpansion2` à froid 1,7 s, puis 6 à 30 ms par requête, mémoire du processus
//! ≈ 118 Mo. Ce dernier chiffre fixe la règle de vie du module :
//! - le processus naît **à la première demande** (jamais au démarrage de l'app, jamais résident) ;
//! - il est **arrêté après `INACTIVITE`** sans demande (un fil de garde) ;
//! - pendant la chauffe (jusqu'à ce que la requête d'échauffement revienne), `demander` rend `None` tout de suite : l'appelant
//!   garde sa table maison ;
//! - jamais d'attente au-delà de `delai` sur le fil d'interface : une réponse en retard est jetée (numéro de requête).
//!
//! Protocole sur l'entrée et la sortie standard (tout en ASCII à l'entrée : la page de codes de la console n'entre pas en jeu) :
//! entrée = `__sf <n°> <ligne en base64 UTF-8> <dossier en base64 UTF-8>` ; sortie = un bloc par requête, d'un seul `Write` :
//! `#<n°> US <ReplacementIndex> US <ReplacementLength>`, puis une ligne `ListItemText US CompletionText US ResultType US info`
//! par candidat (US = U+001F), puis `RS <n°>` (RS = U+001E). Le n° 0 est l'échauffement.

use std::io::{BufRead, BufReader, Write};
use std::os::windows::process::CommandExt;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Sans demande depuis ce temps, le processus est arrêté (il pèse ≈ 118 Mo)
const INACTIVITE: Duration = Duration::from_secs(300);
/// Le fil de garde regarde toutes les 30 s
const GUET: Duration = Duration::from_secs(30);
/// Plafond de candidats par réponse (le menu défile ; au-delà, une lettre de plus est plus utile)
const MAX_ELEMENTS: usize = 200;
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Définition de `__sf` (sur une seule ligne : `-Command -` lit l'entrée ligne par ligne). Pour une variable, l'info est sa
/// valeur courante (`$env:NOM` ou variable de session), sinon l'infobulle de PowerShell réduite à sa première ligne.
const SCRIPT: &str = r##"$ErrorActionPreference='SilentlyContinue'; [Console]::OutputEncoding=New-Object System.Text.UTF8Encoding($false); function __sf($id,$bl,$bd){$s=[string][char]31;$rs=[string][char]30;$u=[Text.Encoding]::UTF8;$l=$u.GetString([Convert]::FromBase64String($bl));$d=$u.GetString([Convert]::FromBase64String($bd));try{Set-Location -LiteralPath $d}catch{};$o=New-Object Text.StringBuilder;try{$r=TabExpansion2 -inputScript $l -cursorColumn $l.Length;[void]$o.AppendLine("#$id$s$($r.ReplacementIndex)$s$($r.ReplacementLength)");$n=0;foreach($m in $r.CompletionMatches){if($n++ -ge 200){break};$t=[string]$m.ToolTip;if($m.ResultType -eq 'Variable'){$v=$null;if($m.CompletionText -match '^\$env:(.+)$'){$v=[Environment]::GetEnvironmentVariable($Matches[1])}elseif($m.CompletionText -match '^\$(\w+)$'){$v=Get-Variable -Name $Matches[1] -ValueOnly -ErrorAction SilentlyContinue};if($null -ne $v){$t='= '+[string]$v}};$t=(($t -split "`r?`n")[0]) -replace '[\x00-\x1f]',' ';if($t.Length -gt 80){$t=$t.Substring(0,80)};[void]$o.AppendLine((($m.ListItemText -replace '[\x00-\x1f]',' ')+$s+($m.CompletionText -replace '[\x00-\x1f]',' ')+$s+$m.ResultType+$s+$t))}}catch{[void]$o.Clear();[void]$o.AppendLine("#$id$s"+"0"+$s+"0")};[void]$o.AppendLine($rs+$id);[Console]::Out.Write($o.ToString());[Console]::Out.Flush()}"##;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Element {
    /// Le nom affiché dans le menu (`ListItemText`)
    pub liste: String,
    /// Ce qui remplace le jeton (`CompletionText`, déjà cité par PowerShell quand il le faut)
    pub texte: String,
    /// `ResultType` de PowerShell : `Command`, `ParameterName`, `Variable`, `ProviderItem`, `ProviderContainer`…
    pub type_ps: String,
    pub info: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reponse {
    /// `ReplacementIndex` : en unités UTF-16 de la ligne envoyée
    pub index: usize,
    pub longueur: usize,
    pub elements: Vec<Element>,
}

struct Moteur {
    enfant: Child,
    entree: ChildStdin,
    recu: Receiver<(u64, Reponse)>,
    pret: bool,
    prochain: u64,
    derniere: Instant,
    /// La dernière réponse obtenue : Tab juste après la liste automatique ne redemande rien
    cache: Option<(String, String, Reponse)>,
}

impl Drop for Moteur {
    fn drop(&mut self) {
        let _ = self.enfant.kill();
        let _ = self.enfant.wait();
    }
}

static MOTEUR: Mutex<Option<Moteur>> = Mutex::new(None);

/// Base64 standard (RFC 4648) : une dizaine de lignes valent mieux qu'une dépendance
pub(crate) fn base64(octets: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::with_capacity(octets.len().div_ceil(3) * 4);
    for bloc in octets.chunks(3) {
        let n = (bloc[0] as u32) << 16 | (*bloc.get(1).unwrap_or(&0) as u32) << 8 | *bloc.get(2).unwrap_or(&0) as u32;
        s.push(T[(n >> 18) as usize & 63] as char);
        s.push(T[(n >> 12) as usize & 63] as char);
        s.push(if bloc.len() > 1 { T[(n >> 6) as usize & 63] as char } else { '=' });
        s.push(if bloc.len() > 2 { T[n as usize & 63] as char } else { '=' });
    }
    s
}

/// Lit la sortie du processus et envoie chaque bloc complet. S'arrête quand le processus ferme sa sortie.
fn lire_blocs(lecteur: impl BufRead, envoi: mpsc::Sender<(u64, Reponse)>) {
    let mut courant: Option<(u64, Reponse)> = None;
    for ligne in lecteur.lines().map_while(Result::ok) {
        if let Some(id) = ligne.strip_prefix('\u{1e}') {
            if let (Some((n, rep)), Ok(id)) = (courant.take(), id.trim().parse::<u64>()) {
                if n == id && envoi.send((n, rep)).is_err() {
                    return;
                }
            }
        } else if let Some((_, rep)) = courant.as_mut() {
            let mut champs = ligne.splitn(4, '\u{1f}');
            if let (Some(liste), Some(texte), Some(type_ps)) = (champs.next(), champs.next(), champs.next()) {
                if rep.elements.len() < MAX_ELEMENTS {
                    let info = champs.next().unwrap_or("").to_string();
                    rep.elements.push(Element { liste: liste.into(), texte: texte.into(), type_ps: type_ps.into(), info });
                }
            }
        } else if let Some(tete) = ligne.strip_prefix('#') {
            let mut c = tete.split('\u{1f}');
            if let (Some(id), Some(i), Some(l)) = (c.next(), c.next(), c.next()) {
                if let (Ok(id), Ok(index), Ok(longueur)) = (id.parse(), i.parse(), l.trim().parse()) {
                    courant = Some((id, Reponse { index, longueur, elements: Vec::new() }));
                }
            }
        }
    }
}

impl Moteur {
    /// Lance le processus caché et l'échauffement. Rend `None` si PowerShell ne démarre pas (la table maison reste seule).
    fn lancer() -> Option<Moteur> {
        let mut enfant = Command::new("powershell.exe")
            .args(["-NoLogo", "-NoProfile", "-NonInteractive", "-Command", "-"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .ok()?;
        let (Some(mut entree), Some(sortie)) = (enfant.stdin.take(), enfant.stdout.take()) else {
            let _ = enfant.kill();
            return None;
        };
        let (envoi, recu) = mpsc::channel();
        std::thread::spawn(move || lire_blocs(BufReader::new(sortie), envoi));
        // L'échauffement : le premier TabExpansion2 charge le moteur (1,7 s mesuré) ; on le paie ici, pas sur une frappe
        let chauffe = format!("{SCRIPT}\r\n__sf 0 {} {}\r\n", base64(b"Get-Ch"), base64(b"C:\\"));
        if entree.write_all(chauffe.as_bytes()).and_then(|_| entree.flush()).is_err() {
            let _ = enfant.kill();
            return None;
        }
        std::thread::spawn(garde);
        Some(Moteur { enfant, entree, recu, pret: false, prochain: 1, derniere: Instant::now(), cache: None })
    }
}

/// Arrête le processus après `INACTIVITE` ; se termine quand il n'y en a plus
fn garde() {
    loop {
        std::thread::sleep(GUET);
        let Ok(mut verrou) = MOTEUR.lock() else { return };
        match verrou.as_ref() {
            None => return,
            Some(m) if m.derniere.elapsed() >= INACTIVITE => {
                *verrou = None;
                return;
            }
            _ => {}
        }
    }
}

/// Les complétions de PowerShell pour `ligne` (tout ce qui précède le curseur) dans `dossier`. `None` : pas de moteur (pas encore
/// chaud, trop lent, absent, désactivé) ; l'appelant garde alors ses sources maison. La première demande lance le processus.
pub fn demander(ligne: &str, dossier: &str, delai: Duration) -> Option<Reponse> {
    // Les tests unitaires ne lancent pas de second processus (un test dédié le fait exprès, par `demander_reel`)
    if cfg!(test) || std::env::var_os("SPACEFILES_SANS_MOTEUR_PS").is_some() {
        return None;
    }
    demander_reel(ligne, dossier, delai)
}

fn demander_reel(ligne: &str, dossier: &str, delai: Duration) -> Option<Reponse> {
    let mut verrou = MOTEUR.lock().ok()?;
    if verrou.is_none() {
        *verrou = Moteur::lancer();
        return None;
    }
    let m = verrou.as_mut()?;
    m.derniere = Instant::now();
    if !m.pret {
        // Le bloc 0 (échauffement) peut être arrivé ; les autres n'existent pas encore
        while let Ok((id, _)) = m.recu.try_recv() {
            if id == 0 {
                m.pret = true;
            }
        }
        if !m.pret {
            if matches!(m.enfant.try_wait(), Ok(Some(_)) | Err(_)) {
                *verrou = None;
            }
            return None;
        }
    }
    if let Some((l, d, rep)) = &m.cache {
        if l == ligne && d == dossier {
            return Some(rep.clone());
        }
    }
    let id = m.prochain;
    m.prochain += 1;
    let requete = format!("__sf {id} {} {}\r\n", base64(ligne.as_bytes()), base64(dossier.as_bytes()));
    if m.entree.write_all(requete.as_bytes()).and_then(|_| m.entree.flush()).is_err() {
        *verrou = None;
        return None;
    }
    let echeance = Instant::now() + delai;
    loop {
        let reste = echeance.saturating_duration_since(Instant::now());
        match m.recu.recv_timeout(reste) {
            Ok((n, rep)) if n == id => {
                m.cache = Some((ligne.to_string(), dossier.to_string(), rep.clone()));
                return Some(rep);
            }
            // Une réponse en retard d'une demande précédente : jetée
            Ok(_) => {}
            Err(RecvTimeoutError::Timeout) => return None,
            Err(RecvTimeoutError::Disconnected) => {
                *verrou = None;
                return None;
            }
        }
    }
}

/// Arrête le processus tout de suite (utile aux tests et à une future fermeture du panneau)
#[allow(dead_code)]
pub fn arreter() {
    if let Ok(mut v) = MOTEUR.lock() {
        *v = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn base64_donne_les_valeurs_de_la_rfc() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(b"foob"), "Zm9vYg==");
        assert_eq!(base64("é".as_bytes()), "w6k=");
    }

    #[test]
    fn la_sortie_se_decoupe_en_blocs_et_jette_ce_qui_est_incomplet() {
        let sortie = "bruit avant\n#0\u{1f}0\u{1f}6\nGet-ChildItem\u{1f}Get-ChildItem\u{1f}Command\u{1f}infos\n\u{1e}0\n\
                      #7\u{1f}4\u{1f}2\n#fichier\u{1f}'#fichier'\u{1f}ProviderItem\u{1f}\nx\u{1f}y\u{1f}Variable\u{1f}= a\u{1f}b\n\u{1e}7\n\
                      #8\u{1f}0\u{1f}0\na\u{1f}b\u{1f}Command\u{1f}\n";
        let (envoi, recu) = mpsc::channel();
        lire_blocs(Cursor::new(sortie), envoi);
        let blocs: Vec<(u64, Reponse)> = recu.try_iter().collect();
        assert_eq!(blocs.len(), 2, "le bloc 8 n'a pas de fin : jeté");
        assert_eq!(blocs[0].0, 0);
        assert_eq!(blocs[0].1.elements[0], Element { liste: "Get-ChildItem".into(), texte: "Get-ChildItem".into(), type_ps: "Command".into(), info: "infos".into() });
        assert_eq!((blocs[1].1.index, blocs[1].1.longueur), (4, 2));
        // une ligne de candidat qui commence par « # » n'ouvre pas un nouveau bloc
        assert_eq!(blocs[1].1.elements[0].liste, "#fichier");
        // une info qui contient le séparateur le garde
        assert_eq!(blocs[1].1.elements[1].info, "= a\u{1f}b");
    }

    /// Avec le vrai PowerShell (≈ 2 s) : le moteur chauffe, répond, rend les paramètres, la valeur d'une variable d'environnement
    /// et gère un dossier et des accents.
    #[test]
    fn le_vrai_powershell_complete_cmdlets_parametres_et_variables() {
        let attendre = |ligne: &str, dossier: &str| -> Reponse {
            let debut = Instant::now();
            loop {
                if let Some(r) = demander_reel(ligne, dossier, Duration::from_secs(5)) {
                    return r;
                }
                assert!(debut.elapsed() < Duration::from_secs(30), "PowerShell n'a pas répondu à {ligne:?} en 30 s");
                std::thread::sleep(Duration::from_millis(100));
            }
        };
        let r = attendre("Get-ChildIt", r"C:\");
        assert!(r.elements.iter().any(|e| e.texte == "Get-ChildItem"), "{r:?}");
        assert_eq!((r.index, r.longueur), (0, 11));
        let r = attendre("Get-ChildItem -Pa", r"C:\");
        assert!(r.elements.iter().any(|e| e.texte == "-Path"), "{r:?}");
        let r = attendre("$env:SystemRo", r"C:\");
        let e = r.elements.iter().find(|e| e.texte.eq_ignore_ascii_case("$env:SystemRoot")).expect("$env:SystemRoot");
        assert!(e.info.starts_with("= ") && e.info.len() > 3, "valeur courante en info : {e:?}");
        let r = attendre("Get-ChildItem Win", r"C:\");
        assert!(r.elements.iter().any(|e| e.texte.contains("Windows")), "{r:?}");
        // la même demande, tout de suite après, sort du cache sans nouvel aller-retour
        let debut = Instant::now();
        assert!(demander_reel("Get-ChildItem Win", r"C:\", Duration::from_millis(1)).is_some());
        assert!(debut.elapsed() < Duration::from_millis(50));
        arreter();
    }
}
