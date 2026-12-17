// Manifeste de SpaceFiles : `%LOCALAPPDATA%\Eco\apps\spacefiles.json` (schéma : `docs/ecosystem/manifest.schema.json`).
// Écrit par le résident à son démarrage, une fois le tube créé ; jamais supprimé à l'arrêt (le Hub affiche « arrêté »).
// Mode essai (`SPACEFILES_PIPE`) : dans le dossier Eco du faux profil, jamais dans le vrai (voir `dossier_eco`).
// Le chemin de l'exe y figure : un client s'en sert pour reconnaître le processus qui sert le tube (`client.rs`).
// `pid` et `startedAt` (QA1-05, facultatifs) : le pid du résident et l'heure de création de son processus (ISO 8601 UTC) ;
// un lecteur s'en sert comme d'un indice (processus mort ou réutilisé = manifeste ignoré), jamais comme d'une preuve.

use std::path::Path;

use super::json::echapper;
use super::trame::{CAPACITES, PROTOCOLE};
use crate::journal::Niveau;

/// Processus qui écrit le manifeste : son pid et l'heure de création de son processus (secondes Unix UTC, None si illisible)
#[derive(Debug, Clone, Copy)]
pub struct Processus {
    pub pid: u32,
    pub demarre: Option<i64>,
}

/// Le document du manifeste ; `tube` est le nom sans préfixe (`Eco.spacefiles.<utilisateur>`)
pub fn contenu(exe: &str, version: &str, tube: &str, processus: Processus) -> String {
    let capacites: Vec<String> = CAPACITES.iter().map(|c| echapper(c)).collect();
    let demarre = processus.demarre.map_or(String::new(), |t| format!("  \"startedAt\": \"{}\",\n", iso_depuis_unix(t)));
    format!(
        "{{\n  \"id\": {},\n  \"name\": \"SpaceFiles\",\n  \"version\": {},\n  \"exe\": {},\n  \"pipe\": {},\n  \"protocol\": {PROTOCOLE},\n  \"pid\": {},\n{demarre}  \"capabilities\": [{}],\n  \"settingsLink\": \"spacefiles://settings\"\n}}\n",
        echapper(super::APP),
        echapper(version),
        echapper(exe),
        echapper(tube),
        processus.pid,
        capacites.join(", ")
    )
}

fn ecrire_dans(dossier_eco: &Path, exe: &str, version: &str, tube: &str, processus: Processus) -> std::io::Result<()> {
    super::ecrire_atomique(&dossier_eco.join("apps").join(format!("{}.json", super::APP)), &contenu(exe, version, tube, processus))
}

// ───────────────────────── Dates ISO 8601 UTC ─────────────────────────
// Sans crate de dates : calendrier grégorien proleptique (algorithmes de H. Hinnant, jours depuis le 01/01/1970).

fn jours_depuis_civil(a: i64, m: i64, j: i64) -> i64 {
    let a = if m <= 2 { a - 1 } else { a };
    let ere = a.div_euclid(400);
    let an_ere = a - ere * 400;
    let mp = if m > 2 { m - 3 } else { m + 9 };
    let jour_an = (153 * mp + 2) / 5 + j - 1;
    let jour_ere = an_ere * 365 + an_ere / 4 - an_ere / 100 + jour_an;
    ere * 146_097 + jour_ere - 719_468
}

fn civil_depuis_jours(jours: i64) -> (i64, i64, i64) {
    let z = jours + 719_468;
    let ere = z.div_euclid(146_097);
    let jour_ere = z.rem_euclid(146_097);
    let an_ere = (jour_ere - jour_ere / 1460 + jour_ere / 36_524 - jour_ere / 146_096) / 365;
    let jour_an = jour_ere - (365 * an_ere + an_ere / 4 - an_ere / 100);
    let mp = (5 * jour_an + 2) / 153;
    let j = jour_an - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (an_ere + ere * 400 + i64::from(m <= 2), m, j)
}

/// `1970-01-01T00:00:00Z` pour 0 : secondes Unix → date-heure ISO 8601 UTC, sans fraction
pub(super) fn iso_depuis_unix(s: i64) -> String {
    let (jours, reste) = (s.div_euclid(86_400), s.rem_euclid(86_400));
    let (a, m, j) = civil_depuis_jours(jours);
    format!("{a:04}-{m:02}-{j:02}T{:02}:{:02}:{:02}Z", reste / 3600, reste % 3600 / 60, reste % 60)
}

