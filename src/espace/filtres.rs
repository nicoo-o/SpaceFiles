// E11 : filtres de recherche (jokers, taille, date, expression régulière) et export CSV des listes de la page ANALYSE.
// Logique pure, sans fenêtre ni disque : le filtre se lit dans un texte (`>100Mo *.mkv >30j re:^IMG_\d+`), l'export est
// une chaîne que la fenêtre écrit dans `%LOCALAPPDATA%\SpaceFiles\exports`. La regex est celle du renommage par lot
// (déjà dans l'exe, aucune dépendance ajoutée) ; un motif invalide est refusé avec son message, jamais ignoré.

// Le filtre est branché sur la page ANALYSE (touche F : zone de saisie dans le sous-titre, Entrée applique, Échap vide ;
// `Etat::valider_filtre` dans `espace/mod.rs`). Il réduit la liste « Gros fichiers » et l'export CSV exporte la liste réduite.
// `filtrer` est la partie pure de ce branchement (testée ici, sans fenêtre).

use regex::RegexBuilder;

/// Ce qu'un filtre sait d'un fichier
pub struct Fiche<'a> {
    pub nom: &'a str,
    pub taille: u64,
    /// Date de modification en FILETIME (100 ns depuis 1601) ; 0 = inconnue
    pub modif: u64,
}

#[derive(Debug, Default)]
pub struct Filtre {
    /// Jokers `*` et `?` sur le nom, sans tenir compte de la casse ; il suffit qu'un seul corresponde
    jokers: Vec<String>,
    regex: Option<regex::Regex>,
    taille_min: Option<u64>,
    taille_max: Option<u64>,
    /// Modifié il y a plus de N jours
    plus_vieux: Option<u64>,
    /// Modifié il y a moins de N jours
    plus_recent: Option<u64>,
}

/// « 100Mo », « 1,5Go », « 800ko » en octets (puissances de 1024, comme le reste de l'application)
fn taille_depuis(t: &str) -> Result<u64, String> {
    let bas = t.to_lowercase().replace(',', ".");
    let (nombre, facteur) = [("to", 1u64 << 40), ("go", 1 << 30), ("mo", 1 << 20), ("ko", 1 << 10), ("o", 1)]
        .iter()
        .find_map(|(u, f)| bas.strip_suffix(u).map(|n| (n.trim().to_string(), *f)))
        .ok_or_else(|| format!("unité de taille manquante dans « {t} » (o, Ko, Mo, Go, To)"))?;
    let n: f64 = nombre.parse().map_err(|_| format!("taille illisible : « {t} »"))?;
    if !n.is_finite() || n < 0.0 {
        return Err(format!("taille illisible : « {t} »"));
    }
    Ok((n * facteur as f64) as u64)
}

fn jours_depuis(t: &str) -> Result<u64, String> {
    t.strip_suffix(['j', 'J']).and_then(|n| n.parse().ok()).ok_or_else(|| format!("durée illisible : « {t} » (ex. 30j)"))
}

impl Filtre {
    /// Lit le texte du filtre : des mots séparés par des espaces, tous obligatoires (sauf les jokers : un seul suffit)
    pub fn lire(texte: &str) -> Result<Filtre, String> {
        let mut f = Filtre::default();
        for mot in texte.split_whitespace() {
            if let Some(motif) = mot.strip_prefix("re:") {
                let r = RegexBuilder::new(motif).case_insensitive(true).size_limit(1 << 20).build().map_err(|e| format!("expression régulière refusée : {e}"))?;
                f.regex = Some(r);
            } else if let Some(t) = mot.strip_prefix('>') {
                if t.ends_with(['j', 'J']) {
                    f.plus_vieux = Some(jours_depuis(t)?);
                } else {
                    f.taille_min = Some(taille_depuis(t)?);
                }
            } else if let Some(t) = mot.strip_prefix('<') {
                if t.ends_with(['j', 'J']) {
                    f.plus_recent = Some(jours_depuis(t)?);
                } else {
                    f.taille_max = Some(taille_depuis(t)?);
                }
            } else {
                f.jokers.push(mot.to_lowercase());
            }
        }
        Ok(f)
    }

    /// Le fichier passe-t-il tous les critères ? `maintenant` en secondes depuis 1970
    pub fn accepte(&self, fi: &Fiche, maintenant: u64) -> bool {
        if self.taille_min.is_some_and(|m| fi.taille <= m) || self.taille_max.is_some_and(|m| fi.taille >= m) {
            return false;
        }
        if self.plus_vieux.is_some() || self.plus_recent.is_some() {
            // Date inconnue : on ne devine pas, le fichier ne passe pas un filtre de date
            let Some(age) = age_en_jours(fi.modif, maintenant) else { return false };
            if self.plus_vieux.is_some_and(|j| age <= j) || self.plus_recent.is_some_and(|j| age >= j) {
                return false;
            }
        }
        if !self.jokers.is_empty() {
            let nom = fi.nom.to_lowercase();
            if !self.jokers.iter().any(|j| joker(j, &nom)) {
                return false;
            }
        }
        self.regex.as_ref().map_or(true, |r| r.is_match(fi.nom))
    }
}

