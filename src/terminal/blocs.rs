//! Blocs de commandes (PLAN-TERMINAL, T12, idée 1 « comme Warp ») : l'invite, la commande tapée et sa sortie forment un
//! bloc, avec son code de sortie et sa durée, que l'on peut replier, choisir et copier. Socle de T15, T16 et T19.
//!
//! Les bornes viennent des marques OSC 133 que le shell émet (`A` début d'invite, `D;code` fin de commande) : un bloc va
//! de la ligne de son invite (comprise) à la ligne de l'invite suivante (exclue). Sans marques (ConPTY ancien, Windows 11
//! 22H2, ou shell qui n'en émet pas), repli dégradé : la fin d'une commande est reconnue au texte de l'invite revenue sous
//! le curseur (`PS …>` ou `C:\…>`), sans code de sortie.
//!
//! Module pur : il lit l'émulateur (`vt::Terminal`) et ne connaît ni la fenêtre ni la session. Le panneau l'appelle à chaque
//! sortie du shell (`observer`) et à chaque Entrée (`commande_envoyee`), et lui demande quelles lignes sont repliées.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use super::vt::Terminal;

/// Blocs gardés : au-delà, les plus anciens sont oubliés (leurs lignes sortent de toute façon de l'historique de 5 000 lignes)
const BLOCS_MAX: usize = 512;

/// Une commande et sa sortie. Les lignes sont absolues (`vt::Marque`) : elles ne bougent pas quand l'écran défile.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bloc {
    /// Ligne de l'invite qui ouvre le bloc
    pub debut: u64,
    /// Ligne où la saisie commence (`OSC 133;B`) : une invite de profil sur deux lignes garde sa commande visible quand le
    /// bloc est replié. Égale à `debut` sans marque.
    pub saisie: u64,
    /// Ligne de l'invite suivante (exclue) ; `None` tant que la commande tourne ou que l'invite attend
    pub fin: Option<u64>,
    /// Texte soumis, quand SpaceFiles l'a vu passer (ligne tenue par T5) ; `None` pour une ligne déléguée au shell
    pub commande: Option<String>,
    /// Code de sortie annoncé par le shell (`OSC 133;D;code`) ; jamais connu en repli dégradé
    pub code: Option<i32>,
    /// De l'Entrée à la fin de la commande
    pub duree: Option<Duration>,
    /// Sortie cachée à l'affichage (l'invite et la commande restent visibles)
    pub replie: bool,
    /// Instant de l'Entrée : la commande est partie
    depart: Option<Instant>,
}

impl Bloc {
    fn nouveau(debut: u64) -> Bloc {
        Bloc { debut, saisie: debut, fin: None, commande: None, code: None, duree: None, replie: false, depart: None }
    }

    /// Une commande a été lancée dans ce bloc (une invite restée vide n'en est pas une)
    pub fn lance(&self) -> bool {
        self.depart.is_some() && self.commande.as_deref().map_or(true, |c| !c.trim().is_empty())
    }

    /// Lignes de sortie (sous la ligne de la saisie) : `None` tant que le bloc est ouvert
    pub fn lignes_de_sortie(&self) -> Option<u64> {
        self.fin.map(|f| f.saturating_sub(self.saisie + 1))
    }

    /// Le badge affiché à droite de la ligne de la commande : lignes repliées, code, durée (`▸ 12 LIGNES · ERR 3 · 0,4 S`).
    /// `None` pour un bloc ouvert ou sans commande lancée.
    pub fn etiquette(&self) -> Option<String> {
        if !self.lance() || self.fin.is_none() {
            return None;
        }
        let mut parts = Vec::new();
        if self.replie {
            parts.push(format!("▸ {} LIGNES", self.lignes_de_sortie().unwrap_or(0)));
        }
        match self.code {
            Some(0) => parts.push("OK".to_string()),
            Some(c) => parts.push(format!("ERR {c}")),
            None => {}
        }
        if let Some(d) = self.duree {
            parts.push(duree_lisible(d));
        }
        (!parts.is_empty()).then(|| parts.join(" · "))
    }

    /// La commande a échoué (code non nul) : badge en rouge
    pub fn en_erreur(&self) -> bool {
        matches!(self.code, Some(c) if c != 0)
    }

    /// La sortie peut être repliée : bloc fermé, au moins une ligne sous l'invite
    pub fn repliable(&self) -> bool {
        self.lignes_de_sortie().is_some_and(|n| n > 0)
    }
}

#[derive(Debug, Default)]
pub struct Blocs {
    liste: VecDeque<Bloc>,
    /// `Terminal::marques_recues` déjà traitées
    marques_vues: u64,
    /// Le shell émet des marques OSC 133 : le repli au texte de l'invite est coupé
    avec_marques: bool,
    /// Bloc choisi au clavier (Ctrl+Maj+↑ / ↓), désigné par la ligne de son invite
    choisi: Option<u64>,
    /// T19 : commandes finies (durée, code) pas encore relevées par le panneau, qui décide de les annoncer
    terminees: Vec<(Duration, Option<i32>)>,
}

