// N20 : suivre la fin d'un fichier journal dans le volet d'aperçu, avec filtre. Un fil relit la fin du fichier (bornée à
// `LECTURE_MAX`) et n'envoie un aperçu que si elle a changé ; lâcher le `Suivi` l'arrête. Le fichier est rouvert à chaque
// tour : une troncature, une rotation ou un remplacement ne demandent rien de plus. Relecture périodique et non
// notification : NTFS n'annonce pas à temps l'allongement d'un fichier qu'un programme garde ouvert.

use std::io::{Read, Seek, SeekFrom};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{IsIconic, PostMessageW};

const LECTURE_MAX: u64 = 256 << 10;
const LIGNES_MAX: usize = 60;
const LARGEUR_MAX: usize = 200;
const PERIODE: std::time::Duration = std::time::Duration::from_millis(700);
const ILLISIBLE: &str = "FICHIER ABSENT OU ILLISIBLE : LE SUIVI ATTEND SON RETOUR";

/// Les dernières lignes du fichier qui contiennent `filtre` (casse ignorée). `Err` : la raison à afficher.
pub fn fin(chemin: &str, filtre: &str) -> Result<String, &'static str> {
    let mut f = std::fs::File::open(chemin).map_err(|_| ILLISIBLE)?;
    let m = f.metadata().map_err(|_| ILLISIBLE)?;
    if !m.is_file() {
        return Err(ILLISIBLE);
    }
    let mut tete = [0u8; 2];
    let utf16 = f.read_exact(&mut tete).is_ok() && matches!(tete, [0xFF, 0xFE] | [0xFE, 0xFF]);
    let mut debut = m.len().saturating_sub(LECTURE_MAX);
    if utf16 {
        debut &= !1;
    }
    f.seek(SeekFrom::Start(debut)).map_err(|_| ILLISIBLE)?;
    let mut o = Vec::new();
    f.take(LECTURE_MAX).read_to_end(&mut o).map_err(|_| ILLISIBLE)?;
    let texte = if utf16 {
        let corps = o.strip_prefix(&tete).filter(|_| debut == 0).unwrap_or(&o);
        let u: Vec<u16> = corps.as_chunks::<2>().0.iter().map(|&c| if tete[0] == 0xFF { u16::from_le_bytes(c) } else { u16::from_be_bytes(c) }).collect();
        let t = String::from_utf16_lossy(&u);
        // Parti au milieu du fichier : la première ligne est incomplète
        match t.split_once('\n') {
            Some((_, reste)) if debut > 0 => reste.to_string(),
            _ => t,
        }
    } else {
        // Parti au milieu du fichier : la première ligne est incomplète
        let mut b = o.as_slice();
        if debut > 0 {
            b = b.iter().position(|&c| c == b'\n').map_or(b, |k| &b[k + 1..]);
        } else {
            b = b.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(b);
        }
        if b.contains(&0) {
            return Err("FICHIER BINAIRE : RIEN À SUIVRE, ARRÊTEZ LE SUIVI");
        }
        match std::str::from_utf8(b) {
            Ok(s) => s.to_string(),
            // Le programme était en train d'écrire un caractère : seule la fin est incomplète
            Err(e) if e.error_len().is_none() => String::from_utf8_lossy(&b[..e.valid_up_to()]).into_owned(),
            Err(_) => b.iter().map(|&c| c as char).collect(),
        }
    };
    let filtre = filtre.to_lowercase();
    let mut lignes: Vec<String> = texte
        .lines()
        .rev()
        .filter(|l| filtre.is_empty() || l.to_lowercase().contains(&filtre))
        .take(LIGNES_MAX)
        .map(|l| l.chars().take(LARGEUR_MAX).map(|c| if c.is_control() || crate::eco::ouvrir::bidi(c) { ' ' } else { c }).collect())
        .collect();
    lignes.reverse();
    Ok(lignes.join("\n"))
}

pub struct Suivi {
    pub chemin: String,
    pub filtre: String,
    /// Numéro de la demande d'aperçu : un autre aperçu demandé le rend périmé
    pub numero: u64,
    arret: Arc<AtomicBool>,
}

impl Drop for Suivi {
    fn drop(&mut self) {
        self.arret.store(true, Ordering::SeqCst);
    }
}

fn apercu(numero: u64, chemin: &str, filtre: &str, lu: Result<String, &str>) -> crate::apercu::Apercu {
    let etat = match &lu {
        Err(e) => (*e).to_string(),
        Ok(t) if t.is_empty() => "AUCUNE LIGNE POUR L'INSTANT".to_string(),
        Ok(_) if filtre.is_empty() => "EN DIRECT · TOUTES LES LIGNES".to_string(),
        Ok(_) => format!("EN DIRECT · FILTRE « {filtre} »"),
    };
    crate::apercu::Apercu {
        numero,
        nom: chemin.rsplit('\\').next().unwrap_or(chemin).to_string(),
        icone: crate::icones::Icone::Texte,
        image: None,
        texte: lu.ok().filter(|t| !t.is_empty()),
        numeroter: false,
        infos: vec![("SUIVI".into(), etat)],
        teintes: vec![(0, 0, crate::apercu::Teinte::Fin)],
    }
}

