// T16 : reconnaître, dans la sortie du terminal, une ligne de `dir` (cmd) ou de `Get-ChildItem` / `ls` (PowerShell) et en tirer le
// nom du fichier ou du dossier, pour que cette ligne se comporte comme une ligne de la liste (Ctrl+clic = montrer dans
// SpaceFiles). Module pur : aucun accès au disque ; l'appelant vérifie que le chemin existe.
//
// Les formats viennent de vraies sorties lancées sur un Windows en français (cmd et PowerShell 5.1, date `22-11-26`, tailles avec
// point de milliers). Les variantes anglaises (date `11/22/2026`, `10:00 AM`, tailles avec virgule) suivent les mêmes colonnes
// mais n'ont pas été capturées ici. Une ligne qui ne tient pas exactement dans ces colonnes n'est pas reconnue : on ne
// devine jamais, elle reste du texte simple.

/// Une entrée reconnue dans une ligne de liste
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entree {
    /// Rang (en caractères) du premier caractère du nom dans la ligne
    pub debut: usize,
    /// Rang après le dernier caractère du nom
    pub fin: usize,
    pub nom: String,
    /// Dossier (`<DIR>`, `<JUNCTION>`, mode `d…`) ; faux pour un fichier
    pub dossier: bool,
}

/// Décalage fixe de `dir` : la colonne du nom commence 19 caractères après la fin de l'heure (4 espaces, un champ de 14
/// caractères aligné à droite pour la taille ou `<DIR>`, une espace). Vérifié sur la sortie réelle, en 24 h et avec AM/PM.
const DECALAGE_NOM_CMD: usize = 19;

fn est_separateur_date(c: char) -> bool {
    matches!(c, '/' | '.' | '-')
}

/// Lit une date (`22-11-26`, `22/11/2026`, `11/22/2026`, `22.11.2026`) à partir de `i` ; rend le rang après elle
fn lire_date(c: &[char], i: usize) -> Option<usize> {
    let mut j = i;
    let (mut chiffres, mut separateurs) = (0, 0);
    while j < c.len() && (c[j].is_ascii_digit() || est_separateur_date(c[j])) {
        if c[j].is_ascii_digit() {
            chiffres += 1;
        } else {
            separateurs += 1;
        }
        j += 1;
    }
    (c.get(i).is_some_and(char::is_ascii_digit) && separateurs == 2 && (4..=8).contains(&chiffres)).then_some(j)
}

/// Lit une heure (`19:15`, `9:05`, `19:15:03`) puis un éventuel ` AM` / ` PM` ; rend le rang après elle
fn lire_heure(c: &[char], i: usize) -> Option<usize> {
    let mut j = i;
    let mut chiffres = 0;
    while j < c.len() && c[j].is_ascii_digit() && chiffres < 2 {
        j += 1;
        chiffres += 1;
    }
    if chiffres == 0 || c.get(j) != Some(&':') {
        return None;
    }
    j += 1;
    let debut_minutes = j;
    while j < c.len() && c[j].is_ascii_digit() && j - debut_minutes < 2 {
        j += 1;
    }
    if j - debut_minutes != 2 {
        return None;
    }
    // Secondes facultatives
    if c.get(j) == Some(&':') && c.get(j + 1).is_some_and(char::is_ascii_digit) && c.get(j + 2).is_some_and(char::is_ascii_digit) {
        j += 3;
    }
    if c.get(j) == Some(&' ') {
        let suite: String = c.iter().skip(j + 1).take(2).collect::<String>().to_uppercase();
        if suite == "AM" || suite == "PM" {
            j += 3;
        }
    }
    Some(j)
}

fn saute_espaces(c: &[char], mut i: usize) -> usize {
    while i < c.len() && c[i] == ' ' {
        i += 1;
    }
    i
}

/// Le nom, sans les espaces finales ; `.` et `..` ne sont pas des entrées utiles
fn fabriquer(c: &[char], debut: usize, dossier: bool) -> Option<Entree> {
    let mut fin = c.len();
    while fin > debut && c[fin - 1].is_whitespace() {
        fin -= 1;
    }
    if fin <= debut {
        return None;
    }
    let nom: String = c[debut..fin].iter().collect();
    if nom == "." || nom == ".." || nom.chars().any(|ch| matches!(ch, '<' | '>' | '"' | '|' | '?' | '*' | '/' | '\\') || ch.is_control()) {
        return None;
    }
    Some(Entree { debut, fin, nom, dossier })
}

