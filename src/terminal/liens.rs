// T9 : liens entre l'explorateur et le terminal, sans Win32. Deux sens : des chemins de l'explorateur deviennent du texte sûr
// pour la ligne de commande (guillemets, accents, espaces), et un chemin écrit dans la sortie du terminal (`src\main.rs:42`)
// est retrouvé sous la souris pour s'ouvrir dans SpaceFiles.

/// Caractères qui obligent à citer un chemin pour PowerShell (espace, séparateurs, opérateurs, jokers, variables)
const A_CITER: &str = " &;()[]{}'$,`@#%^!=+~\"";

/// Un chemin prêt à être collé sur la ligne de commande. Sans caractère spécial, il reste nu (lisible et complétable) ; sinon
/// il est cité : entre guillemets doubles, sauf s'il contient `$` ou un accent grave (PowerShell les développerait dans des
/// guillemets doubles) : alors entre apostrophes, dont l'apostrophe est doublée. Les accents et lettres non latines ne
/// demandent rien (la ligne est de l'UTF-8 de bout en bout, voir `Saisie`).
pub fn citer(chemin: &str) -> String {
    if chemin.is_empty() {
        return "\"\"".to_string();
    }
    if !chemin.chars().any(|c| A_CITER.contains(c)) {
        return chemin.to_string();
    }
    if chemin.contains('$') || chemin.contains('`') {
        return format!("'{}'", chemin.replace('\'', "''"));
    }
    // Un antislash final devant le guillemet fermant ne protège rien en PowerShell, mais cmd et les programmes qui relisent
    // la ligne le prennent pour un échappement : on le double (`"C:\a b\"` devient `"C:\a b\\"`) seulement dans ce cas.
    let mut s = chemin.to_string();
    if s.ends_with('\\') {
        s.push('\\');
    }
    format!("\"{s}\"")
}

/// Les chemins collés à la suite, séparés par une espace. `apres` : ce qui précède sur la ligne (une espace est ajoutée si
/// la ligne n'est pas vide et ne finit pas déjà par une espace) ; un espace final est ajouté pour taper la suite.
pub fn joindre(chemins: &[String], apres_texte: &str) -> String {
    if chemins.is_empty() {
        return String::new();
    }
    let mut sortie = String::new();
    if !apres_texte.is_empty() && !apres_texte.ends_with([' ', '\t']) {
        sortie.push(' ');
    }
    let cites: Vec<String> = chemins.iter().map(|c| citer(c)).collect();
    sortie.push_str(&cites.join(" "));
    sortie.push(' ');
    sortie
}

/// Un chemin repéré dans une ligne de la sortie du terminal
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lien {
    /// Rang (en caractères) du premier caractère du lien dans la ligne
    pub debut: usize,
    /// Rang (en caractères) après le dernier
    pub fin: usize,
    pub chemin: String,
    /// `fichier:12` ou `fichier:12:5` : la ligne visée
    pub ligne: Option<u32>,
}

fn est_lettre_de_lecteur(c: char) -> bool {
    c.is_ascii_alphabetic()
}

/// Caractères interdits dans un nom de fichier Windows (sauf `\` et `:` traités à part)
fn interdit_dans_nom(c: char) -> bool {
    matches!(c, '<' | '>' | '"' | '|' | '?' | '*') || c.is_control()
}

/// Cherche dans `texte` le chemin qui couvre le caractère de rang `rang`. Reconnaît : `C:\dossier\fichier.rs`, `C:\a b\c`
/// seulement entre guillemets, un chemin relatif contenant un `\` ou un `/` (`src\main.rs`, `./x.rs`, `..\y`), et le suffixe
/// `:ligne` ou `:ligne:colonne`. Un nom nu (`Cargo.toml`) sans séparateur n'est un
/// lien que s'il porte un `:ligne` : sinon trop de texte ordinaire (`v1.2`, `a.b`) le serait. Rien n'est lu sur le disque ici :
/// l'appelant vérifie que le chemin existe avant de le montrer cliquable.
pub fn lien_sous(texte: &str, rang: usize) -> Option<Lien> {
    let c: Vec<char> = texte.chars().collect();
    if rang >= c.len() || c[rang].is_whitespace() {
        return None;
    }
    // Entre guillemets : le chemin est ce qui est entre eux (il peut contenir des espaces)
    if let Some(l) = lien_entre_guillemets(&c, rang) {
        return Some(l);
    }
    let est_sep = |ch: char| ch.is_whitespace() || matches!(ch, '"' | '\'' | '<' | '>' | '|' | '(' | ')' | '[' | ']' | '{' | '}' | ',' | ';');
    // Le `:` du suffixe de ligne ne coupe pas ; on étend à tout ce qui n'est pas séparateur
    let mut d = rang;
    while d > 0 && !est_sep(c[d - 1]) {
        d -= 1;
    }
    let mut f = rang + 1;
    while f < c.len() && !est_sep(c[f]) {
        f += 1;
    }
    analyser(&c, d, f)
}

