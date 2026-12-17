// Renommage par lot (E16) : motif avec compteur et date (EXIF), chercher / remplacer (texte ou regex),
// aperçu avant de valider, renommage en deux temps (les échanges de noms marchent), Ctrl+Z.

use regex::Regex;

use crate::edition::Edition;

/// Champs du formulaire
pub const MOTIF: usize = 0;
pub const CHERCHER: usize = 1;
pub const REMPLACER: usize = 2;
pub const LIBELLES: [&str; 3] = ["MOTIF", "CHERCHER", "REMPLACER PAR"];

pub struct Lot {
    pub dossier: String,
    /// Noms d'origine, dans l'ordre d'affichage (le compteur suit cet ordre)
    pub noms: Vec<String>,
    /// Date de chaque élément pour {date} : prise de vue (EXIF) pour une photo, sinon modification
    pub dates: Vec<u64>,
    pub champs: [Edition; 3],
    pub focus: usize,
    /// Chercher est une expression régulière (Ctrl+R)
    pub regex: bool,
    /// Défilement de l'aperçu (en lignes)
    pub defilement: usize,
}

/// Nom et extension : `photo.jpg` → (`photo`, `jpg`) ; un dossier ou `.gitignore` n'a pas d'extension
pub fn decouper(nom: &str, dossier: bool) -> (&str, &str) {
    match nom.rfind('.') {
        Some(i) if i > 0 && !dossier => (&nom[..i], &nom[i + 1..]),
        _ => (nom, ""),
    }
}

impl Lot {
    pub fn nouveau(dossier: String, noms: Vec<String>, dates: Vec<u64>) -> Self {
        Self { dossier, noms, dates, champs: [Edition::champ("{nom}"), Edition::champ(""), Edition::champ("")], focus: MOTIF, regex: false, defilement: 0 }
    }

    fn est_dossier(&self, nom: &str) -> bool {
        std::path::Path::new(&crate::dossier::joindre(&self.dossier, nom)).is_dir()
    }

    /// Nouveaux noms, ou l'erreur qui empêche de valider
    pub fn apercu(&self) -> Result<Vec<String>, String> {
        let motif = self.champs[MOTIF].valeur();
        let chercher = self.champs[CHERCHER].valeur();
        let remplacer = self.champs[REMPLACER].valeur();
        let re = if self.regex && !chercher.is_empty() {
            Some(Regex::new(&chercher).map_err(|_| "EXPRESSION RÉGULIÈRE INVALIDE".to_string())?)
        } else {
            None
        };
        let chiffres = self.noms.len().to_string().len();
        let mut v = Vec::with_capacity(self.noms.len());
        for (k, nom) in self.noms.iter().enumerate() {
            let (base, ext) = decouper(nom, self.est_dossier(nom));
            let n = k + 1;
            let date = self.dates.get(k).map_or(String::new(), |&d| crate::systeme::date_iso(d));
            let mut s = motif
                .replace("{nom}", base)
                .replace("{ext}", ext)
                .replace("{nnn}", &format!("{n:03}"))
                .replace("{nn}", &format!("{n:02}"))
                .replace("{n}", &format!("{n:0chiffres$}"))
                .replace("{date}", &date);
            if !chercher.is_empty() {
                s = match &re {
                    Some(re) => re.replace_all(&s, remplacer.as_str()).into_owned(),
                    None => s.replace(&chercher, &remplacer),
                };
            }
            // L'extension est gardée, sauf si le motif la place lui-même
            if !ext.is_empty() && !motif.contains("{ext}") {
                s = format!("{s}.{ext}");
            }
            v.push(s.trim().to_string());
        }
        // Vérifications : noms valides, distincts, sans écraser un autre élément du dossier
        let mut vus = std::collections::HashSet::new();
        let anciens: std::collections::HashSet<String> = self.noms.iter().map(|n| n.to_lowercase()).collect();
        for n in &v {
            if !crate::operations::nom_valide(n) {
                return Err(format!("NOM INVALIDE : « {n} »"));
            }
            if !vus.insert(n.to_lowercase()) {
                return Err(format!("DEUX ÉLÉMENTS S'APPELLERAIENT « {n} »"));
            }
            if !anciens.contains(&n.to_lowercase()) && crate::operations::existe(&crate::dossier::joindre(&self.dossier, n)) {
                return Err(format!("« {n} » EXISTE DÉJÀ DANS LE DOSSIER"));
            }
        }
        Ok(v)
    }
}

