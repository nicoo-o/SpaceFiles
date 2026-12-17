// T8 : expliquer hors ligne la commande ou l'option tapée (touche F1 sur la ligne du terminal).
//
// Deux temps. F1 : l'explication de la table maison (`completion.rs`), instantanée, sans processus ni réseau. F1 encore :
// l'aide réelle du programme, lue à la demande (`git add -h`, `cargo build --help`, `Get-Help Get-ChildItem`, `dir /?`) et
// montrée telle quelle, en anglais le plus souvent. Aucune IA, aucun accès réseau de SpaceFiles.
//
// Sécurité : l'aide réelle ne lance que des commandes que la table connaît (programmes de `BASE`, commandes intégrées de cmd,
// cmdlets de PowerShell). Un programme inconnu n'est jamais exécuté avec `--help` : certains font autre chose que d'afficher
// une aide. Les noms passés à un processus sont validés (lettres, chiffres, `-`, `_`, `.`) et PowerShell reçoit le sien par
// une variable d'environnement, jamais collé dans le script.

use std::io::Read;
use std::os::windows::process::CommandExt;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

use super::completion::{description_entree, fiche_commande, mot_sous_curseur};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
/// Temps laissé à l'aide réelle avant de la tuer
const DELAI_AIDE: Duration = Duration::from_secs(8);
/// Largeur d'une ligne de la bulle, en caractères
pub const LARGEUR: usize = 72;
/// Lignes d'aide réelle gardées au plus (le reste est coupé, avec une mention)
const LIGNES_MAX: usize = 300;
/// Les commandes intégrées de cmd : seules à répondre à `/?` quand le terminal est en cmd
const INTERNES_CMD: &[&str] = &[
    "cd", "chdir", "cls", "copy", "del", "dir", "echo", "exit", "md", "mkdir", "move", "popd", "pushd", "rd", "ren", "rmdir", "set", "start", "tree",
    "type", "ver",
];

/// Ce que F1 un deuxième coup lancerait
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DemandeAide {
    /// Un programme de la base (`git`, `cargo`…), avec la sous-commande si le mot sous le curseur en est une
    Programme { programme: String, sous: Option<String> },
    /// Une cmdlet ou un alias de PowerShell : `Get-Help`
    PowerShell(String),
    /// Une commande intégrée de cmd : `/?`
    Cmd(String),
}

/// L'explication de la table maison : les lignes à montrer, et l'aide réelle que F1 un deuxième coup irait chercher
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Explication {
    pub lignes: Vec<String>,
    pub aide: Option<DemandeAide>,
}

