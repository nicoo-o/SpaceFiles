// Page OUTILS : quatre actions de ménage du système, chacune derrière une carte de confirmation (aucune ne part sur un
// seul geste), toutes d'une liste fermée (`Outil`), jamais de chemin ni de commande saisis.
//
// - Composants Windows et points de restauration : exécutés par le processus élevé (`admin.rs`, UAC à chaque fois).
// - Docker (`docker system prune -f`) : sans élévation, exécutable cherché par chemin absolu, sans `-a` ni volumes.
// - Compactage des disques virtuels (`.vhdx` de Docker et de WSL) : `wsl --shutdown` puis `diskpart` dans le processus
//   élevé, qui recalcule lui-même la liste des fichiers (aucun chemin ne passe en argument).
// Décisions de l'auteur du 23/11/2026 : les quatre familles sont voulues ; pas de `/ResetBase` ; plafond des points de
// restauration fixé à 5 Go (`PLAFOND_RESTAURATION`).

use std::path::{Path, PathBuf};

/// Les seuls outils de la page
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Outil {
    Composants,
    Restauration,
    Docker,
    Vhdx,
}

pub const OUTILS: [Outil; 4] = [Outil::Composants, Outil::Restauration, Outil::Docker, Outil::Vhdx];

/// Taille maximale gardée pour les points de restauration après réduction (Go)
pub const PLAFOND_RESTAURATION_GO: u64 = 5;

impl Outil {
    pub fn libelle(self) -> &'static str {
        match self {
            Outil::Composants => "Nettoyer les composants Windows",
            Outil::Restauration => "Réduire les points de restauration",
            Outil::Docker => "Docker : purger ce qui ne sert plus",
            Outil::Vhdx => "Compacter les disques virtuels (Docker, WSL)",
        }
    }

    pub fn detail(self) -> &'static str {
        match self {
            Outil::Composants => "DISM StartComponentCleanup · administrateur · peut durer plusieurs minutes",
            Outil::Restauration => "Garde 5 Go au plus pour les points de restauration · administrateur",
            Outil::Docker => "docker system prune -f · conteneurs arrêtés, réseaux et images orphelines",
            Outil::Vhdx => "Arrête WSL et Docker, puis diskpart compacte chaque .vhdx · administrateur",
        }
    }

    /// Ce que la carte de confirmation dit de la conséquence (une phrase par ligne)
    pub fn avertissement(self) -> [&'static str; 2] {
        match self {
            Outil::Composants => ["Windows retire les anciennes versions de ses composants (sans /ResetBase).", "Les mises à jour déjà installées ne peuvent plus être désinstallées une à une ; Windows reste réparable."],
            Outil::Restauration => ["Les points de restauration les plus anciens sont supprimés jusqu'à passer sous 5 Go.", "Ce n'est pas annulable : on ne pourra plus revenir à ces dates."],
            Outil::Docker => ["Supprime les conteneurs arrêtés, les réseaux inutilisés et les images sans nom.", "Ni les volumes ni les images étiquetées ne sont touchés. Docker Desktop doit tourner."],
            Outil::Vhdx => ["WSL et Docker sont arrêtés : les terminaux et conteneurs en cours sont coupés.", "Le contenu des disques n'est pas modifié ; seul l'espace vide est rendu à Windows."],
        }
    }

    pub fn eleve(self) -> bool {
        !matches!(self, Outil::Docker)
    }
}

/// Un nom de fichier que `diskpart` peut recevoir entre guillemets sans risque d'injection de commande
pub fn chemin_sur_pour_diskpart(p: &Path) -> bool {
    let s = p.to_string_lossy();
    s.to_ascii_lowercase().ends_with(".vhdx") && !s.chars().any(|c| c == '"' || c == '\r' || c == '\n' || c == '\0' || c.is_control())
}

/// Les `.vhdx` connus sous ce dossier local : Docker (deux emplacements) et chaque distribution WSL des paquets.
/// Seuls les fichiers qui existent et dont le chemin est sûr pour `diskpart` sont rendus.
pub fn candidats_vhdx(local: &Path) -> Vec<PathBuf> {
    let mut v = vec![local.join("Docker\\wsl\\disk\\docker_data.vhdx"), local.join("Docker\\wsl\\data\\ext4.vhdx")];
    if let Ok(lecture) = std::fs::read_dir(local.join("Packages")) {
        let mut paquets: Vec<PathBuf> = lecture.flatten().map(|e| e.path().join("LocalState").join("ext4.vhdx")).collect();
        paquets.sort();
        v.extend(paquets);
    }
    v.retain(|p| p.is_file() && chemin_sur_pour_diskpart(p));
    v
}

/// Total des tailles de ces fichiers (ceux qui ne se lisent pas comptent 0)
pub fn taille_totale(v: &[PathBuf]) -> u64 {
    v.iter().filter_map(|p| std::fs::metadata(p).ok()).map(|m| m.len()).sum()
}

/// Le script `diskpart` d'un disque : lu sur l'entrée standard, jamais écrit dans un fichier
pub fn script_diskpart(p: &Path) -> String {
    format!("select vdisk file=\"{}\"\r\nattach vdisk readonly\r\ncompact vdisk\r\ndetach vdisk\r\nexit\r\n", p.display())
}