/// Durée en français, à la Nothing : `0,4 S`, `12 S`, `2 MIN 05`
pub fn duree_lisible(d: Duration) -> String {
    let ms = d.as_millis() as u64;
    if ms < 10_000 {
        format!("{},{} S", ms / 1000, (ms % 1000) / 100)
    } else if ms < 60_000 {
        format!("{} S", ms / 1000)
    } else {
        format!("{} MIN {:02}", ms / 60_000, (ms / 1000) % 60)
    }
}

/// Le texte d'une ligne ressemble à une invite vide de PowerShell (`PS C:\Users>`, `PS>`) ou de cmd (`C:\Users>`).
/// Repli dégradé seulement : une ligne de sortie qui finit par `>` avec la même forme serait prise pour une invite.
pub fn est_invite(texte: &str) -> bool {
    let t = texte.trim_end();
    if !t.ends_with('>') || t.len() > 400 {
        return false;
    }
    if t == "PS>" || (t.starts_with("PS ") && t.len() > 4) {
        return true;
    }
    let o = t.as_bytes();
    o.len() >= 4 && o[0].is_ascii_alphabetic() && o[1] == b':' && o[2] == b'\\'
}

impl Blocs {
    pub fn liste(&self) -> &VecDeque<Bloc> {
        &self.liste
    }

    /// Les marques OSC 133 ont été vues au moins une fois
    #[allow(dead_code)] // lu par les tests ; T16 s'en servira pour dire pourquoi un code manque
    pub fn avec_marques(&self) -> bool {
        self.avec_marques
    }

    /// Lit ce que l'émulateur a reçu depuis le dernier appel : nouvelles marques, ou à défaut l'invite revenue sous le curseur.
    /// Rend `true` si un bloc a changé (s'est ouvert ou fermé).
    pub fn observer(&mut self, vt: &Terminal, maintenant: Instant) -> bool {
        let total = vt.marques_recues();
        let nouvelles = total.saturating_sub(self.marques_vues) as usize;
        self.marques_vues = total;
        let mut change = false;
        if nouvelles > 0 {
            self.avec_marques = true;
            let marques = vt.marques();
            // Au-delà du plafond de l'émulateur, les plus anciennes sont perdues : on lit ce qu'il en reste
            let depuis = marques.len().saturating_sub(nouvelles);
            for m in &marques[depuis..] {
                match m.genre {
                    'A' => change |= self.invite(m.ligne, maintenant),
                    'B' => self.debut_de_saisie(m.ligne),
                    'D' => self.fin_de_commande(m.code, maintenant),
                    _ => {} // C : PowerShell 5.1 ne l'émet pas, la sortie commence sous la ligne de saisie
                }
            }
            return change;
        }
        if self.avec_marques || vt.ecran_alterne() {
            return false;
        }
        // Repli dégradé : une invite vide sous le curseur, sur une autre ligne que celle du bloc en cours
        let (col, lig) = vt.curseur();
        let texte = vt.texte_ligne(lig);
        if est_invite(&texte) && col >= texte.chars().count() {
            let ligne = vt.lignes_ecoulees() + vt.historique_len() as u64 + lig as u64;
            if self.liste.back().map_or(true, |b| b.debut != ligne) {
                return self.invite(ligne, maintenant);
            }
        }
        false
    }

    /// Une invite s'affiche à `ligne` : le bloc en cours se ferme, un autre s'ouvre
    fn invite(&mut self, ligne: u64, maintenant: Instant) -> bool {
        // Même invite annoncée deux fois (réaffichage) : rien ne change
        if self.liste.back().is_some_and(|b| b.debut == ligne && b.fin.is_none()) {
            return false;
        }
        // Écran effacé (`cls`) : l'invite revient plus haut, les blocs dessous n'existent plus à l'écran
        while self.liste.back().is_some_and(|b| b.debut >= ligne) {
            self.liste.pop_back();
        }
        if let Some(b) = self.liste.back_mut() {
            if b.fin.is_none() {
                b.fin = Some(ligne);
                if b.duree.is_none() {
                    b.duree = b.depart.map(|d| maintenant.saturating_duration_since(d));
                }
            }
        }
        self.liste.push_back(Bloc::nouveau(ligne));
        while self.liste.len() > BLOCS_MAX {
            self.liste.pop_front();
        }
        if self.choisi.is_some_and(|c| !self.liste.iter().any(|b| b.debut == c)) {
            self.choisi = None;
        }
        true
    }

    /// `OSC 133;B` : la saisie commence sur cette ligne (dernière ligne d'une invite qui en a plusieurs)
    fn debut_de_saisie(&mut self, ligne: u64) {
        if let Some(b) = self.liste.back_mut() {
            if b.fin.is_none() && b.depart.is_none() && ligne >= b.debut {
                b.saisie = ligne;
            }
        }
    }