/// `fs::rename` avec le préfixe `\\?\` quand un nom finit par un espace ou un point : sinon Win32 retire ce caractère et
/// renomme le fichier voisin (QFIO2-a)
fn deplacer(de: String, vers: String) -> std::io::Result<()> {
    let sur = |p: String| if crate::operations::chemin_piege(&p) { crate::operations::avec_prefixe_long(&p) } else { p };
    std::fs::rename(sur(de), sur(vers))
}

// ───────── Reprise après un arrêt en plein renommage (QFN3-a) ─────────
// Entre les deux temps, chaque fichier porte un nom provisoire `.nothing-lot-<pid>-<k>`. Un plantage ou une coupure à ce moment
// le laisse sous ce nom, caché, sans trace de l'ancien. Avant de partir, le lot note donc (provisoire, ancien nom) dans un petit
// fichier des données locales, effacé à la fin ; au démarrage suivant, ce que laisse un processus mort est remis à son nom.

const PREFIXE_JOURNAL: &str = "lot-en-cours-";

static SERIE_JOURNAL: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// Note les couples (provisoire, ancien nom) ; rend le fichier à effacer à la fin
fn noter_lot(dossier: &std::path::Path, couples: &[(String, String)]) -> Option<std::path::PathBuf> {
    std::fs::create_dir_all(dossier).ok()?;
    let n = SERIE_JOURNAL.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let f = dossier.join(format!("{PREFIXE_JOURNAL}{}-{n}.txt", std::process::id()));
    // En-tête (heure de création du processus, pour reconnaître un pid réutilisé) puis une ligne par couple, chacune terminée par un
    // saut de ligne ; écriture atomique, repli sur `fs::write` (S1-18, S1-19). Les anciennes notes (sans en-tête) restent lisibles.
    let texte: String = std::iter::once(crate::operations::entete_marqueur()).chain(couples.iter().map(|(p, a)| format!("{p}\t{a}\n"))).collect();
    crate::operations::ecrire_marqueur(&f, texte.as_bytes()).ok()?;
    Some(f)
}

/// Ce qu'un passage de reprise a remis à leur nom et ce qui est resté sous un nom provisoire
#[derive(Debug, Default, PartialEq, Eq)]
struct BilanLots {
    remis: usize,
    restes: Vec<String>,
}

