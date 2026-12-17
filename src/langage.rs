// Recherche en langage simple (idée N2) : « gros pdf avant 2024 », « > 100 Mo », « images de la semaine » traduits dans la syntaxe
// des filtres (`ext:`, `taille>`, `depuis:`, `avant:`) que la recherche comprend déjà. Règles fixes, sans IA : la grammaire est dans
// `docs/ui/recherche-langage-simple.md`. Tout ou rien : un seul mot inconnu et la phrase n'est qu'une recherche par nom.
// Comprise, elle ajoute ses résultats à ceux de la recherche par nom, sans la remplacer.

/// Année, mois, jour
type Jour = (i64, u32, u32);

/// Numéro du jour depuis le 01/01/1970 (calendrier grégorien)
fn numero((a, m, j): Jour) -> i64 {
    let a = a - i64::from(m <= 2);
    let (ere, rang) = (a.div_euclid(400), a.rem_euclid(400));
    let dans_l_an = (153 * i64::from((m + 9) % 12) + 2) / 5 + i64::from(j) - 1;
    ere * 146_097 + rang * 365 + rang / 4 - rang / 100 + dans_l_an - 719_468
}

fn jour(n: i64) -> Jour {
    let z = n + 719_468;
    let (ere, reste) = (z.div_euclid(146_097), z.rem_euclid(146_097));
    let rang = (reste - reste / 1460 + reste / 36_524 - reste / 146_096) / 365;
    let dans_l_an = reste - (365 * rang + rang / 4 - rang / 100);
    let p = (5 * dans_l_an + 2) / 153;
    let j = (dans_l_an - (153 * p + 2) / 5 + 1) as u32;
    let m = if p < 10 { p + 3 } else { p - 9 } as u32;
    (rang + ere * 400 + i64::from(m <= 2), m, j)
}

/// Premier jour du mois situé `decalage` mois après celui de `(a, m)`
fn mois_decale(a: i64, m: u32, decalage: i64) -> Jour {
    let n = a * 12 + i64::from(m) - 1 + decalage;
    (n.div_euclid(12), n.rem_euclid(12) as u32 + 1, 1)
}

/// Le même quantième `mois` mois plus tôt, ramené à la fin du mois s'il n'existe pas
fn il_y_a_mois((a, m, j): Jour, mois: i64) -> Jour {
    let debut = mois_decale(a, m, -mois);
    let dernier = numero(mois_decale(debut.0, debut.1, 1)) - 1;
    jour((numero(debut) + i64::from(j) - 1).min(dernier))
}

const MOIS: [&str; 12] = ["janvier", "fevrier", "mars", "avril", "mai", "juin", "juillet", "aout", "septembre", "octobre", "novembre", "decembre"];

/// Familles de fichiers, puis extensions dites par leur nom
fn extensions(mot: &str) -> Option<&'static str> {
    Some(match mot {
        "image" | "images" | "photo" | "photos" => "jpg,jpeg,png,gif,bmp,webp,heic,heif,tif,tiff",
        "video" | "videos" | "film" | "films" => "mp4,mkv,avi,mov,wmv,webm,m4v",
        "musique" | "musiques" | "chanson" | "chansons" | "audio" | "audios" => "mp3,flac,wav,m4a,aac,ogg,opus,wma",
        "document" | "documents" => "pdf,doc,docx,odt,txt,rtf,md,xls,xlsx,ods,ppt,pptx,odp",
        "tableur" | "tableurs" => "xls,xlsx,ods,csv",
        "presentation" | "presentations" => "ppt,pptx,odp",
        "archive" | "archives" => "zip,7z,rar,tar,gz",
        _ => {
            const NOMS: [&str; 16] = ["pdf", "doc", "docx", "xlsx", "pptx", "txt", "csv", "zip", "iso", "exe", "msi", "jpg", "png", "mp3", "mp4", "mkv"];
            let seul = mot.strip_suffix('s').unwrap_or(mot);
            return NOMS.iter().find(|n| **n == seul).copied();
        }
    })
}

