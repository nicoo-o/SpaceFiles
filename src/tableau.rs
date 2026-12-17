// N27 : aperçu d'un CSV ou d'un JSON en tableau à chasse fixe (volet et coup d'œil). Le CSV passe par le lecteur de la
// conversion (`documents::enregistrements`), le JSON par celui des échanges Eco (`eco::json::rangees`). La lecture est bornée
// (`LECTURE_MAX`) : un fichier énorme ne coûte que son début. Ce qui n'est pas un tableau garde l'aperçu en texte brut.

use std::io::Read;

const LECTURE_MAX: u64 = 64 << 10;
const LIGNES_MAX: usize = 200;
const COLONNES_MAX: usize = 8;
const CELLULE_MAX: usize = 18;

pub struct Tableau {
    pub entetes: Vec<String>,
    pub lignes: Vec<Vec<String>>,
    /// Colonnes non montrées
    pub masquees: usize,
    /// Le fichier continue au-delà de ce qui est montré
    pub tronque: bool,
}

/// `None` : pas un CSV ni un JSON tabulaire (ou illisible) ; l'appelant montre le texte.
pub fn lire(chemin: &str, ext: &str) -> Option<Tableau> {
    if !matches!(ext, "CSV" | "JSON") {
        return None;
    }
    let mut o = Vec::new();
    std::fs::File::open(chemin).ok()?.take(LECTURE_MAX + 1).read_to_end(&mut o).ok()?;
    let coupe = o.len() as u64 > LECTURE_MAX;
    o.truncate(LECTURE_MAX as usize);
    let texte = match crate::pages::utf16_avec_bom(&o) {
        Some(t) => t,
        None => {
            let b = o.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&o);
            if b.contains(&0) {
                return None;
            }
            match std::str::from_utf8(b) {
                Ok(s) => s.to_string(),
                Err(e) if e.error_len().is_none() => String::from_utf8_lossy(&b[..e.valid_up_to()]).into_owned(),
                Err(_) => b.iter().map(|&c| c as char).collect(),
            }
        }
    };
    if ext == "CSV" { du_csv(&texte, coupe) } else { du_json(texte.trim_start_matches('\u{feff}'), coupe) }
}

fn du_csv(texte: &str, coupe: bool) -> Option<Tableau> {
    let (mut v, mut erreur) = crate::documents::enregistrements(texte, LIGNES_MAX + 2);
    // Fichier coupé par la borne : le dernier enregistrement est peut-être incomplet (une erreur l'a déjà écarté)
    if coupe && !std::mem::take(&mut erreur) && v.len() <= LIGNES_MAX + 1 {
        v.pop();
    }
    if v.is_empty() {
        return None;
    }
    let entetes = v.remove(0);
    let tronque = coupe || erreur || v.len() > LIGNES_MAX;
    v.truncate(LIGNES_MAX);
    Some(borner(entetes, v, tronque))
}

fn du_json(texte: &str, coupe: bool) -> Option<Tableau> {
    let (objets, complet) = crate::eco::json::rangees(texte.as_bytes(), LIGNES_MAX)?;
    let mut entetes: Vec<String> = Vec::new();
    for o in &objets {
        for (cle, _) in o {
            if entetes.len() < 64 && !entetes.contains(cle) {
                entetes.push(cle.clone());
            }
        }
    }
    if entetes.is_empty() {
        return None;
    }
    let lignes = objets.iter().map(|o| entetes.iter().map(|e| o.iter().find(|(c, _)| c == e).map(|(_, v)| v.clone()).unwrap_or_default()).collect()).collect();
    Some(borner(entetes, lignes, coupe || !complet))
}

fn borner(mut entetes: Vec<String>, mut lignes: Vec<Vec<String>>, tronque: bool) -> Tableau {
    let larges = lignes.iter().map(Vec::len).max().unwrap_or(0).max(entetes.len());
    let montrees = larges.min(COLONNES_MAX);
    entetes.resize(montrees, String::new());
    for l in &mut lignes {
        l.resize(montrees, String::new());
    }
    Tableau { entetes, lignes, masquees: larges - montrees, tronque }
}

/// Une cellule sur une ligne, sans caractère de contrôle ni bidirectionnel, coupée à `CELLULE_MAX`
fn cellule(s: &str) -> String {
    let mut c: String = s.chars().take(CELLULE_MAX + 1).map(|c| if c.is_control() || crate::eco::ouvrir::bidi(c) { ' ' } else { c }).collect();
    if c.chars().count() > CELLULE_MAX {
        c = c.chars().take(CELLULE_MAX - 1).collect();
        c.push('…');
    }
    c
}

