// T17 : aperçu avant l'irréversible. Quand la ligne tapée est une suppression qui peut toucher plusieurs éléments ou un dossier
// entier (`del *.tmp`, `rd /s /q dossier`, `Remove-Item -Recurse x`), on liste ce qu'elle emporterait AVANT de l'envoyer au
// shell. L'aperçu ne supprime jamais rien : il lit le disque. Motifs simples seulement : au moindre doute (variable, pipe,
// option inconnue, filtre) on ne devine pas, on le dit (`Apercu::Impossible`) et l'auteur décide en connaissance de cause.
// Une suppression d'un seul fichier nommé, sans joker ni récursion, part sans aperçu (pas de friction inutile).

use std::path::{Path, PathBuf};

/// Éléments comptés au plus avant d'arrêter la lecture du disque
const MAX_LUS: usize = 5000;
/// Noms montrés au plus dans l'aperçu
const MAX_MONTRES: usize = 12;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Apercu {
    /// Ce n'est pas une suppression à prévisualiser (ou rien ne correspond) : la ligne part comme d'habitude
    Aucun,
    /// Ce que la ligne emporterait (texte déjà prêt pour la bulle)
    Liste(Vec<String>),
    /// Suppression reconnue mais trop complexe à lister : la raison
    Impossible(String),
}

fn est_commande_suppression(mot: &str) -> bool {
    matches!(mot.to_lowercase().as_str(), "del" | "erase" | "rd" | "rmdir" | "remove-item" | "ri" | "rm")
}

/// Commande qui ne vide que des dossiers ou des fichiers selon la syntaxe : `del`/`erase` ne touchent que des fichiers
fn ne_touche_que_des_fichiers(mot: &str) -> bool {
    matches!(mot.to_lowercase().as_str(), "del" | "erase")
}

/// Découpe en mots en respectant les guillemets ; `None` : guillemet non fermé
fn mots(ligne: &str) -> Option<Vec<String>> {
    let mut sortie: Vec<String> = Vec::new();
    let mut courant = String::new();
    let mut en_mot = false;
    let mut guillemet: Option<char> = None;
    for c in ligne.chars() {
        match guillemet {
            Some(q) if c == q => guillemet = None,
            Some(_) => courant.push(c),
            None if c == '"' || c == '\'' => {
                guillemet = Some(c);
                en_mot = true;
            }
            None if c.is_whitespace() => {
                if en_mot {
                    sortie.push(std::mem::take(&mut courant));
                    en_mot = false;
                }
            }
            None => {
                courant.push(c);
                en_mot = true;
            }
        }
    }
    if guillemet.is_some() {
        return None;
    }
    if en_mot {
        sortie.push(courant);
    }
    Some(sortie)
}

/// `cmd:` ou `ps:` au début, retiré (le shell l'ignore aussi)
fn sans_prefixe(ligne: &str) -> &str {
    let t = ligne.trim();
    for p in ["cmd:", "ps:"] {
        if t.len() >= p.len() && t.is_char_boundary(p.len()) && t[..p.len()].eq_ignore_ascii_case(p) {
            return t[p.len()..].trim_start();
        }
    }
    t
}

/// La ligne enchaîne plusieurs commandes ou redirige (`&`, `|`, `;`, `>`, `<`, saut de ligne) hors guillemets
fn enchaine(ligne: &str) -> bool {
    let mut guillemet: Option<char> = None;
    for c in ligne.chars() {
        match guillemet {
            Some(q) if c == q => guillemet = None,
            Some(_) => {}
            None if c == '"' || c == '\'' => guillemet = Some(c),
            None if matches!(c, '&' | '|' | ';' | '>' | '<' | '\n' | '\r' | '(' | ')' | '{' | '}') => return true,
            None => {}
        }
    }
    false
}

/// Ce que la suppression a demandé, une fois les options lues
struct Demande {
    commande: String,
    recursif: bool,
    cibles: Vec<String>,
}

fn analyser_mots(m: &[String]) -> Result<Demande, String> {
    let commande = m[0].clone();
    let mut recursif = false;
    let mut cibles: Vec<String> = Vec::new();
    let mut i = 1;
    while i < m.len() {
        let mot = &m[i];
        let bas = mot.to_lowercase();
        if bas.starts_with('-') && mot.len() > 1 {
            let nom = bas[1..].split(':').next().unwrap_or("");
            // Préfixes d'un paramètre PowerShell : `-r` est -Recurse, `-fo` est -Force (`-f` est ambigu avec -Filter)
            let prefixe = |complet: &str, min: usize| nom.len() >= min && complet.starts_with(nom);
            if prefixe("recurse", 1) {
                recursif = true;
            } else if prefixe("force", 2) || prefixe("confirm", 3) || prefixe("whatif", 2) {
                // Sans effet sur ce qui est visé
            } else if prefixe("path", 1) || prefixe("literalpath", 1) {
                i += 1;
                let Some(valeur) = m.get(i) else { return Err("chemin manquant après -Path".into()) };
                cibles.push(valeur.clone());
            } else {
                return Err(format!("option « {mot} » non gérée par l'aperçu"));
            }
        } else if mot.starts_with('/') && mot.len() >= 2 && !mot.contains('\\') {
            // Interrupteurs de cmd : /s (sous-dossiers), /q /f /p sans effet sur ce qui est visé ; /a:… choisit par attribut
            match bas.as_str() {
                "/s" => recursif = true,
                "/q" | "/f" | "/p" => {}
                autre => return Err(format!("option « {autre} » non gérée par l'aperçu")),
            }
        } else {
            cibles.push(mot.clone());
        }
        i += 1;
    }
    Ok(Demande { commande, recursif, cibles })
}