/// « 100 », « 1,5 » avec son unité collée ou dans le mot suivant → (texte de filtre, mots lus)
fn taille(mots: &[&str]) -> Option<(String, usize)> {
    let m = *mots.first()?;
    let fin = m.find(|c: char| !(c.is_ascii_digit() || c == ',' || c == '.')).unwrap_or(m.len());
    let (nombre, unite, lus) = if fin < m.len() { (&m[..fin], &m[fin..], 1) } else { (m, *mots.get(1)?, 2) };
    if !nombre.starts_with(|c: char| c.is_ascii_digit()) || nombre.replace(',', ".").parse::<f64>().is_err() {
        return None;
    }
    let unite = match unite {
        "o" | "octet" | "octets" => "o",
        "k" | "ko" | "kb" => "ko",
        "m" | "mo" | "mb" | "mega" | "megas" => "mo",
        "g" | "go" | "gb" | "giga" | "gigas" => "go",
        "t" | "to" | "tb" => "to",
        _ => return None,
    };
    Some((format!("{}{unite}", nombre.replace(',', ".")), lus))
}

#[derive(Default)]
struct Demande {
    exts: Vec<&'static str>,
    plus: Option<String>,
    moins: Option<String>,
    depuis: Option<Jour>,
    avant: Option<Jour>,
}

impl Demande {
    /// Deux conditions du même genre ne se devinent pas : la phrase reste une recherche par nom
    fn poser<T>(case: &mut Option<T>, v: T) -> Option<()> {
        case.replace(v).is_none().then_some(())
    }

    fn periode(&mut self, depuis: Option<Jour>, avant: Option<Jour>) -> Option<()> {
        if let Some(d) = depuis {
            Self::poser(&mut self.depuis, d)?;
        }
        match avant {
            Some(a) => Self::poser(&mut self.avant, a),
            None => Some(()),
        }
    }
}

