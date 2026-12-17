use super::*;

// Lignes copiées de vraies sorties (Windows 11 en français, cmd et PowerShell 5.1, dossier d'essai du 22/11/2026)
const CMD_FICHIER: &str = "22-11-26  19:15             1.502 2024 rapport.txt";
const CMD_PETIT: &str = "22-11-26  19:15                 3 a b.txt";
const CMD_DOSSIER: &str = "22-11-26  19:15    <DIR>          Dos sier";
const CMD_POINT: &str = "22-11-26  19:15    <DIR>          .";
const CMD_POINT_POINT: &str = "22-11-26  19:15    <DIR>          ..";
const PS_DOSSIER: &str = "d-----          22-11-26     19:15                Dos sier";
const PS_FICHIER: &str = "-a----          22-11-26     19:15           1502 2024 rapport.txt";
const PS_PETIT: &str = "-a----          22-11-26     19:15              3 a b.txt";

fn nom(t: &str) -> Option<(String, bool)> {
    entree_de_ligne(t).map(|e| (e.nom, e.dossier))
}

#[test]
fn dir_reel_fichier_dossier_et_nom_qui_commence_par_des_chiffres() {
    assert_eq!(nom(CMD_FICHIER), Some(("2024 rapport.txt".into(), false)));
    assert_eq!(nom(CMD_PETIT), Some(("a b.txt".into(), false)));
    assert_eq!(nom(CMD_DOSSIER), Some(("Dos sier".into(), true)));
}

#[test]
fn dir_reel_plage_du_nom_en_caracteres() {
    let e = entree_de_ligne(CMD_FICHIER).unwrap();
    let c: Vec<char> = CMD_FICHIER.chars().collect();
    assert_eq!(c[e.debut..e.fin].iter().collect::<String>(), "2024 rapport.txt");
}

#[test]
fn dir_ignore_point_et_point_point() {
    assert_eq!(entree_de_ligne(CMD_POINT), None);
    assert_eq!(entree_de_ligne(CMD_POINT_POINT), None);
}

#[test]
fn dir_variantes_anglaises_et_separateurs_de_milliers() {
    // Même colonnes, non capturées sur ce PC : date américaine, AM/PM, virgule, espace insécable fine
    assert_eq!(nom("11/22/2026  10:05 AM    <DIR>          Docs"), Some(("Docs".into(), true)));
    assert_eq!(nom("11/22/2026  10:05 PM             1,502 notes 2.txt"), Some(("notes 2.txt".into(), false)));
    assert_eq!(nom("22/11/2026  10:05             1\u{202f}502 é.txt"), Some(("é.txt".into(), false)));
    assert_eq!(nom("22.11.2026  10:05    <JUNCTION>     lien"), Some(("lien".into(), true)));
}

#[test]
fn powershell_reel_dossier_et_fichiers() {
    assert_eq!(nom(PS_DOSSIER), Some(("Dos sier".into(), true)));
    assert_eq!(nom(PS_FICHIER), Some(("2024 rapport.txt".into(), false)));
    assert_eq!(nom(PS_PETIT), Some(("a b.txt".into(), false)));
}

#[test]
fn powershell_un_dossier_dont_le_nom_commence_par_des_chiffres_garde_son_nom() {
    assert_eq!(nom("d-----          22-11-26     19:15                2024 archives"), Some(("2024 archives".into(), true)));
}

#[test]
fn powershell_heure_am_pm() {
    assert_eq!(nom("-a---          11/22/2026   10:05 AM           1502 a.txt"), Some(("a.txt".into(), false)));
}

#[test]
fn les_autres_lignes_ne_sont_pas_reconnues() {
    for t in [
        "",
        "Mode                 LastWriteTime         Length Name",
        "----                 -------------         ------ ----",
        " Le volume dans le lecteur C n’a pas de nom.",
        " Répertoire de C:\\Users\\x",
        "               2 fichier(s)            1.505 octets",
        "               3 Rép(s)  79.902.322.688 octets libres",
        "22-11-26  19:15 trop court",
        // Colonne décalée (dir /q ajoute le propriétaire) : le décalage n'est plus celui de dir, pas de devinette
        "22-11-26  19:15    <DIR>          DESKTOP\\utilisateur   Dos sier",
        "lundi 22 novembre 2026",
    ] {
        assert_eq!(entree_de_ligne(t), None, "{t:?}");
    }
}

#[test]
fn en_tete_de_dossier_cmd_powershell_et_anglais() {
    assert_eq!(dossier_annonce(" Répertoire de C:\\Users\\utilisateur\\sf16"), Some("C:\\Users\\utilisateur\\sf16".into()));
    assert_eq!(dossier_annonce("    Répertoire : C:\\Users\\utilisateur\\sf16"), Some("C:\\Users\\utilisateur\\sf16".into()));
    assert_eq!(dossier_annonce(" Directory of C:\\Temp\\x y"), Some("C:\\Temp\\x y".into()));
    assert_eq!(dossier_annonce("    Directory: D:\\a"), Some("D:\\a".into()));
    assert_eq!(dossier_annonce("    Répertoire : \\\\serveur\\partage\\d"), Some("\\\\serveur\\partage\\d".into()));
}

#[test]
fn en_tete_refuse_ce_qui_n_est_pas_un_chemin() {
    assert_eq!(dossier_annonce("Répertoire de test"), None);
    assert_eq!(dossier_annonce("Directory: relatif"), None);
    assert_eq!(dossier_annonce(""), None);
}
