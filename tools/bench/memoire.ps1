# Étape O2 : mémoire de la fenêtre et du résident, avec sa décomposition (faux profil, bureau Windows à part, sans souris ni focus).
# Pour chaque lancement :
#  - SPACEFILES_MESURE_DEMARRAGE pose les repères du démarrage ; chaque repère porte aussi la mémoire privée et le working set
#    notés par l'exe à cet instant (src/chrono_demarrage.rs) : le coût de chaque étape d'initialisation ;
#  - après -Repos secondes : mémoire privée, working set, fils, handles (Get-Process) ;
#  - au premier essai de chaque taille (et du résident) : relevé détaillé, lecture seule du processus lancé ici :
#      * mémoire privée validée (MEM_COMMIT + MEM_PRIVATE) regroupée par réservation (base d'allocation), avec la part résidente
#        (QueryWorkingSetEx), la protection, et l'étiquette « pile » (pile d'un fil) ou « tas » (tas de processus, liste du PEB) ;
#      * fils : identifiant, nom (GetThreadDescription : les fils Rust nommés par thread::Builder), module de l'adresse de départ.
# Ne ferme que les processus lancés ici (par identifiant). Aucune entrée souris ni clavier.
# Lancer par -Command (piège de -File avec un tableau, voir le brief O2) :
#   powershell -NoProfile -ExecutionPolicy Bypass -Command "& '.\tools\bench\memoire.ps1' -Exe '<exe>' -Tailles 0,1000,10000 -Essais 5"
param(
    [string]$Exe = (Join-Path $PSScriptRoot '..\..\target\release\spacefiles.exe'),
    [int[]]$Tailles = @(0, 1000, 10000),
    [int]$Essais = 5,
    [int]$Repos = 30,
    [switch]$SansResident,
    [switch]$SansFenetre,
    # Sans ce commutateur, chaque faux profil reçoit une analyse automatique de l'espace datée de maintenant (le cas courant : elle
    # ne tourne qu'une fois par 24 h) ; avec, l'analyse part à chaque lancement (premier lancement du jour, profil neuf)
    [switch]$AvecAnalyse,
    # Diagnostic : réglage « animations = false » dans le faux profil (pas d'ouverture animée, ni fondus, ni ressorts)
    [switch]$SansAnimations,
    [string]$Brut = '',
    # Comparaison (plancher) : -Exe est un autre programme, lancé -Essais fois avec ces arguments sur le même bureau à part, puis
    # mesuré et détaillé comme la fenêtre ; ni faux profil ni dossier de test, -Tailles et le résident sont ignorés
    [string]$Comparer = $null
)
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'commun.ps1')
Add-Type -TypeDefinition @"
using System; using System.Collections.Generic; using System.Runtime.InteropServices; using System.Text;
public static class NeMemoire {
    [StructLayout(LayoutKind.Sequential)]
    struct MBI { public ulong BaseAddress, AllocationBase; public uint AllocationProtect, Align1; public ulong RegionSize; public uint State, Protect, Type, Align2; }
    [StructLayout(LayoutKind.Sequential)]
    struct WSEX { public IntPtr VirtualAddress; public IntPtr Attributes; }
    [StructLayout(LayoutKind.Sequential)]
    struct PBI { public IntPtr ExitStatus, PebBaseAddress, AffinityMask, BasePriority, UniqueProcessId, InheritedFrom; }
    [StructLayout(LayoutKind.Sequential)]
    struct TBI { public int ExitStatus; public IntPtr TebBaseAddress, ClientPid, ClientTid, AffinityMask; public int Priority, BasePriority; }
    [StructLayout(LayoutKind.Sequential)]
    struct MODINFO { public IntPtr Base; public uint Size; public IntPtr Entry; }
    [DllImport("kernel32.dll", SetLastError = true)] static extern IntPtr OpenProcess(uint acces, bool h, int pid);
    [DllImport("kernel32.dll", SetLastError = true)] static extern IntPtr OpenThread(uint acces, bool h, int tid);
    [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr h);
    [DllImport("kernel32.dll")] static extern IntPtr VirtualQueryEx(IntPtr p, IntPtr adr, out MBI m, IntPtr taille);
    [DllImport("kernel32.dll")] static extern bool ReadProcessMemory(IntPtr p, IntPtr adr, byte[] tampon, IntPtr taille, out IntPtr lus);
    [DllImport("kernel32.dll", CharSet = CharSet.Unicode)] static extern int GetThreadDescription(IntPtr t, out IntPtr texte);
    [DllImport("kernel32.dll")] static extern IntPtr LocalFree(IntPtr p);
    [DllImport("psapi.dll")] static extern bool QueryWorkingSetEx(IntPtr p, [In, Out] WSEX[] t, int taille);
    [DllImport("psapi.dll", SetLastError = true)] static extern bool EnumProcessModulesEx(IntPtr p, [Out] IntPtr[] m, int taille, out int requis, uint filtre);
    [DllImport("psapi.dll", CharSet = CharSet.Unicode)] static extern uint GetModuleBaseNameW(IntPtr p, IntPtr m, StringBuilder s, int n);
    [DllImport("psapi.dll")] static extern bool GetModuleInformation(IntPtr p, IntPtr m, out MODINFO i, int taille);
    [StructLayout(LayoutKind.Sequential)]
    struct PMC2 { public uint cb, PageFaultCount; public UIntPtr PeakWorkingSetSize, WorkingSetSize, QuotaPeakPagedPoolUsage, QuotaPagedPoolUsage, QuotaPeakNonPagedPoolUsage, QuotaNonPagedPoolUsage, PagefileUsage, PeakPagefileUsage, PrivateUsage, PrivateWorkingSetSize; public ulong SharedCommitUsage; }
    [DllImport("psapi.dll")] static extern bool GetProcessMemoryInfo(IntPtr p, ref PMC2 c, uint taille);
    // Working set privé (pages que ce processus est seul à tenir en mémoire vive) ; -1 si illisible
    public static long WsPrive(int pid) {
        IntPtr p = OpenProcess(0x1000, false, pid); // QUERY_LIMITED_INFORMATION
        if (p == IntPtr.Zero) return -1;
        var c = new PMC2(); c.cb = (uint)Marshal.SizeOf(typeof(PMC2));
        long r = GetProcessMemoryInfo(p, ref c, c.cb) ? (long)c.PrivateWorkingSetSize.ToUInt64() : -1;
        CloseHandle(p);
        return r;
    }
    [DllImport("ntdll.dll")] static extern int NtQueryInformationProcess(IntPtr p, int classe, out PBI i, int taille, out int lus);
    [DllImport("ntdll.dll")] static extern int NtQueryInformationThread(IntPtr t, int classe, out TBI i, int taille, out int lus);
    [DllImport("ntdll.dll")] static extern int NtQueryInformationThread(IntPtr t, int classe, out IntPtr i, int taille, out int lus);

