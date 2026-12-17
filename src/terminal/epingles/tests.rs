use super::*;

#[test]
fn basculer_epingle_puis_retire() {
    let mut e = Epingles::default();
    assert_eq!(e.basculer(r"C:\Projets\Mon Site", "npm run dev"), Some(true));
    assert_eq!(e.du_dossier(r"c:\projets\mon site\"), vec!["npm run dev"], "casse et `\\` final ignorés");
    assert_eq!(e.basculer(r"c:\projets\mon site", "  npm run dev "), Some(false));
    assert!(e.du_dossier(r"C:\Projets\Mon Site").is_empty());
}

#[test]
fn refuse_vide_multiligne_et_dossier_inconnu() {
    let mut e = Epingles::default();
    assert_eq!(e.basculer(r"C:\a", "   "), None);
    assert_eq!(e.basculer(r"C:\a", "a\nb"), None);
    assert_eq!(e.basculer(r"C:\a", "a\tb"), None);
    assert_eq!(e.basculer("", "ls"), None);
}

#[test]
fn les_epingles_sont_par_dossier() {
    let mut e = Epingles::default();
    e.basculer(r"C:\a", "cargo test");
    e.basculer(r"C:\b", "npm test");
    e.basculer(r"C:\a", "cargo build --release");
    assert_eq!(e.du_dossier(r"C:\a"), vec!["cargo test", "cargo build --release"]);
    assert_eq!(e.du_dossier(r"C:\b"), vec!["npm test"]);
    assert!(e.du_dossier(r"C:\c").is_empty());
}

#[test]
fn suivante_fait_le_tour() {
    let mut e = Epingles::default();
    e.basculer(r"C:\a", "un");
    e.basculer(r"C:\a", "deux");
    assert_eq!(e.suivante(r"C:\a", ""), Some("un"));
    assert_eq!(e.suivante(r"C:\a", "un"), Some("deux"));
    assert_eq!(e.suivante(r"C:\a", "deux"), Some("un"));
    assert_eq!(e.suivante(r"C:\a", "autre chose"), Some("un"));
    assert_eq!(e.suivante(r"C:\z", ""), None);
}

#[test]
fn aller_retour_fichier_accents_et_espaces() {
    let mut e = Epingles::default();
    e.basculer(r"C:\Users\Zoé\Mes Docs", r#"Get-Content "été.txt""#);
    e.basculer(r"C:\Users\Zoé\Mes Docs", "git status");
    let relu = Epingles::depuis_texte(&e.vers_texte());
    assert_eq!(relu, e);
    // Lignes abîmées et doublons ignorés
    let t = "pas de tabulation\nC:\\a\tls\nC:\\A\tls\n\t vide\nC:\\a\t\n";
    assert_eq!(Epingles::depuis_texte(t).du_dossier(r"C:\a"), vec!["ls"]);
}
