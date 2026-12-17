// T13 : relais de la palette et du menu d'un fichier vers le terminal, module pur (ni fenêtre ni shell). Une commande tapée
// après `>` dans la palette, ou le modèle « EXÉCUTER DANS LE TERMINAL » du menu d'un fichier, devient une ligne posée sur la
// ligne de saisie du terminal : `{fichier}` y est remplacé par les éléments choisis, cités selon le shell qui recevra la ligne
// (règles de T6, `melange::decider`). D-T9 (choix proposé le 22/11/2026) : la ligne est seulement posée, jamais lancée ;
// l'auteur la relit et valide par Entrée, ce qui tient lieu de confirmation (§ 5 du plan).

use super::liens;
use super::melange::decider;
use super::session::Shell;

/// La marque remplacée par les éléments choisis
pub const MARQUE: &str = "{fichier}";

/// T14 : la marque remplacée par le dossier ouvert dans l'explorateur
pub const MARQUE_DOSSIER: &str = "{dossier}";

/// Le modèle du menu d'un programme : l'opérateur d'appel `&` exécute un chemin cité (sans lui, PowerShell afficherait la
/// chaîne au lieu de lancer le programme) ; l'espace final laisse taper des arguments
pub const MODELE_PROGRAMME: &str = "& {fichier} ";

/// Extensions qu'on lance depuis la ligne de commande (le menu d'un fichier ne propose l'entrée que pour elles)
pub fn est_executable(ext: &str) -> bool {
    matches!(ext.to_ascii_lowercase().as_str(), "exe" | "com" | "bat" | "cmd" | "ps1" | "msi")
}

/// Pourquoi une commande n'est pas posée
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refus {
    /// Rien après `>`
    Vide,
    /// `{fichier}` sans élément choisi
    SansFichier,
    /// `{dossier}` sans dossier ouvert dans l'explorateur
    SansDossier,
    /// Plusieurs lignes : jamais posées d'un bloc (une ligne qui se lancerait seule au collage)
    Multiligne,
}

impl Refus {
    pub fn message(self) -> &'static str {
        match self {
            Refus::Vide => "TAPEZ UNE COMMANDE APRÈS >",
            Refus::SansFichier => "{FICHIER} : AUCUN ÉLÉMENT CHOISI",
            Refus::SansDossier => "{DOSSIER} : AUCUN DOSSIER OUVERT",
            Refus::Multiligne => "UNE SEULE LIGNE À LA FOIS",
        }
    }
}

/// Caractères qui obligent à citer un chemin pour cmd (séparateurs et opérateurs de cmd)
const A_CITER_CMD: &str = " &()[]{}^=;!'+,`~%";

/// Un chemin cité pour cmd : entre guillemets doubles seulement (cmd ne connaît pas les apostrophes et ne développe pas `$`).
/// L'antislash final est doublé comme dans `liens::citer`. Limite : un `%NOM%` dans un nom de dossier est développé par cmd
/// même entre guillemets ; on ne peut pas l'échapper sur une ligne envoyée par `cmd /c`.
pub fn citer_cmd(chemin: &str) -> String {
    if chemin.is_empty() {
        return "\"\"".to_string();
    }
    if !chemin.chars().any(|c| A_CITER_CMD.contains(c)) {
        return chemin.to_string();
    }
    let mut s = chemin.to_string();
    if s.ends_with('\\') {
        s.push('\\');
    }
    format!("\"{s}\"")
}

/// La ligne à poser sur la saisie du terminal, sans dossier (palette `>`, menu d'un programme). Voir `preparer_avec`.
pub fn preparer(modele: &str, chemins: &[String]) -> Result<String, Refus> {
    preparer_avec(modele, chemins, None)
}