/// La phrase traduite en filtres, ou `None` (recherche par nom). `ici` est la date du jour.
pub fn traduire(phrase: &str, ici: Jour) -> Option<String> {
    let comparaison = phrase.trim_start().starts_with(['>', '<']);
    // Un mot seul (« photos », « hier », « 2024 ») est un nom qu'on cherche ; la syntaxe à « : » est déjà un filtre
    if phrase.contains(':') || (!comparaison && phrase.split_whitespace().nth(1).is_none()) {
        return None;
    }
    let texte = crate::dossier::normaliser(phrase).replace(['\'', '’'], " ").replace("au-dess", "au dess").replace('>', " > ").replace('<', " < ");
    let mots: Vec<&str> = texte.split_whitespace().collect();
    let mut d = Demande::default();
    let (aujourd_hui, (a, m, _)) = (numero(ici), ici);
    let lundi = aujourd_hui - (aujourd_hui + 3).rem_euclid(7);
    // Comparaison de taille en attente de son nombre, préposition de date en attente de sa date
    let (mut sens, mut prep): (Option<bool>, &str) = (None, "");
    let mut i = 0;
    while i < mots.len() {
        let (mot, suite) = (mots[i], mots.get(i + 1).copied().unwrap_or(""));
        let mut lus = 1;
        if let Some(plus) = sens {
            // « plus de 100 Mo », « supérieur à 1 Go »
            if !matches!(mot, "de" | "a" | "d") {
                let (t, n) = taille(&mots[i..])?;
                Demande::poser(if plus { &mut d.plus } else { &mut d.moins }, t)?;
                sens = None;
                lus = n;
            }
            i += lus;
            continue;
        }
        let dernier = matches!(suite, "dernier" | "derniere" | "passe" | "passee");
        let annee = |s: &str| s.parse::<i64>().ok().filter(|n| (1970..=2100).contains(n));
        match mot {
            ">" | "superieur" | "superieurs" | "superieure" | "superieures" | "dessus" => sens = Some(true),
            "<" | "inferieur" | "inferieurs" | "inferieure" | "inferieures" | "dessous" => sens = Some(false),
            "plus" | "moins" if matches!(suite, "de" | "d") => sens = Some(mot == "plus"),
            "gros" | "grosse" | "grosses" | "volumineux" | "volumineuse" | "volumineuses" | "lourd" | "lourds" | "lourde" | "lourdes" => Demande::poser(&mut d.plus, "100mo".into())?,
            "enorme" | "enormes" => Demande::poser(&mut d.plus, "1go".into())?,
            "tres" if matches!(suite, "gros" | "grosse" | "grosses" | "lourd" | "lourds") => {
                Demande::poser(&mut d.plus, "1go".into())?;
                lus = 2;
            }
            "petit" | "petits" | "petite" | "petites" => Demande::poser(&mut d.moins, "1mo".into())?,
            "avant" | "apres" | "depuis" => {
                if !prep.is_empty() {
                    return None;
                }
                prep = mot;
            }
            "hier" => d.periode(Some(jour(aujourd_hui - 1)), Some(ici))?,
            "aujourd" if suite == "hui" => {
                d.periode(Some(ici), None)?;
                lus = 2;
            }
            "recent" | "recents" | "recente" | "recentes" => d.periode(Some(jour(aujourd_hui - 7)), None)?,
            "vieux" | "vieille" | "vieilles" | "ancien" | "anciens" | "ancienne" | "anciennes" => d.periode(None, Some(il_y_a_mois(ici, 12)))?,
            "semaine" => {
                if dernier {
                    d.periode(Some(jour(lundi - 7)), Some(jour(lundi)))?;
                    lus = 2;
                } else if i > 0 && mots[i - 1] == "cette" {
                    d.periode(Some(jour(lundi)), None)?;
                } else {
                    d.periode(Some(jour(aujourd_hui - 7)), None)?;
                }
                prep = "";
            }
            "mois" => {
                if dernier {
                    d.periode(Some(mois_decale(a, m, -1)), Some((a, m, 1)))?;
                    lus = 2;
                } else {
                    d.periode(Some((a, m, 1)), None)?;
                }
                prep = "";
            }
            "annee" | "an" => {
                if dernier {
                    d.periode(Some((a - 1, 1, 1)), Some((a, 1, 1)))?;
                    lus = 2;
                } else {
                    d.periode(Some((a, 1, 1)), None)?;
                }
                prep = "";
            }
            _ => {
                if let Some(e) = extensions(mot) {
                    d.exts.push(e);
                } else if let Some(k) = MOIS.iter().position(|x| *x == mot) {
                    let mo = k as u32 + 1;
                    let dit = annee(suite);
                    lus = 1 + usize::from(dit.is_some());
                    // Sans année : le dernier mois de ce nom qui a commencé
                    let an = dit.unwrap_or(if mo > m { a - 1 } else { a });
                    let (debut, fin) = ((an, mo, 1), mois_decale(an, mo, 1));
                    match std::mem::take(&mut prep) {
                        "avant" => d.periode(None, Some(debut))?,
                        "apres" => d.periode(Some(fin), None)?,
                        "depuis" => d.periode(Some(debut), None)?,
                        _ => d.periode(Some(debut), Some(fin))?,
                    }
                } else if mot.parse::<u32>().is_ok() && matches!(suite, "derniers" | "dernieres" | "jour" | "jours" | "semaine" | "semaines" | "mois" | "an" | "ans" | "annee" | "annees") {
                    // « 3 derniers jours », « depuis 2 semaines »
                    let n = i64::from(mot.parse::<u16>().ok()?);
                    let saute = usize::from(matches!(suite, "derniers" | "dernieres"));
                    let depuis = match mots.get(i + 1 + saute).copied()? {
                        "jour" | "jours" => jour(aujourd_hui - n),
                        "semaine" | "semaines" => jour(aujourd_hui - 7 * n),
                        "mois" => il_y_a_mois(ici, n),
                        "an" | "ans" | "annee" | "annees" => il_y_a_mois(ici, 12 * n),
                        _ => return None,
                    };
                    if saute == 0 && prep != "depuis" {
                        return None;
                    }
                    prep = "";
                    // Borné : « 9000 derniers jours » tombait avant 1601 et rendait « filtre incompris »
                    d.periode(Some(depuis.max((1970, 1, 1))), None)?;
                    lus = 2 + saute;
                } else if let Some(an) = annee(mot) {
                    let (debut, fin) = ((an, 1, 1), (an + 1, 1, 1));
                    match std::mem::take(&mut prep) {
                        "avant" => d.periode(None, Some(debut))?,
                        "apres" => d.periode(Some(fin), None)?,
                        "depuis" => d.periode(Some(debut), None)?,
                        _ => d.periode(Some(debut), Some(fin))?,
                    }
                } else if !matches!(mot, "le" | "la" | "les" | "l" | "de" | "des" | "du" | "d" | "un" | "une" | "mes" | "tous" | "toutes" | "et" | "ou" | "en" | "a" | "au" | "ce" | "cet" | "cette" | "fichier" | "fichiers" | "taille" | "pesant" | "pese" | "pesent" | "font" | "fait" | "qui" | "modifie" | "modifies" | "modifiee" | "modifiees" | "datant") {
                    return None;
                }
            }
        }
        i += lus;
    }
    // Comparaison ou préposition restée sans suite ; ni taille ni date : des mots ordinaires, donc un nom
    if sens.is_some() || !prep.is_empty() || (d.plus.is_none() && d.moins.is_none() && d.depuis.is_none() && d.avant.is_none()) {
        return None;
    }
    let date = |mot: &str, (a, m, j): Jour| format!("{mot}:{a:04}-{m:02}-{j:02}");
    let mut v = Vec::new();
    if !d.exts.is_empty() {
        v.push(format!("ext:{}", d.exts.join(",")));
    }
    v.extend(d.plus.map(|t| format!("taille>{t}")));
    v.extend(d.moins.map(|t| format!("taille<{t}")));
    v.extend(d.depuis.map(|j| date("depuis", j)));
    v.extend(d.avant.map(|j| date("avant", j)));
    Some(v.join(" "))
}

