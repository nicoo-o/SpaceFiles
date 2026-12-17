# Garde-fou des budgets (étape O5) : lance les bancs utiles, compare aux budgets et aux références de budgets.json, rend un tableau
# « budget / mesuré / verdict ». Les chiffres (budgets, références, marges de bruit) sont dans budgets.json, jamais ici.
#   TENU     : le chiffre mesuré est sous le budget absolu ;
#   DÉPASSÉ  : il est au-dessus du budget absolu (ne bloque pas : plusieurs budgets ne sont pas tenus aujourd'hui) ;
#   DÉGRADÉ  : il est au-dessus de la référence enregistrée de plus de la marge de bruit de cette mesure (même si le budget est
#              déjà dépassé) : c'est ce verdict qui bloque un lot.
# Code de sortie : 1 si au moins un DÉGRADÉ ; sinon 2 si une mesure demandée n'a pas pu être faite (jamais « tenue ») ; sinon 0.
# Modes : -Rapide (défaut : taille de l'exe, quelques secondes, l'app n'est pas lancée) ; -Complet (tout : démarrage, mémoire,
# défilement ; environ 10 minutes, bureau Windows à part, faux profil, sans souris). -Enregistrer réécrit les références du json
# avec les chiffres du jour : seulement quand l'auteur l'a décidé. Ne ferme que les processus lancés par les bancs appelés.
# Lancer : powershell -NoProfile -ExecutionPolicy Bypass -File tools\bench\garde-fou.ps1 [-Rapide|-Complet] [-Enregistrer] [-Exe x.exe]
param(
    [string]$Exe = (Join-Path $PSScriptRoot '..\..\target\release\spacefiles.exe'),
    [switch]$Rapide,
    [switch]$Complet,
    [switch]$Enregistrer,
    [string]$Budgets = (Join-Path $PSScriptRoot 'budgets.json'),
    # Séries de chaque mesure (au moins 3 pour une médiane honnête ; la taille de l'exe n'en a qu'une)
    [int]$Series = 5,
    # Preuve et tests : un json {"<id>": {"valeur": x, "n": 3}} remplace les mesures réelles (aucun lancement de l'app)
    [string]$MesuresFournies = '',
    # Rapport de la première référence, écrit dans le json par -Enregistrer
    [string]$Rapport = 'docs/mesures/o5-2026-12-11.md',
    [double]$ChargeMax = 35
)
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
if ($Rapide -and $Complet) { throw 'Choisir -Rapide ou -Complet, pas les deux.' }
if (-not $Complet) { $Rapide = $true }
$Series = [math]::Max(3, $Series)
$ci = [Globalization.CultureInfo]::InvariantCulture
$Budgets = (Resolve-Path $Budgets).Path
$config = [IO.File]::ReadAllText($Budgets, [Text.Encoding]::UTF8) | ConvertFrom-Json
$groupes = if ($Complet) { 'exe', 'demarrage', 'memoire', 'defilement' } else { , 'exe' }
$demande = @($config.mesures | ? { $groupes -contains $_.groupe })
$debut = Get-Date
$mesures = @{}     # id -> @{ Valeur; N; Charge }
$journalBancs = @()

