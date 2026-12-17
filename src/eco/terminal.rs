// T19 : événement `terminal.done` vers SpaceNotch quand une commande du terminal intégré, longue, se termine
// (`{durationMs, exitCode, folder}`). Contrat : `docs/ecosystem/protocol.md`. Jamais la ligne de commande (elle peut
// porter un mot de passe ou une clé) : seulement la durée, le code de sortie et le NOM du dossier (dernier élément du
// chemin, pas le chemin entier).
//
// Absent = aucun coût : sans tube `Eco.spacenotch.*` rien n'est lancé. Sinon un fil court (borné à 300 ms) envoie
// l'événement et s'arrête ; le fil d'interface n'attend jamais. Une commande plus longue que le seuil est rare, donc pas
// de file ni de coalescence.

use std::time::Duration;

use super::client::{self, Cible};
use super::json::echapper;

/// Budget d'un envoi (comme les autres clients)
const BUDGET: Duration = Duration::from_millis(300);

/// Faut-il annoncer une commande de cette durée ? `seuil_secondes` = 0 : jamais.
pub fn doit_annoncer(duree: Duration, seuil_secondes: u32) -> bool {
    seuil_secondes > 0 && duree >= Duration::from_secs(seuil_secondes as u64)
}

/// Dernier élément d'un chemin (`C:\Users\a\projet` → `projet`, `C:\` → `C:`), sans caractère de contrôle, 64 caractères au plus
pub fn nom_du_dossier(chemin: &str) -> String {
    let t = chemin.trim_end_matches(['\\', '/']);
    let nom = t.rsplit(['\\', '/']).next().unwrap_or("");
    nom.chars().filter(|c| !c.is_control()).take(64).collect()
}

/// Le texte de `args` : `{"durationMs":N,"exitCode":N|null,"folder":"…"}`
pub fn args_terminal_done(duree: Duration, code: Option<i32>, dossier: &str) -> String {
    let code = code.map_or("null".to_string(), |c| c.to_string());
    format!("{{\"durationMs\":{},\"exitCode\":{code},\"folder\":{}}}", duree.as_millis() as u64, echapper(&nom_du_dossier(dossier)))
}

/// Annonce la fin d'une commande longue. Ne bloque pas ; ne fait rien si SpaceNotch est absent.
pub fn annoncer(duree: Duration, code: Option<i32>, dossier: &str) {
    let cible = Cible::pour("spacenotch", &std::env::var("USERNAME").unwrap_or_default(), super::essai().as_deref());
    let args = args_terminal_done(duree, code, dossier);
    if !cible.present() {
        return;
    }
    // Échec jeté sans trace : une notification perdue ne gêne jamais le terminal
    let _ = std::thread::Builder::new().name("eco-terminal-done".into()).spawn(move || {
        let _ = client::emettre(&cible, "terminal.done", &args, BUDGET);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_seuil_decide_et_zero_coupe_tout() {
        assert!(!doit_annoncer(Duration::from_secs(29), 30));
        assert!(doit_annoncer(Duration::from_secs(30), 30));
        assert!(doit_annoncer(Duration::from_secs(600), 30));
        assert!(!doit_annoncer(Duration::from_secs(600), 0), "0 = jamais");
    }

    #[test]
    fn seul_le_nom_du_dossier_part() {
        assert_eq!(nom_du_dossier("C:\\Users\\a\\projet"), "projet");
        assert_eq!(nom_du_dossier("C:\\Users\\a\\projet\\"), "projet");
        assert_eq!(nom_du_dossier("C:\\"), "C:");
        assert_eq!(nom_du_dossier(""), "");
        assert_eq!(nom_du_dossier("D:\\x\\a\u{7}b"), "ab");
        assert_eq!(nom_du_dossier(&format!("C:\\{}", "z".repeat(200))).chars().count(), 64);
    }

    #[test]
    fn les_args_portent_duree_code_et_nom_sans_chemin() {
        let a = args_terminal_done(Duration::from_millis(42_500), Some(0), "C:\\secret\\mon \"projet\"");
        assert_eq!(a, "{\"durationMs\":42500,\"exitCode\":0,\"folder\":\"mon \\\"projet\\\"\"}");
        assert!(!a.contains("secret"));
        let b = args_terminal_done(Duration::from_secs(61), None, "C:\\x");
        assert_eq!(b, "{\"durationMs\":61000,\"exitCode\":null,\"folder\":\"x\"}");
        let c = args_terminal_done(Duration::from_secs(61), Some(-1), "C:\\x");
        assert!(c.contains("\"exitCode\":-1"));
    }

    #[test]
    fn les_args_sont_un_json_lisible() {
        use crate::eco::json::{analyser_json, champ, Json};
        let a = args_terminal_done(Duration::from_secs(31), Some(1), "C:\\d\\é");
        let Some(Json::Objet(o)) = analyser_json(&a) else { panic!("json illisible : {a}") };
        assert!(matches!(champ(&o, "folder"), Some(Json::Texte(t)) if t == "é"));
    }
}