impl Tableau {
    /// L'en-tête, un filet, puis les lignes `debut..debut + n`, colonnes alignées
    pub fn en_texte(&self, debut: usize, n: usize) -> String {
        let montrees: Vec<Vec<String>> = std::iter::once(&self.entetes).chain(self.lignes.iter().skip(debut).take(n)).map(|l| l.iter().map(|c| cellule(c)).collect()).collect();
        let largeurs: Vec<usize> = (0..self.entetes.len()).map(|k| montrees.iter().map(|l| l[k].chars().count()).max().unwrap_or(0)).collect();
        let ligne = |l: &[String]| l.iter().zip(&largeurs).map(|(c, &w)| format!("{c:<w$}")).collect::<Vec<_>>().join(" │ ");
        let filet = largeurs.iter().map(|&w| "─".repeat(w)).collect::<Vec<_>>().join("─┼─");
        let mut t = vec![ligne(&montrees[0]), filet];
        t.extend(montrees[1..].iter().map(|l| ligne(l)));
        t.join("\n")
    }

    /// « 12 LIGNES · 3 COLONNES », et ce qui n'est pas montré
    pub fn resume(&self) -> String {
        let (n, c) = (self.lignes.len(), self.entetes.len() + self.masquees);
        let mut s = format!("{n} LIGNE{} · {c} COLONNE{}", if n > 1 { "S" } else { "" }, if c > 1 { "S" } else { "" });
        if self.tronque {
            s += " · DÉBUT SEULEMENT";
        }
        if self.masquees > 0 {
            s += &format!(" · {} NON MONTRÉES", self.masquees);
        }
        s
    }

    /// Pages du coup d'œil : l'en-tête répété, 24 lignes par page
    pub fn pages(&self) -> Vec<String> {
        (0..self.lignes.len().max(1)).step_by(24).map(|d| self.en_texte(d, 24)).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fichier(nom: &str, octets: &[u8]) -> String {
        let p = std::env::temp_dir().join(format!("spacefiles-tableau-{}-{nom}", std::process::id()));
        std::fs::write(&p, octets).unwrap();
        p.to_string_lossy().into_owned()
    }

    #[test]
    fn csv_et_json_en_tableau() {
        let p = fichier("a.csv", "\u{feff}nom;ville\n\"Re;né\";Orléans\nAnne;\"Le\nMans\"\n".as_bytes());
        let t = lire(&p, "CSV").unwrap();
        assert_eq!(t.en_texte(0, 10), "nom   │ ville  \n──────┼────────\nRe;né │ Orléans\nAnne  │ Le Mans");
        assert_eq!(t.resume(), "2 LIGNES · 2 COLONNES");
        let _ = std::fs::remove_file(p);
        let p = fichier("a.json", br#"[{"id": 9007199254740993, "n": "a"}, {"n": "b", "x": [1, {"y": null}]}]"#);
        let t = lire(&p, "JSON").unwrap();
        assert_eq!(t.entetes, ["id", "n", "x"]);
        // Les nombres gardent leur écriture : un identifiant sur 64 bits n'est pas arrondi
        assert_eq!(t.lignes, [vec!["9007199254740993".to_string(), "a".into(), String::new()], vec![String::new(), "b".into(), r#"[1, {"y": null}]"#.into()]]);
        let _ = std::fs::remove_file(p);
    }

    #[test]
    fn fichier_enorme_ou_hostile_borne() {
        // 200 Ko de CSV : seul le début est lu, et la dernière ligne (coupée) n'est pas montrée
        let p = fichier("gros.csv", "a,b\n".to_string().add_repeat("123456789,abcdefghi\n", 10_000).as_bytes());
        let t = lire(&p, "CSV").unwrap();
        assert!(t.tronque && t.lignes.len() == LIGNES_MAX && t.lignes.iter().all(|l| l[1] == "abcdefghi"));
        assert!(t.pages().len() > 1);
        let _ = std::fs::remove_file(p);
        // Colonnes innombrables, imbrication sans fin, guillemet jamais fermé, binaire : ni panique ni tableau faux
        let p = fichier("large.csv", ",".repeat(900).as_bytes());
        assert!(lire(&p, "CSV").is_some_and(|t| t.entetes.len() == COLONNES_MAX && t.masquees == 901 - COLONNES_MAX));
        let _ = std::fs::remove_file(p);
        for (nom, ext, octets) in [("p.json", "JSON", "[{\"a\":".to_string() + &"[".repeat(60_000)), ("o.json", "JSON", "{\"a\": 1}".into()), ("g.csv", "CSV", "\"jamais fermé".into()), ("b.csv", "CSV", "a\0b".into())] {
            let p = fichier(nom, octets.as_bytes());
            assert!(lire(&p, ext).is_none(), "{nom}");
            let _ = std::fs::remove_file(p);
        }
    }

    trait Repeter {
        fn add_repeat(self, s: &str, n: usize) -> String;
    }
    impl Repeter for String {
        fn add_repeat(self, s: &str, n: usize) -> String {
            self + &s.repeat(n)
        }
    }
}