/// Les éléments de `lignes` que `filtre` accepte, dans leur ordre ; `fiche` dit le nom, la taille et la date de chacun
pub fn filtrer<T: Clone>(filtre: &Filtre, lignes: &[T], maintenant: u64, fiche: impl for<'a> Fn(&'a T) -> Fiche<'a>) -> Vec<T> {
    lignes.iter().filter(|l| filtre.accepte(&fiche(l), maintenant)).cloned().collect()
}

/// Âge en jours entiers d'une date FILETIME ; `None` si elle est inconnue (0)
fn age_en_jours(modif: u64, maintenant: u64) -> Option<u64> {
    let unix = (modif / 10_000_000).checked_sub(11_644_473_600).filter(|_| modif > 0)?;
    Some(maintenant.saturating_sub(unix) / 86_400)
}

/// Correspondance `*` (n'importe quoi) et `?` (un caractère) ; tout est déjà en minuscules
pub(crate) fn joker(motif: &str, texte: &str) -> bool {
    let (m, t): (Vec<char>, Vec<char>) = (motif.chars().collect(), texte.chars().collect());
    let (mut i, mut j, mut etoile, mut reprise) = (0, 0, None, 0);
    while j < t.len() {
        if i < m.len() && (m[i] == '?' || m[i] == t[j]) {
            i += 1;
            j += 1;
        } else if i < m.len() && m[i] == '*' {
            etoile = Some(i);
            reprise = j;
            i += 1;
        } else if let Some(e) = etoile {
            i = e + 1;
            reprise += 1;
            j = reprise;
        } else {
            return false;
        }
    }
    m[i..].iter().all(|&c| c == '*')
}

/// Une ligne d'export
pub struct LigneCsv {
    pub nom: String,
    pub chemin: String,
    pub taille: u64,
    /// FILETIME, 0 = inconnue
    pub modif: u64,
    pub detail: String,
}

/// Date ISO 8601 en UTC (« 2026-11-23T10:15:00Z ») d'un FILETIME ; vide si inconnue
pub fn date_utc(modif: u64) -> String {
    let Some(unix) = (modif / 10_000_000).checked_sub(11_644_473_600).filter(|_| modif > 0) else { return String::new() };
    let (jours, reste) = ((unix / 86_400) as i64, unix % 86_400);
    // Jours depuis 1970 → date civile (algorithme de H. Hinnant)
    let z = jours + 719_468;
    let ere = z.div_euclid(146_097);
    let jde = z.rem_euclid(146_097);
    let ae = (jde - jde / 1460 + jde / 36_524 - jde / 146_096) / 365;
    let a = ae + ere * 400;
    let jda = jde - (365 * ae + ae / 4 - ae / 100);
    let mp = (5 * jda + 2) / 153;
    let jour = jda - (153 * mp + 2) / 5 + 1;
    let mois = if mp < 10 { mp + 3 } else { mp - 9 };
    let annee = if mois <= 2 { a + 1 } else { a };
    format!("{annee:04}-{mois:02}-{jour:02}T{:02}:{:02}:{:02}Z", reste / 3600, reste % 3600 / 60, reste % 60)
}

fn champ(t: &str) -> String {
    // Une formule de tableur (=, +, -, @) en tête de champ s'exécuterait à l'ouverture : on la neutralise par une apostrophe
    let t = if t.starts_with(['=', '+', '-', '@']) { format!("'{t}") } else { t.to_string() };
    if t.contains([';', '"', '\n', '\r']) {
        format!("\"{}\"", t.replace('"', "\"\""))
    } else {
        t
    }
}