    static long Lire64(IntPtr p, ulong adr) {
        var b = new byte[8]; IntPtr lus;
        return ReadProcessMemory(p, (IntPtr)(long)adr, b, (IntPtr)8, out lus) ? BitConverter.ToInt64(b, 0) : 0;
    }
    static int Lire32(IntPtr p, ulong adr) {
        var b = new byte[4]; IntPtr lus;
        return ReadProcessMemory(p, (IntPtr)(long)adr, b, (IntPtr)4, out lus) ? BitConverter.ToInt32(b, 0) : 0;
    }
    static List<Tuple<ulong, ulong, string>> Modules(IntPtr p) {
        var l = new List<Tuple<ulong, ulong, string>>();
        var m = new IntPtr[1024]; int requis;
        if (!EnumProcessModulesEx(p, m, m.Length * IntPtr.Size, out requis, 3)) return l;
        for (int i = 0; i < Math.Min(m.Length, requis / IntPtr.Size); i++) {
            var s = new StringBuilder(260); GetModuleBaseNameW(p, m[i], s, 260);
            MODINFO mi; GetModuleInformation(p, m[i], out mi, Marshal.SizeOf(typeof(MODINFO)));
            l.Add(Tuple.Create((ulong)mi.Base.ToInt64(), (ulong)mi.Size, s.ToString()));
        }
        return l;
    }
    static string ModuleDe(List<Tuple<ulong, ulong, string>> mods, ulong a) {
        foreach (var m in mods) if (a >= m.Item1 && a < m.Item1 + m.Item2) return m.Item3 + "+0x" + (a - m.Item1).ToString("x");
        return "0x" + a.ToString("x");
    }
    // Fils : "tid|nom|départ|base de pile" ; base de pile = DeallocationStack du TEB (début de la réservation de la pile)
    public static string[] Fils(int pid, int[] tids) {
        var res = new List<string>();
        IntPtr p = OpenProcess(0x0410, false, pid); // QUERY_INFORMATION | VM_READ
        if (p == IntPtr.Zero) return res.ToArray();
        var mods = Modules(p);
        foreach (int tid in tids) {
            IntPtr t = OpenThread(0x0040 | 0x0800, false, tid); // QUERY_INFORMATION | QUERY_LIMITED_INFORMATION
            if (t == IntPtr.Zero) { res.Add(tid + "|?|?|0"); continue; }
            string nom = ""; IntPtr texte;
            if (GetThreadDescription(t, out texte) >= 0 && texte != IntPtr.Zero) { nom = Marshal.PtrToStringUni(texte); LocalFree(texte); }
            IntPtr depart; int lus; string dep = "?";
            if (NtQueryInformationThread(t, 9, out depart, IntPtr.Size, out lus) == 0) dep = ModuleDe(mods, (ulong)depart.ToInt64());
            TBI tbi; long pile = 0;
            if (NtQueryInformationThread(t, 0, out tbi, Marshal.SizeOf(typeof(TBI)), out lus) == 0)
                pile = Lire64(p, (ulong)tbi.TebBaseAddress.ToInt64() + 0x1478);
            res.Add(tid + "|" + nom + "|" + dep + "|" + pile);
            CloseHandle(t);
        }
        CloseHandle(p);
        return res.ToArray();
    }
    // Réservations de mémoire privée validée : "base|validé|résident|protections|étiquette|régions", triées par taille validée.
    // `piles` : bases de pile des fils ; les tas viennent du PEB (ProcessHeaps, NumberOfHeaps).
    public static string[] Regions(int pid, long[] piles) {
        IntPtr p = OpenProcess(0x0410, false, pid);
        if (p == IntPtr.Zero) return new string[0];
        var tas = new HashSet<ulong>();
        PBI pbi; int lus;
        if (NtQueryInformationProcess(p, 0, out pbi, Marshal.SizeOf(typeof(PBI)), out lus) == 0) {
            ulong peb = (ulong)pbi.PebBaseAddress.ToInt64();
            int n = Lire32(p, peb + 0xE8); ulong liste = (ulong)Lire64(p, peb + 0xF0);
            for (int i = 0; i < n && i < 256; i++) tas.Add((ulong)Lire64(p, liste + (ulong)(8 * i)));
        }
        var pileSet = new HashSet<ulong>(); foreach (var x in piles) pileSet.Add((ulong)x);
        var valide = new Dictionary<ulong, ulong>(); var resident = new Dictionary<ulong, ulong>();
        var prot = new Dictionary<ulong, HashSet<string>>(); var nb = new Dictionary<ulong, int>();
        ulong a = 0; MBI m;
        while (a < 0x7FFFFFFF0000UL && VirtualQueryEx(p, (IntPtr)(long)a, out m, (IntPtr)Marshal.SizeOf(typeof(MBI))) != IntPtr.Zero) {
            if (m.State == 0x1000 && m.Type == 0x20000) {
                ulong b = m.AllocationBase;
                if (!valide.ContainsKey(b)) { valide[b] = 0; resident[b] = 0; prot[b] = new HashSet<string>(); nb[b] = 0; }
                valide[b] += m.RegionSize; nb[b]++; prot[b].Add("0x" + m.Protect.ToString("x"));
                // Part résidente, par paquets de 4096 pages
                ulong pages = m.RegionSize / 4096;
                for (ulong d = 0; d < pages; d += 4096) {
                    int k = (int)Math.Min(4096UL, pages - d);
                    var t = new WSEX[k];
                    for (int j = 0; j < k; j++) t[j].VirtualAddress = (IntPtr)(long)(m.BaseAddress + (d + (ulong)j) * 4096);
                    if (QueryWorkingSetEx(p, t, k * Marshal.SizeOf(typeof(WSEX))))
                        foreach (var e in t) if ((e.Attributes.ToInt64() & 1) != 0) resident[b] += 4096;
                }
            }
            ulong suivant = m.BaseAddress + m.RegionSize;
            if (suivant <= a) break;
            a = suivant;
        }
        CloseHandle(p);
        var res = new List<string>();
        foreach (var kv in valide) {
            string etiq = pileSet.Contains(kv.Key) ? "pile" : (tas.Contains(kv.Key) ? "tas" : "");
            res.Add(kv.Key.ToString("x") + "|" + kv.Value + "|" + resident[kv.Key] + "|" + string.Join(",", prot[kv.Key]) + "|" + etiq + "|" + nb[kv.Key]);
        }
        res.Sort((x, y) => long.Parse(y.Split('|')[1]).CompareTo(long.Parse(x.Split('|')[1])));
        return res.ToArray();
    }
    // Pages inscriptibles des modules (sections .data copiées à l'écriture : comptées dans la mémoire privée dès le chargement)
    // et des vues partagées inscriptibles : "module|validé" par module, plus "(vues partagées)|validé". Triées par taille.
    public static string[] Images(int pid) {
        IntPtr p = OpenProcess(0x0410, false, pid);
        if (p == IntPtr.Zero) return new string[0];
        var mods = Modules(p);
        var parMod = new Dictionary<string, ulong>();
        ulong a = 0; MBI m;
        while (a < 0x7FFFFFFF0000UL && VirtualQueryEx(p, (IntPtr)(long)a, out m, (IntPtr)Marshal.SizeOf(typeof(MBI))) != IntPtr.Zero) {
            uint pr = m.Protect & 0xFF;
            bool ecrit = pr == 0x04 || pr == 0x08 || pr == 0x40 || pr == 0x80;
            if (m.State == 0x1000 && ecrit && (m.Type == 0x1000000 || m.Type == 0x40000)) {
                string nom = "(vues partagées)";
                if (m.Type == 0x1000000) { nom = ModuleDe(mods, m.AllocationBase); int i = nom.IndexOf('+'); if (i > 0) nom = nom.Substring(0, i); }
                if (!parMod.ContainsKey(nom)) parMod[nom] = 0;
                parMod[nom] += m.RegionSize;
            }
            ulong suivant = m.BaseAddress + m.RegionSize;
            if (suivant <= a) break;
            a = suivant;
        }
        CloseHandle(p);
        var res = new List<string>();
        foreach (var kv in parMod) res.Add(kv.Key + "|" + kv.Value);
        res.Sort((x, y) => long.Parse(y.Split('|')[1]).CompareTo(long.Parse(x.Split('|')[1])));
        return res.ToArray();
    }
}
"@