/// Remet à leur nom les fichiers laissés sous un nom provisoire par un processus mort (`vivant` dit si un pid tourne encore).
/// Ne remplace jamais rien : si l'ancien nom est repris par un autre fichier, le provisoire reste.
/// La note n'est effacée que si chaque couple est remis ou déjà sans provisoire ; sinon elle est réécrite avec les seuls
/// couples restants (S1-02) : effacée, elle laissait un fichier caché orphelin sans aucun avertissement.
///
/// `vivant(pid, heure_de_creation_notee)` : le propriétaire de la note tourne-t-il encore ? Une note de plus de 7 jours est reprise
/// même si son pid « vit » (pid réutilisé, S1-18). Une note coupée est journalisée en Avert (S1-19) : ses lignes complètes sont
/// reprises, le reste est écarté, puis elle est effacée avec les autres.
fn lots_interrompus_dans(dossier: &std::path::Path, pid_courant: u32, vivant: impl Fn(u32, Option<u64>) -> bool) -> BilanLots {
    let mut bilan = BilanLots::default();
    let Ok(lecture) = std::fs::read_dir(dossier) else { return bilan };
    for e in lecture.flatten() {
        let nom = e.file_name().to_string_lossy().into_owned();
        let Some(pid) = nom.strip_prefix(PREFIXE_JOURNAL).and_then(|r| r.split('-').next()).and_then(|p| p.parse::<u32>().ok()) else { continue };
        if pid == pid_courant {
            continue;
        }
        // Note illisible : on la garde telle quelle plutôt que de perdre les noms qu'elle contient
        let Ok(contenu) = std::fs::read_to_string(e.path()) else { continue };
        if !crate::operations::marqueur_trop_vieux(&e.path()) && vivant(pid, crate::operations::creation_notee(&contenu)) {
            continue;
        }
        let (lignes, coupee) = crate::operations::lignes_de_marqueur(&contenu, true);
        if coupee {
            crate::journal::ecrire(crate::journal::Niveau::Avert, "lot", &format!("note de lot incomplete ({nom}) : {} couple(s) lisible(s) repris, le reste est ecarte", lignes.len()));
        }
        let mut restants: Vec<(&str, &str)> = Vec::new();
        for ligne in lignes {
            let Some((provisoire, ancien)) = ligne.split_once('\t') else { continue };
            // `existe` voit un lien pendant et ne confond pas `a ` avec `a` ; sans provisoire présent, il n'y a plus rien à remettre
            if !crate::operations::existe(provisoire) {
                continue;
            }
            if !crate::operations::existe(ancien) && deplacer(provisoire.to_string(), ancien.to_string()).is_ok() {
                bilan.remis += 1;
            } else {
                restants.push((provisoire, ancien));
            }
        }
        if restants.is_empty() {
            let _ = std::fs::remove_file(e.path());
            continue;
        }
        for (provisoire, ancien) in &restants {
            crate::journal::ecrire(
                crate::journal::Niveau::Erreur,
                "lot",
                &format!("renommage en lot coupe : « {provisoire} » n'a pas pu reprendre le nom « {ancien} » (nom repris ou deplacement refuse), le fichier reste sous son nom provisoire"),
            );
            bilan.restes.push((*provisoire).to_string());
        }
        // En-tête d'origine recopié : sans lui la note réécrite perdait l'heure de création de son propriétaire (pid réutilisé non
        // détectable) et, sans `#`, une coupure de la réécriture n'était plus reconnue comme telle
        let entete = contenu.lines().next().filter(|l| l.starts_with("#processus ")).map(|l| format!("{l}\r\n")).unwrap_or_default();
        let texte: String = std::iter::once(entete).chain(restants.iter().map(|(p, a)| format!("{p}\t{a}\n"))).collect();
        if crate::atomique::ecrire(&e.path(), texte.as_bytes()).is_err() {
            let _ = std::fs::write(e.path(), texte);
        }
    }
    bilan
}

/// À appeler une fois au démarrage : phrase d'annonce si un renommage en lot a été coupé lors d'une session précédente
pub fn lots_interrompus() -> Option<String> {
    let bilan = lots_interrompus_dans(&crate::reglages::dossier_donnees(true)?, std::process::id(), crate::operations::proprietaire_vivant);
    annonce_lots(&bilan)
}

fn annonce_lots(bilan: &BilanLots) -> Option<String> {
    let pluriel = |n: usize| if n > 1 { "S" } else { "" };
    let (remis, restes) = (bilan.remis, bilan.restes.len());
    match (remis, restes) {
        (0, 0) => None,
        (r, 0) => Some(format!("RENOMMAGE EN LOT INTERROMPU : {r} ÉLÉMENT{} REMIS À SON NOM", pluriel(r))),
        (0, s) => Some(format!("RENOMMAGE EN LOT INTERROMPU : {s} ÉLÉMENT{} RESTE{} SOUS UN NOM PROVISOIRE CACHÉ (VOIR LE JOURNAL)", pluriel(s), pluriel(s))),
        (r, s) => Some(format!(
            "RENOMMAGE EN LOT INTERROMPU : {r} ÉLÉMENT{} REMIS À SON NOM, {s} RESTE{} SOUS UN NOM PROVISOIRE CACHÉ (VOIR LE JOURNAL)",
            pluriel(r),
            pluriel(s)
        )),
    }
}

/// Renomme en deux temps (noms provisoires d'abord) : `a→b` et `b→a` dans le même lot fonctionnent.
/// En cas d'échec, ce qui a été fait est défait.
pub fn renommer(dossier: &str, paires: &[(String, String)]) -> Result<(), String> {
    renommer_en_detail(dossier, paires).1.map_or(Ok(()), Err)
}

