//! Tests des blocs de commandes (T12). Deux familles : les flux réels de cmd et de PowerShell enregistrés avec les invites
//! de SpaceFiles (`docs/terminal/flux-t12/`, test ignoré `enregistre_flux_t12` dans `essai_t0.rs`), rejoués morceau par
//! morceau comme s'ils arrivaient du shell ; et l'arithmétique du repli (lignes cachées, rang affiché).

use super::*;
use crate::terminal::vt::Terminal;
use std::time::Duration;

const POWERSHELL: &[u8] = include_bytes!("../../../docs/terminal/flux-t12/powershell.bin");
const CMD: &[u8] = include_bytes!("../../../docs/terminal/flux-t12/cmd.bin");
/// Commandes tapées pendant l'enregistrement, dans l'ordre (`""` = Entrée sur une ligne vide)
const COMMANDES_PS: [&str; 7] = ["echo un", "cmd /c exit 3", "Get-Item nexistepas", "", "Write-Output deux trois", "cls", "echo quatre"];
const COMMANDES_CMD: [&str; 6] = ["echo un", "dir nexistepas", "", "echo deux", "cls", "echo trois"];

const MARQUE_B: &[u8] = b"\x1b]133;B\x1b\\";

/// Coupe le flux juste après chaque marque `B` : chaque morceau finit sur une invite qui attend la saisie, comme au moment
/// où l'utilisateur tape sa commande.
fn morceaux(flux: &[u8]) -> Vec<&[u8]> {
    let mut v = Vec::new();
    let mut depuis = 0;
    let mut i = 0;
    while i + MARQUE_B.len() <= flux.len() {
        if &flux[i..i + MARQUE_B.len()] == MARQUE_B {
            i += MARQUE_B.len();
            v.push(&flux[depuis..i]);
            depuis = i;
        } else {
            i += 1;
        }
    }
    v.push(&flux[depuis..]);
    v
}

/// Le même flux sans aucune marque OSC 133 : un shell qui n'en émet pas, ou un ConPTY qui les avale (Windows 11 22H2)
fn sans_osc_133(flux: &[u8]) -> Vec<u8> {
    let mut v = Vec::with_capacity(flux.len());
    let mut i = 0;
    while i < flux.len() {
        if flux[i..].starts_with(b"\x1b]133;") {
            match flux[i..].windows(2).position(|w| w == b"\x1b\\") {
                Some(p) => i += p + 2,
                None => break,
            }
        } else {
            v.push(flux[i]);
            i += 1;
        }
    }
    v
}

/// Rejoue `flux` dans un émulateur de 120 × 30 (la taille de l'enregistrement) : après chaque invite, la commande suivante
/// est « envoyée » 500 ms après l'invite et sa fin est vue au morceau suivant : chaque commande dure 500 ms simulées. Rend l'émulateur, les blocs et l'état des blocs juste
/// avant le `cls`, que le `cls` efface.
fn rejouer(flux: &[u8], commandes: &[&str], sans_marques: bool) -> (Terminal, Blocs, Vec<Bloc>) {
    let mut vt = Terminal::new(120, 30);
    let mut blocs = Blocs::default();
    let t0 = Instant::now();
    let mut avant_cls = Vec::new();
    for (k, m) in morceaux(flux).into_iter().enumerate() {
        let octets = if sans_marques { sans_osc_133(m) } else { m.to_vec() };
        vt.ecrire(&octets);
        let t = t0 + Duration::from_millis(1000 * k as u64);
        blocs.observer(&vt, t);
        if let Some(c) = commandes.get(k) {
            if *c == "cls" {
                avant_cls = blocs.liste().iter().cloned().collect();
            }
            blocs.commande_envoyee(Some(c), t + Duration::from_millis(500));
        }
    }
    (vt, blocs, avant_cls)
}

fn code_de(blocs: &[Bloc], commande: &str) -> Option<i32> {
    blocs.iter().find(|b| b.commande.as_deref() == Some(commande)).and_then(|b| b.code)
}