/// Démarre le fil : il s'arrête quand le `Suivi` est lâché ou que la fenêtre n'existe plus.
pub fn lancer(hwnd: HWND, numero: u64, chemin: String, filtre: String) -> Suivi {
    let arret = Arc::new(AtomicBool::new(false));
    let (a, c, q, fenetre) = (arret.clone(), chemin.clone(), filtre.clone(), hwnd.0 as isize);
    std::thread::spawn(move || {
        let (mut vu, mut dernier) = (None, None);
        while !a.load(Ordering::SeqCst) {
            // SAFETY: IsIconic accepte tout HWND. Fenêtre réduite : rien n'est montré, rien n'est lu
            let reduite = unsafe { IsIconic(HWND(fenetre as *mut _)) }.as_bool();
            // Le fichier n'est relu que si sa taille ou sa date ont changé
            let marque = if reduite { None } else { std::fs::metadata(&c).ok().and_then(|m| Some((m.len(), m.modified().ok()?))) };
            if reduite || (marque.is_some() && marque == vu) {
                std::thread::sleep(PERIODE);
                continue;
            }
            let lu = fin(&c, &q);
            // Une lecture refusée un instant (verrou d'un autre programme) est retentée
            vu = marque.filter(|_| lu != Err(ILLISIBLE));
            // Le suivi a pu être arrêté pendant la lecture : plus rien à poster
            if !a.load(Ordering::SeqCst) && dernier.as_ref() != Some(&lu) {
                dernier = Some(lu.clone());
                let p = Box::into_raw(Box::new(apercu(numero, &c, &q, lu)));
                // SAFETY: la boîte est donnée au message ; si l'envoi échoue (fenêtre détruite) elle est reprise ici
                unsafe {
                    if PostMessageW(HWND(fenetre as *mut _), crate::apercu::WM_APERCU, WPARAM(0), LPARAM(p as isize)).is_err() {
                        drop(Box::from_raw(p));
                        return;
                    }
                }
            }
            std::thread::sleep(PERIODE);
        }
    });
    Suivi { chemin, filtre, numero, arret }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fin_filtree_bornee_troncature_et_remplacement() {
        let p = std::env::temp_dir().join(format!("spacefiles-suivi-{}.log", std::process::id()));
        let c = p.to_string_lossy().into_owned();
        // Plus gros que la borne : les 60 dernières lignes, entières
        let gros: String = (0..30_000).map(|i| format!("ligne {i} {}\n", if i % 1000 == 0 { "ERREUR" } else { "ok" })).collect();
        std::fs::write(&p, &gros).unwrap();
        let t = fin(&c, "").unwrap();
        assert_eq!((t.lines().count(), t.lines().next(), t.lines().last()), (60, Some("ligne 29940 ok"), Some("ligne 29999 ok")));
        assert!(fin(&c, "erreur").unwrap().ends_with("ligne 29000 ERREUR"));
        // Un écrivain garde le fichier ouvert, puis le tronque, puis le remplace
        let mut e = std::fs::OpenOptions::new().append(true).open(&p).unwrap();
        std::io::Write::write_all(&mut e, b"ajout \xc3").unwrap();
        assert!(fin(&c, "ajout").unwrap().starts_with("ajout"));
        e.set_len(0).unwrap_or_default();
        std::fs::write(&p, "neuf\n").unwrap();
        assert_eq!(fin(&c, ""), Ok("neuf".into()));
        drop(e);
        std::fs::remove_file(&p).unwrap();
        assert!(fin(&c, "").is_err());
        std::fs::write(&p, [b'M', b'Z', 0, 0]).unwrap();
        assert!(fin(&c, "").is_err());
        // UTF-16 (journaux Windows)
        std::fs::write(&p, [0xFF, 0xFE, b'a', 0, b'\n', 0, b'b', 0]).unwrap();
        assert_eq!(fin(&c, ""), Ok("a\nb".into()));
        // UTF-16 plus gros que la borne : la ligne coupée par la borne est écartée ; les caractères bidirectionnels aussi
        let longue = "\u{feff}".to_string() + &"x".repeat(LECTURE_MAX as usize) + "\nfin\u{202e}gpj\n";
        std::fs::write(&p, longue.encode_utf16().flat_map(u16::to_le_bytes).collect::<Vec<u8>>()).unwrap();
        assert_eq!(fin(&c, ""), Ok("fin gpj".into()));
        let _ = std::fs::remove_file(&p);
    }

    #[test]
    fn lacher_le_suivi_arrete_le_fil() {
        let s = lancer(HWND(std::ptr::null_mut()), 1, "Z:\\absent".into(), String::new());
        let arret = s.arret.clone();
        drop(s);
        assert!(arret.load(Ordering::SeqCst));
    }
}