/// La ligne à poser sur la saisie du terminal. Le shell qui la recevra est décidé sur le modèle (marques remplacées par un mot
/// neutre), pour que le nom d'un fichier ne change pas la décision : un chemin contenant `%PATH%` ou ` & ` ferait passer une
/// ligne PowerShell à cmd. Si la ligne finale serait quand même classée autrement que le modèle, le préfixe `ps:` ou `cmd:` de
/// T6 la garde au bon shell. T14 : `{fichier}` devient les éléments choisis, `{dossier}` le dossier ouvert ; une seule passe sur
/// le modèle, pour qu'un nom de fichier qui contiendrait `{dossier}` ne soit jamais remplacé à son tour.
pub fn preparer_avec(modele: &str, chemins: &[String], dossier: Option<&str>) -> Result<String, Refus> {
    if modele.contains(['\n', '\r']) {
        return Err(Refus::Multiligne);
    }
    let modele = modele.trim_start();
    if modele.trim().is_empty() {
        return Err(Refus::Vide);
    }
    let veut_fichier = modele.contains(MARQUE);
    let veut_dossier = modele.contains(MARQUE_DOSSIER);
    if !veut_fichier && !veut_dossier {
        return Ok(modele.to_string());
    }
    if veut_fichier && chemins.is_empty() {
        return Err(Refus::SansFichier);
    }
    let dossier = dossier.filter(|d| !d.is_empty());
    if veut_dossier && dossier.is_none() {
        return Err(Refus::SansDossier);
    }
    // Un chemin ne contient jamais de retour à la ligne sous Windows ; on le refuse tout de même plutôt que de le coller
    if chemins.iter().map(String::as_str).chain(dossier).any(|c| c.contains(['\n', '\r'])) {
        return Err(Refus::Multiligne);
    }
    let attendu = decider(&modele.replace(MARQUE, "fichier").replace(MARQUE_DOSSIER, "dossier")).shell;
    let citer = |c: &str| match attendu {
        Shell::Cmd => citer_cmd(c),
        Shell::PowerShell => liens::citer(c),
    };
    let fichiers = chemins.iter().map(|c| citer(c)).collect::<Vec<_>>().join(" ");
    let dossier_cite = dossier.map(citer).unwrap_or_default();
    let mut ligne = String::with_capacity(modele.len() + fichiers.len() + dossier_cite.len());
    let mut reste = modele;
    while let Some((i, marque, valeur)) = prochaine_marque(reste, &fichiers, &dossier_cite) {
        ligne.push_str(&reste[..i]);
        ligne.push_str(valeur);
        reste = &reste[i + marque.len()..];
    }
    ligne.push_str(reste);
    if decider(&ligne).shell == attendu {
        return Ok(ligne);
    }
    Ok(match attendu {
        Shell::PowerShell => format!("ps: {ligne}"),
        Shell::Cmd => format!("cmd: {ligne}"),
    })
}