#[test]
fn flux_reel_powershell_codes_de_sortie() {
    let (_, blocs, avant_cls) = rejouer(POWERSHELL, &COMMANDES_PS, false);
    assert!(blocs.avec_marques());
    // Une commande réussie, un programme qui rend 3, une commande PowerShell en erreur (1, pas le 3 périmé), puis 0
    assert_eq!(code_de(&avant_cls, "echo un"), Some(0));
    assert_eq!(code_de(&avant_cls, "cmd /c exit 3"), Some(3));
    assert_eq!(code_de(&avant_cls, "Get-Item nexistepas"), Some(1));
    assert_eq!(code_de(&avant_cls, "Write-Output deux trois"), Some(0));
    // L'Entrée vide ouvre et ferme un bloc sans commande : ni code ni repli
    let vide = avant_cls.iter().find(|b| b.commande.as_deref() == Some("")).expect("bloc de l'Entrée vide");
    assert!(!vide.lance() && vide.code.is_none());
    // Durée : de l'Entrée à la marque de fin (500 ms simulées)
    let un = avant_cls.iter().find(|b| b.commande.as_deref() == Some("echo un")).unwrap();
    assert_eq!(un.duree, Some(Duration::from_millis(500)));
}

#[test]
fn flux_reel_powershell_bornes() {
    let (_, _, avant_cls) = rejouer(POWERSHELL, &COMMANDES_PS, false);
    // Blocs contigus : chacun finit où le suivant commence
    for p in avant_cls.windows(2) {
        assert_eq!(p[0].fin, Some(p[1].debut), "{:?}", p);
    }
    // L'invite du profil enregistré tient sur deux lignes, précédées d'une ligne vide sauf la toute première : la saisie
    // est une ou deux lignes sous la marque A
    assert_eq!(avant_cls[0].saisie, avant_cls[0].debut + 1);
    assert!(avant_cls[1..].iter().all(|b| b.saisie == b.debut + 2), "{avant_cls:?}");
    // `Write-Output deux trois` : deux lignes de sortie ; `Get-Item` en erreur : le message de PowerShell (9 lignes)
    let wo = avant_cls.iter().find(|b| b.commande.as_deref() == Some("Write-Output deux trois")).unwrap();
    assert_eq!(wo.lignes_de_sortie(), Some(2));
    let gi = avant_cls.iter().find(|b| b.commande.as_deref() == Some("Get-Item nexistepas")).unwrap();
    assert!(gi.lignes_de_sortie().unwrap() >= 7, "{gi:?}");
}

#[test]
fn flux_reel_powershell_cls_efface_les_blocs() {
    let (vt, blocs, avant_cls) = rejouer(POWERSHELL, &COMMANDES_PS, false);
    assert!(avant_cls.len() >= 6);
    // Après `cls`, l'invite revient en haut : les blocs effacés disparaissent, il reste `echo quatre` et l'invite qui attend
    let l: Vec<_> = blocs.liste().iter().map(|b| b.commande.clone()).collect();
    assert_eq!(l, vec![Some("echo quatre".to_string()), None], "{:?}", blocs.liste());
    assert_eq!(blocs.liste()[0].code, Some(0));
    assert_eq!(blocs.liste()[0].lignes_de_sortie(), Some(1));
    // Le bloc ouvert commence sur la ligne de l'invite visible
    let dernier = blocs.liste().back().unwrap();
    let (_, lig) = vt.curseur();
    assert_eq!(dernier.saisie, vt.lignes_ecoulees() + vt.historique_len() as u64 + lig as u64);
}

#[test]
fn flux_reel_cmd_sans_code_mais_bornes() {
    let (_, blocs, avant_cls) = rejouer(CMD, &COMMANDES_CMD, false);
    assert!(blocs.avec_marques());
    // cmd annonce la fin (`D` sans code) : bornes et durée, pas de code
    let dir = avant_cls.iter().find(|b| b.commande.as_deref() == Some("dir nexistepas")).unwrap();
    assert_eq!(dir.code, None);
    assert_eq!(dir.duree, Some(Duration::from_millis(500)));
    assert!(dir.repliable());
    assert!(avant_cls.iter().all(|b| b.saisie == b.debut), "invite d'une ligne : {avant_cls:?}");
    let l: Vec<_> = blocs.liste().iter().map(|b| b.commande.clone()).collect();
    assert_eq!(l, vec![Some("echo trois".to_string()), None]);
}