$Exe = (Resolve-Path $Exe).Path
$racine = Join-Path $env:TEMP "ne-bench-memoire-$PID"
New-Item -ItemType Directory -Force $racine | Out-Null
Ouvrir-Bureau
$copie = Join-Path $racine 'spacefiles.exe'; Copy-Item $Exe $copie
$base = Join-Path $env:TEMP 'ne-bench-dossiers'
$dossiers = @{}
foreach ($n in $Tailles) {
    $d = Join-Path $base "d$n"
    $existant = if (Test-Path $d) { (Get-ChildItem $d -Force | Measure-Object).Count } else { -1 }
    if ($existant -ne $n) { "création du dossier de $n éléments..."; $existant = Creer-DossierTest $d $n }
    $dossiers[$n] = $d
}
# Analyse automatique « faite à l'instant » (src/espace/instantane.rs : en-tête, date en secondes Unix) : elle ne repart pas
function Poser-Profil([string]$chemin) {
    $pr = Poser-FauxProfil $chemin
    if (-not $AvecAnalyse) {
        $date = [DateTimeOffset]::UtcNow.ToUnixTimeSeconds()
        [IO.File]::WriteAllText((Join-Path $pr.Local 'SpaceFiles\analyse-auto.txt'), "SpaceFiles-analyse 1`ndate $date`n")
    }
    if ($SansAnimations) { [IO.File]::WriteAllText((Join-Path $pr.Roaming 'SpaceFiles\reglages.toml'), "animations = false`n") }
    $pr
}
function Fermer($p) { if ($p -and -not $p.HasExited) { Stop-Process -Id $p.Id -Force } }
function Mo($o) { [math]::Round($o / 1MB, 2) }

