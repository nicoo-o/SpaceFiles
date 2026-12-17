// Historique de l'espace libre (S2 de docs/PLAN-SANTE-PC.md) : format du fichier `espace-historique.bin` et calculs
// (rotation, trous, baisse récente, tendance, repères de nettoyage). Tout est PUR et testé sans disque réel ; seules
// `lire` et `relever` touchent un fichier, à un chemin donné par l'appelant. Le relevé (Win32, résident) est dans
// `releve.rs`, le dessin dans `rendu/sante.rs`.
//
// Format (petit boutien) : « SFEH », version u16, nombre de volumes u16 ; par volume GUID (16 octets), lettre (u8),
// réserve (u8), nombre de relevés u16, total en Mio u32, dernier relevé u32 ; puis les relevés (heure UTC en secondes
// u32, libre en Mio u32), strictement croissants ; enfin une somme FNV-1a de tout ce qui précède. Au pire 86 552 octets.

use std::io::Read;
use std::path::Path;
use std::sync::atomic::{AtomicU8, Ordering};

use crate::journal::{ecrire as tracer, Niveau};

pub const FICHIER: &str = "espace-historique.bin";
const MARQUE: &[u8; 4] = b"SFEH";
const VERSION: u16 = 1;
/// Volumes gardés au plus : le moins récemment vu cède sa place
pub const MAX_VOLUMES: usize = 5;
pub const HEURE_S: u32 = 3600;
pub const JOUR_S: u32 = 86_400;
/// Durée gardée par volume
const GARDE_S: u32 = 90 * JOUR_S;
/// Un relevé par heure pendant 90 jours
pub const MAX_RELEVES: usize = 90 * 24;
const ENTETE: usize = 8;
const ENTETE_VOLUME: usize = 28;
/// Taille du fichier au pire cas : aucune lecture ni allocation ne dépasse cette borne
pub const TAILLE_MAX: usize = ENTETE + MAX_VOLUMES * (ENTETE_VOLUME + MAX_RELEVES * 8) + 4;
/// Au-delà de cet écart entre deux relevés, il en manque un : c'est un trou, la courbe s'interrompt
pub const TROU_S: u32 = HEURE_S + HEURE_S / 2;
/// Périodes de la courbe, en jours
pub const PERIODES: [u32; 3] = [7, 30, 90];

pub type Guid = [u8; 16];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Releve {
    /// Heure UTC (secondes depuis 1970)
    pub t: u32,
    /// Espace libre (Mio)
    pub libre: u32,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Volume {
    /// Identité du volume : jamais la lettre, qui change d'un branchement à l'autre
    pub guid: Guid,
    /// Dernière lettre vue (affichage seulement)
    pub lettre: char,
    pub total: u32,
    /// Heure du dernier relevé pris (sert à choisir le volume qui part)
    pub vu: u32,
    pub releves: Vec<Releve>,
}

#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Historique {
    pub volumes: Vec<Volume>,
}

/// Une mesure d'un disque fixe, en octets
#[derive(Clone, Copy, Debug)]
pub struct Mesure {
    pub guid: Guid,
    pub lettre: char,
    pub libre: u64,
    pub total: u64,
}

#[derive(PartialEq, Eq, Debug)]
pub enum Lecture {
    Absent,
    Ok(Historique),
    /// Tronqué, abîmé ou étranger : remplacé au prochain relevé
    Illisible,
    /// Écrit par une version plus récente : jamais réécrit
    PlusRecent,
    /// Erreur d'entrée-sortie (partage, droits) : on ne touche à rien
    Inaccessible,
}

/// Seuls les disques fixes (`DRIVE_FIXED` = 3) sont relevés : aucune poignée sur une clé, un CD ou un partage
pub fn releve_permis(type_lecteur: u32) -> bool {
    type_lecteur == 3
}

/// Les 32 chiffres hexadécimaux de « \\?\Volume{xxxxxxxx-xxxx-xxxx-xxxx-xxxxxxxxxxxx}\ »
pub fn guid_depuis_nom(nom: &str) -> Option<Guid> {
    let interieur = nom.split_once('{')?.1.split_once('}')?.0;
    let mut chiffres = interieur.chars().filter(|&c| c != '-').map(|c| c.to_digit(16));
    let mut g = [0u8; 16];
    for o in &mut g {
        *o = (chiffres.next()?? * 16 + chiffres.next()??) as u8;
    }
    chiffres.next().is_none().then_some(g)
}

fn somme(o: &[u8]) -> u32 {
    o.iter().fold(0x811c_9dc5u32, |s, &b| (s ^ b as u32).wrapping_mul(0x0100_0193))
}