/// Dossier local de l'utilisateur d'après le Shell (jamais la variable d'environnement)
pub fn dossier_local() -> Option<PathBuf> {
    use windows::Win32::UI::Shell::FOLDERID_LocalAppData;
    crate::systeme::dossier_connu(&FOLDERID_LocalAppData).map(PathBuf::from)
}

/// `docker.exe` de Docker Desktop, par chemin absolu sous Program Files (jamais le PATH)
pub fn docker_exe() -> Option<PathBuf> {
    use windows::Win32::UI::Shell::FOLDERID_ProgramFiles;
    let p = PathBuf::from(crate::systeme::dossier_connu(&FOLDERID_ProgramFiles)?).join("Docker\\Docker\\resources\\bin\\docker.exe");
    p.is_file().then_some(p)
}

/// La ligne « Total reclaimed space: 1.2GB » de `docker system prune`, ou la dernière ligne utile
pub fn resume_docker(sortie: &str) -> String {
    sortie
        .lines()
        .map(str::trim)
        .find(|l| l.to_lowercase().starts_with("total reclaimed space"))
        .or_else(|| sortie.lines().map(str::trim).rfind(|l| !l.is_empty()))
        .unwrap_or("aucune sortie")
        .chars()
        .take(160)
        .collect()
}

/// `docker system prune -f` (fil de fond). Rend le message à afficher.
pub fn purger_docker() -> String {
    use std::os::windows::process::CommandExt;
    let Some(exe) = docker_exe() else { return "Docker Desktop est introuvable (docker.exe)".into() };
    match std::process::Command::new(exe).args(["system", "prune", "-f"]).creation_flags(0x0800_0000).stdin(std::process::Stdio::null()).output() {
        Ok(o) if o.status.success() => format!("Docker : {}", resume_docker(&String::from_utf8_lossy(&o.stdout))),
        Ok(o) => {
            let e = String::from_utf8_lossy(&o.stderr);
            format!("Docker : échec ({}) — Docker Desktop tourne-t-il ?", resume_docker(&e))
        }
        Err(e) => format!("Docker : lancement impossible ({e})"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_liste_est_fermee_et_dit_ce_qui_exige_l_administrateur() {
        assert_eq!(OUTILS.len(), 4);
        assert!(Outil::Composants.eleve() && Outil::Restauration.eleve() && Outil::Vhdx.eleve());
        assert!(!Outil::Docker.eleve(), "docker prune ne demande pas l'UAC");
        for o in OUTILS {
            assert!(!o.libelle().is_empty() && !o.detail().is_empty());
            assert!(o.avertissement().iter().all(|l| !l.is_empty()));
        }
    }

    #[test]
    fn diskpart_ne_recoit_que_des_chemins_vhdx_sans_guillemet_ni_saut_de_ligne() {
        assert!(chemin_sur_pour_diskpart(Path::new("C:\\Users\\a\\Docker\\wsl\\disk\\docker_data.vhdx")));
        assert!(chemin_sur_pour_diskpart(Path::new("C:\\x\\ext4.VHDX")));
        assert!(!chemin_sur_pour_diskpart(Path::new("C:\\x\\ext4.vhd")));
        assert!(!chemin_sur_pour_diskpart(Path::new("C:\\x\"\r\nclean all\r\n\\a.vhdx")));
        assert!(!chemin_sur_pour_diskpart(Path::new("C:\\x\\a\nb.vhdx")));
    }

    #[test]
    fn les_candidats_viennent_du_dossier_local_et_existent() {
        let d = std::env::temp_dir().join(format!("sf-vhdx-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let docker = d.join("Docker\\wsl\\disk");
        let wsl = d.join("Packages\\Ubuntu_abc\\LocalState");
        let autre = d.join("Packages\\Autre_x\\LocalState");
        for dossier in [&docker, &wsl, &autre] {
            std::fs::create_dir_all(dossier).unwrap();
        }
        std::fs::write(docker.join("docker_data.vhdx"), vec![0u8; 10]).unwrap();
        std::fs::write(wsl.join("ext4.vhdx"), vec![0u8; 20]).unwrap();
        std::fs::write(autre.join("notes.txt"), b"x").unwrap();
        let v = candidats_vhdx(&d);
        assert_eq!(v.len(), 2, "docker_data.vhdx et l'ext4 de WSL ; ni le .txt ni les chemins absents : {v:?}");
        assert_eq!(taille_totale(&v), 30);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn le_script_diskpart_compacte_en_lecture_seule_puis_detache() {
        let s = script_diskpart(Path::new("C:\\a\\ext4.vhdx"));
        assert_eq!(s, "select vdisk file=\"C:\\a\\ext4.vhdx\"\r\nattach vdisk readonly\r\ncompact vdisk\r\ndetach vdisk\r\nexit\r\n");
    }

    #[test]
    fn le_resume_docker_prend_la_ligne_d_espace_rendu() {
        assert_eq!(resume_docker("Deleted Containers:\nabc\n\nTotal reclaimed space: 1.2GB\n"), "Total reclaimed space: 1.2GB");
        assert_eq!(resume_docker("rien d'utile\nderniere ligne\n"), "derniere ligne");
        assert_eq!(resume_docker(""), "aucune sortie");
    }
}