# Relevé détaillé du processus `pid` (lecture seule)
function Detail([int]$procId, [string]$titre) {
    $p = Get-Process -Id $procId
    $tids = @($p.Threads | % { $_.Id })
    $fils = [NeMemoire]::Fils($procId, $tids)
    $piles = @($fils | % { [long]($_.Split('|')[3]) })
    $regions = [NeMemoire]::Regions($procId, $piles)
    "--- détail : $titre (pid $procId) ---"
    $tot = 0L; $res = 0L; $parEtiq = @{}
    foreach ($r in $regions) {
        $c = $r.Split('|'); $v = [long]$c[1]; $tot += $v; $res += [long]$c[2]
        $e = if ($c[4]) { $c[4] } else { 'autre' }
        if (-not $parEtiq.ContainsKey($e)) { $parEtiq[$e] = @(0L, 0L, 0) }
        $parEtiq[$e] = @(($parEtiq[$e][0] + $v), ($parEtiq[$e][1] + [long]$c[2]), ($parEtiq[$e][2] + 1))
    }
    "privé validé (somme des régions) : {0} Mo, dont résident {1} Mo ; {2} réservations" -f (Mo $tot), (Mo $res), $regions.Count
    foreach ($k in $parEtiq.Keys | Sort-Object) { "  {0,-6} : {1,8} Mo validés, {2,8} Mo résidents, {3} réservations" -f $k, (Mo $parEtiq[$k][0]), (Mo $parEtiq[$k][1]), $parEtiq[$k][2] }
    "  30 plus grosses réservations (base | validé Mo | résident Mo | protections | étiquette | régions) :"
    foreach ($r in $regions | Select-Object -First 30) {
        $c = $r.Split('|'); "    {0,14} | {1,8} | {2,8} | {3,-22} | {4,-4} | {5}" -f $c[0], (Mo ([long]$c[1])), (Mo ([long]$c[2])), $c[3], $c[4], $c[5]
    }
    $petites = @($regions | ? { [long]($_.Split('|')[1]) -lt 1MB })
    "  réservations < 1 Mo : {0}, total {1} Mo" -f $petites.Count, (Mo (($petites | % { [long]($_.Split('|')[1]) } | Measure-Object -Sum).Sum))
    $images = [NeMemoire]::Images($procId)
    $totImg = ($images | ? { $_ -notmatch '^\(vues' } | % { [long]($_.Split('|')[1]) } | Measure-Object -Sum).Sum
    "  pages inscriptibles des modules (copie à l'écriture, comptées dans le privé) : {0} Mo ; les 12 plus gros :" -f (Mo $totImg)
    foreach ($x in $images | Select-Object -First 12) { $c = $x.Split('|'); "    {0,-30} {1,8} Mo" -f $c[0], (Mo ([long]$c[1])) }
    "  privé du processus (Get-Process) : {0} Mo = régions privées {1} + modules {2} + reste {3} Mo" -f (Mo $p.PrivateMemorySize64), (Mo $tot), (Mo $totImg), (Mo ($p.PrivateMemorySize64 - $tot - $totImg))
    "  fils ({0}) : tid | nom | départ" -f $fils.Count
    foreach ($f in $fils) { $c = $f.Split('|'); "    {0,6} | {1,-28} | {2}" -f $c[0], $c[1], $c[2] }
}