# Les CSV des bancs (Export-Csv) écrivent les décimaux avec la virgule de la culture : on accepte les deux séparateurs
function Nombre([string]$s) { [double]::Parse(($s -replace ',', '.'), [Globalization.CultureInfo]::InvariantCulture) }
function Mediane($v) { $r = Resume-Valeurs $v; if ($r) { $r.Mediane } else { $null } }
# Statistique d'une mesure, déclarée dans budgets.json ("statistique" : mediane par défaut, min pour le privé de la fenêtre : voir sa justification)
function Valeur-Stat([string]$id, $v) {
    $m = $config.mesures | ? id -eq $id
    $r = Resume-Valeurs $v; if (-not $r) { return $null }
    if ($m.PSObject.Properties['statistique'] -and $m.statistique -eq 'min') { $r.Min } else { $r.Mediane }
}
function Charge-Cpu {
    # Charge moyenne du processeur sur 5 relevés d'une seconde, avant une mesure (un PC chargé fausse démarrage et défilement)
    $v = 1..5 | % { $x = (Get-CimInstance Win32_Processor | Measure-Object LoadPercentage -Average).Average; Start-Sleep -Seconds 1; $x }
    [math]::Round(($v | Measure-Object -Average).Average, 0)
}
# Lance un banc dans son propre processus PowerShell (piège de -File avec un tableau : passer par -Command) ; renvoie ses lignes
function Lancer-Banc([string]$script, [string]$arguments) {
    $cmd = "& '$(Join-Path $PSScriptRoot $script)' $arguments"
    $sortie = & powershell.exe -NoProfile -ExecutionPolicy Bypass -Command $cmd 2>&1 | % { "$_" }
    $script:journalBancs += "--- $script $arguments (code $LASTEXITCODE)"; $script:journalBancs += $sortie
    if ($LASTEXITCODE -ne 0) { $script:journalBancs | Select-Object -Last 8 | % { Write-Host "  $_" }; throw "le banc $script a échoué (code $LASTEXITCODE)" }
    $sortie
}

# Verdict d'une mesure : renvoie TENU, DÉPASSÉ ou DÉGRADÉ (la dégradation l'emporte, même si le budget est déjà dépassé)
function Verdict($m, [double]$valeur) {
    $ref = if ($m.reference) { [double]$m.reference.valeur } else { $null }
    if ($ref -ne $null) {
        $seuil = $ref * (1 + [double]$m.marge_bruit_pct / 100)
        if ($valeur -gt $seuil) { return 'DÉGRADÉ' }
    }
    if ($m.budget -ne $null -and $valeur -gt [double]$m.budget) { return 'DÉPASSÉ' }
    'TENU'
}

# ---------------------------------------------------------------- mesures
function Mesurer-Exe {
    $f = (Resolve-Path $Exe).Path
    $mesures['exe_taille'] = @{ Valeur = [double](Get-Item $f).Length; N = 1; Charge = $null }
}
function Mesurer-Demarrage([string]$exe, [string]$tmp) {
    $csv = Join-Path $tmp 'demarrage.csv'
    $null = Lancer-Banc 'demarrage.ps1' "-Exe '$exe' -Froid 0 -Chaud $Series -Brut '$csv'"
    $v = @(Import-Csv $csv -Encoding UTF8 | ? sorte -eq 'chaud' | ? { $_.main -and $_.image_1 } | % { (Nombre $_.image_1) - (Nombre $_.main) })
    if ($v.Count -ge 3) { $mesures['demarrage_main_image'] = @{ Valeur = (Valeur-Stat 'demarrage_main_image' $v); N = $v.Count } }
}
function Mesurer-Memoire([string]$exe, [string]$tmp) {
    $csv = Join-Path $tmp 'memoire.csv'
    $null = Lancer-Banc 'memoire.ps1' "-Exe '$exe' -Tailles 10000 -Essais $Series -Repos 30 -Brut '$csv'"
    $l = @(Import-Csv $csv -Encoding UTF8)
    $col = { param($sorte, $c) @($l | ? Sorte -eq $sorte | % { (Nombre $_.$c) }) }
    $p = & $col 'fenetre-10000' 'PriveMo'; $w = & $col 'fenetre-10000' 'WsPriveMo'; $r = & $col 'resident' 'WsMo'
    if ($p.Count -ge 3) { $mesures['memoire_fenetre_prive_10000'] = @{ Valeur = (Valeur-Stat 'memoire_fenetre_prive_10000' $p); N = $p.Count } }
    if ($w.Count -ge 3) { $mesures['memoire_fenetre_ws_prive_10000'] = @{ Valeur = (Valeur-Stat 'memoire_fenetre_ws_prive_10000' $w); N = $w.Count } }
    if ($r.Count -ge 3) { $mesures['memoire_resident_ws'] = @{ Valeur = (Valeur-Stat 'memoire_resident_ws' $r); N = $r.Count } }
}
function Mesurer-Defilement([string]$exe) {
    # Une exécution de fenetre.ps1 = une série (un lancement par taille et par vue) ; p95 de l'intervalle lu sur la ligne MESURE
    $par = @{}
    for ($s = 1; $s -le [math]::Min($Series, 3); $s++) {
        $sortie = Lancer-Banc 'fenetre.ps1' "-Exe '$exe' -Tailles 1000,10000 -EssaisMemoire 0"
        foreach ($ligne in $sortie) {
            if ($ligne -match '^N=(\d+) (liste|grille) : .*intervalle\(ms\) mediane=[\d.]+ p95=([\d.]+)') {
                $id = "defilement_$($Matches[2])_$($Matches[1])_p95"
                if (-not $par.ContainsKey($id)) { $par[$id] = @() }
                $par[$id] += [double]::Parse($Matches[3], $ci)
            }
        }
    }
    foreach ($id in $par.Keys) { if ($par[$id].Count -ge 3) { $mesures[$id] = @{ Valeur = (Valeur-Stat $id $par[$id]); N = $par[$id].Count } } }
}

