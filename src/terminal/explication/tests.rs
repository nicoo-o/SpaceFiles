// Tests de T8 : explication hors ligne (table maison) et lecture de l'aide réelle.

use super::*;

fn texte(e: &Explication) -> String {
    e.lignes.join("\n")
}

#[test]
fn une_commande_connue_est_expliquee_et_offre_son_aide_reelle() {
    let e = expliquer("git", 3, false);
    assert!(texte(&e).contains("git : Gestion de versions"), "{}", texte(&e));
    assert_eq!(e.aide, Some(DemandeAide::Programme { programme: "git".into(), sous: None }));
}

#[test]
fn une_sous_commande_est_expliquee_avec_sa_portee() {
    let e = expliquer("git clone https://x", 8, false);
    let t = texte(&e);
    assert!(t.contains("clone : Copie un dépôt distant"), "{t}");
    assert!(t.contains("agit dans ce dossier"), "{t}");
    assert_eq!(e.aide, Some(DemandeAide::Programme { programme: "git".into(), sous: Some("clone".into()) }));
}

#[test]
fn le_mot_sous_le_curseur_est_pris_en_entier() {
    // Curseur au milieu de « commit » : le mot entier est expliqué
    let e = expliquer("git commit -m x", 7, false);
    assert!(texte(&e).contains("commit : Enregistre les changements"), "{}", texte(&e));
}

#[test]
fn une_option_connue_et_une_option_inconnue() {
    let e = expliquer("cargo build --release", 21, false);
    assert!(texte(&e).contains("--release"), "{}", texte(&e));
    let inconnue = expliquer("cargo build --zzz", 17, false);
    assert!(texte(&inconnue).contains("option que la table maison ne connaît pas"), "{}", texte(&inconnue));
    // Une option reste expliquée par l'aide du programme entier, pas d'une sous-commande
    assert_eq!(inconnue.aide, Some(DemandeAide::Programme { programme: "cargo".into(), sous: None }));
}

#[test]
fn un_argument_n_est_pas_une_sous_commande() {
    let e = expliquer("git add src", 11, false);
    assert!(texte(&e).contains("un argument"), "{}", texte(&e));
}

#[test]
fn curseur_apres_un_espace_explique_la_commande() {
    let e = expliquer("git ", 4, false);
    assert!(texte(&e).contains("git : Gestion de versions"), "{}", texte(&e));
}

#[test]
fn ligne_vide_rien_a_expliquer() {
    let e = expliquer("", 0, false);
    assert!(texte(&e).contains("Rien à expliquer"));
    assert_eq!(e.aide, None);
}

#[test]
fn commande_inconnue_pas_d_aide_reelle_sauf_cmdlet() {
    let e = expliquer("zzzprog --x", 3, false);
    assert!(texte(&e).contains("inconnue de la table maison"), "{}", texte(&e));
    assert_eq!(e.aide, None, "un programme inconnu n'est jamais lancé avec --help");
    // Une cmdlet inconnue de la table : Get-Help ne l'exécute pas
    let c = expliquer("Get-Foo", 7, false);
    assert_eq!(c.aide, Some(DemandeAide::PowerShell("get-foo".into())));
    // En cmd, ce n'est pas une commande qu'on explique ainsi
    assert_eq!(expliquer("Get-Foo", 7, true).aide, None);
}

#[test]
fn commande_integree_cmd_ou_powershell_selon_le_shell() {
    assert_eq!(expliquer("dir", 3, true).aide, Some(DemandeAide::Cmd("dir".into())));
    assert_eq!(expliquer("dir", 3, false).aide, Some(DemandeAide::PowerShell("dir".into())));
    assert_eq!(expliquer("Get-ChildItem", 5, true).aide, Some(DemandeAide::PowerShell("Get-ChildItem".into())));
}

#[test]
fn un_nom_douteux_ne_part_jamais_a_un_processus() {
    for mauvais in ["", "a b", "a&b", "-x", "a\"b", "..\\x", "a;b", "x|y", "%PATH%"] {
        assert!(!valide(mauvais), "{mauvais:?}");
    }
    assert!(valide("Get-ChildItem") && valide("cargo") && valide("python3.12"));
    assert!(lancer_aide(&DemandeAide::Cmd("dir & calc".into())).is_err());
    assert!(lancer_aide(&DemandeAide::Programme { programme: "git".into(), sous: Some("x&y".into()) }).is_err());
    assert!(lancer_aide(&DemandeAide::PowerShell("a;b".into())).is_err());
}

#[test]
fn enrouler_coupe_sur_les_espaces_et_garde_l_indentation() {
    let l = enrouler(&["  un deux trois quatre cinq six sept huit".to_string()], 20);
    assert!(l.iter().all(|x| x.chars().count() <= 20), "{l:?}");
    assert!(l.len() > 1);
    assert!(l.iter().skip(1).all(|x| x.starts_with("  ")), "{l:?}");
    assert_eq!(enrouler(&["court".to_string()], 20), vec!["court".to_string()]);
    // Un mot plus long que la ligne est coupé franchement, sans boucle infinie
    let long = enrouler(&["x".repeat(50)], 20);
    assert!(long.iter().all(|x| x.chars().count() <= 20) && long.concat().len() == 50, "{long:?}");
}

#[test]
fn nettoyer_retire_couleurs_controles_et_tabulations() {
    let l = nettoyer("\u{1b}[1mUSAGE\u{1b}[0m\r\n\tgit add\u{7}  \r\n\r\n".as_bytes());
    assert_eq!(l, vec!["USAGE".to_string(), "    git add".to_string()]);
    let beaucoup = "x\n".repeat(LIGNES_MAX + 20);
    let l = nettoyer(beaucoup.as_bytes());
    assert_eq!(l.len(), LIGNES_MAX + 1);
    assert!(l.last().unwrap().contains("aide coupée"));
}

#[test]
fn le_vrai_cmd_et_le_vrai_powershell_donnent_leur_aide() {
    // Délai large : sous charge (suite complète en parallèle) le vrai PowerShell dépasse les 8 s du produit
    let large = std::time::Duration::from_secs(90);
    let a = lancer_aide_delai(&DemandeAide::Cmd("dir".into()), large).expect("dir /?");
    assert!(a.iter().any(|l| l.to_lowercase().contains("dir")), "{a:?}");
    let b = lancer_aide_delai(&DemandeAide::PowerShell("Get-Date".into()), large).expect("Get-Help Get-Date");
    assert!(b.iter().any(|l| l.contains("Get-Date")), "{b:?}");
}
