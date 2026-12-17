//! T9 : commandes épinglées par dossier. Une commande épinglée pour un dossier se rappelle d'une touche quand le terminal
//! est dans ce dossier (Ctrl+Maj+E l'épingle ou la retire, Ctrl+Maj+B rappelle la suivante). Stockage : un fichier texte,
//! une épingle par ligne (`dossier<TAB>commande`), dans `%LOCALAPPDATA%\SpaceFiles` comme l'historique. Module pur : le
//! fichier est lu et écrit par l'appelant.

/// Une commande épinglée pour un dossier
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Epingle {
    pub dossier: String,
    pub commande: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Epingles {
    liste: Vec<Epingle>,
}

/// Les dossiers Windows se comparent sans tenir compte de la casse ni du `\` final
fn meme_dossier(a: &str, b: &str) -> bool {
    a.trim_end_matches(['\\', '/']).eq_ignore_ascii_case(b.trim_end_matches(['\\', '/']))
}

/// Une commande épinglable : non vide, sur une seule ligne (la tabulation sert de séparateur dans le fichier)
fn valide(commande: &str) -> bool {
    !commande.trim().is_empty() && !commande.chars().any(|c| c == '\n' || c == '\r' || c == '\t')
}

impl Epingles {
    pub fn depuis_texte(texte: &str) -> Self {
        let mut e = Epingles::default();
        for ligne in texte.lines() {
            if let Some((d, c)) = ligne.split_once('\t') {
                if !d.is_empty() && valide(c) && !e.contient(d, c) {
                    e.liste.push(Epingle { dossier: d.to_string(), commande: c.to_string() });
                }
            }
        }
        e
    }

    pub fn vers_texte(&self) -> String {
        self.liste.iter().map(|p| format!("{}\t{}\n", p.dossier, p.commande)).collect()
    }

    fn contient(&self, dossier: &str, commande: &str) -> bool {
        self.liste.iter().any(|p| meme_dossier(&p.dossier, dossier) && p.commande == commande)
    }

    /// Épingle la commande pour ce dossier, ou la retire si elle l'est déjà. `Some(true)` : épinglée ; `Some(false)` :
    /// retirée ; `None` : commande refusée (vide ou sur plusieurs lignes) ou dossier inconnu.
    pub fn basculer(&mut self, dossier: &str, commande: &str) -> Option<bool> {
        let commande = commande.trim();
        if dossier.is_empty() || !valide(commande) {
            return None;
        }
        if self.contient(dossier, commande) {
            self.liste.retain(|p| !(meme_dossier(&p.dossier, dossier) && p.commande == commande));
            Some(false)
        } else {
            self.liste.push(Epingle { dossier: dossier.to_string(), commande: commande.to_string() });
            Some(true)
        }
    }

    /// Les commandes épinglées pour ce dossier, dans l'ordre où elles ont été épinglées
    pub fn du_dossier(&self, dossier: &str) -> Vec<&str> {
        self.liste.iter().filter(|p| meme_dossier(&p.dossier, dossier)).map(|p| p.commande.as_str()).collect()
    }

    /// La commande à mettre sur la ligne : celle qui suit `courante` parmi les épinglées du dossier (la première si
    /// `courante` n'en est pas une, ou si c'était la dernière)
    pub fn suivante(&self, dossier: &str, courante: &str) -> Option<&str> {
        let l = self.du_dossier(dossier);
        if l.is_empty() {
            return None;
        }
        let i = l.iter().position(|c| *c == courante.trim()).map_or(0, |i| (i + 1) % l.len());
        Some(l[i])
    }
}

#[cfg(test)]
mod tests;