/// Une ligne de `dir` : `22-11-26  19:15             1.502 2024 rapport.txt` ou `22-11-26  19:15    <DIR>          Dos sier`
fn ligne_cmd(c: &[char]) -> Option<Entree> {
    let apres_date = lire_date(c, 0)?;
    let debut_heure = saute_espaces(c, apres_date);
    if debut_heure == apres_date {
        return None;
    }
    let t = lire_heure(c, debut_heure)?;
    let debut_nom = t + DECALAGE_NOM_CMD;
    // Le nom commence juste après une espace, sur un caractère visible ; sinon le décalage n'est pas celui de `dir`
    if c.len() <= debut_nom || c[debut_nom - 1] != ' ' || c[debut_nom] == ' ' {
        return None;
    }
    let champ: String = c[t..debut_nom - 1].iter().collect();
    let champ = champ.trim_matches(' ');
    if champ.is_empty() {
        return None;
    }
    let dossier = if champ.starts_with('<') && champ.ends_with('>') && !champ[1..champ.len() - 1].contains([' ', '<', '>']) {
        true
    } else if champ.chars().next().is_some_and(|ch| ch.is_ascii_digit())
        && champ.chars().last().is_some_and(|ch| ch.is_ascii_digit())
        && champ.chars().all(|ch| ch.is_ascii_digit() || matches!(ch, '.' | ',' | ' ' | '\u{a0}' | '\u{202f}'))
    {
        false
    } else {
        return None;
    };
    fabriquer(c, debut_nom, dossier)
}

/// Une ligne de `Get-ChildItem` : `-a----          22-11-26     19:15           1502 2024 rapport.txt` ou
/// `d-----          22-11-26     19:15                Dos sier`
fn ligne_powershell(c: &[char]) -> Option<Entree> {
    let mut i = 0;
    while i < c.len() && "dlarhsec-".contains(c[i]) {
        i += 1;
    }
    // Le mode (5 à 7 caractères) suivi d'une espace ; `l` (lien) n'est pas géré : on ne sait pas s'il porte une taille
    if !(5..=7).contains(&i) || c.get(i) != Some(&' ') || c[0] == 'l' {
        return None;
    }
    let dossier = c[0] == 'd';
    let debut_date = saute_espaces(c, i);
    let apres_date = lire_date(c, debut_date)?;
    let debut_heure = saute_espaces(c, apres_date);
    if debut_heure == apres_date {
        return None;
    }
    let apres_heure = lire_heure(c, debut_heure)?;
    let mut debut = saute_espaces(c, apres_heure);
    if debut == apres_heure {
        return None;
    }
    if !dossier {
        // Un fichier porte sa taille (chiffres seuls), puis une espace, puis le nom
        let debut_taille = debut;
        while debut < c.len() && c[debut].is_ascii_digit() {
            debut += 1;
        }
        if debut == debut_taille || c.get(debut) != Some(&' ') {
            return None;
        }
        debut = saute_espaces(c, debut);
    }
    if debut >= c.len() {
        return None;
    }
    fabriquer(c, debut, dossier)
}

/// L'entrée de liste que contient `texte` (une rangée du terminal), si c'est une ligne de `dir` ou de `Get-ChildItem`
pub fn entree_de_ligne(texte: &str) -> Option<Entree> {
    let c: Vec<char> = texte.chars().collect();
    ligne_cmd(&c).or_else(|| ligne_powershell(&c))
}

fn minuscules_sans_accents(texte: &str) -> Vec<char> {
    texte
        .chars()
        .map(|c| match c.to_lowercase().next().unwrap_or(c) {
            'é' | 'è' | 'ê' => 'e',
            x => x,
        })
        .collect()
}

/// Le dossier annoncé par l'en-tête d'un groupe (` Répertoire de C:\x` de `dir`, `    Répertoire : C:\x` de PowerShell,
/// versions anglaises `Directory of` et `Directory:`). Sert à résoudre les noms listés sous un `dir /s` ou un
/// `Get-ChildItem -Recurse`, où le dossier change d'un groupe à l'autre.
pub fn dossier_annonce(texte: &str) -> Option<String> {
    let t = texte.trim_start();
    let n = minuscules_sans_accents(t);
    for prefixe in ["repertoire de ", "repertoire : ", "repertoire :", "directory of ", "directory: ", "directory:"] {
        let p: Vec<char> = prefixe.chars().collect();
        if n.starts_with(&p) {
            let reste: String = t.chars().skip(p.len()).collect();
            let reste = reste.trim();
            let c: Vec<char> = reste.chars().collect();
            let lecteur = c.len() >= 3 && c[0].is_ascii_alphabetic() && c[1] == ':' && c[2] == '\\';
            if lecteur || reste.starts_with("\\\\") {
                return Some(reste.to_string());
            }
            return None;
        }
    }
    None
}

#[cfg(test)]
mod tests;