/// Comme `renommer`, mais rend aussi les paires (ancien, nouveau) réellement renommées : en cas d'échec partiel de la
/// seconde phase, l'appelant doit les noter dans l'historique et relire le dossier (QFN5-d).
pub fn renommer_en_detail(dossier: &str, paires: &[(String, String)]) -> (Vec<(String, String)>, Option<String>) {
    let chemin = |n: &str| crate::dossier::joindre(dossier, n);
    let paires: Vec<&(String, String)> = paires.iter().filter(|(a, b)| a != b).collect();
    let provisoire = |k: usize| format!(".nothing-lot-{}-{k}", std::process::id());
    let mut faits: Vec<usize> = Vec::new();
    let couples: Vec<(String, String)> = paires.iter().enumerate().map(|(k, (a, _))| (chemin(&provisoire(k)), chemin(a))).collect();
    let note = if couples.is_empty() { None } else { crate::reglages::dossier_donnees(true).and_then(|d| noter_lot(&d, &couples)) };
    let efface = || {
        if let Some(f) = &note {
            let _ = std::fs::remove_file(f);
        }
    };
    for (k, (a, _)) in paires.iter().enumerate() {
        if let Err(e) = deplacer(chemin(a), chemin(&provisoire(k))) {
            for &j in faits.iter().rev() {
                let _ = deplacer(chemin(&provisoire(j)), chemin(&paires[j].0));
            }
            efface();
            return (Vec::new(), Some(format!("« {a} » : {}", e.to_string().to_uppercase())));
        }
        faits.push(k);
    }
    let mut erreur = None;
    let mut suivis: Vec<(String, String)> = Vec::new();
    let mut renommes: Vec<(String, String)> = Vec::new();
    for (k, (a, b)) in paires.iter().enumerate() {
        if let Err(e) = deplacer(chemin(&provisoire(k)), chemin(b)) {
            // On remet au moins l'ancien nom
            let _ = deplacer(chemin(&provisoire(k)), chemin(a));
            erreur.get_or_insert(format!("« {b} » : {}", e.to_string().to_uppercase()));
        } else {
            suivis.push((chemin(a), chemin(b)));
            renommes.push(((*a).clone(), (*b).clone()));
        }
    }
    efface();
    // Les étiquettes suivent les seuls éléments réellement renommés
    crate::etiquettes::suivre_paires(&suivis);
    (renommes, erreur)
}

