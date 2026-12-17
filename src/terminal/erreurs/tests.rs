// Tests de T15 : reconnaissance des erreurs fréquentes. Les textes sont de vraies sorties lancées le 22/11/2026 sur un
// Windows 11 en français (cmd et PowerShell 5.1), apostrophes typographiques comprises.

use super::*;

#[test]
fn cmd_fichier_introuvable() {
    assert_eq!(reconnaitre("Le fichier spécifié est introuvable."), Some(Genre::Introuvable));
    assert_eq!(reconnaitre("Le chemin d’accès spécifié est introuvable."), Some(Genre::Introuvable));
}

#[test]
fn cmd_commande_inconnue() {
    let s = "'zzzprog' n’est pas reconnu en tant que commande interne\nou externe, un programme exécutable ou un fichier de commandes.";
    assert_eq!(reconnaitre(s), Some(Genre::CommandeInconnue));
}

#[test]
fn cmd_fichier_utilise() {
    let s = "C:\\Users\\x\\a.txt\nLe processus ne peut pas accéder au fichier car ce fichier est utilisé par un autre processus.";
    assert_eq!(reconnaitre(s), Some(Genre::FichierUtilise));
    assert_eq!(reconnaitre("        0 fichier(s) copié(s)."), None);
}

#[test]
fn powershell_fichier_utilise() {
    let s = "Remove-Item : Impossible de supprimer l'élément C:\\x\\a.txt: Le processus ne peut pas accéder au fichier 'C:\\x\\a.txt', car il est en cours d'utilisation par un autre processus.";
    assert_eq!(reconnaitre(s), Some(Genre::FichierUtilise));
}

#[test]
fn powershell_chemin_introuvable() {
    let s = "Get-ChildItem : Impossible de trouver le chemin d'accès « C:\\zzz », car il n'existe pas.\n    + FullyQualifiedErrorId : PathNotFound,Microsoft.PowerShell.Commands.GetChildItemCommand";
    assert_eq!(reconnaitre(s), Some(Genre::Introuvable));
}

#[test]
fn powershell_commande_inconnue() {
    let s = "zzzprog : Le terme «zzzprog» n'est pas reconnu comme nom d'applet de commande, fonction, fichier de script ou programme exécutable.";
    assert_eq!(reconnaitre(s), Some(Genre::CommandeInconnue));
}

#[test]
fn versions_anglaises() {
    assert_eq!(reconnaitre("Access is denied."), Some(Genre::AccesRefuse));
    assert_eq!(reconnaitre("The process cannot access the file because it is being used by another process."), Some(Genre::FichierUtilise));
    assert_eq!(reconnaitre("The term 'zzz' is not recognized as the name of a cmdlet"), Some(Genre::CommandeInconnue));
    assert_eq!(reconnaitre("Cannot find path 'C:\\zzz' because it does not exist."), Some(Genre::Introuvable));
    assert_eq!(reconnaitre("There is not enough space on the disk."), Some(Genre::DisqueRempli));
}

#[test]
fn acces_refuse_en_francais() {
    assert_eq!(reconnaitre("Accès refusé."), Some(Genre::AccesRefuse));
    assert_eq!(reconnaitre("Remove-Item : L'accès au chemin d'accès 'C:\\x' est refusé."), Some(Genre::AccesRefuse));
}

#[test]
fn le_fichier_utilise_passe_avant_acces_refuse() {
    assert_eq!(reconnaitre("Accès refusé. Le fichier est utilisé par un autre processus."), Some(Genre::FichierUtilise));
}

#[test]
fn sortie_inconnue_ou_vide_ne_donne_rien() {
    assert_eq!(reconnaitre(""), None);
    assert_eq!(reconnaitre("Compilation réussie en 3 s"), None);
    assert_eq!(reconnaitre("error[E0425]: cannot find value `x` in this scope"), None);
}

#[test]
fn l_explication_renvoie_au_gestionnaire_pour_un_fichier_utilise() {
    let e = expliquer(Genre::FichierUtilise).join("\n");
    assert!(e.contains("QUI UTILISE CE FICHIER"));
    assert!(e.ends_with("Échap : fermer"));
    for g in [Genre::AccesRefuse, Genre::CommandeInconnue, Genre::Introuvable, Genre::DisqueRempli] {
        assert!(expliquer(g).len() >= 3);
    }
}
