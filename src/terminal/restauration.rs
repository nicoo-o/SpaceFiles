//! Session du terminal restaurée (PLAN-TERMINAL, T18) : les dossiers des onglets ouverts et l'onglet affiché sont écrits dans
//! `%APPDATA%\SpaceFiles\terminal-session.txt`, et reviennent à la première ouverture du panneau après un redémarrage.
//!
//! Ce qui revient : des onglets vides, chacun dans son dossier. **Rien d'autre** : aucun processus n'est repris et aucune
//! commande n'est rejouée (un shell neuf démarre dans le dossier, c'est tout). L'historique des commandes, lui, est déjà gardé
//! par T5 (`historique`, qui exclut les lignes de secrets, D-T7) : ce fichier-ci ne contient jamais une ligne tapée.
//!
//! Module pur : le format, le tri de ce qui est restaurable, et la lecture / écriture du fichier.

use std::path::Path;

use super::onglets::ONGLETS_MAX;

/// Dossiers des onglets (dans l'ordre) et rang de l'onglet affiché
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SessionSauvee {
    pub dossiers: Vec<String>,
    pub actif: usize,
}

impl SessionSauvee {
    /// Format : une première ligne `actif=N`, puis un dossier par ligne. Texte simple, relisible à la main.
    pub fn vers_texte(&self) -> String {
        let mut t = format!("actif={}\n", self.actif);
        for d in &self.dossiers {
            t.push_str(d);
            t.push('\n');
        }
        t
    }

    /// Relit le texte ; tolérant : une ligne vide, un caractère de contrôle (un fichier modifié à la main) ou un excédent
    /// d'onglets est écarté, un `actif` illisible ou hors liste retombe sur le premier onglet. Jamais de panique.
    pub fn depuis_texte(texte: &str) -> SessionSauvee {
        let mut actif = 0usize;
        let mut dossiers = Vec::new();
        for (i, ligne) in texte.lines().enumerate() {
            let ligne = ligne.trim_end_matches('\r');
            if i == 0 {
                if let Some(n) = ligne.strip_prefix("actif=") {
                    actif = n.trim().parse().unwrap_or(0);
                    continue;
                }
            }
            if ligne.trim().is_empty() || ligne.chars().any(char::is_control) || dossiers.len() >= ONGLETS_MAX || !chemin_plausible(ligne) {
                continue;
            }
            dossiers.push(ligne.to_string());
        }
        if actif >= dossiers.len() {
            actif = 0;
        }
        SessionSauvee { dossiers, actif }
    }

    /// Ce qu'on peut rouvrir : seuls les dossiers qui existent encore (un onglet vers un dossier supprimé ou un disque absent
    /// n'est pas recréé) ; le rang affiché suit son onglet, ou à défaut tombe sur le premier. `existe` est passé en paramètre
    /// pour tester sans disque.
    pub fn restaurable(&self, existe: impl Fn(&str) -> bool) -> SessionSauvee {
        let mut dossiers = Vec::new();
        let mut actif = 0;
        for (i, d) in self.dossiers.iter().enumerate() {
            if existe(d) {
                if i == self.actif {
                    actif = dossiers.len();
                }
                dossiers.push(d.clone());
            }
        }
        SessionSauvee { dossiers, actif }
    }
}

/// Taille au-delà de laquelle le fichier n'est pas une session (ONGLETS_MAX lignes d'au plus `LIGNE_MAX` caractères en tiennent
/// largement dedans) : un fichier étranger ou gonflé n'est pas lu en entier sur le fil d'interface (S1-07).
const FICHIER_MAX: u64 = 64 * 1024;
/// Longueur maximale d'une ligne : un chemin Windows long fait au plus 32 767 caractères mais un dossier de terminal reste
/// très en deçà ; au-delà, la ligne est écartée plutôt que passée à `est_dossier`.
const LIGNE_MAX: usize = 1024;

/// Forme plausible d'un dossier : lettre de lecteur (`C:\…`, `C:/…`) ou chemin réseau (`\\serveur\…`), pas trop long. Écarte le
/// texte quelconque d'un fichier abîmé ou étranger avant qu'il n'aille sonder le disque.
fn chemin_plausible(ligne: &str) -> bool {
    if ligne.len() > LIGNE_MAX {
        return false;
    }
    let o = ligne.as_bytes();
    let lecteur = o.len() >= 3 && o[0].is_ascii_alphabetic() && o[1] == b':' && (o[2] == b'\\' || o[2] == b'/');
    lecteur || (o.len() >= 3 && ligne.starts_with("\\\\"))
}

/// Lit le fichier ; absent, illisible ou plus gros que `FICHIER_MAX` = aucune session
pub fn charger(chemin: &Path) -> SessionSauvee {
    use std::io::Read;
    let Ok(f) = std::fs::File::open(chemin) else { return SessionSauvee::default() };
    // Un octet de plus que le plafond : pour savoir si le fichier le dépasse sans le lire en entier
    let mut octets = Vec::new();
    if f.take(FICHIER_MAX + 1).read_to_end(&mut octets).is_err() || octets.len() as u64 > FICHIER_MAX {
        return SessionSauvee::default();
    }
    SessionSauvee::depuis_texte(&String::from_utf8_lossy(&octets))
}

/// Efface la session sauvée : fermer tous les onglets est un choix de l'utilisateur, la prochaine ouverture ne doit pas
/// ressusciter l'ancienne session (S1-09). Absent = déjà fait ; une erreur d'effacement est sans suite (au pire l'ancienne
/// session revient), mais le fichier est alors vidé à défaut.
pub fn effacer(chemin: &Path) {
    if let Err(e) = std::fs::remove_file(chemin) {
        if e.kind() != std::io::ErrorKind::NotFound {
            crate::atomique::ecrire_journalise(chemin, b"", "terminal");
        }
    }
}

/// Écrit la session par `atomique::ecrire` (temporaire au nom unique, `sync_all`, renommage : un arrêt ou une coupure de courant ne
/// laisse ni fichier coupé ni vide, deux instances ne partagent pas leur temporaire, et le balayage du démarrage nettoie les restes,
/// ZR-09). Une session
/// vide n'écrase rien : ouvrir puis fermer le programme sans panneau garde la dernière session connue. Erreur sans suite.
pub fn sauver(chemin: &Path, s: &SessionSauvee) {
    if s.dossiers.is_empty() {
        return;
    }
    crate::atomique::ecrire_journalise(chemin, s.vers_texte().as_bytes(), "terminal");
}

#[cfg(test)]
mod tests;
