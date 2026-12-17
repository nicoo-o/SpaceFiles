use super::*;

fn s(dossiers: &[&str], actif: usize) -> SessionSauvee {
    SessionSauvee { dossiers: dossiers.iter().map(|d| d.to_string()).collect(), actif }
}

#[test]
fn le_texte_fait_l_aller_retour() {
    let a = s(&["C:\\a b", "D:\\é\\x"], 1);
    assert_eq!(SessionSauvee::depuis_texte(&a.vers_texte()), a);
}

#[test]
fn le_fichier_ne_contient_que_des_dossiers() {
    let t = s(&["C:\\projet"], 0).vers_texte();
    assert_eq!(t, "actif=0\nC:\\projet\n");
}

#[test]
fn un_fichier_abime_ne_panique_pas_et_se_nettoie() {
    let t = "actif=zz\r\nC:\\a\r\n\r\nC:\\b\u{7}x\nD:\\c\n";
    let r = SessionSauvee::depuis_texte(t);
    assert_eq!(r, s(&["C:\\a", "D:\\c"], 0), "ligne vide et caractère de contrôle écartés, actif illisible = 0");
    assert_eq!(SessionSauvee::depuis_texte(""), SessionSauvee::default());
    assert_eq!(SessionSauvee::depuis_texte("actif=5\nC:\\a\n"), s(&["C:\\a"], 0), "actif hors liste = premier onglet");
}

#[test]
fn les_lignes_qui_ne_sont_pas_des_chemins_sont_ecartees() {
    let longue = format!("C:\\{}", "x".repeat(2000));
    let t = format!("actif=0\nhello\nrelatif\\dossier\nC:\\ok\n\\\\serveur\\partage\nC:/slash\n{longue}\n");
    assert_eq!(SessionSauvee::depuis_texte(&t), s(&["C:\\ok", "\\\\serveur\\partage", "C:/slash"], 0));
}

#[test]
fn un_fichier_trop_gros_n_est_pas_une_session() {
    let dossier = std::env::temp_dir().join(format!("sf18g_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dossier);
    std::fs::create_dir_all(&dossier).unwrap();
    let chemin = dossier.join("terminal-session.txt");
    let gros = format!("actif=0\n{}", "C:\\a\n".repeat(FICHIER_MAX as usize / 4));
    std::fs::write(&chemin, gros).unwrap();
    assert_eq!(charger(&chemin), SessionSauvee::default());
    let _ = std::fs::remove_dir_all(&dossier);
}

#[test]
fn effacer_supprime_la_session_sauvee() {
    let dossier = std::env::temp_dir().join(format!("sf18e_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dossier);
    let chemin = dossier.join("terminal-session.txt");
    effacer(&chemin); // absent : sans effet
    sauver(&chemin, &s(&["C:\\a"], 0));
    assert_eq!(charger(&chemin), s(&["C:\\a"], 0));
    effacer(&chemin);
    assert_eq!(charger(&chemin), SessionSauvee::default(), "fermer tous les onglets ne ressuscite pas l'ancienne session");
    let _ = std::fs::remove_dir_all(&dossier);
}

#[test]
fn jamais_plus_d_onglets_que_le_maximum() {
    let t: String = (0..20).map(|i| format!("C:\\d{i}\n")).collect();
    assert_eq!(SessionSauvee::depuis_texte(&t).dossiers.len(), ONGLETS_MAX);
}

#[test]
fn seuls_les_dossiers_existants_reviennent_et_l_onglet_affiche_suit() {
    let a = s(&["C:\\a", "C:\\perdu", "C:\\c"], 2);
    let r = a.restaurable(|d| d != "C:\\perdu");
    assert_eq!(r, s(&["C:\\a", "C:\\c"], 1), "l'onglet C est maintenant au rang 1");
    // L'onglet affiché a disparu : retour au premier
    assert_eq!(s(&["C:\\a", "C:\\perdu"], 1).restaurable(|d| d != "C:\\perdu"), s(&["C:\\a"], 0));
    // Plus rien : liste vide
    assert!(a.restaurable(|_| false).dossiers.is_empty());
}

#[test]
fn le_disque_garde_la_session_et_une_session_vide_n_ecrase_rien() {
    let dossier = std::env::temp_dir().join(format!("sf18_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dossier);
    let chemin = dossier.join("sous").join("terminal-session.txt");
    assert_eq!(charger(&chemin), SessionSauvee::default(), "fichier absent : aucune session");
    let a = s(&["C:\\a", "C:\\b"], 1);
    sauver(&chemin, &a);
    assert_eq!(charger(&chemin), a);
    sauver(&chemin, &SessionSauvee::default());
    assert_eq!(charger(&chemin), a, "une session vide ne remplace pas la dernière connue");
    let _ = std::fs::remove_dir_all(&dossier);
}