/// Comme `traduire`, à la date de ce PC
pub fn comprendre(phrase: &str) -> Option<String> {
    // SAFETY: lecture de l'horloge locale, sans argument
    let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    traduire(phrase, (i64::from(t.wYear), u32::from(t.wMonth), u32::from(t.wDay)))
}

/// `AAAA-MM-JJ` (jetons `depuis:` et `avant:`) → FILETIME de ce jour à minuit, heure locale
pub fn filetime_du_jeton(v: &str) -> Option<u64> {
    let mut p = v.split('-').map(|x| x.parse::<u32>().ok());
    let (a, m, j) = (p.next()??, p.next()??, p.next()??);
    (p.next().is_none() && (1601..=9999).contains(&a)).then(|| crate::systeme::filetime(a, m, j, 0, 0)).filter(|&f| f != 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Samedi 12 décembre 2026 : la semaine a commencé le lundi 7
    const ICI: Jour = (2026, 12, 12);

    #[test]
    fn calendrier() {
        assert_eq!(numero((1970, 1, 1)), 0);
        for n in [-800, 0, 59, 60, 11_016, 20_799, 40_000] {
            assert_eq!(numero(jour(n)), n);
        }
        assert_eq!(il_y_a_mois((2026, 3, 31), 1), (2026, 2, 28));
        assert_eq!(il_y_a_mois((2024, 2, 29), 12), (2023, 2, 28));
    }

    #[test]
    fn trente_phrases() {
        let img = "ext:jpg,jpeg,png,gif,bmp,webp,heic,heif,tif,tiff";
        let videos = "ext:mp4,mkv,avi,mov,wmv,webm,m4v";
        let comprises: [(&str, String); 30] = [
            ("gros pdf avant 2024", "ext:pdf taille>100mo avant:2024-01-01".into()),
            ("> 100 Mo", "taille>100mo".into()),
            (">1,5Go", "taille>1.5go".into()),
            ("< 10 ko", "taille<10ko".into()),
            ("images de la semaine", format!("{img} depuis:2026-12-05")),
            ("les images de cette semaine", format!("{img} depuis:2026-12-07")),
            ("photos de la semaine dernière", format!("{img} depuis:2026-11-30 avant:2026-12-07")),
            ("vidéos de plus de 2 Go", format!("{videos} taille>2go")),
            ("fichiers de moins de 5 mo", "taille<5mo".into()),
            ("pdf d'aujourd'hui", "ext:pdf depuis:2026-12-12".into()),
            ("documents d'hier", "ext:pdf,doc,docx,odt,txt,rtf,md,xls,xlsx,ods,ppt,pptx,odp depuis:2026-12-11 avant:2026-12-12".into()),
            ("zip du mois", "ext:zip depuis:2026-12-01".into()),
            ("zip du mois dernier", "ext:zip depuis:2026-11-01 avant:2026-12-01".into()),
            ("pdf de cette année", "ext:pdf depuis:2026-01-01".into()),
            ("pdf de l'année dernière", "ext:pdf depuis:2025-01-01 avant:2026-01-01".into()),
            ("photos 2024", format!("{img} depuis:2024-01-01 avant:2025-01-01")),
            ("photos après 2023", format!("{img} depuis:2024-01-01")),
            ("photos depuis 2023", format!("{img} depuis:2023-01-01")),
            ("pdf avant mars 2025", "ext:pdf avant:2025-03-01".into()),
            ("pdf en mars", "ext:pdf depuis:2026-03-01 avant:2026-04-01".into()),
            ("pdf depuis décembre", "ext:pdf depuis:2026-12-01".into()),
            ("gros fichiers récents", "taille>100mo depuis:2026-12-05".into()),
            ("très gros fichiers", "taille>1go".into()),
            ("petites images", format!("{img} taille<1mo")),
            ("vieux zip", "ext:zip avant:2025-12-12".into()),
            ("pdf des 3 derniers jours", "ext:pdf depuis:2026-12-09".into()),
            ("pdf depuis 2 semaines", "ext:pdf depuis:2026-11-28".into()),
            ("exe des 6 derniers mois", "ext:exe depuis:2026-06-12".into()),
            ("fichiers supérieurs à 500 Mo", "taille>500mo".into()),
            ("PDF et DOCX au-dessus de 10 Mo", "ext:pdf,docx taille>10mo".into()),
        ];
        for (phrase, filtre) in &comprises {
            assert_eq!(traduire(phrase, ICI).as_deref(), Some(filtre.as_str()), "{phrase}");
            assert_eq!(traduire(phrase, ICI), traduire(phrase, ICI), "déterministe");
        }
        for phrase in ["pdf des 65000 derniers jours", "pdf des 60000 dernières semaines", "pdf des 9000 derniers mois", "pdf des 9000 dernières années"] {
            assert_eq!(traduire(phrase, ICI).as_deref(), Some("ext:pdf depuis:1970-01-01"), "{phrase}");
        }
    }

    #[test]
    fn une_phrase_non_comprise_reste_une_recherche_par_nom() {
        for phrase in [
            "rapport", "photos", "hier", "2024", "gros", "rapport 2024", "budget avant 2024", "gros chat", "mes documents", "images et videos",
            "plus de 3", "plus de sous", "pdf avant", "pdf de plus de", "gros pdf > 1 go", "photos-2024 x", "ext:pdf avant 2024",
            "le seigneur des anneaux", "planete mars", "contenu:gros pdf", "> abc", "pdf 2023 2024",
        ] {
            assert_eq!(traduire(phrase, ICI), None, "{phrase}");
        }
    }

    #[test]
    fn jeton_de_date() {
        assert_eq!(filetime_du_jeton("2024-01-01"), Some(crate::systeme::filetime(2024, 1, 1, 0, 0)));
        for faux in ["2024", "2024-13-01", "2024-02-30", "a-b-c", "2024-1-1-1", ""] {
            assert_eq!(filetime_du_jeton(faux), None, "{faux}");
        }
    }
}