. (Join-Path $PSScriptRoot 'commun.ps1')
$charge = $null
if ($MesuresFournies) {
    $f = [IO.File]::ReadAllText((Resolve-Path $MesuresFournies).Path, [Text.Encoding]::UTF8) | ConvertFrom-Json
    foreach ($p in $f.PSObject.Properties) { $mesures[$p.Name] = @{ Valeur = [double]$p.Value.valeur; N = [int]$p.Value.n; Charge = $null } }
    "Mesures fournies par $MesuresFournies (aucun lancement)."
} else {
    $exeAbs = (Resolve-Path $Exe).Path
    "Garde-fou : mode $(if ($Complet) { 'COMPLET (environ 10 minutes : démarrage, mémoire, défilement)' } else { 'RAPIDE (taille de l''exe)' }), exe $exeAbs"
    Mesurer-Exe
    if ($Complet) {
        $tmp = Join-Path $env:TEMP "ne-garde-fou-$PID"; New-Item -ItemType Directory -Force $tmp | Out-Null
        try {
            foreach ($g in 'demarrage', 'memoire', 'defilement') {
                $charge = Charge-Cpu
                "[$g] charge CPU moyenne avant la mesure : $charge %" + $(if ($charge -gt $ChargeMax) { '  <-- PC chargé : mesure à refaire avant de conclure' } else { '' })
                try {
                    switch ($g) { 'demarrage' { Mesurer-Demarrage $exeAbs $tmp } 'memoire' { Mesurer-Memoire $exeAbs $tmp } 'defilement' { Mesurer-Defilement $exeAbs } }
                } catch { "[$g] ÉCHEC : $($_.Exception.Message)" }
                foreach ($m in $demande | ? groupe -eq $g) { if ($mesures.ContainsKey($m.id)) { $mesures[$m.id].Charge = $charge } }
            }
        } finally { Remove-Item $tmp -Recurse -Force -ErrorAction SilentlyContinue }
    }
}