/// Un nom que l'on peut confier à un processus sans qu'il y change de sens
fn valide(nom: &str) -> bool {
    !nom.is_empty() && nom.len() <= 64 && !nom.starts_with(['-', '.']) && nom.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

/// Explique la commande ou le mot sous le curseur de `ligne`. `cmd` : la ligne sera lue par cmd (badge CMD).
pub fn expliquer(ligne: &str, curseur: usize, cmd: bool) -> Explication {
    let m = mot_sous_curseur(ligne, curseur);
    if m.commande.is_empty() && m.mot.is_none() {
        return Explication { lignes: vec!["Rien à expliquer : tape une commande, puis F1.".into(), "Échap : fermer".into()], aide: None };
    }
    let fiche = fiche_commande(&m.commande);
    let mut lignes: Vec<String> = Vec::new();
    let mut aide: Option<DemandeAide> = None;
    // Le mot visé : une sous-commande ou une option ; hors rang 0, un autre mot est un argument
    let entree = match &m.mot {
        Some((rang, mot)) if *rang >= 1 => Some((mot.clone(), description_entree(&m.commande, mot))),
        _ => None,
    };
    match (&fiche, &entree) {
        (Some(f), Some((mot, Some(d)))) => {
            lignes.push(format!("{mot} : {d}"));
            lignes.push(format!("de {} : {}", f.nom, f.description));
            if f.programme && !mot.starts_with('-') {
                aide = Some(DemandeAide::Programme { programme: f.nom.clone(), sous: Some(mot.clone()) });
            }
        }
        (Some(f), Some((mot, None))) => {
            if mot.starts_with('-') {
                lignes.push(format!("{mot} : option que la table maison ne connaît pas pour {}.", f.nom));
            } else {
                lignes.push(format!("« {mot} » : un argument (fichier, dossier ou valeur), pas une sous-commande connue de {}.", f.nom));
            }
            lignes.push(format!("{} : {}", f.nom, f.description));
        }
        (Some(f), None) => {
            lignes.push(format!("{} : {}", f.nom, f.description));
            if f.programme {
                lignes.push(format!("{} sous-commandes et les options usuelles sont connues : Tab les liste.", f.sous_commandes));
            }
        }
        (None, Some((mot, _))) => {
            lignes.push(format!("{} : inconnue de la table maison (programme externe, alias ou script).", m.commande));
            lignes.push(format!("Le mot « {mot} » n'est pas expliqué."));
        }
        (None, None) => {
            lignes.push(format!("{} : inconnue de la table maison (programme externe, alias ou script).", m.commande));
        }
    }
    // L'aide réelle de la commande (ou du programme entier quand le mot visé n'est pas une sous-commande connue)
    if aide.is_none() {
        aide = match &fiche {
            Some(f) if f.programme => Some(DemandeAide::Programme { programme: f.nom.clone(), sous: None }),
            Some(f) if cmd && INTERNES_CMD.contains(&f.nom.to_lowercase().as_str()) => Some(DemandeAide::Cmd(f.nom.to_lowercase())),
            Some(f) => Some(DemandeAide::PowerShell(f.nom.clone())),
            // Une cmdlet que la table ne connaît pas : `Get-Help` ne l'exécute pas, il lit son aide
            None if !cmd && m.commande.contains('-') => Some(DemandeAide::PowerShell(m.commande.clone())),
            None => None,
        };
    }
    // Un nom invalide (guillemets, espaces, caractère spécial) ne part jamais à un processus
    if let Some(a) = &aide {
        let sain = match a {
            DemandeAide::Programme { programme, sous } => valide(programme) && sous.as_deref().is_none_or(valide),
            DemandeAide::PowerShell(n) | DemandeAide::Cmd(n) => valide(n),
        };
        if !sain {
            aide = None;
        }
    }
    lignes.push(match &aide {
        Some(_) => "F1 encore : l'aide réelle du programme (anglais) · Échap : fermer".into(),
        None => "Pas d'aide réelle pour cette commande · Échap : fermer".into(),
    });
    Explication { lignes: enrouler(&lignes, LARGEUR), aide }
}

/// Coupe chaque ligne à `largeur` caractères, de préférence sur un espace ; l'indentation de tête est reprise sur les suites
pub fn enrouler(lignes: &[String], largeur: usize) -> Vec<String> {
    let largeur = largeur.max(8);
    let mut sortie: Vec<String> = Vec::new();
    for ligne in lignes {
        let ligne = ligne.trim_end();
        if ligne.chars().count() <= largeur {
            sortie.push(ligne.to_string());
            continue;
        }
        let indent: String = ligne.chars().take_while(|c| *c == ' ').take(largeur / 2).collect();
        let mut reste: Vec<char> = ligne.chars().collect();
        let mut premiere = true;
        while !reste.is_empty() {
            let place = if premiere { largeur } else { largeur - indent.chars().count() };
            if reste.len() <= place {
                sortie.push(if premiere { reste.iter().collect() } else { format!("{indent}{}", reste.iter().collect::<String>()) });
                break;
            }
            // Dernier espace dans la fenêtre (après l'indentation) ; faute d'espace, coupe franche
            let coupe = reste[..=place].iter().rposition(|c| *c == ' ').filter(|&i| i > indent.chars().count()).unwrap_or(place);
            let morceau: String = reste[..coupe].iter().collect();
            sortie.push(if premiere { morceau.trim_end().to_string() } else { format!("{indent}{}", morceau.trim_end()) });
            reste.drain(..coupe);
            while reste.first() == Some(&' ') {
                reste.remove(0);
            }
            premiere = false;
        }
    }
    sortie
}

/// Ce qu'un processus d'aide a écrit, rendu montrable : UTF-8, sans séquences d'échappement ni caractères de contrôle,
/// tabulations en espaces, au plus `LIGNES_MAX` lignes
pub fn nettoyer(brut: &[u8]) -> Vec<String> {
    let texte = String::from_utf8_lossy(brut).replace('\r', "");
    let mut propre = String::with_capacity(texte.len());
    let mut chars = texte.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            // Séquence CSI : ESC [ … lettre
            '\u{1b}' => {
                if chars.peek() == Some(&'[') {
                    chars.next();
                    for s in chars.by_ref() {
                        if s.is_ascii_alphabetic() || s == '~' {
                            break;
                        }
                    }
                }
            }
            '\t' => propre.push_str("    "),
            '\n' => propre.push('\n'),
            c if c.is_control() => {}
            c => propre.push(c),
        }
    }
    let mut lignes: Vec<String> = propre.lines().map(|l| l.trim_end().to_string()).collect();
    while lignes.last().is_some_and(|l| l.is_empty()) {
        lignes.pop();
    }
    while lignes.first().is_some_and(|l| l.is_empty()) {
        lignes.remove(0);
    }
    if lignes.len() > LIGNES_MAX {
        lignes.truncate(LIGNES_MAX);
        lignes.push("… (aide coupée : lance la commande dans le terminal pour tout lire)".into());
    }
    lignes
}

