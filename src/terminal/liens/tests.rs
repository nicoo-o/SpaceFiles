// Tests de T9 : citation des chemins pour la ligne de commande et repérage des chemins dans la sortie.

use super::*;

#[test]
fn un_chemin_simple_reste_nu() {
    assert_eq!(citer(r"C:\Users\utilisateur\fichier.txt"), r"C:\Users\utilisateur\fichier.txt");
    // Accents et lettres non latines : rien à citer
    assert_eq!(citer(r"C:\Données\été\日本.txt"), r"C:\Données\été\日本.txt");
}

#[test]
fn espaces_et_caracteres_speciaux_sont_cites() {
    assert_eq!(citer(r"C:\Mes Documents\a.txt"), r#""C:\Mes Documents\a.txt""#);
    assert_eq!(citer(r"C:\a&b\x.txt"), r#""C:\a&b\x.txt""#);
    assert_eq!(citer(r"C:\a(1)\x.txt"), r#""C:\a(1)\x.txt""#);
    assert_eq!(citer(r"C:\fiche #3\x"), r#""C:\fiche #3\x""#);
}

#[test]
fn dollar_et_accent_grave_passent_entre_apostrophes() {
    // Entre guillemets doubles PowerShell les développerait
    assert_eq!(citer(r"C:\a $b\x"), r"'C:\a $b\x'");
    assert_eq!(citer(r"C:\a`b\x"), r"'C:\a`b\x'");
    // Une apostrophe dans une chaîne à apostrophes est doublée
    assert_eq!(citer(r"C:\l'été $x\f"), r"'C:\l''été $x\f'");
    // Sans $ ni accent grave, une apostrophe se contente de guillemets doubles
    assert_eq!(citer(r"C:\l'été\f"), r#""C:\l'été\f""#);
}

#[test]
fn un_antislash_final_est_double_dans_les_guillemets() {
    assert_eq!(citer(r"C:\Mes Documents\"), r#""C:\Mes Documents\\""#);
    // Nu, il reste tel quel
    assert_eq!(citer(r"C:\Dossier\"), r"C:\Dossier\");
}

#[test]
fn chemin_vide_donne_deux_guillemets() {
    assert_eq!(citer(""), r#""""#);
}

#[test]
fn joindre_ajoute_une_espace_avant_et_apres() {
    let v = vec![r"C:\a b\x".to_string(), r"C:\c.txt".to_string()];
    assert_eq!(joindre(&v, ""), r#""C:\a b\x" C:\c.txt "#);
    assert_eq!(joindre(&v, "git add"), r#" "C:\a b\x" C:\c.txt "#);
    assert_eq!(joindre(&v, "git add "), r#""C:\a b\x" C:\c.txt "#);
    assert_eq!(joindre(&[], "x"), "");
}

fn lien(t: &str, rang: usize) -> Option<(String, Option<u32>, String)> {
    let c: Vec<char> = t.chars().collect();
    lien_sous(t, rang).map(|l| (l.chemin.clone(), l.ligne, c[l.debut..l.fin].iter().collect()))
}

#[test]
fn chemin_absolu_et_relatif() {
    let t = r"erreur dans C:\proj\src\main.rs ici";
    assert_eq!(lien(t, 15).unwrap().0, r"C:\proj\src\main.rs");
    let t = r"voir src\main.rs et ..\x.rs";
    assert_eq!(lien(t, 6).unwrap().0, r"src\main.rs");
    assert_eq!(lien(t, 22).unwrap().0, r"..\x.rs");
    // Hors du lien : espace ou mot ordinaire
    assert_eq!(lien(t, 4), None);
    assert_eq!(lien(t, 1), None);
}

#[test]
fn suffixe_ligne_et_colonne() {
    let t = r" --> src\main.rs:42:7";
    let (chemin, ligne, texte) = lien(t, 8).unwrap();
    assert_eq!((chemin.as_str(), ligne), (r"src\main.rs", Some(42)));
    assert_eq!(texte, r"src\main.rs:42:7");
    assert_eq!(lien(r"a\b.rs:9", 3).unwrap().1, Some(9));
    // Le `:` du lecteur n'est pas un suffixe
    assert_eq!(lien(r"C:\x\y.rs:3", 5).unwrap(), (r"C:\x\y.rs".to_string(), Some(3), r"C:\x\y.rs:3".to_string()));
}

#[test]
fn nom_nu_seulement_avec_extension_et_ligne() {
    assert_eq!(lien("Cargo.toml:3", 2).unwrap().0, "Cargo.toml");
    assert_eq!(lien("Cargo.toml", 2), None);
    assert_eq!(lien("v1.2", 1), None);
    assert_eq!(lien("12:30", 1), None);
}

#[test]
fn ponctuation_de_fin_ignoree() {
    assert_eq!(lien(r"voir src\a.rs.", 6).unwrap().0, r"src\a.rs");
    assert_eq!(lien(r"(src\a.rs:5)", 3).unwrap(), (r"src\a.rs".to_string(), Some(5), r"src\a.rs:5".to_string()));
}

#[test]
fn chemin_entre_guillemets_avec_espaces() {
    let t = r#"ouvre "C:\Mes Docs\a b.txt" maintenant"#;
    assert_eq!(lien(t, 12).unwrap().0, r"C:\Mes Docs\a b.txt");
    assert_eq!(lien(t, 22).unwrap().0, r"C:\Mes Docs\a b.txt");
    // Sur les guillemets eux-mêmes : rien
    assert_eq!(lien(t, 6), None);
}

#[test]
fn adresses_et_caracteres_interdits_ne_sont_pas_des_liens() {
    assert_eq!(lien("https://exemple.fr/a/b.html", 10), None);
    assert_eq!(lien("file://x/y", 3), None);
    assert_eq!(lien("a/b*.rs", 2), None);
}

#[test]
fn rang_hors_ligne_ou_sur_espace() {
    assert_eq!(lien_sous("", 0), None);
    assert_eq!(lien_sous(r"a\b", 9), None);
    assert_eq!(lien_sous(r"a  b\c", 1), None);
}

#[test]
fn les_rangs_comptent_des_caracteres_pas_des_octets() {
    // `é` pèse deux octets : le rang reste en caractères
    let t = r"é src\ï.rs:2";
    let l = lien_sous(t, 4).unwrap();
    assert_eq!((l.debut, l.fin, l.ligne), (2, 12, Some(2)));
}