# ---------------------------------------------------------------- tableau
$lignes = @(); $degrades = 0; $manquees = 0; $depasses = 0; $charges = 0
foreach ($m in $demande) {
    $x = $mesures[$m.id]
    $ref = if ($m.reference) { [double]$m.reference.valeur } else { $null }
    if (-not $x) { $manquees++; $v = 'MANQUÉE'; $val = $null; $ecart = $null }
    else {
        $val = $x.Valeur; $v = Verdict $m $val
        if ($v -eq 'DÉGRADÉ') { $degrades++ } elseif ($v -eq 'DÉPASSÉ') { $depasses++ }
        $ecart = if ($ref) { ($val - $ref) / $ref * 100 } else { $null }
    }
    $note = @()
    if ($x -and $x.Charge -ne $null -and $x.Charge -gt $ChargeMax) { $note += "PC chargé ($($x.Charge) %)"; $charges++ }
    if ($x -and -not $ref) { $note += 'sans référence' }
    if ($m.budget -eq $null) { $note += 'sans budget' }
    $f = { param($n) if ($n -eq $null) { '-' } elseif ($m.unite -eq 'o') { '{0:N0}' -f $n } else { '{0:N2}' -f $n } }
    $lignes += [pscustomobject]@{
        Mesure = $m.nom; Unite = $m.unite; Budget = (& $f $m.budget); Reference = (& $f $ref); Marge = ('{0} %' -f $m.marge_bruit_pct)
        Mesure_ = (& $f $val); Ecart = $(if ($ecart -ne $null) { '{0:+0.0;-0.0;0.0} %' -f $ecart } else { '-' })
        Series = $(if ($x) { $x.N } else { 0 }); Verdict = $v; Note = ($note -join ', ')
    }
}
''
$lignes | Select-Object @{n = 'Mesure'; e = { $_.Mesure } }, Unite, Budget, Reference, @{n = 'Marge'; e = { $_.Marge } }, @{n = 'Mesuré'; e = { $_.Mesure_ } }, @{n = 'Écart/réf'; e = { $_.Ecart } }, @{n = 'Séries'; e = { $_.Series } }, Verdict, Note |
    Format-Table -AutoSize -Wrap | Out-String -Width 250 | % { $_.TrimEnd() }
''
$duree = [math]::Round(((Get-Date) - $debut).TotalSeconds, 1)
"Durée : $duree s. DÉGRADÉ : $degrades, DÉPASSÉ : $depasses, MANQUÉE : $manquees."
if ($charges) { "Attention : $charges mesure(s) faite(s) sur un PC chargé : un DÉGRADÉ n'est à croire qu'après une seconde exécution au repos." }
if ($degrades) { 'Un chiffre se dégrade : le lot est bloqué (sortie 1).' }
elseif ($manquees) { 'Une mesure n''a pas pu être faite : elle n''est jamais « tenue » (sortie 2).' }
else { 'Aucun DÉGRADÉ (sortie 0).' }

# ---------------------------------------------------------------- enregistrement
if ($Enregistrer) {
    $commit = (& git -C (Join-Path $PSScriptRoot '..\..') rev-parse --short HEAD 2>$null)
    $jour = Get-Date -Format 'yyyy-MM-dd'
    $n = 0
    foreach ($m in $config.mesures) {
        if (-not $mesures.ContainsKey($m.id)) { continue }
        $x = $mesures[$m.id]
        $ref = [pscustomobject]@{ valeur = [math]::Round($x.Valeur, 3); date = $jour; commit = "$commit"; rapport = $Rapport; series = $x.N; charge_cpu_pct = $x.Charge }
        if ($m.PSObject.Properties['reference']) { $m.reference = $ref } else { $m | Add-Member reference $ref }
        $n++
    }
    $json = $config | ConvertTo-Json -Depth 8
    $json = $json -replace '\\u0027', "'" -replace '\\u0026', '&' -replace '\\u003c', '<' -replace '\\u003e', '>'
    [IO.File]::WriteAllText($Budgets, ($json + "`n"), [Text.UTF8Encoding]::new($false))
    "-Enregistrer : $n référence(s) réécrite(s) dans $Budgets (commit $commit, $jour, rapport $Rapport)."
    if ($degrades) { "Attention : des mesures DÉGRADÉES viennent d'être enregistrées comme nouvelles références." }
}
if ($journalBancs.Count) { $j = Join-Path $env:TEMP 'garde-fou-dernier-banc.txt'; [IO.File]::WriteAllLines($j, $journalBancs, [Text.UTF8Encoding]::new($false)); "Sortie brute des bancs : $j" }
if ($degrades) { exit 1 }
if ($manquees) { exit 2 }
exit 0