/// Repli dégradé (22H2, aucune marque) : la fin de commande est vue au retour de l'invite `C:\…>` sous le curseur
#[test]
fn repli_degrade_cmd_sans_marques() {
    let (_, blocs, avant_cls) = rejouer(CMD, &COMMANDES_CMD, true);
    assert!(!blocs.avec_marques());
    let lances: Vec<_> = avant_cls.iter().filter(|b| b.lance()).map(|b| b.commande.clone().unwrap()).collect();
    assert_eq!(lances, ["echo un", "dir nexistepas", "echo deux"]);
    let (_, avec, avec_cls) = rejouer(CMD, &COMMANDES_CMD, false);
    // Mêmes bornes qu'avec les marques, durée connue, jamais de code
    let bornes = |v: &[Bloc]| v.iter().map(|b| (b.debut, b.fin)).collect::<Vec<_>>();
    assert_eq!(bornes(&avant_cls), bornes(&avec_cls));
    assert!(avant_cls.iter().all(|b| b.code.is_none()));
    assert!(avant_cls.iter().filter(|b| b.lance()).all(|b| b.duree.is_some()));
    assert_eq!(blocs.liste().len(), avec.liste().len());
}

/// L'invite PowerShell enregistrée vient d'un profil personnalisé (deux lignes, pas de `PS …>`) : sans marques, rien n'est
/// reconnu et aucun bloc n'est inventé.
#[test]
fn repli_degrade_invite_inconnue_ne_cree_rien() {
    let (_, blocs, _) = rejouer(POWERSHELL, &COMMANDES_PS, true);
    assert!(blocs.liste().is_empty());
}

#[test]
fn invites_reconnues() {
    for oui in ["PS C:\\Users>", "PS>", "C:\\>", "C:\\Users\\moi>", "PS C:\\Users> ", "D:\\code projets>"] {
        assert!(est_invite(oui), "{oui:?}");
    }
    for non in ["", ">", "echo a>", "1:\\x>", "C:\\Users", "PS", "abc PS C:\\>", "C:/Users>"] {
        assert!(!est_invite(non), "{non:?}");
    }
}

// ---------------------------------------------------------------- repli de la sortie

/// Trois blocs fermés : [0, 4) (sortie 1..4), [4, 6) (sortie 5), [6, 10) (sortie 7..10), puis l'invite ouverte à 10
fn trois_blocs() -> Blocs {
    let mut b = Blocs::default();
    let t = Instant::now();
    for (debut, commande) in [(0, "a"), (4, "b"), (6, "c")] {
        b.invite(debut, t);
        b.commande_envoyee(Some(commande), t);
    }
    b.invite(10, t);
    b
}

#[test]
fn sans_repli_le_rang_affiche_est_la_ligne() {
    let b = trois_blocs();
    for v in 0..20 {
        assert_eq!(b.absolue_de_visuelle(v, 0, 20), v);
        assert_eq!(b.visuelle_de_absolue(v, 0, 20), Some(v));
    }
    assert_eq!(b.nb_cachees(0, 20), 0);
}

#[test]
fn repli_cache_la_sortie_et_garde_l_invite() {
    let mut b = trois_blocs();
    // Sans choix, le dernier bloc fermé (c) est replié
    assert!(b.basculer_repli());
    assert!(b.bloc(6).unwrap().replie);
    assert_eq!(b.nb_cachees(0, 20), 3);
    // Lignes 7, 8, 9 cachées : la 7e ligne affichée est l'invite suivante (10)
    assert_eq!(b.absolue_de_visuelle(6, 0, 20), 6);
    assert_eq!(b.absolue_de_visuelle(7, 0, 20), 10);
    assert_eq!(b.visuelle_de_absolue(8, 0, 20), None);
    assert_eq!(b.visuelle_de_absolue(10, 0, 20), Some(7));
    // Aller-retour sur toutes les lignes visibles
    for v in 0..15 {
        let a = b.absolue_de_visuelle(v, 0, 20);
        assert_eq!(b.visuelle_de_absolue(a, 0, 20), Some(v), "v = {v}");
    }
    // Rogné à la fenêtre : à partir de la ligne 8, seule la 9 est cachée
    assert_eq!(b.nb_cachees(8, 20), 2);
    assert_eq!(b.absolue_de_visuelle(0, 8, 20), 10);
    // Déplier rend la sortie
    assert!(b.basculer_repli());
    assert_eq!(b.nb_cachees(0, 20), 0);
}