/// Lit `AAAA-MM-JJThh:mm:ss[.fraction]Z` (UTC seulement, comme le contrat) en secondes Unix ; None si autre chose
pub(super) fn unix_depuis_iso(t: &str) -> Option<i64> {
    let o = t.as_bytes();
    if o.len() < 20 || o[4] != b'-' || o[7] != b'-' || o[10] != b'T' || o[13] != b':' || o[16] != b':' || *o.last()? != b'Z' {
        return None;
    }
    let nombre = |a: usize, b: usize| -> Option<i64> {
        let c = t.get(a..b)?;
        if c.bytes().all(|x| x.is_ascii_digit()) { c.parse().ok() } else { None }
    };
    // Fraction de seconde facultative (ignorée) : `.` puis au moins un chiffre, jusqu'au `Z`
    match &o[19..o.len() - 1] {
        [] => {}
        [b'.', chiffres @ ..] if !chiffres.is_empty() && chiffres.iter().all(u8::is_ascii_digit) => {}
        _ => return None,
    }
    let (a, m, j, h, mi, sec) = (nombre(0, 4)?, nombre(5, 7)?, nombre(8, 10)?, nombre(11, 13)?, nombre(14, 16)?, nombre(17, 19)?);
    if !(1..=12).contains(&m) || !(1..=31).contains(&j) || h > 23 || mi > 59 || sec > 60 {
        return None;
    }
    Some(jours_depuis_civil(a, m, j) * 86_400 + h * 3600 + mi * 60 + sec)
}

