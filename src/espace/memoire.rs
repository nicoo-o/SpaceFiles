// Page MÉMOIRE de ESPACE (E8) : les programmes qui occupent le plus de mémoire, regroupés par exécutable (un navigateur
// et ses dizaines de processus font une seule ligne). Le chiffre est la mémoire privée de travail, celle de la colonne
// « Mémoire » du Gestionnaire des tâches. On peut fermer un groupe après confirmation ; jamais de bouton « libérer la
// RAM » (décision du plan : ce genre d'outil ne fait que vider le cache et ralentit tout).
// Fermer = `TerminateProcess` : les données non enregistrées sont perdues, la carte de confirmation le dit. Les
// processus de Windows, le shell et SpaceFiles lui-même sont refusés (`est_protege`), avant tout appel système.

use std::collections::HashMap;
use windows::Win32::Foundation::CloseHandle;
use windows::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS};
use windows::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX2};
use windows::Win32::System::Threading::{OpenProcess, TerminateProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE};

/// Nombre de groupes gardés (les plus gros) : au-delà, ce sont des miettes
const GROUPES_MAX: usize = 60;
/// Mémoire sous laquelle un groupe n'est pas montré (octets)
const SEUIL: u64 = 8 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Processus {
    pub pid: u32,
    pub exe: String,
    pub prive: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Groupe {
    /// Nom de l'exécutable, tel que Windows le donne (« chrome.exe »)
    pub exe: String,
    pub pids: Vec<u32>,
    pub octets: u64,
}

impl Groupe {
    /// Nom lisible : l'exécutable sans « .exe », première lettre en majuscule
    pub fn nom(&self) -> String {
        let base = self.exe.strip_suffix(".exe").or_else(|| self.exe.strip_suffix(".EXE")).unwrap_or(&self.exe);
        let mut c = base.chars();
        c.next().map_or(String::new(), |p| p.to_uppercase().chain(c).collect())
    }
}

/// Processus qu'on ne ferme jamais : le système, le shell, les services, et SpaceFiles
pub fn est_protege(exe: &str) -> bool {
    const NOMS: [&str; 28] = [
        "system", "system idle process", "registry", "memcompression", "smss.exe", "csrss.exe", "wininit.exe", "winlogon.exe", "services.exe", "lsass.exe",
        "svchost.exe", "dwm.exe", "explorer.exe", "fontdrvhost.exe", "sihost.exe", "ctfmon.exe", "taskhostw.exe", "runtimebroker.exe", "searchhost.exe",
        "startmenuexperiencehost.exe", "shellexperiencehost.exe", "spacefiles.exe",
        // fermer ces groupes tuerait toutes les consoles (dont le terminal de SpaceFiles) ou toutes les applis UWP
        "conhost.exe", "openconsole.exe", "dllhost.exe", "textinputhost.exe", "applicationframehost.exe", "windowsterminal.exe",
    ];
    NOMS.iter().any(|n| exe.eq_ignore_ascii_case(n))
}

/// Regroupe par exécutable (sans tenir compte de la casse), du plus gros au plus petit ; les petits groupes tombent
pub fn regrouper(v: Vec<Processus>) -> Vec<Groupe> {
    let mut par_nom: HashMap<String, Groupe> = HashMap::new();
    for p in v {
        let g = par_nom.entry(p.exe.to_lowercase()).or_insert_with(|| Groupe { exe: p.exe.clone(), pids: Vec::new(), octets: 0 });
        g.pids.push(p.pid);
        g.octets += p.prive;
    }
    let mut r: Vec<Groupe> = par_nom.into_values().filter(|g| g.octets >= SEUIL).collect();
    crate::tri::trier_par(&mut r, |a, b| b.octets.cmp(&a.octets).then_with(|| a.exe.to_lowercase().cmp(&b.exe.to_lowercase())));
    r.truncate(GROUPES_MAX);
    r
}

fn nom_exe(e: &PROCESSENTRY32W) -> String {
    let n = e.szExeFile.iter().position(|&c| c == 0).unwrap_or(e.szExeFile.len());
    String::from_utf16_lossy(&e.szExeFile[..n])
}

/// Tous les processus (pid, exécutable) à cet instant
fn processus_vivants() -> Vec<(u32, String)> {
    let mut v = Vec::new();
    // SAFETY : l'instantané est un handle propre à cette fonction, fermé avant de sortir ; `PROCESSENTRY32W` est initialisé
    // avec sa taille (`dwSize`), exigée par Process32FirstW.
    unsafe {
        let Ok(h) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return v };
        let mut e = PROCESSENTRY32W { dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        if Process32FirstW(h, &mut e).is_ok() {
            loop {
                v.push((e.th32ProcessID, nom_exe(&e)));
                if Process32NextW(h, &mut e).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(h);
    }
    v
}

/// Mémoire privée de travail d'un processus ; `None` si on ne peut pas l'interroger (processus d'un autre compte, protégé)
fn memoire_privee(pid: u32) -> Option<u64> {
    // SAFETY : handle limité aux questions, fermé avant de sortir ; la structure EX2 commence par celle de
    // PROCESS_MEMORY_COUNTERS (même début, `cb` donne la taille réelle du tampon que Windows peut remplir).
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut c = PROCESS_MEMORY_COUNTERS_EX2 { cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX2>() as u32, ..Default::default() };
        let ok = GetProcessMemoryInfo(h, std::ptr::addr_of_mut!(c).cast::<PROCESS_MEMORY_COUNTERS>(), c.cb).is_ok();
        let _ = CloseHandle(h);
        ok.then_some(c.PrivateWorkingSetSize as u64)
    }
}

/// Les plus gros consommateurs, regroupés. Lecture seule, quelques dizaines de millisecondes.
pub fn lire() -> Vec<Groupe> {
    let moi = std::process::id();
    let v = processus_vivants().into_iter().filter(|(pid, _)| *pid != 0 && *pid != moi).filter_map(|(pid, exe)| memoire_privee(pid).map(|prive| Processus { pid, exe, prive })).collect();
    regrouper(v)
}

/// Ferme le processus `pid` si son exécutable est toujours `exe` (le pid a pu être réattribué depuis la lecture) et s'il
/// n'est pas protégé. Rend vrai si le processus a été terminé.
#[cfg(test)]
pub fn fermer_processus(pid: u32, exe: &str) -> bool {
    fermer_avec(pid, exe, &processus_vivants())
}

/// Même chose avec un instantané déjà pris (un seul pour tout un groupe)
fn fermer_avec(pid: u32, exe: &str, vivants: &[(u32, String)]) -> bool {
    if est_protege(exe) || pid == 0 || pid == std::process::id() {
        return false;
    }
    if !vivants.iter().any(|(p, n)| *p == pid && n.eq_ignore_ascii_case(exe)) {
        return false;
    }
    // SAFETY : handle limité à la fin du processus, fermé avant de sortir.
    unsafe {
        let Ok(h) = OpenProcess(PROCESS_TERMINATE, false, pid) else { return false };
        let ok = TerminateProcess(h, 1).is_ok();
        let _ = CloseHandle(h);
        ok
    }
}

/// Ferme tous les processus d'un groupe ; rend (fermés, refusés ou échoués)
pub fn fermer(g: &Groupe) -> (usize, usize) {
    let vivants = processus_vivants();
    let fermes = g.pids.iter().filter(|&&pid| fermer_avec(pid, &g.exe, &vivants)).count();
    (fermes, g.pids.len() - fermes)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(pid: u32, exe: &str, mo: u64) -> Processus {
        Processus { pid, exe: exe.into(), prive: mo * 1024 * 1024 }
    }

    #[test]
    fn la_garde_refuse_le_systeme_le_shell_et_soi_meme() {
        for exe in ["csrss.exe", "CSRSS.EXE", "explorer.exe", "svchost.exe", "lsass.exe", "dwm.exe", "SpaceFiles.exe", "System", "Registry", "winlogon.exe"] {
            assert!(est_protege(exe), "{exe} doit être protégé");
        }
        for exe in ["chrome.exe", "notepad.exe", "spacenotch.exe", "code.exe"] {
            assert!(!est_protege(exe), "{exe} n'est pas protégé");
        }
        // La garde agit avant tout appel système : même un pid réel est refusé
        assert!(!fermer_processus(4, "System"));
        assert!(!fermer_processus(std::process::id(), "spacefiles.exe"));
        assert!(!fermer_processus(0, "chrome.exe"));
    }

    #[test]
    fn regroupement_par_executable_du_plus_gros_au_plus_petit() {
        let g = regrouper(vec![p(1, "chrome.exe", 300), p(2, "Chrome.exe", 500), p(3, "code.exe", 600), p(4, "petit.exe", 2), p(5, "gros.exe", 1000)]);
        let noms: Vec<_> = g.iter().map(|g| g.exe.as_str()).collect();
        assert_eq!(noms, ["gros.exe", "chrome.exe", "code.exe"], "petit.exe sous le seuil, chrome regroupé malgré la casse");
        assert_eq!(g[1].pids, vec![1, 2]);
        assert_eq!(g[1].octets, 800 * 1024 * 1024);
    }

    #[test]
    fn nom_lisible_du_groupe() {
        let g = Groupe { exe: "chrome.exe".into(), pids: vec![1], octets: 0 };
        assert_eq!(g.nom(), "Chrome");
        let v = Groupe { exe: "sans_extension".into(), pids: vec![], octets: 0 };
        assert_eq!(v.nom(), "Sans_extension");
    }

    /// Un vrai processus jetable : il apparaît dans la lecture, `fermer_processus` le termine, et un mauvais nom est refusé
    #[test]
    fn fermer_un_processus_de_test() {
        use std::os::windows::process::CommandExt;
        let mut enfant = std::process::Command::new("ping.exe").args(["-n", "60", "127.0.0.1"]).creation_flags(0x0800_0000).stdout(std::process::Stdio::null()).spawn().expect("ping.exe");
        let pid = enfant.id();
        assert!(memoire_privee(pid).is_some(), "la mémoire du processus de test se lit");
        assert!(!fermer_processus(pid, "autre.exe"), "un nom qui ne correspond pas est refusé");
        assert!(enfant.try_wait().unwrap().is_none(), "il tourne encore");
        assert!(fermer_processus(pid, "ping.exe"));
        let fini = enfant.wait().expect("fin du processus");
        assert_eq!(fini.code(), Some(1), "terminé par TerminateProcess avec le code 1");
    }

    #[test]
    #[ignore = "lit les vrais processus de la machine"]
    fn lecture_reelle() {
        let t = std::time::Instant::now();
        let g = lire();
        eprintln!("{} groupes en {:?}", g.len(), t.elapsed());
        for x in g.iter().take(12) {
            eprintln!("{:>8} Mo  {} ({} processus)", x.octets / 1024 / 1024, x.exe, x.pids.len());
        }
        assert!(!g.is_empty());
    }
}
