use super::*;
use std::fs;

/// Jeu d'essai dans un dossier temporaire à part : `a.tmp`, `b.tmp`, `garde.txt`, `sous\c.tmp`, `sous\d.txt`, `vide\`
struct Jeu {
    racine: PathBuf,
}

impl Jeu {
    fn nouveau(nom: &str) -> Jeu {
        let racine = std::env::temp_dir().join(format!("sf17_{}_{nom}", std::process::id()));
        let _ = fs::remove_dir_all(&racine);
        fs::create_dir_all(racine.join("sous")).unwrap();
        fs::create_dir_all(racine.join("vide")).unwrap();
        for f in ["a.tmp", "b.tmp", "garde.txt", "sous\\c.tmp", "sous\\d.txt"] {
            fs::write(racine.join(f), b"x").unwrap();
        }
        Jeu { racine }
    }

    fn dossier(&self) -> String {
        self.racine.to_string_lossy().to_string()
    }
}

impl Drop for Jeu {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.racine);
    }
}

fn liste(a: Apercu) -> Vec<String> {
    match a {
        Apercu::Liste(l) => l,
        autre => panic!("liste attendue : {autre:?}"),
    }
}

#[test]
fn del_joker_liste_les_fichiers_du_motif_sans_les_sous_dossiers() {
    let j = Jeu::nouveau("joker");
    let l = liste(analyser("del *.tmp", &j.dossier()));
    assert!(l[0].contains("2 fichier(s) et 0 dossier(s)"), "{l:?}");
    assert!(l.contains(&"a.tmp".to_string()) && l.contains(&"b.tmp".to_string()));
    assert!(!l.iter().any(|x| x.contains("c.tmp") || x.contains("garde")), "{l:?}");
    // Rien n'a été supprimé par l'aperçu
    assert!(j.racine.join("a.tmp").exists());
}

#[test]
fn del_s_descend_dans_les_sous_dossiers() {
    let j = Jeu::nouveau("del_s");
    let l = liste(analyser("del /s /q *.tmp", &j.dossier()));
    assert!(l[0].contains("3 fichier(s)"), "{l:?}");
    assert!(l.contains(&"sous\\c.tmp".to_string()), "{l:?}");
}

#[test]
fn remove_item_recurse_liste_le_dossier_et_son_contenu() {
    let j = Jeu::nouveau("ri");
    let l = liste(analyser("Remove-Item -Recurse sous", &j.dossier()));
    assert!(l[0].contains("2 fichier(s) et 1 dossier(s)"), "{l:?}");
    assert!(l.contains(&"[dossier] sous".to_string()), "{l:?}");
}

#[test]
fn rd_s_q_et_prefixes_de_shell() {
    let j = Jeu::nouveau("rd");
    let l = liste(analyser("cmd: rd /s /q sous", &j.dossier()));
    assert!(l[0].contains("1 dossier(s)"), "{l:?}");
    let l = liste(analyser("ps: rm -r -fo sous", &j.dossier()));
    assert!(l[0].contains("2 fichier(s)"), "{l:?}");
}

#[test]
fn chemin_absolu_et_guillemets() {
    let j = Jeu::nouveau("abs");
    let cible = format!("\"{}\\*.tmp\"", j.dossier());
    let l = liste(analyser(&format!("del {cible}"), "C:\\ailleurs"));
    assert!(l[0].contains("2 fichier(s)"), "{l:?}");
}

#[test]
fn un_seul_fichier_nomme_part_sans_apercu() {
    let j = Jeu::nouveau("simple");
    assert_eq!(analyser("del a.tmp", &j.dossier()), Apercu::Aucun);
    assert_eq!(analyser("Remove-Item garde.txt", &j.dossier()), Apercu::Aucun);
}

#[test]
fn rien_ne_correspond_part_sans_apercu() {
    let j = Jeu::nouveau("rien");
    assert_eq!(analyser("del *.zzz", &j.dossier()), Apercu::Aucun);
    assert_eq!(analyser("rd inexistant", &j.dossier()), Apercu::Aucun);
}

#[test]
fn les_autres_commandes_ne_sont_pas_concernees() {
    let j = Jeu::nouveau("autres");
    for t in ["dir *.tmp", "echo del *.tmp", "git status", "", "   ", "delete"] {
        assert_eq!(analyser(t, &j.dossier()), Apercu::Aucun, "{t:?}");
    }
}

#[test]
fn motif_complexe_dit_pourquoi() {
    let j = Jeu::nouveau("complexe");
    for t in [
        "del *.tmp & echo fini",
        "echo a && del *.tmp",
        "Remove-Item $env:TEMP\\* -Recurse",
        "Remove-Item * -Include *.tmp",
        "del %TEMP%\\*.tmp",
        "del /a:h *",
        "Get-ChildItem | Remove-Item",
        "rm -Recurse \"sous",
        "rm [ab].tmp",
    ] {
        assert!(matches!(analyser(t, &j.dossier()), Apercu::Impossible(_)), "{t:?} -> {:?}", analyser(t, &j.dossier()));
    }
}

#[test]
fn dossier_courant_inconnu_est_dit() {
    assert!(matches!(analyser("del *.tmp", ""), Apercu::Impossible(_)));
}

#[test]
fn liste_longue_est_coupee_avec_mention() {
    let j = Jeu::nouveau("longue");
    for i in 0..30 {
        fs::write(j.racine.join(format!("n{i:02}.log")), b"x").unwrap();
    }
    let l = liste(analyser("del *.log", &j.dossier()));
    assert!(l[0].contains("30 fichier(s)"), "{l:?}");
    assert!(l.iter().any(|x| x.starts_with("… et 18 autre(s)")), "{l:?}");
}

#[test]
fn motifs_joker() {
    assert!(correspond("*.tmp", "A.TMP"));
    assert!(correspond("a?.log", "ab.log") && !correspond("a?.log", "a.log"));
    assert!(correspond("*.*", "sans_point"));
    assert!(!correspond("*.tmp", "a.tmpx"));
}

#[test]
fn une_suppression_apres_un_saut_de_ligne_est_vue() {
    // Constaté à l'écran le 22/11 : deux lignes collées d'un coup, la seconde `del *.tmp`, partaient sans aperçu
    assert!(matches!(analyser("cd x\ndel *.tmp", "C:\t"), Apercu::Impossible(_)));
    assert!(matches!(analyser("cd x\r\ndel *.tmp", "C:\t"), Apercu::Impossible(_)));
    assert!(matches!(analyser("cd x\necho ok", "C:\t"), Apercu::Aucun));
}