pub fn encoder(h: &Historique) -> Vec<u8> {
    let mut o = Vec::with_capacity(ENTETE + 4 + h.volumes.iter().map(|v| ENTETE_VOLUME + v.releves.len() * 8).sum::<usize>());
    o.extend_from_slice(MARQUE);
    o.extend_from_slice(&VERSION.to_le_bytes());
    o.extend_from_slice(&(h.volumes.len() as u16).to_le_bytes());
    for v in &h.volumes {
        o.extend_from_slice(&v.guid);
        o.extend_from_slice(&[v.lettre as u8, 0]);
        o.extend_from_slice(&(v.releves.len() as u16).to_le_bytes());
        o.extend_from_slice(&v.total.to_le_bytes());
        o.extend_from_slice(&v.vu.to_le_bytes());
        for r in &v.releves {
            o.extend_from_slice(&r.t.to_le_bytes());
            o.extend_from_slice(&r.libre.to_le_bytes());
        }
    }
    let s = somme(&o);
    o.extend_from_slice(&s.to_le_bytes());
    o
}

/// Prend `n` octets en tête : `None` si le fichier ment sur sa longueur
fn prendre<'a>(o: &mut &'a [u8], n: usize) -> Option<&'a [u8]> {
    let (tete, reste) = (o.get(..n)?, o.get(n..)?);
    *o = reste;
    Some(tete)
}

fn u16_de(o: &mut &[u8]) -> Option<u16> {
    Some(u16::from_le_bytes(prendre(o, 2)?.try_into().ok()?))
}

fn u32_de(o: &mut &[u8]) -> Option<u32> {
    Some(u32::from_le_bytes(prendre(o, 4)?.try_into().ok()?))
}

fn decoder_corps(mut o: &[u8]) -> Option<Historique> {
    let n = u16_de(&mut o)? as usize;
    if n > MAX_VOLUMES {
        return None;
    }
    let mut h = Historique::default();
    for _ in 0..n {
        let guid: Guid = prendre(&mut o, 16)?.try_into().ok()?;
        let lettre = prendre(&mut o, 2)?[0];
        let k = u16_de(&mut o)? as usize;
        let (total, vu) = (u32_de(&mut o)?, u32_de(&mut o)?);
        if !lettre.is_ascii_uppercase() || k > MAX_RELEVES || h.volumes.iter().any(|v| v.guid == guid) {
            return None;
        }
        // Les octets sont pris avant toute allocation : un nombre mensonger n'en provoque aucune
        let corps = prendre(&mut o, k * 8)?;
        let mut releves = Vec::with_capacity(k);
        for bloc in corps.as_chunks::<8>().0 {
            let mut bloc: &[u8] = bloc;
            let r = Releve { t: u32_de(&mut bloc)?, libre: u32_de(&mut bloc)? };
            if r.libre > total || releves.last().is_some_and(|p: &Releve| p.t >= r.t) {
                return None;
            }
            releves.push(r);
        }
        h.volumes.push(Volume { guid, lettre: lettre as char, total, vu, releves });
    }
    o.is_empty().then_some(h)
}

/// Lit des octets. La version est regardée AVANT tout le reste : un format plus récent peut changer longueur et somme.
pub fn decoder(o: &[u8]) -> Lecture {
    if o.len() >= 6 && &o[..4] == MARQUE && u16::from_le_bytes([o[4], o[5]]) > VERSION {
        return Lecture::PlusRecent;
    }
    if o.len() < ENTETE + 4 || o.len() > TAILLE_MAX || &o[..4] != MARQUE || o[4..6] != VERSION.to_le_bytes() {
        return Lecture::Illisible;
    }
    let (corps, fin) = o.split_at(o.len() - 4);
    if somme(corps).to_le_bytes() != fin {
        return Lecture::Illisible;
    }
    decoder_corps(&corps[6..]).map_or(Lecture::Illisible, Lecture::Ok)
}

/// Lit le fichier sans jamais charger plus que la borne, quelle que soit sa taille
pub fn lire(chemin: &Path) -> Lecture {
    let mut f = match std::fs::File::open(chemin) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Lecture::Absent,
        Err(_) => return Lecture::Inaccessible,
    };
    // Un octet de plus que la borne suffit à reconnaître un fichier démesuré (et à lire sa version) sans le charger
    let Ok(taille) = f.metadata().map(|m| m.len().min(TAILLE_MAX as u64 + 1)) else { return Lecture::Inaccessible };
    let mut o = vec![0; taille as usize];
    if f.read_exact(&mut o).is_err() {
        return Lecture::Inaccessible;
    }
    decoder(&o)
}

fn mio(octets: u64) -> u32 {
    (octets >> 20).min(u32::MAX as u64) as u32
}