/// Lance l'aide réelle (bloquant : à appeler depuis un fil à part) et rend ses lignes, déjà enroulées
pub fn lancer_aide(demande: &DemandeAide) -> Result<Vec<String>, String> {
    lancer_aide_delai(demande, DELAI_AIDE)
}

/// Même chose avec un délai choisi : les tests sur les vrais shells en prennent un large, car un poste chargé dépasse 8 s
pub(crate) fn lancer_aide_delai(demande: &DemandeAide, delai: Duration) -> Result<Vec<String>, String> {
    let mut c = match demande {
        DemandeAide::Programme { programme, sous } => {
            if !valide(programme) || !sous.as_deref().is_none_or(valide) {
                return Err("nom refusé".into());
            }
            // git affiche son manuel dans un navigateur avec --help : son résumé est `-h`
            let drapeau = if programme == "git" { "-h" } else { "--help" };
            let sous = sous.as_deref().map(|s| format!(" {s}")).unwrap_or_default();
            via_cmd(&format!("{programme}{sous} {drapeau}"))
        }
        DemandeAide::Cmd(nom) => {
            if !valide(nom) {
                return Err("nom refusé".into());
            }
            via_cmd(&format!("{nom} /?"))
        }
        DemandeAide::PowerShell(nom) => {
            if !valide(nom) {
                return Err("nom refusé".into());
            }
            let mut c = Command::new("powershell.exe");
            c.args([
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                "[Console]::OutputEncoding=[Text.Encoding]::UTF8; Get-Help $env:SF_AIDE | Out-String -Width 100",
            ]);
            c.env("SF_AIDE", nom);
            c
        }
    };
    c.env("NO_COLOR", "1").stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).creation_flags(CREATE_NO_WINDOW);
    let mut enfant = c.spawn().map_err(|e| format!("lancement impossible : {e}"))?;
    let mut sortie = enfant.stdout.take().ok_or("sortie illisible")?;
    let (tx, rx) = mpsc::channel::<Vec<u8>>();
    // Un fil lit : si un petit-fils garde le tube ouvert après la mort du processus, ce fil seul reste en attente
    let _ = std::thread::Builder::new().name("terminal-aide".into()).spawn(move || {
        let mut octets = Vec::new();
        let _ = sortie.by_ref().take(2_000_000).read_to_end(&mut octets);
        let _ = tx.send(octets);
    });
    match rx.recv_timeout(delai) {
        Ok(octets) => {
            let _ = enfant.wait();
            let lignes = nettoyer(&octets);
            if lignes.is_empty() {
                Err("le programme n'a rien affiché".into())
            } else {
                Ok(enrouler(&lignes, LARGEUR))
            }
        }
        Err(_) => {
            let _ = enfant.kill();
            let _ = enfant.wait();
            Err(format!("pas de réponse en {} secondes", delai.as_secs()))
        }
    }
}

/// `cmd /d /c chcp 65001 & <commande> 2>&1` : les accents des commandes intégrées arrivent en UTF-8 et les erreurs avec
/// la sortie. La commande est déjà validée mot à mot : le texte brut ne contient que des lettres, chiffres, `-`, `_`, `.`, `/?`.
fn via_cmd(commande: &str) -> Command {
    let mut c = Command::new("cmd.exe");
    c.raw_arg(format!("/d /c chcp 65001>nul&{commande} 2>&1"));
    c
}

#[cfg(test)]
mod tests;