fn a_joker(t: &str) -> bool {
    t.contains(['*', '?'])
}

/// Caractères dont le sens (variable, échappement, tableau, classe) dépasse l'aperçu
fn trop_complexe(cible: &str) -> bool {
    cible.contains(['$', '%', '`', '~', '[', ']', '^', ',', '!', '@', '{', '}'])
}

/// Un nom répond au motif `*` / `?` (sans casse) ; `*.*` vaut tout, comme dans cmd
fn correspond(motif: &str, nom: &str) -> bool {
    let m: Vec<char> = motif.to_lowercase().chars().collect();
    let n: Vec<char> = nom.to_lowercase().chars().collect();
    if m == ['*', '.', '*'] {
        return true;
    }
    fn rec(m: &[char], n: &[char]) -> bool {
        match m.split_first() {
            None => n.is_empty(),
            Some(('*', reste)) => (0..=n.len()).any(|k| rec(reste, &n[k..])),
            Some(('?', reste)) => !n.is_empty() && rec(reste, &n[1..]),
            Some((c, reste)) => n.first() == Some(c) && rec(reste, &n[1..]),
        }
    }
    rec(&m, &n)
}

/// Compteur de ce qui est lu, avec arrêt à `MAX_LUS`
struct Releve {
    fichiers: Vec<PathBuf>,
    dossiers: Vec<PathBuf>,
    /// Éléments lus (fichiers et dossiers, contenu des dossiers compris)
    total: usize,
    tronque: bool,
}

impl Releve {
    fn plein(&mut self) -> bool {
        if self.total >= MAX_LUS {
            self.tronque = true;
        }
        self.tronque
    }

    /// Un dossier avec tout ce qu'il contient
    fn arbre(&mut self, dossier: &Path) {
        if self.plein() {
            return;
        }
        self.dossiers.push(dossier.to_path_buf());
        self.total += 1;
        let Ok(lecture) = std::fs::read_dir(dossier) else { return };
        for e in lecture.flatten() {
            if self.plein() {
                return;
            }
            let chemin = e.path();
            // Un lien de dossier n'est pas suivi : le supprimer retire le lien, pas la cible
            let vrai_dossier = e.file_type().is_ok_and(|t| t.is_dir() && !t.is_symlink());
            if vrai_dossier {
                self.arbre(&chemin);
            } else {
                self.fichiers.push(chemin);
                self.total += 1;
            }
        }
    }

    /// Les fichiers de `parent` dont le nom répond au motif ; avec `sous_dossiers`, dans toute l'arborescence (`del /s`)
    fn fichiers_du_motif(&mut self, parent: &Path, motif: &str, sous_dossiers: bool) {
        let Ok(lecture) = std::fs::read_dir(parent) else { return };
        for e in lecture.flatten() {
            if self.plein() {
                return;
            }
            let chemin = e.path();
            let Ok(t) = e.file_type() else { continue };
            if t.is_dir() && !t.is_symlink() {
                if sous_dossiers {
                    self.fichiers_du_motif(&chemin, motif, true);
                }
            } else if correspond(motif, &e.file_name().to_string_lossy()) {
                self.fichiers.push(chemin);
                self.total += 1;
            }
        }
    }
}

fn resoudre(cible: &str, dossier: &str) -> PathBuf {
    let c: Vec<char> = cible.chars().collect();
    let absolu = (c.len() >= 3 && c[0].is_ascii_alphabetic() && c[1] == ':' && (c[2] == '\\' || c[2] == '/')) || cible.starts_with("\\\\");
    if absolu {
        PathBuf::from(cible)
    } else {
        Path::new(dossier).join(cible)
    }
}

/// Le chemin tel que l'auteur le lit : relatif au dossier courant quand il est dedans
fn affiche(chemin: &Path, dossier: &str) -> String {
    let s = chemin.to_string_lossy().to_string();
    let base = dossier.trim_end_matches('\\');
    match s.strip_prefix(base) {
        Some(reste) if reste.starts_with('\\') && !base.is_empty() => reste[1..].to_string(),
        _ => s,
    }
}