/// Ajoute les mesures prises à `maintenant`. Un volume n'est relevé que si aucun de ses relevés n'est à moins
/// d'`espacement` secondes (une heure en usage normal) : pas de doublon, même si l'horloge a reculé puis revient.
/// À l'écriture d'un volume, ses relevés datés au-delà de `maintenant + TROU_S` (horloge avancée puis corrigée) sont
/// écartés ; sauf si son historique est plein : un relevé plus ancien que le dernier est alors ignoré. Rend vrai si changé.
pub fn enregistrer(h: &mut Historique, mesures: &[Mesure], maintenant: u32, espacement: u32) -> bool {
    let mut change = false;
    let presents: Vec<Guid> = mesures.iter().map(|m| m.guid).collect();
    // Les volumes déjà connus d'abord : leur `vu` est à jour avant qu'un nouveau venu ne cherche qui évincer.
    // Deux passes plutôt qu'un tri : le tri stable instancié pour cette seule ligne pesait 10 Ko dans l'exe
    for (connus, m) in [true, false].into_iter().flat_map(|c| mesures.iter().map(move |m| (c, m))) {
        let k = h.volumes.iter().position(|v| v.guid == m.guid);
        if m.total == 0 || k.is_some() != connus {
            continue;
        }
        let k = match k {
            Some(k) => k,
            None => {
                if h.volumes.len() >= MAX_VOLUMES {
                    // Le moins récemment vu parmi les ABSENTS : plus de cinq disques fixes branchés ne doivent pas
                    // s'évincer à tour de rôle et perdre chaque fois leur historique
                    let Some(k) = (0..h.volumes.len()).filter(|&k| !presents.contains(&h.volumes[k].guid)).min_by_key(|&k| h.volumes[k].vu) else { continue };
                    h.volumes.remove(k);
                }
                h.volumes.push(Volume { guid: m.guid, lettre: m.lettre, total: 0, vu: 0, releves: Vec::new() });
                h.volumes.len() - 1
            }
        };
        let v = &mut h.volumes[k];
        if v.releves.iter().any(|r| r.t.abs_diff(maintenant) < espacement.max(1)) {
            continue;
        }
        // Horloge reculée sur un historique plein : ce relevé ne fait tomber aucun relevé plus récent, il est ignoré
        if v.releves.len() >= MAX_RELEVES && v.releves.last().is_some_and(|r| r.t > maintenant) {
            continue;
        }
        // Les relevés « du futur » ne ressortiront pas plus tard comme des mesures, ni ne bloqueront une vraie heure
        v.releves.retain(|r| r.t <= maintenant.saturating_add(TROU_S) && r.t >= maintenant.saturating_sub(GARDE_S));
        let total = mio(m.total);
        (v.lettre, v.total, v.vu) = (m.lettre, total, maintenant);
        // Un volume rétréci laisserait d'anciens « libres » plus grands que le total : bornés, sinon le fichier serait refusé
        for r in &mut v.releves {
            r.libre = r.libre.min(total);
        }
        let i = v.releves.partition_point(|r| r.t < maintenant);
        v.releves.insert(i, Releve { t: maintenant, libre: mio(m.libre).min(total) });
        // Un seul en trop au plus, et le nouveau est alors le dernier (voir plus haut) : le plus ancien part
        if v.releves.len() > MAX_RELEVES {
            v.releves.remove(0);
        }
        change = true;
    }
    change
}

/// Secondes avant le prochain relevé utile : une heure après le plus ancien des derniers relevés des volumes présents
pub fn echeance(h: &Historique, mesures: &[Mesure], maintenant: u32) -> u32 {
    mesures
        .iter()
        .filter_map(|m| h.volumes.iter().find(|v| v.guid == m.guid))
        .filter_map(|v| v.releves.iter().find(|r| r.t.abs_diff(maintenant) < HEURE_S))
        .map(|r| (r.t.saturating_add(HEURE_S)).saturating_sub(maintenant))
        .min()
        .unwrap_or(HEURE_S)
        .clamp(60, HEURE_S)
}

/// Un état anormal (non nul) n'est écrit au journal qu'à son apparition, pas à chaque relevé
fn a_signaler(dernier: &AtomicU8, etat: u8) -> bool {
    dernier.swap(etat, Ordering::Relaxed) != etat && etat != 0
}

/// Lit, ajoute, réécrit (par `atomique`) ; rend le délai avant le prochain relevé. Rien n'est gardé après le retour.
pub fn relever(chemin: &Path, mesures: &[Mesure], maintenant: u32, espacement: u32) -> u32 {
    static ETAT: AtomicU8 = AtomicU8::new(0);
    let (lu, etat) = match lire(chemin) {
        Lecture::Ok(h) => (Some(h), 0),
        Lecture::Absent => (Some(Historique::default()), 0),
        Lecture::Illisible => {
            tracer(Niveau::Avert, "historique", "historique de l'espace libre illisible : il est remplacé par un neuf");
            (Some(Historique::default()), 0)
        }
        Lecture::PlusRecent => (None, 1),
        Lecture::Inaccessible => (None, 2),
    };
    if a_signaler(&ETAT, etat) {
        let texte = if etat == 1 { "historique écrit par une version plus récente : il n'est pas réécrit" } else { "historique de l'espace libre inaccessible : relevé abandonné, vérifier les droits" };
        tracer(Niveau::Avert, "historique", texte);
    }
    let Some(mut h) = lu else { return HEURE_S };
    if enregistrer(&mut h, mesures, maintenant, espacement) {
        crate::atomique::ecrire_journalise(chemin, &encoder(&h), "historique");
    }
    echeance(&h, mesures, maintenant)
}

// ───────────────────────── Calculs d'affichage ─────────────────────────