/// Date de prise de vue d'une photo (EXIF, lue par Windows), sinon None
pub fn date_prise(chemin: &str) -> Option<u64> {
    use windows::core::PCWSTR;
    use windows::Win32::Storage::EnhancedStorage::PKEY_Photo_DateTaken;
    use windows::Win32::UI::Shell::{IShellItem2, SHCreateItemFromParsingName};
    let w: Vec<u16> = chemin.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let item: IShellItem2 = SHCreateItemFromParsingName(PCWSTR(w.as_ptr()), None).ok()?;
        let ft = item.GetFileTime(&PKEY_Photo_DateTaken).ok()?;
        let t = (ft.dwHighDateTime as u64) << 32 | ft.dwLowDateTime as u64;
        (t > 0).then_some(t)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lot(noms: &[&str]) -> Lot {
        Lot::nouveau(r"C:\nexistepas-nothing".into(), noms.iter().map(|s| s.to_string()).collect(), vec![0; noms.len()])
    }

    #[test]
    fn motifs() {
        let mut l = lot(&["IMG_001.jpg", "IMG_002.jpg", "notes.txt"]);
        l.champs[MOTIF] = Edition::champ("vacances {nn}");
        assert_eq!(l.apercu().unwrap(), vec!["vacances 01.jpg", "vacances 02.jpg", "vacances 03.txt"]);
        l.champs[MOTIF] = Edition::champ("{nom}");
        l.champs[CHERCHER] = Edition::champ(r"IMG_(\d+)");
        l.champs[REMPLACER] = Edition::champ("photo-$1");
        l.regex = true;
        assert_eq!(l.apercu().unwrap(), vec!["photo-001.jpg", "photo-002.jpg", "notes.txt"]);
        l.champs[CHERCHER] = Edition::champ("(");
        assert!(l.apercu().is_err());
        l.regex = false;
        l.champs[CHERCHER] = Edition::champ("IMG_");
        l.champs[REMPLACER] = Edition::champ("");
        assert_eq!(l.apercu().unwrap(), vec!["001.jpg", "002.jpg", "notes.txt"]);
        // Deux fois le même nom : refusé
        l.champs[MOTIF] = Edition::champ("x");
        l.champs[CHERCHER] = Edition::champ("");
        assert!(l.apercu().is_err());
    }

    #[test]
    fn un_lot_interrompu_remet_les_noms_et_ne_remplace_rien() {
        let d = std::env::temp_dir().join(format!("nothing-lot-reprise-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let journal = d.join("journal");
        std::fs::create_dir_all(d.join("dossier")).unwrap();
        let p = |n: &str| d.join("dossier").join(n).to_string_lossy().into_owned();
        // Arrêt brutal entre les deux temps : `a.txt` et `b.txt` n'existent plus que sous leur nom provisoire
        std::fs::write(p(".nothing-lot-4242-0"), "A").unwrap();
        std::fs::write(p(".nothing-lot-4242-1"), "B").unwrap();
        // `b.txt` a été recréé entre-temps par un autre programme : il ne doit pas être remplacé
        std::fs::write(p("b.txt"), "AUTRE").unwrap();
        let f = noter_lot(&journal, &[(p(".nothing-lot-4242-0"), p("a.txt")), (p(".nothing-lot-4242-1"), p("b.txt"))]).unwrap();
        // Le processus qui a écrit la note tourne encore : rien n'est touché
        assert_eq!(lots_interrompus_dans(&journal, 1, |_, _| true), BilanLots::default());
        assert!(f.exists());
        // Mort : le premier est remis, le second reste sous son nom provisoire
        let entete = std::fs::read_to_string(&f).unwrap().lines().next().unwrap().to_string();
        assert!(entete.starts_with("#processus "), "{entete}");
        let bilan = lots_interrompus_dans(&journal, 1, |_, _| false);
        assert_eq!(bilan, BilanLots { remis: 1, restes: vec![p(".nothing-lot-4242-1")] });
        assert_eq!(std::fs::read_to_string(p("a.txt")).unwrap(), "A");
        assert_eq!(std::fs::read_to_string(p("b.txt")).unwrap(), "AUTRE");
        assert_eq!(std::fs::read_to_string(p(".nothing-lot-4242-1")).unwrap(), "B");
        // La note reste, réduite au seul couple non remis (S1-02), avec son en-tête d'origine
        assert_eq!(std::fs::read_to_string(&f).unwrap(), format!("{entete}\r\n{}\t{}\n", p(".nothing-lot-4242-1"), p("b.txt")));
        assert!(annonce_lots(&bilan).unwrap().contains("REMIS À SON NOM, 1 RESTE SOUS UN NOM PROVISOIRE"));
        // L'autre fichier est parti : plus de provisoire, la note est enfin effacée
        std::fs::remove_file(p("b.txt")).unwrap();
        std::fs::rename(p(".nothing-lot-4242-1"), p("b.txt")).unwrap();
        assert_eq!(lots_interrompus_dans(&journal, 1, |_, _| false), BilanLots::default());
        assert!(!f.exists(), "la note est effacée");
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn un_lot_entierement_remis_efface_sa_note() {
        let d = std::env::temp_dir().join(format!("nothing-lot-tout-remis-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let journal = d.join("journal");
        std::fs::create_dir_all(d.join("dossier")).unwrap();
        let p = |n: &str| d.join("dossier").join(n).to_string_lossy().into_owned();
        std::fs::write(p(".nothing-lot-4243-0"), "A").unwrap();
        std::fs::write(p(".nothing-lot-4243-1"), "B").unwrap();
        let f = noter_lot(&journal, &[(p(".nothing-lot-4243-0"), p("a.txt")), (p(".nothing-lot-4243-1"), p("b.txt"))]).unwrap();
        let bilan = lots_interrompus_dans(&journal, 1, |_, _| false);
        assert_eq!(bilan, BilanLots { remis: 2, restes: vec![] });
        assert_eq!(annonce_lots(&bilan).unwrap(), "RENOMMAGE EN LOT INTERROMPU : 2 ÉLÉMENTS REMIS À SON NOM");
        assert!(!f.exists());
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn un_lot_a_moitie_traite_ne_garde_que_ce_qui_reste() {
        let d = std::env::temp_dir().join(format!("nothing-lot-moitie-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let journal = d.join("journal");
        std::fs::create_dir_all(d.join("dossier")).unwrap();
        let p = |n: &str| d.join("dossier").join(n).to_string_lossy().into_owned();
        // Premier couple déjà traité (provisoire absent), deuxième bloqué, troisième remettable
        std::fs::write(p(".nothing-lot-4244-1"), "B").unwrap();
        std::fs::write(p(".nothing-lot-4244-2"), "C").unwrap();
        std::fs::write(p("b.txt"), "AUTRE").unwrap();
        let f = noter_lot(&journal, &[(p(".nothing-lot-4244-0"), p("a.txt")), (p(".nothing-lot-4244-1"), p("b.txt")), (p(".nothing-lot-4244-2"), p("c.txt"))]).unwrap();
        let entete = std::fs::read_to_string(&f).unwrap().lines().next().unwrap().to_string();
        let bilan = lots_interrompus_dans(&journal, 1, |_, _| false);
        assert_eq!(bilan, BilanLots { remis: 1, restes: vec![p(".nothing-lot-4244-1")] });
        assert_eq!(std::fs::read_to_string(p("c.txt")).unwrap(), "C");
        assert_eq!(std::fs::read_to_string(&f).unwrap(), format!("{entete}\r\n{}\t{}\n", p(".nothing-lot-4244-1"), p("b.txt")));
        // Un lancement de plus : rien de plus à remettre, le couple bloqué reste noté et annoncé
        let encore = lots_interrompus_dans(&journal, 1, |_, _| false);
        assert_eq!(encore, BilanLots { remis: 0, restes: vec![p(".nothing-lot-4244-1")] });
        assert!(annonce_lots(&encore).unwrap().contains("1 ÉLÉMENT RESTE SOUS UN NOM PROVISOIRE"));
        std::fs::remove_dir_all(&d).unwrap();
    }

    /// Dossier de test avec un provisoire `.nothing-lot-<n>-0` à remettre en `a.txt` ; rend (racine, journal, chemin de dossier)
    fn lot_a_remettre(nom: &str, n: u32) -> (std::path::PathBuf, std::path::PathBuf, impl Fn(&str) -> String) {
        let d = std::env::temp_dir().join(format!("nothing-lot-{nom}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("dossier")).unwrap();
        let racine = d.clone();
        let p = move |x: &str| racine.join("dossier").join(x).to_string_lossy().into_owned();
        std::fs::write(p(&format!(".nothing-lot-{n}-0")), "A").unwrap();
        let journal = d.join("journal");
        (d, journal, p)
    }

    /// S1-19 : une note coupée en pleine ligne est journalisée, ses lignes complètes sont reprises, la ligne incomplète écartée
    #[test]
    fn une_note_tronquee_reprend_les_lignes_completes_et_s_efface() {
        let (d, journal, p) = lot_a_remettre("tronquee", 4245);
        std::fs::create_dir_all(&journal).unwrap();
        let f = journal.join(format!("{PREFIXE_JOURNAL}4245-0.txt"));
        // 2e ligne coupée au milieu du nom : sans saut de ligne final, elle ne doit jamais servir de nom
        std::fs::write(&f, format!("#processus 99\r\n{}\t{}\n{}\t{}", p(".nothing-lot-4245-0"), p("a.txt"), p(".nothing-lot-4245-1"), p("b.t"))).unwrap();
        let bilan = lots_interrompus_dans(&journal, 1, |_, _| false);
        assert_eq!(bilan, BilanLots { remis: 1, restes: vec![] });
        assert_eq!(std::fs::read_to_string(p("a.txt")).unwrap(), "A");
        assert!(!f.exists(), "la note coupée est effacée");
        // Note vide : effacée aussi
        std::fs::write(&f, "").unwrap();
        assert_eq!(lots_interrompus_dans(&journal, 1, |_, _| false), BilanLots::default());
        assert!(!f.exists());
        std::fs::remove_dir_all(&d).unwrap();
    }

    /// S1-18 : l'heure de création notée est transmise à `vivant` ; un pid réutilisé (autre heure) laisse reprendre la note
    #[test]
    fn un_pid_reutilise_ne_protege_pas_la_note() {
        let (d, journal, p) = lot_a_remettre("pid", 4246);
        let f = noter_lot(&journal, &[(p(".nothing-lot-4246-0"), p("a.txt"))]).unwrap();
        let notee = crate::operations::creation_notee(&std::fs::read_to_string(&f).unwrap()).expect("heure notée");
        // Même heure : le propriétaire est là
        assert_eq!(lots_interrompus_dans(&journal, 1, |_, c| c == Some(notee)), BilanLots::default());
        assert!(f.exists());
        // Heure différente pour ce pid : repris
        assert_eq!(lots_interrompus_dans(&journal, 1, |_, c| c.is_some_and(|c| c != notee)), BilanLots { remis: 1, restes: vec![] });
        assert!(!f.exists());
        std::fs::remove_dir_all(&d).unwrap();
    }

    /// S1-18 : une note de plus de 7 jours est reprise même si son pid « vit » (ancien format, sans heure de création)
    #[test]
    fn une_note_orpheline_de_plus_de_sept_jours_est_reprise() {
        let (d, journal, p) = lot_a_remettre("vieille", 4247);
        std::fs::create_dir_all(&journal).unwrap();
        let f = journal.join(format!("{PREFIXE_JOURNAL}4247-0.txt"));
        std::fs::write(&f, format!("{}\t{}\n", p(".nothing-lot-4247-0"), p("a.txt"))).unwrap();
        assert_eq!(lots_interrompus_dans(&journal, 1, |_, _| true), BilanLots::default(), "récente et pid vivant : intacte");
        let vieux = std::time::SystemTime::now() - crate::operations::AGE_ORPHELIN_MAX - std::time::Duration::from_secs(3600);
        std::fs::OpenOptions::new().write(true).open(&f).unwrap().set_modified(vieux).unwrap();
        assert_eq!(lots_interrompus_dans(&journal, 1, |_, _| true), BilanLots { remis: 1, restes: vec![] });
        assert!(!f.exists());
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn echange() {
        let d = std::env::temp_dir().join(format!("nothing-lot-test-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("a.txt"), "A").unwrap();
        std::fs::write(d.join("b.txt"), "B").unwrap();
        let ds = d.to_string_lossy().into_owned();
        renommer(&ds, &[("a.txt".into(), "b.txt".into()), ("b.txt".into(), "a.txt".into())]).unwrap();
        assert_eq!(std::fs::read_to_string(d.join("a.txt")).unwrap(), "B");
        assert_eq!(std::fs::read_to_string(d.join("b.txt")).unwrap(), "A");
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn echec_partiel_rend_ce_qui_a_ete_renomme() {
        let d = std::env::temp_dir().join(format!("nothing-lot-partiel-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("plein")).unwrap();
        std::fs::write(d.join("plein").join("x"), "x").unwrap();
        std::fs::write(d.join("a.txt"), "A").unwrap();
        std::fs::write(d.join("b.txt"), "B").unwrap();
        let ds = d.to_string_lossy().into_owned();
        // Le second nom final est un dossier non vide : cette rename échoue en seconde phase, la première réussit
        let (faits, erreur) = renommer_en_detail(&ds, &[("a.txt".into(), "c.txt".into()), ("b.txt".into(), "plein".into())]);
        assert_eq!(faits, vec![("a.txt".to_string(), "c.txt".to_string())]);
        assert!(erreur.is_some());
        assert_eq!(std::fs::read_to_string(d.join("c.txt")).unwrap(), "A");
        assert_eq!(std::fs::read_to_string(d.join("b.txt")).unwrap(), "B", "l'ancien nom est remis");
        std::fs::remove_dir_all(&d).unwrap();
    }
}