function Lire-Reperes([string]$fichier) {
    $r = @()
    if (Test-Path $fichier) { foreach ($l in [IO.File]::ReadAllLines($fichier)) { $c = $l.Split(';'); if ($c.Count -ge 5) { $r += [pscustomobject]@{ Nom = $c[0]; Ms = [double]$c[1]; Prive = [long]$c[3]; Ws = [long]$c[4] } } } }
    $r
}

if ($PSBoundParameters.ContainsKey('Comparer')) {
    $lignes = @()
    for ($i = 1; $i -le $Essais; $i++) {
        $p = Lancer-SansFocus $Exe $Comparer
        try {
            Start-Sleep -Seconds $Repos
            $p.Refresh()
            $l = [pscustomobject]@{ Essai = $i; PriveMo = (Mo $p.PrivateMemorySize64); WsMo = (Mo $p.WorkingSet64); WsPriveMo = (Mo ([NeMemoire]::WsPrive($p.Id))); Fils = $p.Threads.Count; Handles = $p.HandleCount }
            $lignes += $l
            "comparaison essai {0} : privé {1} Mo, WS {2} Mo (dont privé {3} Mo), {4} fils, {5} handles" -f $i, $l.PriveMo, $l.WsMo, $l.WsPriveMo, $l.Fils, $l.Handles
            if ($i -eq 1) { Detail $p.Id "comparaison après $Repos s" }
        } finally { Fermer $p }
        Start-Sleep -Seconds 1
    }
    "=== Résumé de la comparaison ($([IO.Path]::GetFileName($Exe)) $Comparer ; médiane / p95, n = $Essais, après $Repos s)"
    foreach ($c in 'PriveMo', 'WsMo', 'WsPriveMo', 'Fils', 'Handles') { "{0,-9} {1}" -f $c, (Texte-Resume (Resume-Valeurs ($lignes | % { $_.$c }))) }
    Fermer-Bureau
    return
}
$lignes = @(); $reperes = @()
if (-not $SansFenetre) {
    foreach ($n in $Tailles) {
        for ($i = 1; $i -le $Essais; $i++) {
            $null = Poser-Profil (Join-Path $racine "f$n-$i")
            $fichier = Join-Path $racine "reperes-$n-$i.txt"
            $env:SPACEFILES_MESURE_DEMARRAGE = $fichier
            $p = Lancer-SansFocus $copie "`"$($dossiers[$n])`""
            $env:SPACEFILES_MESURE_DEMARRAGE = $null
            try {
                Start-Sleep -Seconds $Repos
                $p.Refresh()
                $l = [pscustomobject]@{ Sorte = "fenetre-$n"; Essai = $i; PriveMo = (Mo $p.PrivateMemorySize64); WsMo = (Mo $p.WorkingSet64); WsPriveMo = (Mo ([NeMemoire]::WsPrive($p.Id))); Fils = $p.Threads.Count; Handles = $p.HandleCount }
                $lignes += $l
                "fenêtre N={0} essai {1} : privé {2} Mo, WS {3} Mo (dont privé {6} Mo), {4} fils, {5} handles" -f $n, $i, $l.PriveMo, $l.WsMo, $l.Fils, $l.Handles, $l.WsPriveMo
                if ($i -eq 1) { Detail $p.Id "fenêtre N=$n après $Repos s" }
            } finally { Fermer $p }
            foreach ($r in Lire-Reperes $fichier) { $reperes += [pscustomobject]@{ N = $n; Essai = $i; Nom = $r.Nom; Ms = $r.Ms; Prive = $r.Prive; Ws = $r.Ws } }
            Start-Sleep -Seconds 1
        }
    }
}
if (-not $SansResident) {
    for ($i = 1; $i -le $Essais; $i++) {
        $null = Poser-Profil (Join-Path $racine "r$i")
        $env:SPACEFILES_PIPE = "benchmem$PID-$i"
        $r = Lancer-SansFocus $copie '--resident' -Cache
        Remove-Item Env:\SPACEFILES_PIPE
        try {
            Start-Sleep -Seconds $Repos
            $r.Refresh()
            $l = [pscustomobject]@{ Sorte = 'resident'; Essai = $i; PriveMo = (Mo $r.PrivateMemorySize64); WsMo = (Mo $r.WorkingSet64); WsPriveMo = (Mo ([NeMemoire]::WsPrive($r.Id))); Fils = $r.Threads.Count; Handles = $r.HandleCount }
            $lignes += $l
            "résident essai {0} : privé {1} Mo, WS {2} Mo (dont privé {5} Mo), {3} fils, {4} handles" -f $i, $l.PriveMo, $l.WsMo, $l.Fils, $l.Handles, $l.WsPriveMo
            if ($i -eq 1) { Detail $r.Id "résident après $Repos s" }
        } finally { Fermer $r }
        Start-Sleep -Seconds 2
    }
}

"=== Résumé (médiane / p95, n = $Essais, après $Repos s ; analyse automatique : $(if ($AvecAnalyse) { 'à chaque lancement' } else { 'déjà faite' }))"
foreach ($s in $lignes | % Sorte | Select-Object -Unique) {
    $x = $lignes | ? Sorte -eq $s
    foreach ($c in 'PriveMo', 'WsMo', 'WsPriveMo', 'Fils', 'Handles') { "{0,-15} {1,-9} {2}" -f $s, $c, (Texte-Resume (Resume-Valeurs ($x | % { $_.$c }))) }
}
if ($reperes.Count) {
    "=== Mémoire privée au fil du démarrage (médiane sur les essais, Mo ; écart avec le repère précédent)"
    foreach ($n in $Tailles) {
        $ordre = @($reperes | ? { $_.N -eq $n -and $_.Essai -eq 1 } | % Nom)
        $prec = 0.0
        foreach ($nom in $ordre) {
            $v = Resume-Valeurs ($reperes | ? { $_.N -eq $n -and $_.Nom -eq $nom } | % { $_.Prive / 1MB })
            $w = Resume-Valeurs ($reperes | ? { $_.N -eq $n -and $_.Nom -eq $nom } | % { $_.Ws / 1MB })
            if ($v) { "N={0,-6} {1,-20} privé {2,7:N2} (+{3,6:N2})  WS {4,7:N2}" -f $n, $nom, $v.Mediane, ($v.Mediane - $prec), $w.Mediane; $prec = $v.Mediane }
        }
    }
}
if ($Brut) { $lignes | Export-Csv -NoTypeInformation -Encoding UTF8 $Brut; $reperes | Export-Csv -NoTypeInformation -Encoding UTF8 ($Brut -replace '\.csv$', '-reperes.csv') }
Fermer-Bureau
Remove-Item $racine -Recurse -Force -ErrorAction SilentlyContinue