/// Relevés de la fenêtre `[fin - jours, fin]` : rien de ce qui est après `fin` (donc rien « dans le futur »)
pub fn fenetre(r: &[Releve], fin: u32, jours: u32) -> &[Releve] {
    let a = r.partition_point(|x| x.t < fin.saturating_sub(jours * JOUR_S));
    let b = r.partition_point(|x| x.t <= fin);
    &r[a..b.max(a)]
}

/// Bornes verticales (Mio) de la courbe : minimum et maximum de la fenêtre avec une marge, au moins 1 Gio d'écart pour
/// qu'un bruit de quelques mégaoctets ne dessine pas une falaise
pub fn echelle(r: &[Releve]) -> (u32, u32) {
    let bas = r.iter().map(|x| x.libre).min().unwrap_or(0);
    let haut = r.iter().map(|x| x.libre).max().unwrap_or(0);
    let marge = ((haut - bas) / 10).max(1024u32.saturating_sub(haut - bas) / 2);
    (bas.saturating_sub(marge), haut.saturating_add(marge))
}

/// La courbe en segments de points normalisés (0 à 1, y = 0 en bas). Un trou coupe : rien n'est interpolé.
pub fn trace(r: &[Releve], fin: u32, jours: u32, (bas, haut): (u32, u32)) -> Vec<Vec<(f32, f32)>> {
    let duree = (jours * JOUR_S) as f32;
    let debut = fin.saturating_sub(jours * JOUR_S);
    let mut segments: Vec<Vec<(f32, f32)>> = Vec::new();
    let mut precedent = None;
    for x in fenetre(r, fin, jours) {
        let p = ((x.t - debut) as f32 / duree, x.libre.saturating_sub(bas) as f32 / (haut - bas).max(1) as f32);
        match segments.last_mut() {
            Some(s) if precedent.is_some_and(|t| x.t - t <= TROU_S) => s.push(p),
            _ => segments.push(vec![p]),
        }
        precedent = Some(x.t);
    }
    segments
}

/// Part (%) de la période que ne couvre aucun relevé. Un relevé couvre jusqu'au suivant s'il n'y a pas de trou, sinon une heure.
pub fn sans_releve(r: &[Releve], fin: u32, jours: u32) -> u32 {
    let f = fenetre(r, fin, jours);
    let couvert: u64 = f
        .iter()
        .enumerate()
        .map(|(i, x)| match f.get(i + 1) {
            Some(s) if s.t - x.t <= TROU_S => (s.t - x.t) as u64,
            _ => (fin - x.t).min(HEURE_S) as u64,
        })
        .sum();
    let duree = (jours * JOUR_S) as u64;
    (((duree - couvert.min(duree)) * 100 + duree / 2) / duree) as u32
}