/// Écrit le manifeste du résident. Le journal dit seulement ce qui s'est passé (ni chemin ni nom de fichier).
pub fn ecrire_au_demarrage() {
    // Mode portable : tout reste dans le dossier de l'exe ; rien n'est publié dans le profil de l'utilisateur
    if crate::reglages::dossier_portable().is_some() {
        super::trace(Niveau::Info, "eco", "manifeste non ecrit (mode portable)");
        return;
    }
    let Some(dossier) = super::dossier_eco() else {
        super::trace(Niveau::Avert, "eco", "manifeste non ecrit (dossier Eco introuvable, ou essai sans faux profil)");
        return;
    };
    let Ok(exe) = std::env::current_exe() else { return };
    let processus = Processus { pid: std::process::id(), demarre: super::client::creation_unix_courante() };
    match ecrire_dans(&dossier, &exe.to_string_lossy(), env!("CARGO_PKG_VERSION"), &super::nom_court_courant(super::APP), processus) {
        Ok(()) => super::trace(Niveau::Info, "eco", "manifeste ecrit"),
        Err(e) => super::trace(Niveau::Avert, "eco", &format!("manifeste non ecrit ({:?})", e.kind())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::eco::json::{analyser_json, champ, Json};
    use crate::eco::ok;

    fn moi() -> Processus {
        Processus { pid: 4242, demarre: Some(1_800_000_000) }
    }

    const SCHEMA: &str = include_str!("../../docs/ecosystem/manifest.schema.json");

    /// Valide un document contre le schéma, sans crate JSON Schema : champs `required`, `type` de chaque propriété
    /// présente, `pattern` de `id`, `minimum` de `protocol`, éléments de `capabilities`
    fn valider(doc: &str) -> Result<(), String> {
        let Some(Json::Objet(schema)) = analyser_json(SCHEMA) else { return Err("schema illisible".into()) };
        let Some(Json::Objet(manifeste)) = analyser_json(doc) else { return Err("manifeste illisible".into()) };
        let Some(Json::Liste(requis)) = champ(&schema, "required") else { return Err("pas de required".into()) };
        for r in requis {
            let Json::Texte(nom) = r else { return Err("required mal forme".into()) };
            if champ(&manifeste, nom).is_none() {
                return Err(format!("champ requis absent : {nom}"));
            }
        }
        let Some(Json::Objet(props)) = champ(&schema, "properties") else { return Err("pas de properties".into()) };
        for (nom, valeur) in &manifeste {
            let Some(Json::Objet(p)) = champ(props, nom) else { continue };
            let Some(Json::Texte(genre)) = champ(p, "type") else { continue };
            let bon = match (genre.as_str(), valeur) {
                ("string", Json::Texte(_)) | ("object", Json::Objet(_)) | ("array", Json::Liste(_)) => true,
                ("integer", Json::Nombre(n)) => n.fract() == 0.0,
                _ => false,
            };
            if !bon {
                return Err(format!("type faux : {nom} devrait etre {genre}"));
            }
            if let (Some(Json::Texte(motif)), Json::Texte(t)) = (champ(p, "pattern"), valeur) {
                let re = regex::Regex::new(motif).map_err(|e| e.to_string())?;
                if !re.is_match(t) {
                    return Err(format!("{nom} ne respecte pas {motif}"));
                }
            }
            if let (Some(Json::Nombre(min)), Json::Nombre(n)) = (champ(p, "minimum"), valeur) {
                if n < min {
                    return Err(format!("{nom} sous le minimum"));
                }
            }
            if let (Some(Json::Objet(item)), Json::Liste(l)) = (champ(p, "items"), valeur) {
                if champ(item, "type") == Some(&Json::Texte("string".into())) && l.iter().any(|e| !matches!(e, Json::Texte(_))) {
                    return Err(format!("{nom} : un element n'est pas une chaine"));
                }
            }
        }
        Ok(())
    }

    #[test]
    fn manifeste_conforme_au_schema() {
        let doc = contenu(r"C:\Users\x\AppData\Local\Programs\SpaceFiles\spacefiles.exe", "0.1.0", "Eco.spacefiles.x", moi());
        assert_eq!(valider(&doc), Ok(()), "{doc}");
        let Some(Json::Objet(m)) = analyser_json(&doc) else { panic!("illisible") };
        assert_eq!(champ(&m, "id"), Some(&Json::Texte("spacefiles".into())));
        assert_eq!(champ(&m, "name"), Some(&Json::Texte("SpaceFiles".into())));
        assert_eq!(champ(&m, "protocol"), Some(&Json::Nombre(1.0)));
        assert_eq!(champ(&m, "pipe"), Some(&Json::Texte("Eco.spacefiles.x".into())));
        // QA1-05 : pid entier et startedAt ISO 8601 UTC (secondes Unix lues par le lecteur du client)
        assert_eq!(champ(&m, "pid"), Some(&Json::Nombre(4242.0)));
        let Some(Json::Texte(t)) = champ(&m, "startedAt") else { panic!("startedAt absent") };
        assert_eq!(unix_depuis_iso(t), Some(1_800_000_000), "{t}");
        assert_eq!(champ(&m, "settingsLink"), Some(&Json::Texte("spacefiles://settings".into())));
        assert_eq!(champ(&m, "capabilities"), Some(&Json::Liste(vec![Json::Texte("search.query".into()), Json::Texte("explorer.open".into())])));
        // Les capacités du manifeste sont celles de `hello`
        assert!(crate::eco::trame::reponse_hello("1").contains("\"capabilities\":[\"search.query\",\"explorer.open\"]"));
    }

    /// Le validateur à la main refuse bien ce que le schéma interdit (sinon le test ci-dessus ne prouverait rien)
    #[test]
    fn le_validateur_refuse_un_manifeste_faux() {
        assert!(valider("{\"id\":\"spacefiles\"}").is_err(), "champs requis absents");
        let sans_exe = "{\"id\":\"a\",\"name\":\"A\",\"version\":\"1\",\"pipe\":\"p\",\"protocol\":1}";
        assert!(valider(sans_exe).unwrap_err().contains("exe"));
        let base = |id: &str, protocole: &str| format!("{{\"id\":{id},\"name\":\"A\",\"version\":\"1\",\"exe\":\"x\",\"pipe\":\"p\",\"protocol\":{protocole}}}");
        assert_eq!(valider(&base("\"a-b\"", "1")), Ok(()));
        assert!(valider(&base("\"Majuscule\"", "1")).is_err(), "id hors du motif");
        assert!(valider(&base("\"a\"", "0")).is_err(), "protocol sous le minimum");
        assert!(valider(&base("\"a\"", "1.5")).is_err(), "protocol non entier");
        assert!(valider(&base("3", "1")).is_err(), "id non chaine");
        // `pid` entier, `startedAt` chaîne : facultatifs, mais typés quand ils sont là
        let avec = |extra: &str| format!("{{\"id\":\"a\",\"name\":\"A\",\"version\":\"1\",\"exe\":\"x\",\"pipe\":\"p\",\"protocol\":1,{extra}}}");
        assert_eq!(valider(&avec("\"pid\":12,\"startedAt\":\"2026-12-12T10:00:00Z\"")), Ok(()));
        assert!(valider(&avec("\"pid\":\"12\"")).is_err(), "pid non entier");
        assert!(valider(&avec("\"pid\":1.5")).is_err());
        assert!(valider(&avec("\"pid\":0")).is_err(), "pid sous le minimum");
        assert!(valider(&avec("\"startedAt\":123")).is_err(), "startedAt non chaine");
    }

    /// Un manifeste N-1 (sans `pid` ni `startedAt`) reste conforme : les deux champs sont facultatifs
    #[test]
    fn manifeste_sans_pid_reste_conforme() {
        let sans = Processus { pid: 1, demarre: None };
        let doc = contenu(r"C:\x\spacefiles.exe", "0.1.0", "Eco.spacefiles.x", sans);
        assert_eq!(valider(&doc), Ok(()), "{doc}");
        assert!(!doc.contains("startedAt"));
        let n_moins_1 = "{\"id\":\"spacefiles\",\"name\":\"SpaceFiles\",\"version\":\"1\",\"exe\":\"x\",\"pipe\":\"p\",\"protocol\":1}";
        assert_eq!(valider(n_moins_1), Ok(()));
    }

    #[test]
    fn dates_iso_aller_retour() {
        assert_eq!(iso_depuis_unix(0), "1970-01-01T00:00:00Z");
        assert_eq!(iso_depuis_unix(951_868_800), "2000-03-01T00:00:00Z");
        assert_eq!(iso_depuis_unix(951_782_400), "2000-02-29T00:00:00Z", "année bissextile");
        assert_eq!(iso_depuis_unix(1_800_000_000), "2027-01-15T08:00:00Z");
        assert_eq!(iso_depuis_unix(-1), "1969-12-31T23:59:59Z");
        for t in [0, 1, 86_399, 86_400, 951_868_800, 1_765_533_296, 4_102_444_799, -86_400] {
            assert_eq!(unix_depuis_iso(&iso_depuis_unix(t)), Some(t), "{t}");
        }
        assert_eq!(unix_depuis_iso("2026-12-12T10:00:00.123Z"), unix_depuis_iso("2026-12-12T10:00:00Z"), "fraction ignorée");
        for mauvais in ["", "hier", "2026-12-12", "2026-12-12T10:00:00", "2026-12-12 10:00:00Z", "2026-13-12T10:00:00Z", "2026-12-32T10:00:00Z", "2026-12-12T24:00:00Z", "2026-12-12T10:00:00+01:00", "2026-12-12T10:00:00.Z", "+026-12-12T10:00:00Z", "2026-12-12T10:00:00xZ"] {
            assert_eq!(unix_depuis_iso(mauvais), None, "{mauvais}");
        }
    }

    #[test]
    fn ecriture_dans_un_dossier_jetable() {
        let d = std::env::temp_dir().join(format!("eco-manifeste-{}", std::process::id()));
        ok(ecrire_dans(&d, r"C:\x\spacefiles.exe", "0.1.0", "Eco.spacefiles.t", moi()), "ecriture");
        let texte = ok(std::fs::read_to_string(d.join("apps").join("spacefiles.json")), "lecture");
        assert_eq!(valider(&texte), Ok(()));
        // Réécrit à chaque démarrage : un second passage remplace sans erreur
        ok(ecrire_dans(&d, r"C:\y\spacefiles.exe", "0.2.0", "Eco.spacefiles.t", moi()), "seconde ecriture");
        let texte = ok(std::fs::read_to_string(d.join("apps").join("spacefiles.json")), "relecture");
        assert!(texte.contains("0.2.0") && texte.contains(r"C:\\y\\spacefiles.exe"));
        let _ = std::fs::remove_dir_all(&d);
    }
}