/// CSV UTF-8 avec BOM (Excel le lit alors correctement), séparateur `;` (Excel en français), fins de ligne CRLF, tailles
/// en octets, dates en UTC
pub fn csv(lignes: &[LigneCsv]) -> String {
    let mut s = String::from("\u{feff}nom;chemin;taille_octets;modifie_utc;detail\r\n");
    for l in lignes {
        s.push_str(&format!("{};{};{};{};{}\r\n", champ(&l.nom), champ(&l.chemin), l.taille, date_utc(l.modif), champ(&l.detail)));
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    const JOUR: u64 = 86_400;
    /// FILETIME d'un instant unix
    fn ft(unix: u64) -> u64 {
        (unix + 11_644_473_600) * 10_000_000
    }
    fn fi(nom: &str, taille: u64, modif: u64) -> Fiche<'_> {
        Fiche { nom, taille, modif }
    }

    #[test]
    fn jokers_taille_et_date() {
        let maintenant = 1_700_000_000;
        let f = Filtre::lire(">100Mo *.mkv >30j").unwrap();
        let vieux = ft(maintenant - 40 * JOUR);
        assert!(f.accepte(&fi("Film.MKV", 200 << 20, vieux), maintenant), "casse ignorée");
        assert!(!f.accepte(&fi("film.mkv", 50 << 20, vieux), maintenant), "trop petit");
        assert!(!f.accepte(&fi("film.avi", 200 << 20, vieux), maintenant), "mauvais joker");
        assert!(!f.accepte(&fi("film.mkv", 200 << 20, ft(maintenant - 5 * JOUR)), maintenant), "trop récent");
        assert!(!f.accepte(&fi("film.mkv", 200 << 20, 0), maintenant), "date inconnue : refusé par un filtre de date");
        assert!(Filtre::lire("").unwrap().accepte(&fi("x", 0, 0), maintenant), "filtre vide : tout passe");
        let petit = Filtre::lire("<1,5Ko <7j").unwrap();
        assert!(petit.accepte(&fi("a", 1000, ft(maintenant - JOUR)), maintenant));
        assert!(!petit.accepte(&fi("a", 2000, ft(maintenant - JOUR)), maintenant));
    }

    #[test]
    fn filtrer_une_liste_garde_l_ordre_et_les_seuls_acceptes() {
        let maintenant = 1_700_000_000;
        let liste = vec![("a.mkv", 300u64 << 20, ft(maintenant - 90 * JOUR)), ("b.avi", 400 << 20, ft(maintenant - 90 * JOUR)), ("c.mkv", 10 << 20, ft(maintenant - 90 * JOUR)), ("d.MKV", 200 << 20, ft(maintenant - JOUR))];
        fn f<'a>(l: &'a (&'static str, u64, u64)) -> Fiche<'a> {
            Fiche { nom: l.0, taille: l.1, modif: l.2 }
        }
        let tout = filtrer(&Filtre::lire("").unwrap(), &liste, maintenant, f);
        assert_eq!(tout.len(), 4, "filtre vide : tout passe");
        let gardes = filtrer(&Filtre::lire("*.mkv >100Mo >30j").unwrap(), &liste, maintenant, f);
        assert_eq!(gardes.iter().map(|l| l.0).collect::<Vec<_>>(), vec!["a.mkv"], "joker, taille et date se cumulent");
        assert!(filtrer(&Filtre::lire("*.zip").unwrap(), &liste, maintenant, f).is_empty());
    }

    #[test]
    fn jokers_etoile_et_point_d_interrogation() {
        assert!(joker("*.txt", "a.txt") && joker("a?c*", "abcdef") && joker("*", "") && joker("a*b*c", "aXbYc"));
        assert!(!joker("*.txt", "a.txtx") && !joker("a?c", "ac") && !joker("a*b", "abc"));
    }

    #[test]
    fn regex_invalide_ou_unite_manquante_refusees() {
        assert!(Filtre::lire("re:(").unwrap_err().contains("expression régulière"));
        assert!(Filtre::lire(">100").unwrap_err().contains("unité"));
        assert!(Filtre::lire(">abcMo").is_err());
        assert!(Filtre::lire(">xj").is_err());
        let f = Filtre::lire(r"re:^img_\d+\.jpg$").unwrap();
        assert!(f.accepte(&fi("IMG_0042.JPG", 1, 0), 0) && !f.accepte(&fi("img_x.jpg", 1, 0), 0));
    }

    #[test]
    fn dates_en_utc() {
        assert_eq!(date_utc(0), "");
        assert_eq!(date_utc(ft(0)), "1970-01-01T00:00:00Z");
        assert_eq!(date_utc(ft(1_700_000_000)), "2023-11-14T22:13:20Z");
        assert_eq!(date_utc(ft(951_782_400)), "2000-02-29T00:00:00Z", "année bissextile");
    }

    #[test]
    fn csv_utf8_separateur_et_neutralisation() {
        let s = csv(&[
            LigneCsv { nom: "a;b.txt".into(), chemin: "C:\\x\\a;b.txt".into(), taille: 12, modif: ft(0), detail: String::new() },
            LigneCsv { nom: "=2+2".into(), chemin: "dit \"oui\"".into(), taille: 0, modif: 0, detail: "é".into() },
        ]);
        let lignes: Vec<&str> = s.split("\r\n").collect();
        assert!(lignes[0].starts_with('\u{feff}') && lignes[0].ends_with("nom;chemin;taille_octets;modifie_utc;detail"));
        assert_eq!(lignes[1], "\"a;b.txt\";\"C:\\x\\a;b.txt\";12;1970-01-01T00:00:00Z;");
        assert_eq!(lignes[2], "'=2+2;\"dit \"\"oui\"\"\";0;;é", "formule neutralisée, guillemets doublés, accents conservés");
    }
}