/// La première marque de `texte` (position, marque, valeur à y mettre)
fn prochaine_marque<'a>(texte: &str, fichiers: &'a str, dossier: &'a str) -> Option<(usize, &'static str, &'a str)> {
    match (texte.find(MARQUE), texte.find(MARQUE_DOSSIER)) {
        (Some(f), Some(d)) if d < f => Some((d, MARQUE_DOSSIER, dossier)),
        (Some(f), _) => Some((f, MARQUE, fichiers)),
        (None, Some(d)) => Some((d, MARQUE_DOSSIER, dossier)),
        (None, None) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(c: &[&str]) -> Vec<String> {
        c.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn sans_marque_la_commande_reste_telle_quelle() {
        assert_eq!(preparer("git status", &[]), Ok("git status".to_string()));
        assert_eq!(preparer("   cargo build ", &v(&["C:\\x"])), Ok("cargo build ".to_string()));
    }

    #[test]
    fn vide_et_multiligne_refuses() {
        assert_eq!(preparer("", &[]), Err(Refus::Vide));
        assert_eq!(preparer("   ", &[]), Err(Refus::Vide));
        assert_eq!(preparer("echo a\necho b", &[]), Err(Refus::Multiligne));
        assert_eq!(preparer("echo a\r", &[]), Err(Refus::Multiligne));
        assert_eq!(preparer("type {fichier}", &v(&["C:\\a\nb"])), Err(Refus::Multiligne));
    }

    #[test]
    fn marque_sans_selection_refusee() {
        assert_eq!(preparer("code {fichier}", &[]), Err(Refus::SansFichier));
    }

    #[test]
    fn chemin_powershell_avec_espaces_et_accents() {
        let l = preparer("& {fichier} ", &v(&["C:\\Program Files\\Été\\outil.exe"])).unwrap();
        assert_eq!(l, "& \"C:\\Program Files\\Été\\outil.exe\" ");
        assert_eq!(decider(&l).shell, Shell::PowerShell);
        // Accents sans espace : rien à citer (la ligne est de l'UTF-8 de bout en bout)
        assert_eq!(preparer("code {fichier}", &v(&["C:\\Données\\é.txt"])).unwrap(), "code C:\\Données\\é.txt");
    }

    #[test]
    fn chemin_powershell_avec_dollar_et_apostrophe() {
        let l = preparer("Get-Item {fichier}", &v(&["C:\\a $b\\l'été.txt"])).unwrap();
        assert_eq!(l, "Get-Item 'C:\\a $b\\l''été.txt'");
    }

    #[test]
    fn plusieurs_elements_separes_par_une_espace() {
        let l = preparer("code {fichier}", &v(&["C:\\a b\\x.rs", "C:\\c\\y.rs"])).unwrap();
        assert_eq!(l, "code \"C:\\a b\\x.rs\" C:\\c\\y.rs");
    }

    #[test]
    fn modele_cmd_cite_en_guillemets_doubles() {
        // `dir /b` est du cmd (T6) : jamais d'apostrophes, même avec `$` ou `'`
        let l = preparer("dir /b {fichier}", &v(&["C:\\a $b\\l'été"])).unwrap();
        assert_eq!(l, "dir /b \"C:\\a $b\\l'été\"");
        let d = decider(&l);
        assert_eq!(d.shell, Shell::Cmd);
        assert_eq!(d.envoi, "cmd --% /s /c \"dir /b \"C:\\a $b\\l'été\"\"");
        // Préfixe explicite
        let l = preparer("cmd: type {fichier}", &v(&["C:\\x y\\z.txt"])).unwrap();
        assert_eq!(l, "cmd: type \"C:\\x y\\z.txt\"");
        assert_eq!(decider(&l).shell, Shell::Cmd);
    }

    #[test]
    fn un_nom_de_fichier_ne_fait_pas_changer_de_shell() {
        // `%PATH%` dans un nom ferait classer la ligne en cmd (T6) : `ps:` la garde à PowerShell
        let l = preparer("& {fichier}", &v(&["C:\\x%PATH%\\y.exe"])).unwrap();
        assert_eq!(l, "ps: & \"C:\\x%PATH%\\y.exe\"");
        let d = decider(&l);
        assert_eq!(d.shell, Shell::PowerShell);
        assert_eq!(d.envoi, "& \"C:\\x%PATH%\\y.exe\"");
    }

    #[test]
    fn citation_cmd() {
        assert_eq!(citer_cmd("C:\\a\\b.txt"), "C:\\a\\b.txt");
        assert_eq!(citer_cmd("C:\\a b\\"), "\"C:\\a b\\\\\"");
        assert_eq!(citer_cmd("C:\\R&D\\x"), "\"C:\\R&D\\x\"");
        assert_eq!(citer_cmd(""), "\"\"");
    }

    #[test]
    fn extensions_executables() {
        assert!(est_executable("EXE") && est_executable("ps1") && est_executable("bat"));
        assert!(!est_executable("txt") && !est_executable(""));
    }

    #[test]
    fn marque_dossier_citee_selon_le_shell() {
        // PowerShell : guillemets simples doublés
        assert_eq!(
            preparer_avec("Get-ChildItem {dossier}", &[], Some(r"C:\l'a $b")).unwrap(),
            r"Get-ChildItem 'C:\l''a $b'"
        );
        assert_eq!(
            preparer_avec("Set-Location {dossier}", &[], Some(r"C:\Mes Projets\Été")).unwrap(),
            r#"Set-Location "C:\Mes Projets\Été""#
        );
        // cmd : guillemets doubles seulement
        assert_eq!(preparer_avec("dir /b {dossier}", &[], Some(r"C:\R&D\x")).unwrap(), r#"dir /b "C:\R&D\x""#);
    }

    #[test]
    fn fichier_et_dossier_ensemble_dans_un_seul_passage() {
        let l = preparer_avec("ffmpeg -i {fichier} -f {dossier}", &v(&[r"C:\a b\x.mp4", r"C:\c\{dossier}.mp4"]), Some(r"C:\out")).unwrap();
        assert!(l.contains(r"C:\c\{dossier}.mp4") && l.ends_with(r"-f C:\out"), "{l}");
        // Un dossier contenant `{fichier}` n'est pas remplacé à son tour
        let l = preparer_avec("tool {dossier} {fichier}", &v(&[r"C:\f.txt"]), Some(r"C:\{fichier}")).unwrap();
        assert_eq!(l, r#"tool "C:\{fichier}" C:\f.txt"#);
    }

    #[test]
    fn dossier_sans_dossier_refuse() {
        assert_eq!(preparer_avec("cd {dossier}", &[], None), Err(Refus::SansDossier));
        assert_eq!(preparer_avec("cd {dossier}", &[], Some("")), Err(Refus::SansDossier));
        assert_eq!(preparer_avec("x {dossier} {fichier}", &[], Some(r"C:\a")), Err(Refus::SansFichier));
        assert_eq!(preparer_avec("x {dossier}", &[], Some("C:\\a\nb")), Err(Refus::Multiligne));
        // Sans marque dossier, l'absence de dossier ne gêne pas
        assert_eq!(preparer_avec("git status", &[], None), Ok("git status".to_string()));
    }

    #[test]
    fn un_dossier_avec_pourcent_ne_change_pas_de_shell() {
        let l = preparer_avec("Get-ChildItem {dossier}", &[], Some(r"C:\x%PATH%\y")).unwrap();
        assert!(l.starts_with("ps: "), "{l}");
        assert_eq!(decider(&l).shell, Shell::PowerShell);
    }
}