/// Analyse la ligne soumise. `dossier` : dossier courant du shell (vide si inconnu).
pub fn analyser(ligne: &str, dossier: &str) -> Apercu {
    let t = sans_prefixe(ligne);
    // Sans mot de suppression au début (ou dans un enchaînement), rien à prévisualiser
    let premier = t.split_whitespace().next().unwrap_or("");
    let enchaine = enchaine(t);
    if !est_commande_suppression(premier) {
        if enchaine && t.split(['&', '|', ';', '\n', '\r']).any(|seg| est_commande_suppression(seg.trim_start().split_whitespace().next().unwrap_or(""))) {
            return Apercu::Impossible("la ligne enchaîne plusieurs commandes dont une supprime".into());
        }
        return Apercu::Aucun;
    }
    if enchaine {
        return Apercu::Impossible("la ligne enchaîne plusieurs commandes ou redirige".into());
    }
    let Some(m) = mots(t) else { return Apercu::Impossible("guillemet non fermé".into()) };
    let demande = match analyser_mots(&m) {
        Ok(d) => d,
        Err(raison) => return Apercu::Impossible(raison),
    };
    if demande.cibles.is_empty() {
        return Apercu::Aucun;
    }
    if let Some(c) = demande.cibles.iter().find(|c| trop_complexe(c)) {
        return Apercu::Impossible(format!("« {c} » contient une variable, un échappement ou une liste"));
    }
    // Cible relative sans dossier courant connu : on ne sait pas où elle pointe
    if dossier.is_empty() && !demande.cibles.iter().all(|c| Path::new(c).is_absolute()) {
        return Apercu::Impossible("dossier courant inconnu".into());
    }
    let mut releve = Releve { fichiers: Vec::new(), dossiers: Vec::new(), total: 0, tronque: false };
    let fichiers_seulement = ne_touche_que_des_fichiers(&demande.commande);
    let mut a_previsualiser = demande.recursif;
    for cible in &demande.cibles {
        let chemin = resoudre(cible, dossier);
        let nom = chemin.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        if a_joker(&nom) {
            a_previsualiser = true;
            let parent = chemin.parent().map(Path::to_path_buf).unwrap_or_default();
            if a_joker(&parent.to_string_lossy()) {
                return Apercu::Impossible("joker dans un dossier du chemin".into());
            }
            if fichiers_seulement || !demande.recursif {
                // `del` : les fichiers du motif (et ceux des sous-dossiers avec /s) ; Remove-Item sans -Recurse : le motif seul
                releve.fichiers_du_motif(&parent, &nom, fichiers_seulement && demande.recursif);
            } else {
                // Remove-Item / rd avec récursion : les éléments du motif, dossiers compris, avec leur contenu
                if let Ok(lecture) = std::fs::read_dir(&parent) {
                    for e in lecture.flatten() {
                        if releve.plein() {
                            break;
                        }
                        if !correspond(&nom, &e.file_name().to_string_lossy()) {
                            continue;
                        }
                        if e.file_type().is_ok_and(|t| t.is_dir() && !t.is_symlink()) {
                            releve.arbre(&e.path());
                        } else {
                            releve.fichiers.push(e.path());
                            releve.total += 1;
                        }
                    }
                }
            }
        } else if chemin.is_dir() {
            a_previsualiser = true;
            if fichiers_seulement {
                // `del dossier` supprime les fichiers qu'il contient (sans les sous-dossiers)
                releve.fichiers_du_motif(&chemin, "*", demande.recursif);
            } else {
                releve.arbre(&chemin);
            }
        } else if chemin.exists() {
            releve.fichiers.push(chemin);
            releve.total += 1;
        }
    }
    if !a_previsualiser || (releve.fichiers.is_empty() && releve.dossiers.is_empty()) {
        return Apercu::Aucun;
    }
    Apercu::Liste(rediger(&releve, dossier))
}

fn rediger(r: &Releve, dossier: &str) -> Vec<String> {
    let plus = if r.tronque { "plus de " } else { "" };
    let mut l = vec![format!(
        "SUPPRESSION : {plus}{} fichier(s) et {plus}{} dossier(s) seraient supprimés, définitivement.",
        r.fichiers.len(),
        r.dossiers.len()
    )];
    let mut noms: Vec<String> = r.dossiers.iter().map(|d| format!("[dossier] {}", affiche(d, dossier))).collect();
    noms.extend(r.fichiers.iter().map(|f| affiche(f, dossier)));
    let montres = noms.len().min(MAX_MONTRES);
    l.extend(noms.iter().take(montres).cloned());
    if noms.len() > montres {
        l.push(format!("… et {} autre(s)", noms.len() - montres));
    }
    l.push("Entrée : exécuter · Échap : annuler".into());
    l.push("Pour pouvoir récupérer : annulez puis supprimez depuis SpaceFiles (Corbeille).".into());
    l
}

/// Le texte de la bulle quand l'aperçu est impossible
pub fn texte_impossible(raison: &str) -> Vec<String> {
    vec![
        format!("SUPPRESSION : aperçu impossible ({raison})."),
        "Rien n'a été lu sur le disque ; la commande peut supprimer plus que prévu.".into(),
        "Entrée : exécuter quand même · Échap : annuler".into(),
    ]
}

#[cfg(test)]
mod tests;
