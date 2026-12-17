# Mesure la page ESPACE « Vue d'ensemble » (S1), sans souris ni clavier, sur le bureau Windows à part de commun.ps1 :
#  - working set de la fenêtre jamais ouverte sur la page (A), page ouverte +5 s (B), page refermée +5 s (C) ;
#  - CPU du processus sur -DureeCpu secondes page ouverte (temps noyau + utilisateur consommé / durée) ;
#  - taille de l'exe et écart au budget.
# La page s'ouvre par le crochet d'essai SPACEFILES_OUVRIR_ESPACE=vue[,ferme=S] (actif seulement avec SPACEFILES_SANS_REGISTRE=1).
# Le résident n'est pas mesuré ici : la page n'existe que dans la fenêtre (voir resident.ps1).
param(
    [string]$Exe = (Join-Path $PSScriptRoot '..\..\target\release\spacefiles.exe'),
    [int]$Essais = 3,
    [int]$DureeCpu = 30,
    [long]$Budget = 5800000
)
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'commun.ps1')
$Exe = (Resolve-Path $Exe).Path
$racine = Join-Path $env:TEMP "ne-bench-sante-$PID"
New-Item -ItemType Directory -Force $racine | Out-Null
Ouvrir-Bureau
$copie = Join-Path $racine 'spacefiles.exe'; Copy-Item $Exe $copie
function Fermer($p) { if ($p -and -not $p.HasExited) { Stop-Process -Id $p.Id -Force } }
function Lancer-Essai([string]$nom, [string]$crochet) {
    $null = Poser-FauxProfil (Join-Path $racine $nom)
    if ($crochet) { $env:SPACEFILES_OUVRIR_ESPACE = $crochet } else { Remove-Item Env:\SPACEFILES_OUVRIR_ESPACE -ErrorAction SilentlyContinue }
    $p = Lancer-SansFocus $copie
    Remove-Item Env:\SPACEFILES_OUVRIR_ESPACE -ErrorAction SilentlyContinue
    $p
}
function Ws($p) { $p.Refresh(); [math]::Round($p.WorkingSet64 / 1MB, 2) }
$a = @(); $b = @(); $c = @(); $cpu = @()
for ($i = 1; $i -le $Essais; $i++) {
    # A : fenêtre ouverte sur le dossier, jamais sur la page ; mesurée 10 s après le lancement
    $p = Lancer-Essai "a$i" ''
    try { Start-Sleep -Seconds 10; $a += Ws $p } finally { Fermer $p }
    # B : page ouverte au lancement ; mesurée 10 s après (5 s de démarrage + 5 s page ouverte)
    $p = Lancer-Essai "b$i" 'vue'
    try { Start-Sleep -Seconds 10; $b += Ws $p } finally { Fermer $p }
    # C : page ouverte puis quittée à +5 s ; mesurée 5 s après la sortie
    $p = Lancer-Essai "c$i" 'vue,ferme=5'
    try { Start-Sleep -Seconds 10; $c += Ws $p } finally { Fermer $p }
    Start-Sleep -Seconds 1
}
# CPU : page ouverte, 5 s de démarrage laissés de côté, puis $DureeCpu s mesurées
$p = Lancer-Essai 'cpu' 'vue'
try {
    Start-Sleep -Seconds 5; $p.Refresh(); $t0 = $p.TotalProcessorTime.TotalMilliseconds
    Start-Sleep -Seconds $DureeCpu; $p.Refresh(); $t1 = $p.TotalProcessorTime.TotalMilliseconds
    $cpuMs = $t1 - $t0
} finally { Fermer $p }
Fermer-Bureau
Remove-Item $racine -Recurse -Force -ErrorAction SilentlyContinue
"A jamais ouverte (10 s)        : WS " + (Texte-Resume (Resume-Valeurs $a) ' Mo')
"B page ouverte (+5 s)          : WS " + (Texte-Resume (Resume-Valeurs $b) ' Mo')
"C page refermée (+5 s)         : WS " + (Texte-Resume (Resume-Valeurs $c) ' Mo')
"CPU page ouverte sur $DureeCpu s : {0:N0} ms de CPU, soit {1:N3} % d'un coeur" -f $cpuMs, ($cpuMs / ($DureeCpu * 1000) * 100)
$t = (Get-Item $Exe).Length
"Exe : $t octets (budget $Budget, écart au budget $($t - $Budget), référence 5542912, écart à la référence $($t - 5542912))"