fn lien_entre_guillemets(c: &[char], rang: usize) -> Option<Lien> {
    // Le guillemet ouvrant le plus proche à gauche, en comptant les guillemets : un nombre impair avant le rang = on est dedans
    let avant = c[..rang].iter().filter(|&&x| x == '"').count();
    if c[rang] == '"' || avant % 2 == 0 {
        return None;
    }
    let ouvrant = c[..rang].iter().rposition(|&x| x == '"')?;
    let fermant = c[rang..].iter().position(|&x| x == '"').map(|p| p + rang)?;
    analyser(c, ouvrant + 1, fermant)
}

/// Lit `c[d..f]` : chemin, puis éventuellement `:ligne[:colonne]` ou `(ligne[,colonne])`
fn analyser(c: &[char], d: usize, f: usize) -> Option<Lien> {
    // Ponctuation de phrase en fin de mot (`voir src\a.rs.`, `src\a.rs:`) : retirée
    let mut f = f;
    while f > d && matches!(c[f - 1], '.' | ':' | '!' | ';') {
        f -= 1;
    }
    if f <= d {
        return None;
    }
    let mot: String = c[d..f].iter().collect();
    let (chemin, ligne) = separer_ligne(&mot);
    if chemin.is_empty() || chemin.chars().any(|ch| ch != ':' && interdit_dans_nom(ch)) {
        return None;
    }
    let avec_separateur = chemin.contains('\\') || chemin.contains('/');
    let lecteur = {
        let mut it = chemin.chars();
        matches!((it.next(), it.next()), (Some(a), Some(':')) if est_lettre_de_lecteur(a))
    };
    // Le `:` n'est permis qu'en deuxième position (lecteur)
    if chemin.char_indices().any(|(i, ch)| ch == ':' && i != 1) || (chemin.contains(':') && !lecteur) {
        return None;
    }
    // Un nom nu ne vaut lien que s'il a une extension et un numéro de ligne
    let nom_nu_valide = ligne.is_some() && chemin.rsplit_once('.').is_some_and(|(a, ext)| !a.is_empty() && !ext.is_empty());
    if !(avec_separateur || lecteur || nom_nu_valide) {
        return None;
    }
    // Une adresse (http://…, file://…) n'est pas un chemin de fichier local
    if chemin.contains("://") {
        return None;
    }
    Some(Lien { debut: d, fin: f, chemin: chemin.to_string(), ligne })
}

/// `src\a.rs:12:5` → (`src\a.rs`, 12) ; `src\a.rs(12,5)` → (`src\a.rs`, 12) ; sans suffixe : (mot, None)
fn separer_ligne(mot: &str) -> (&str, Option<u32>) {
    // `:colonne` puis `:ligne`
    let mut reste = mot;
    let mut nombres: Vec<u32> = Vec::new();
    while nombres.len() < 2 {
        let Some(i) = reste.rfind(':') else { break };
        // Le `:` du lecteur (position 1) n'est jamais un suffixe
        if i == 1 {
            break;
        }
        match reste[i + 1..].parse::<u32>() {
            Ok(n) => {
                nombres.push(n);
                reste = &reste[..i];
            }
            Err(_) => break,
        }
    }
    // Le dernier retiré (le plus à gauche) est la ligne
    (reste, nombres.last().copied())
}

#[cfg(test)]
mod tests;