/// Le dernier relevé, seulement s'il a moins de deux jours : une annonce sur des chiffres périmés serait fausse
fn dernier_recent(r: &[Releve], maintenant: u32) -> Option<Releve> {
    let d = *r[..r.partition_point(|x| x.t <= maintenant)].last()?;
    (maintenant - d.t <= 2 * JOUR_S).then_some(d)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Baisse {
    pub mio: u32,
    pub jours: u32,
}

/// Idée A : la baisse entre DEUX relevés réels, le dernier et celui qui est le plus près de trois jours avant (entre un et
/// sept jours). Rien sous 1 Gio, rien si la place n'a pas baissé, rien sans ces deux relevés.
pub fn baisse(r: &[Releve], maintenant: u32) -> Option<Baisse> {
    let d = dernier_recent(r, maintenant)?;
    let avant = r.iter().filter(|x| x.t < d.t && (JOUR_S..=7 * JOUR_S).contains(&(d.t - x.t))).min_by_key(|x| (d.t - x.t).abs_diff(3 * JOUR_S))?;
    let perte = avant.libre.checked_sub(d.libre).filter(|&p| p >= 1024)?;
    Some(Baisse { mio: perte, jours: (d.t - avant.t + JOUR_S / 2) / JOUR_S })
}

pub fn texte_baisse(b: &Baisse) -> String {
    let jours = if b.jours > 1 { "JOURS" } else { "JOUR" };
    format!("−{} EN {} {jours}", crate::systeme::taille((b.mio as u64) << 20), b.jours)
}

/// Idée B : droite de tendance (moindres carrés) sur les trente derniers jours. Rend le nombre de jours avant que la place
/// soit épuisée. Rien sous sept jours couverts par des relevés (sept jours distincts sur au moins sept jours d'écart),
/// rien si la pente ne baisse pas, rien au-delà de 365 jours.
pub fn prevision(r: &[Releve], maintenant: u32) -> Option<u32> {
    let d = dernier_recent(r, maintenant)?;
    let f = fenetre(r, maintenant, 30);
    let premier = f.first()?;
    let mut jours_vus = 0;
    let mut precedent = None;
    for x in f {
        if precedent != Some(x.t / JOUR_S) {
            jours_vus += 1;
            precedent = Some(x.t / JOUR_S);
        }
    }
    if jours_vus < 7 || d.t - premier.t < 7 * JOUR_S {
        return None;
    }
    let n = f.len() as f64;
    let (mut sx, mut sy) = (0.0f64, 0.0f64);
    for x in f {
        sx += (x.t - premier.t) as f64 / JOUR_S as f64;
        sy += x.libre as f64;
    }
    let (mx, my) = (sx / n, sy / n);
    let (mut sxy, mut sxx) = (0.0f64, 0.0f64);
    for x in f {
        let dx = (x.t - premier.t) as f64 / JOUR_S as f64 - mx;
        sxy += dx * (x.libre as f64 - my);
        sxx += dx * dx;
    }
    let pente = sxy / sxx;
    // `is_nan` à part : une pente incalculable ne doit pas donner de prévision
    if pente.is_nan() || pente >= 0.0 {
        return None;
    }
    let reste = d.libre as f64 / -pente;
    (reste <= 365.0).then(|| (reste.round() as u32).max(1))
}

/// « AAAA-MM-JJ HH:MM » (heure locale du journal) en heure UTC ; `decalage` : local moins UTC, en secondes
pub fn epoch_local(quand: &str, decalage: i64) -> Option<u32> {
    let (a, m, j, hh, mm) = crate::journal_historique::analyser_date(quand)?;
    u32::try_from(secondes(a, m, j, hh, mm) - decalage).ok()
}

/// Secondes depuis 1970 d'une date et d'une heure, sans fuseau
pub fn secondes(a: i64, m: i64, j: i64, hh: i64, mm: i64) -> i64 {
    (crate::journal_historique::jours(a, m, j) - crate::journal_historique::jours(1970, 1, 1)) * JOUR_S as i64 + hh * 3600 + mm * 60
}

/// Heures des nettoyages du journal (pages NETTOYAGE et AUTOMATIQUE : leur libellé commence par « Nettoyage »)
pub fn nettoyages(entrees: &[crate::journal_historique::Entree], decalage: i64) -> Vec<u32> {
    entrees.iter().filter(|e| e.libelle.starts_with("Nettoyage")).filter_map(|e| epoch_local(&e.quand, decalage)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Un instant de référence (02/12/2026 vers midi UTC)
    const T: u32 = 1_796_212_800;
    const GIO: u64 = 1 << 30;

    fn guid(n: u8) -> Guid {
        [n; 16]
    }

    fn mesure(n: u8, libre_gio: u64) -> Mesure {
        Mesure { guid: guid(n), lettre: 'C', libre: libre_gio * GIO, total: 500 * GIO }
    }

    /// `n` relevés horaires finissant à `fin`, libre en Mio donné par le rang
    fn serie(fin: u32, n: u32, libre: impl Fn(u32) -> u32) -> Vec<Releve> {
        (0..n).map(|i| Releve { t: fin - (n - 1 - i) * HEURE_S, libre: libre(i) }).collect()
    }

    fn dossier(nom: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("sf-histo-{nom}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn seul_un_disque_fixe_est_releve() {
        for t in [0, 1, 2, 4, 5, 6] {
            assert!(!releve_permis(t), "type {t} : amovible, réseau, CD, RAM ou inconnu");
        }
        assert!(releve_permis(3));
    }

    #[test]
    fn guid_du_nom_de_volume() {
        let g = guid_depuis_nom(r"\\?\Volume{01234567-89ab-cdef-0123-456789ABCDEF}\").unwrap();
        assert_eq!(&g[..4], &[0x01, 0x23, 0x45, 0x67]);
        assert_eq!(g[15], 0xef);
        for faux in ["C:\\", "Volume{12}", r"\\?\Volume{zz234567-89ab-cdef-0123-456789abcdef}\", r"\\?\Volume{01234567-89ab-cdef-0123-456789abcdef00}\"] {
            assert_eq!(guid_depuis_nom(faux), None, "{faux}");
        }
    }

    #[test]
    fn aller_retour_du_format() {
        let mut h = Historique::default();
        assert!(enregistrer(&mut h, &[mesure(1, 100), mesure(2, 50)], T, HEURE_S));
        assert!(enregistrer(&mut h, &[mesure(1, 99)], T + HEURE_S, HEURE_S));
        assert_eq!(decoder(&encoder(&h)), Lecture::Ok(h.clone()));
        assert_eq!(decoder(&encoder(&Historique::default())), Lecture::Ok(Historique::default()));
        assert_eq!(h.volumes[0].releves[1], Releve { t: T + HEURE_S, libre: 99 * 1024 });
    }

    #[test]
    fn un_seul_releve_par_heure() {
        let mut h = Historique::default();
        assert!(enregistrer(&mut h, &[mesure(1, 100)], T, HEURE_S));
        assert!(!enregistrer(&mut h, &[mesure(1, 90)], T, HEURE_S));
        assert!(!enregistrer(&mut h, &[mesure(1, 90)], T + HEURE_S - 1, HEURE_S));
        assert!(enregistrer(&mut h, &[mesure(1, 90)], T + HEURE_S, HEURE_S));
        assert_eq!(h.volumes[0].releves.len(), 2);
        assert_eq!(echeance(&h, &[mesure(1, 90)], T + HEURE_S + 600), HEURE_S - 600);
        assert_eq!(echeance(&h, &[mesure(1, 90)], T + 2 * HEURE_S - 1), 60, "jamais une minuterie de rafale");
        assert_eq!(echeance(&h, &[], T), HEURE_S);
    }

    #[test]
    fn horloge_reculee_ou_avancee_ni_doublon_ni_futur() {
        let mut h = Historique::default();
        enregistrer(&mut h, &[mesure(1, 100)], T, HEURE_S);
        // Recul de dix jours : un relevé à la nouvelle heure ; celui « du futur » est écarté à cette écriture
        assert!(enregistrer(&mut h, &[mesure(1, 90)], T - 10 * JOUR_S, HEURE_S));
        let heures = |h: &Historique| h.volumes[0].releves.iter().map(|r| r.t).collect::<Vec<_>>();
        assert_eq!(heures(&h), vec![T - 10 * JOUR_S]);
        // L'horloge revient : la vraie heure est relevée
        assert!(enregistrer(&mut h, &[mesure(1, 80)], T + 60, HEURE_S));
        assert_eq!(decoder(&encoder(&h)), Lecture::Ok(h.clone()));
        // Avance d'un an puis retour : le relevé lointain ne bloque pas les suivants et ne reste pas
        enregistrer(&mut h, &[mesure(1, 70)], T + 365 * JOUR_S, HEURE_S);
        assert!(enregistrer(&mut h, &[mesure(1, 60)], T + 2 * HEURE_S, HEURE_S));
        assert_eq!(heures(&h), vec![T + 2 * HEURE_S]);
        // Petite correction d'horloge (moins de TROU_S) : le relevé à peine en avance est gardé
        assert!(enregistrer(&mut h, &[mesure(1, 50)], T + HEURE_S - 60, HEURE_S));
        assert_eq!(heures(&h), vec![T + HEURE_S - 60, T + 2 * HEURE_S]);
        assert_eq!(baisse(&[Releve { t: T + JOUR_S, libre: 1 }], T), None);
        // Bornes extrêmes : aucune panique
        for t in [0, 1, u32::MAX - 1, u32::MAX] {
            enregistrer(&mut h, &[mesure(1, 1)], t, HEURE_S);
            let r = &h.volumes[0].releves;
            let _ = (trace(r, t, 90, echelle(r)), sans_releve(r, t, 90), baisse(r, t), prevision(r, t), echeance(&h, &[mesure(1, 1)], t));
        }
    }

    #[test]
    fn rotation_a_90_jours() {
        let mut h = Historique::default();
        for i in 0..100 * 24 {
            enregistrer(&mut h, &[mesure(1, 100)], T + i * HEURE_S, HEURE_S);
        }
        let r = &h.volumes[0].releves;
        assert_eq!(r.len(), MAX_RELEVES);
        let dernier = T + (100 * 24 - 1) * HEURE_S;
        assert_eq!(r.last().unwrap().t, dernier);
        assert!(dernier - r[0].t < GARDE_S);
        // Après une longue absence, tout ce qui a plus de 90 jours part d'un coup
        enregistrer(&mut h, &[mesure(1, 100)], dernier + 200 * JOUR_S, HEURE_S);
        assert_eq!(h.volumes[0].releves.len(), 1);
    }

    #[test]
    fn cinq_volumes_le_moins_recemment_vu_part() {
        let mut h = Historique::default();
        for n in 1..=5 {
            enregistrer(&mut h, &[mesure(n, 10)], T + n as u32 * HEURE_S, HEURE_S);
        }
        enregistrer(&mut h, &[mesure(6, 10)], T + 10 * HEURE_S, HEURE_S);
        assert_eq!(h.volumes.len(), MAX_VOLUMES);
        assert!(!h.volumes.iter().any(|v| v.guid == guid(1)), "le plus ancien est parti");
        // Six disques fixes branchés ensemble : les cinq connus gardent leur historique, le sixième attend
        let mut six: Vec<Mesure> = (2..=7).map(|n| mesure(n, 10)).collect();
        six.rotate_left(5);
        enregistrer(&mut h, &six, T + 20 * HEURE_S, HEURE_S);
        assert!((2..=6).all(|n| h.volumes.iter().any(|v| v.guid == guid(n) && v.releves.len() >= 2)));
    }

    #[test]
    fn taille_maximale_sous_100_ko() {
        let h = Historique {
            volumes: (1..=MAX_VOLUMES as u8).map(|n| Volume { guid: guid(n), lettre: 'C', total: u32::MAX, vu: T, releves: serie(T, MAX_RELEVES as u32, |i| i) }).collect(),
        };
        let o = encoder(&h);
        assert_eq!(o.len(), TAILLE_MAX);
        assert!(o.len() < 100_000, "{} o", o.len());
        assert_eq!(decoder(&o), Lecture::Ok(h));
    }

    /// Refait la somme après une retouche : le contrôle qui refuse doit être celui des longueurs, pas la somme seule
    fn resommer(mut o: Vec<u8>) -> Vec<u8> {
        let n = o.len() - 4;
        let s = somme(&o[..n]).to_le_bytes();
        o[n..].copy_from_slice(&s);
        o
    }

    #[test]
    fn fichier_tronque_aleatoire_ou_menteur() {
        let mut h = Historique::default();
        enregistrer(&mut h, &[mesure(1, 100)], T, HEURE_S);
        enregistrer(&mut h, &[mesure(1, 90)], T + HEURE_S, HEURE_S);
        let bon = encoder(&h);
        for n in 0..bon.len() {
            assert_eq!(decoder(&bon[..n]), Lecture::Illisible, "tronqué à {n}");
        }
        let mut graine = 12345u32;
        for n in 0..300 {
            let mut o: Vec<u8> = (0..n).map(|_| { graine = graine.wrapping_mul(1_103_515_245).wrapping_add(12345); (graine >> 16) as u8 }).collect();
            assert_eq!(decoder(&o), Lecture::Illisible);
            // Même avec la marque, la version et une somme juste devant du bruit
            if n >= ENTETE + 4 {
                o[..4].copy_from_slice(MARQUE);
                o[4..6].copy_from_slice(&VERSION.to_le_bytes());
                assert!(matches!(decoder(&resommer(o)), Lecture::Illisible | Lecture::Ok(_)));
            }
        }
        // Un octet retourné n'importe où est refusé (sauf une version qui paraît plus récente)
        for i in 0..bon.len() {
            let mut o = bon.clone();
            o[i] ^= 0xff;
            assert!(matches!(decoder(&o), Lecture::Illisible | Lecture::PlusRecent), "octet {i}");
        }
        // Longueurs mensongères : nombre de volumes, nombre de relevés
        for (pos, v) in [(6, u16::MAX), (6, 5), (6, 0), (ENTETE + 18, u16::MAX), (ENTETE + 18, MAX_RELEVES as u16), (ENTETE + 18, 1)] {
            let mut o = bon.clone();
            o[pos..pos + 2].copy_from_slice(&v.to_le_bytes());
            assert_eq!(decoder(&resommer(o)), Lecture::Illisible, "position {pos}, valeur {v}");
        }
        assert_eq!(decoder(&vec![0; TAILLE_MAX + 1]), Lecture::Illisible);
    }

    #[test]
    fn historique_plein_et_horloge_reculee_rien_ne_tombe() {
        let mut h = Historique { volumes: vec![Volume { guid: guid(1), lettre: 'C', total: 500 * 1024, vu: T, releves: serie(T, MAX_RELEVES as u32, |_| 1024) }] };
        let avant = h.clone();
        for recul in [2 * HEURE_S, 10 * JOUR_S, 200 * JOUR_S] {
            assert!(!enregistrer(&mut h, &[mesure(1, 1)], T - recul - 1800, HEURE_S), "{recul}");
            assert_eq!(h, avant);
        }
        // À l'heure suivante, le plus ancien cède sa place comme d'habitude
        assert!(enregistrer(&mut h, &[mesure(1, 1)], T + HEURE_S, HEURE_S));
        let r = &h.volumes[0].releves;
        assert_eq!((r.len(), r[r.len() - 1].t, r[0].t), (MAX_RELEVES, T + HEURE_S, avant.volumes[0].releves[1].t));
    }

    #[test]
    fn etat_anormal_signale_au_changement_seulement() {
        let e = AtomicU8::new(0);
        assert_eq!([0, 1, 1, 2, 2, 0, 0, 2].map(|x| a_signaler(&e, x)), [false, true, false, true, false, false, false, true]);
    }

    #[test]
    fn illisible_remplace_version_future_intacte() {
        let d = dossier("fichier");
        let c = d.join(FICHIER);
        assert_eq!(lire(&c), Lecture::Absent);
        std::fs::write(&c, b"n'importe quoi").unwrap();
        assert_eq!(lire(&c), Lecture::Illisible);
        assert_eq!(relever(&c, &[mesure(1, 100)], T, HEURE_S), HEURE_S);
        assert!(matches!(lire(&c), Lecture::Ok(h) if h.volumes.len() == 1), "remplacé au relevé");
        // Un second relevé trop tôt ne réécrit pas
        let avant = std::fs::read(&c).unwrap();
        assert_eq!(relever(&c, &[mesure(1, 1)], T + 100, HEURE_S), HEURE_S - 100);
        assert_eq!(std::fs::read(&c).unwrap(), avant);
        // Version future, même énorme et sans somme : jamais touchée
        let mut futur = MARQUE.to_vec();
        futur.extend_from_slice(&2u16.to_le_bytes());
        futur.resize(TAILLE_MAX * 2, 7);
        std::fs::write(&c, &futur).unwrap();
        assert_eq!(lire(&c), Lecture::PlusRecent);
        relever(&c, &[mesure(1, 100)], T + JOUR_S, HEURE_S);
        assert_eq!(std::fs::read(&c).unwrap(), futur);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn un_trou_coupe_la_courbe() {
        let mut r = serie(T - 2 * JOUR_S, 24, |_| 5000);
        r.extend(serie(T, 12, |_| 4000));
        let t = trace(&r, T, 7, echelle(&r));
        assert_eq!(t.len(), 2, "aucun point inventé dans le trou");
        assert_eq!((t[0].len(), t[1].len()), (24, 12));
        assert!(t.iter().flatten().all(|&(x, y)| (0.0..=1.0).contains(&x) && (0.0..=1.0).contains(&y)));
        // Un seul relevé manqué suffit
        let mut s = serie(T, 5, |_| 1);
        s.remove(2);
        assert_eq!(trace(&s, T, 7, (0, 2)).len(), 2);
        assert_eq!(trace(&serie(T, 48, |_| 1), T, 7, (0, 2)).len(), 1);
    }

    #[test]
    fn part_sans_releve() {
        assert_eq!(sans_releve(&[], T, 7), 100);
        assert_eq!(sans_releve(&serie(T, 7 * 24 + 1, |_| 1), T, 7), 0);
        assert_eq!(sans_releve(&serie(T, 7 * 12 + 1, |_| 1), T, 7), 50);
    }

    #[test]
    fn echelle_au_moins_un_gio() {
        let (bas, haut) = echelle(&serie(T, 3, |_| 100_000));
        assert!(haut - bas >= 1024);
        assert_eq!(echelle(&[]), (0, 512));
    }

    #[test]
    fn baisse_seulement_avec_deux_releves_reels() {
        assert_eq!(baisse(&[], T), None);
        assert_eq!(baisse(&[Releve { t: T, libre: 100 }], T), None, "un seul relevé");
        assert_eq!(baisse(&serie(T, 20, |i| 100_000 - i * 1000), T), None, "moins d'un jour d'écart");
        let deux = [Releve { t: T - 3 * JOUR_S, libre: 20 * 1024 }, Releve { t: T, libre: 8 * 1024 }];
        let b = baisse(&deux, T).unwrap();
        assert_eq!(b, Baisse { mio: 12 * 1024, jours: 3 });
        assert_eq!(texte_baisse(&b), "−12,0 GO EN 3 JOURS");
        assert_eq!(texte_baisse(&Baisse { mio: 2048, jours: 1 }), "−2,0 GO EN 1 JOUR");
        assert_eq!(baisse(&deux, T + 3 * JOUR_S), None, "chiffres périmés");
        let monte = [Releve { t: T - 3 * JOUR_S, libre: 8 * 1024 }, Releve { t: T, libre: 20 * 1024 }];
        assert_eq!(baisse(&monte, T), None);
        let loin = [Releve { t: T - 30 * JOUR_S, libre: 20 * 1024 }, Releve { t: T, libre: 8 * 1024 }];
        assert_eq!(baisse(&loin, T), None);
    }

    #[test]
    fn tendance_sur_serie_synthetique() {
        // 1 Gio perdu par jour, 10 jours de relevés, 23 Gio restants : 23 jours
        let n = 10 * 24 + 1;
        let r = serie(T, n, |i| 23 * 1024 + (n - 1 - i) * 1024 / 24);
        let j = prevision(&r, T).unwrap();
        assert!((22..=24).contains(&j), "{j}");
        assert_eq!(prevision(&serie(T, 6 * 24, |i| 90_000 - i * 40), T), None, "sous sept jours");
        let deux = [Releve { t: T - 20 * JOUR_S, libre: 50_000 }, Releve { t: T, libre: 40_000 }];
        assert_eq!(prevision(&deux, T), None, "deux relevés éloignés ne couvrent pas sept jours");
        assert_eq!(prevision(&serie(T, n, |i| 10_000 + i * 40), T), None, "la place augmente");
        assert_eq!(prevision(&serie(T, n, |_| 10_000), T), None, "pente nulle");
        assert_eq!(prevision(&serie(T, n, |i| 4_000_000 - i), T), None, "au-delà de 365 jours");
        assert_eq!(prevision(&r, T + 5 * JOUR_S), None, "dernier relevé périmé");
    }

    #[test]
    fn reperes_de_nettoyage_du_journal() {
        assert_eq!(epoch_local("1970-01-02 01:00", 3600), Some(JOUR_S));
        assert_eq!(epoch_local("2026-12-02 13:00", 3600), Some(T));
        assert_eq!(epoch_local("hier", 0), None);
        assert_eq!(epoch_local("1960-01-01 00:00", 0), None);
        let e = |libelle: &str| crate::journal_historique::Entree { id: 0, quand: "2026-12-02 12:00".into(), libelle: libelle.into(), detail: String::new(), etat: crate::journal_historique::Etat::Passe };
        let v = [e("Nettoyage · Regle ANCIENS · SEUIL"), e("Copie · a.txt"), e("Nettoyage · Fichiers temporaires")];
        assert_eq!(nettoyages(&v, 0), vec![T, T]);
    }
}
