// E16 : événement `disk.low` vers SpaceNotch quand le lecteur système dépasse le seuil de remplissage
// (`{drive, usedPercent, reclaimableBytes?}`). Contrat : `docs/ecosystem/protocol.md`. Jamais de chemin ni de nom de fichier.
//
// Déclenché seulement après une analyse automatique (E4c), donc au plus une fois par 24 h : pas de minuterie ni de fichier
// d'état en plus. `reclaimableBytes` vient de cette mesure (le total récupérable de NETTOYAGE), jamais d'un parcours lancé
// pour l'alerte. Sans tube `Eco.spacenotch.*`, rien n'est lancé ; sinon un fil court (300 ms) envoie puis s'arrête.

use std::time::Duration;

use super::client::{self, Cible};

const BUDGET: Duration = Duration::from_millis(300);

/// Pourcentage de remplissage (0–100) d'un lecteur, arrondi à l'entier le plus proche ; `None` si le total est nul
pub fn pourcent_utilise(total: u64, libre: u64) -> Option<u8> {
    if total == 0 {
        return None;
    }
    let utilise = total.saturating_sub(libre.min(total));
    Some(((u128::from(utilise) * 100 + u128::from(total) / 2) / u128::from(total)).min(100) as u8)
}

/// Faut-il alerter ? `seuil` = 0 : jamais ; sinon à partir du seuil inclus
pub fn doit_alerter(pourcent: u8, seuil: u32) -> bool {
    seuil > 0 && u32::from(pourcent) >= seuil
}

/// Lettre de lecteur d'un chemin (`C:\Windows` → `C:`), `None` pour un chemin sans lettre (UNC)
pub fn lecteur_de(chemin: &str) -> Option<String> {
    let mut c = chemin.chars();
    let (l, d) = (c.next()?, c.next()?);
    (l.is_ascii_alphabetic() && d == ':').then(|| format!("{}:", l.to_ascii_uppercase()))
}

/// Le texte de `args` : `{"drive":"C:","usedPercent":92,"reclaimableBytes":N}` (le dernier champ absent si non mesuré)
pub fn args_disk_low(lecteur: &str, pourcent: u8, recuperable: Option<u64>) -> String {
    let lettre: String = lecteur.chars().filter(|c| c.is_ascii_alphabetic()).take(1).collect::<String>().to_ascii_uppercase();
    let mut s = format!("{{\"drive\":\"{lettre}:\",\"usedPercent\":{}", pourcent.min(100));
    if let Some(o) = recuperable {
        s.push_str(&format!(",\"reclaimableBytes\":{o}"));
    }
    s.push('}');
    s
}

/// Annonce un disque presque plein. Ne bloque pas ; ne fait rien si SpaceNotch est absent.
pub fn annoncer(lecteur: &str, pourcent: u8, recuperable: Option<u64>) {
    let cible = Cible::pour("spacenotch", &std::env::var("USERNAME").unwrap_or_default(), super::essai().as_deref());
    if !cible.present() {
        return;
    }
    let args = args_disk_low(lecteur, pourcent, recuperable);
    let _ = std::thread::Builder::new().name("eco-disk-low".into()).spawn(move || {
        let _ = client::emettre(&cible, "disk.low", &args, BUDGET);
    });
}

/// Total et libre du lecteur d'un chemin, en octets (le libre total du volume, pas celui du quota de l'utilisateur)
pub fn espace_du_lecteur(racine: &str) -> Option<(u64, u64)> {
    let (mut libre, mut total) = (0u64, 0u64);
    // SAFETY: `HSTRING` terminée par 0 qui vit pendant l'appel ; les sorties sont des variables locales
    let ok = unsafe {
        windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW(&windows::core::HSTRING::from(racine), None, Some(&mut total), Some(&mut libre)).is_ok()
    };
    ok.then_some((total, libre))
}

/// Après une analyse automatique : alerte si le lecteur système dépasse le seuil du réglage `disque_alerte_pourcent`
pub fn alerter_si_plein(recuperable: u64) {
    let seuil = crate::reglages::actuels().disque_alerte_pourcent;
    if seuil == 0 {
        return;
    }
    let systeme = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into());
    let Some(lecteur) = lecteur_de(&systeme) else { return };
    let Some((total, libre)) = espace_du_lecteur(&format!("{lecteur}\\")) else { return };
    if let Some(p) = pourcent_utilise(total, libre) {
        if doit_alerter(p, seuil) {
            annoncer(&lecteur, p, (recuperable > 0).then_some(recuperable));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_pourcentage_est_arrondi_et_borne() {
        assert_eq!(pourcent_utilise(0, 0), None);
        assert_eq!(pourcent_utilise(1000, 80), Some(92));
        assert_eq!(pourcent_utilise(1000, 1000), Some(0));
        assert_eq!(pourcent_utilise(1000, 5000), Some(0), "libre > total : jamais négatif");
        assert_eq!(pourcent_utilise(1000, 0), Some(100));
    }

    #[test]
    fn le_seuil_decide_et_zero_coupe_tout() {
        assert!(!doit_alerter(89, 90));
        assert!(doit_alerter(90, 90));
        assert!(!doit_alerter(100, 0), "0 = jamais");
    }

    #[test]
    fn le_lecteur_vient_d_un_chemin_a_lettre() {
        assert_eq!(lecteur_de("c:\\Windows").as_deref(), Some("C:"));
        assert_eq!(lecteur_de("C:").as_deref(), Some("C:"));
        assert_eq!(lecteur_de("\\\\srv\\part"), None);
        assert_eq!(lecteur_de(""), None);
    }

    #[test]
    fn les_args_n_ont_ni_chemin_ni_nom() {
        assert_eq!(args_disk_low("C:", 92, Some(15_032_385_536)), "{\"drive\":\"C:\",\"usedPercent\":92,\"reclaimableBytes\":15032385536}");
        assert_eq!(args_disk_low("d:\\secret\\x", 120, None), "{\"drive\":\"D:\",\"usedPercent\":100}");
        let a = args_disk_low("C:", 90, Some(1));
        use crate::eco::json::{analyser_json, champ, Json};
        let Some(Json::Objet(o)) = analyser_json(&a) else { panic!("json illisible : {a}") };
        assert!(matches!(champ(&o, "drive"), Some(Json::Texte(t)) if t == "C:"));
    }
}