    /// `OSC 133;D;code` : la commande du bloc en cours vient de finir. Sans commande lancée (première invite, Entrée sur
    /// une ligne vide), le code est celui d'avant et ne veut rien dire : ignoré.
    fn fin_de_commande(&mut self, code: Option<i32>, maintenant: Instant) {
        let Some(b) = self.liste.back_mut() else { return };
        if b.fin.is_some() || !b.lance() {
            return;
        }
        b.code = code;
        b.duree = b.depart.map(|d| maintenant.saturating_duration_since(d));
        if let Some(d) = b.duree {
            if self.terminees.len() < 16 {
                self.terminees.push((d, code));
            }
        }
    }

    /// T19 : les commandes finies depuis le dernier appel, dans l'ordre
    pub fn prendre_terminees(&mut self) -> Vec<(Duration, Option<i32>)> {
        std::mem::take(&mut self.terminees)
    }

    /// Entrée envoyée au shell. `commande` = la ligne soumise si SpaceFiles la connaît. Seule la première Entrée d'un bloc
    /// compte (les suivantes vont au programme lancé : `python`, une question `O/N`).
    pub fn commande_envoyee(&mut self, commande: Option<&str>, maintenant: Instant) {
        let Some(b) = self.liste.back_mut() else { return };
        if b.fin.is_some() || b.depart.is_some() {
            return;
        }
        b.depart = Some(maintenant);
        b.commande = commande.map(str::to_string);
    }

    // ---------------------------------------------------------------- repli

    /// Plages de lignes cachées `[debut, fin)`, croissantes et disjointes, rognées à `[bas, haut)`
    fn cachees(&self, bas: u64, haut: u64) -> impl Iterator<Item = (u64, u64)> + '_ {
        self.liste.iter().filter(|b| b.replie && b.repliable()).filter_map(move |b| {
            let d = (b.saisie + 1).max(bas);
            let f = b.fin.unwrap_or(d).min(haut);
            (d < f).then_some((d, f))
        })
    }

    /// Nombre de lignes cachées dans `[bas, haut)`
    pub fn nb_cachees(&self, bas: u64, haut: u64) -> u64 {
        self.cachees(bas, haut).map(|(d, f)| f - d).sum()
    }

    /// Ligne absolue de la `v`-ième ligne affichée, en comptant depuis `bas` et en sautant les lignes cachées
    pub fn absolue_de_visuelle(&self, v: u64, bas: u64, haut: u64) -> u64 {
        let mut abs = bas + v;
        for (d, f) in self.cachees(bas, haut) {
            if d <= abs {
                abs += f - d;
            } else {
                break;
            }
        }
        abs
    }

    /// Rang d'affichage d'une ligne absolue, `None` si elle est cachée ou sous `bas`
    pub fn visuelle_de_absolue(&self, abs: u64, bas: u64, haut: u64) -> Option<u64> {
        if abs < bas {
            return None;
        }
        let mut cachees = 0;
        for (d, f) in self.cachees(bas, haut) {
            if abs >= f {
                cachees += f - d;
            } else if abs >= d {
                return None;
            } else {
                break;
            }
        }
        Some(abs - bas - cachees)
    }

    /// Le bloc qui commence à `debut` (ligne de son invite)
    pub fn bloc(&self, debut: u64) -> Option<&Bloc> {
        self.liste.iter().find(|b| b.debut == debut)
    }

    // ---------------------------------------------------------------- choix au clavier

    pub fn choisi(&self) -> Option<u64> {
        self.choisi
    }

    pub fn oublier_choix(&mut self) {
        self.choisi = None;
    }

    /// Choisit le bloc précédent (`vers_le_haut`) ou suivant parmi ceux où une commande a été lancée. Sans choix, part du
    /// dernier. Rend la ligne de l'invite du bloc choisi.
    pub fn choisir(&mut self, vers_le_haut: bool) -> Option<u64> {
        let lances: Vec<u64> = self.liste.iter().filter(|b| b.lance()).map(|b| b.debut).collect();
        let suivant = match (self.choisi, vers_le_haut) {
            (None, true) => lances.last().copied(),
            (None, false) => None,
            (Some(c), true) => lances.iter().rev().find(|d| **d < c).copied().or(Some(c)),
            (Some(c), false) => lances.iter().find(|d| **d > c).copied(),
        };
        // Descendre sous le dernier bloc quitte le choix (retour à la saisie)
        self.choisi = suivant;
        suivant
    }

    /// Replie ou déplie le bloc choisi, ou à défaut le dernier bloc fermé. Rend `true` si l'affichage change.
    pub fn basculer_repli(&mut self) -> bool {
        let cible = self.choisi.or_else(|| self.liste.iter().rev().find(|b| b.repliable() && b.lance()).map(|b| b.debut));
        let Some(cible) = cible else { return false };
        match self.liste.iter_mut().find(|b| b.debut == cible) {
            Some(b) if b.repliable() => {
                b.replie = !b.replie;
                true
            }
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests;