#[test]
fn choix_au_clavier_et_repli_du_choisi() {
    let mut b = trois_blocs();
    assert_eq!(b.choisir(false), None, "descendre sans choix ne choisit rien");
    assert_eq!(b.choisir(true), Some(6));
    assert_eq!(b.choisir(true), Some(4));
    assert_eq!(b.choisir(true), Some(0));
    assert_eq!(b.choisir(true), Some(0), "le premier reste choisi");
    assert!(b.basculer_repli());
    assert!(b.bloc(0).unwrap().replie);
    assert_eq!(b.nb_cachees(0, 20), 3);
    // Deux blocs repliés : lignes 1..4 et 7..10 cachées
    b.choisir(false);
    b.choisir(false);
    assert_eq!(b.choisi(), Some(6));
    assert!(b.basculer_repli());
    assert_eq!(b.nb_cachees(0, 20), 6);
    assert_eq!(b.absolue_de_visuelle(1, 0, 20), 4);
    assert_eq!(b.absolue_de_visuelle(3, 0, 20), 6);
    assert_eq!(b.absolue_de_visuelle(4, 0, 20), 10);
    assert_eq!(b.choisir(false), None, "descendre sous le dernier rend la saisie");
}

#[test]
fn bloc_court_non_repliable() {
    let mut b = Blocs::default();
    let t = Instant::now();
    b.invite(0, t);
    b.commande_envoyee(Some("cd .."), t);
    b.invite(1, t);
    // `cd` n'écrit rien : rien à replier
    assert!(!b.bloc(0).unwrap().repliable());
    assert!(!b.basculer_repli());
}

#[test]
fn cls_retire_les_blocs_effaces_et_le_choix() {
    let mut b = trois_blocs();
    b.choisir(true);
    assert_eq!(b.choisi(), Some(6));
    // L'invite revient à la ligne 4 (écran effacé) : les blocs 4 et 6 n'existent plus
    b.invite(4, Instant::now());
    assert_eq!(b.liste().iter().map(|x| x.debut).collect::<Vec<_>>(), vec![0, 4]);
    assert_eq!(b.choisi(), None);
}

#[test]
fn seule_la_premiere_entree_compte() {
    let mut b = Blocs::default();
    let t = Instant::now();
    b.invite(0, t);
    b.commande_envoyee(Some("python"), t);
    // Les Entrées suivantes vont au programme lancé
    b.commande_envoyee(Some("print(1)"), t + Duration::from_secs(1));
    assert_eq!(b.liste()[0].commande.as_deref(), Some("python"));
    b.fin_de_commande(Some(0), t + Duration::from_secs(5));
    assert_eq!(b.liste()[0].duree, Some(Duration::from_secs(5)));
    assert_eq!(b.liste()[0].code, Some(0));
}

#[test]
fn plafond_de_blocs() {
    let mut b = Blocs::default();
    let t = Instant::now();
    for i in 0..(BLOCS_MAX as u64 + 10) {
        b.invite(i * 2, t);
    }
    assert_eq!(b.liste().len(), BLOCS_MAX);
    assert_eq!(b.liste().front().unwrap().debut, 20);
}

#[test]
fn t19_les_commandes_finies_sont_relevees_une_fois() {
    let mut b = Blocs::default();
    assert!(b.prendre_terminees().is_empty());
    b.liste.push_back(Bloc::nouveau(0));
    b.commande_envoyee(Some("sleep 40"), Instant::now());
    b.fin_de_commande(Some(0), Instant::now() + Duration::from_secs(40));
    let r = b.prendre_terminees();
    assert_eq!(r.len(), 1);
    assert_eq!(r[0].1, Some(0));
    assert!(r[0].0 >= Duration::from_secs(40));
    assert!(b.prendre_terminees().is_empty(), "relevées une seule fois");
}
