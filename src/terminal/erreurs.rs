// T15 : expliquer en français les erreurs fréquentes d'une commande qui vient d'échouer (F1 sur une ligne vide).
//
// Table maison, sans réseau ni processus : on lit le texte de la sortie du dernier bloc (T12) et on le compare à quelques
// messages connus de cmd et de PowerShell, en français comme en anglais (le shell parle la langue du système). Les
// messages ci-dessous viennent de vraies sorties lancées sur un Windows en français (voir `tests.rs`) ; « accès refusé » et
// « disque plein » sont les libellés standard de Windows, non captures ici. Une sortie non reconnue ne donne rien : on ne
// devine jamais.

/// Les familles d'erreurs reconnues
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Genre {
    /// Le fichier est ouvert par un autre programme
    FichierUtilise,
    AccesRefuse,
    CommandeInconnue,
    /// Fichier, dossier ou chemin qui n'existe pas
    Introuvable,
    DisqueRempli,
}

/// Minuscules, sans accents, apostrophe droite : « Accès refusé » et « acces refuse » se comparent égaux
fn normaliser(texte: &str) -> String {
    texte
        .chars()
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'à' | 'â' | 'ä' => 'a',
            'î' | 'ï' => 'i',
            'ô' | 'ö' => 'o',
            'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            '’' | '‘' | '`' => '\'',
            c => c,
        })
        .collect()
}

fn contient(texte: &str, motifs: &[&str]) -> bool {
    motifs.iter().any(|m| texte.contains(m))
}

/// La première famille reconnue dans `sortie`, de la plus précise à la plus générale (un fichier utilisé répond aussi
/// « accès refusé » dans certains programmes : c'est la cause précise qu'on veut dire)
pub fn reconnaitre(sortie: &str) -> Option<Genre> {
    let t = normaliser(sortie);
    if contient(&t, &["utilise par un autre processus", "en cours d'utilisation", "used by another process", "being used by"]) {
        Some(Genre::FichierUtilise)
    } else if contient(&t, &["acces refuse", "access is denied", "unauthorizedaccess", "permission denied", "est refuse"]) {
        Some(Genre::AccesRefuse)
    } else if contient(&t, &["n'est pas reconnu", "is not recognized", "commandnotfoundexception", "command not found"]) {
        Some(Genre::CommandeInconnue)
    } else if contient(&t, &["introuvable", "cannot find path", "cannot find the", "impossible de trouver", "n'existe pas", "does not exist", "pathnotfound"]) {
        Some(Genre::Introuvable)
    } else if contient(&t, &["espace insuffisant", "not enough space", "no space left", "disk is full", "disque est plein"]) {
        Some(Genre::DisqueRempli)
    } else {
        None
    }
}

/// Le texte de la bulle : un titre, la cause, ce qu'on peut faire. Les lignes sont déjà courtes (enroulées ensuite par
/// l'appelant à la largeur de la bulle).
pub fn expliquer(genre: Genre) -> Vec<String> {
    let l: &[&str] = match genre {
        Genre::FichierUtilise => &[
            "FICHIER UTILISÉ PAR UN AUTRE PROGRAMME",
            "Un programme garde ce fichier ouvert : Windows refuse de le supprimer, le déplacer ou le remplacer.",
            "Ctrl+K puis « QUI UTILISE CE FICHIER ? » nomme le programme. Ferme-le, puis relance la commande.",
        ],
        Genre::AccesRefuse => &[
            "ACCÈS REFUSÉ",
            "Ton compte n'a pas le droit de faire cela ici (dossier système, fichier en lecture seule ou d'un autre compte).",
            "Essaie dans un dossier à toi, ou ouvre un terminal en administrateur si tu sais pourquoi il le faut.",
        ],
        Genre::CommandeInconnue => &[
            "COMMANDE INCONNUE",
            "Le shell ne trouve aucun programme, alias ou script de ce nom.",
            "Vérifie l'orthographe. Un programme installé peut être absent du PATH : rouvre le terminal après une installation.",
        ],
        Genre::Introuvable => &[
            "FICHIER OU CHEMIN INTROUVABLE",
            "Le fichier ou le dossier nommé n'existe pas à cet endroit.",
            "Vérifie le nom et le dossier courant (Tab complète les noms). Un chemin avec des espaces se met entre guillemets.",
        ],
        Genre::DisqueRempli => &[
            "ESPACE INSUFFISANT SUR LE DISQUE",
            "Le disque de destination n'a plus assez de place libre.",
            "Libère de la place (la Corbeille compte), ou choisis un autre disque.",
        ],
    };
    let mut v: Vec<String> = l.iter().map(|s| (*s).to_string()).collect();
    v.push("Échap : fermer".to_string());
    v
}

#[cfg(test)]
mod tests;
