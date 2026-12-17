# Étape O1 : démarrage de `spacefiles.exe` découpé en phases, avec la première image présentée.
# Chaque lancement pose SPACEFILES_MESURE_DEMARRAGE=<fichier> : l'exe y écrit ses repères (src/chrono_demarrage.rs), en FILETIME absolu.
# Le banc note l'heure précise (GetSystemTimePreciseAsFileTime) juste avant CreateProcess : on situe ainsi la création du processus
# (GetProcessTimes, écrite par l'exe), l'entrée de `main`, la fenêtre et la première image sur la même horloge.
# Phases : banc → création du processus (ouverture et analyse de l'exe, section d'image, avant que le processus existe),
# création → `main` (chargeur, DLL importées, initialisation Rust), `main` → ShowWindow, ShowWindow → première image (fin du premier EndDraw).
# Même cadre que lancement.ps1 : faux profil, bureau Windows à part (jamais devant l'utilisateur, DWM ne compose pas ce bureau),
# « froid » = premier lancement d'une copie neuve de l'exe (le PC n'est pas redémarré), « chaud » = relances de la même copie.
# Ne ferme que le processus lancé ici (par identifiant). Aucune entrée souris ni clavier.
param([string]$Exe = (Join-Path $PSScriptRoot '..\..\target\release\spacefiles.exe'), [int]$Froid = 10, [int]$Chaud = 10,
      [string]$Dossier = '', [string]$Brut = '')
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'commun.ps1')
Add-Type -TypeDefinition @"
using System; using System.Runtime.InteropServices;
public static class NeHorloge {
    [DllImport("kernel32.dll")] static extern void GetSystemTimePreciseAsFileTime(out long ft);
    public static long Maintenant() { long t; GetSystemTimePreciseAsFileTime(out t); return t; }
}
"@
$Exe = (Resolve-Path $Exe).Path
$racine = Join-Path $env:TEMP "ne-bench-demarrage-$PID"
$null = Poser-FauxProfil $racine
Ouvrir-Bureau
if (-not $Dossier) { $Dossier = Join-Path $racine 'petit'; $null = Creer-DossierTest $Dossier 20 }

# Repères lus dans le fichier de l'exe : nom → FILETIME absolu
function Lire-Reperes([string]$fichier) {
    $r = [ordered]@{}
    if (Test-Path $fichier) { foreach ($l in [IO.File]::ReadAllLines($fichier)) { $c = $l.Split(';'); if ($c.Count -ge 3) { $r[$c[0]] = [long]$c[2] } } }
    $r
}

$numero = 0
function Un-Lancement([string]$exe) {
    $script:numero++
    $fichier = Join-Path $racine "reperes-$($script:numero).txt"
    $env:SPACEFILES_MESURE_DEMARRAGE = $fichier
    $sw = [Diagnostics.Stopwatch]::StartNew()
    $t0 = [NeHorloge]::Maintenant()
    $p = Lancer-SansFocus $exe "`"$Dossier`""
    $fenetre = $null
    while ($sw.ElapsedMilliseconds -lt 10000) {
        if ($fenetre -eq $null -and [NeLance]::TrouverFenetre('SpaceFiles', [uint32]$p.Id) -ne 0) { $fenetre = $sw.ElapsedMilliseconds }
        if ((Test-Path $fichier) -and ((Get-Content $fichier -Raw) -match 'image_avec_dossier')) { break }
        Start-Sleep -Milliseconds 5
    }
    Start-Sleep -Milliseconds 300
    if (-not $p.HasExited) { Stop-Process -Id $p.Id -Force }
    Start-Sleep -Milliseconds 700
    $env:SPACEFILES_MESURE_DEMARRAGE = $null
    $r = Lire-Reperes $fichier
    $ms = [ordered]@{ fenetre_vue_par_le_banc = $fenetre }
    foreach ($k in $r.Keys) { $ms[$k] = ($r[$k] - $t0) / 10000.0 }
    $ms
}

$essais = @()
for ($i = 1; $i -le $Froid; $i++) {
    $copie = Join-Path $racine "froid$i.exe"
    Copy-Item $Exe $copie
    $m = Un-Lancement $copie; $m['sorte'] = 'froid'; $essais += [pscustomobject]$m
    "froid $i : création {0:N1} ms, main {1:N1} ms, ShowWindow {2:N1} ms, première image {3:N1} ms" -f $m.creation, $m.main, $m.showwindow, $m.image_1
}
$copie = Join-Path $racine 'chaud.exe'; Copy-Item $Exe $copie
$null = Un-Lancement $copie   # premier lancement de cette copie : non compté
for ($i = 1; $i -le $Chaud; $i++) {
    $m = Un-Lancement $copie; $m['sorte'] = 'chaud'; $essais += [pscustomobject]$m
    "chaud $i : création {0:N1} ms, main {1:N1} ms, ShowWindow {2:N1} ms, première image {3:N1} ms" -f $m.creation, $m.main, $m.showwindow, $m.image_1
}
if ($Brut) { $essais | Export-Csv -NoTypeInformation -Encoding UTF8 $Brut }

# Phases (écarts entre repères) puis détail de `main` repère par repère
$phases = @(
    @('banc -> creation du processus', 'creation', $null),
    @('creation -> main', 'main', 'creation'),
    @('main -> ShowWindow', 'showwindow', 'main'),
    @('ShowWindow -> premiere image', 'image_1', 'showwindow'),
    @('TOTAL banc -> premiere image', 'image_1', $null),
    @('TOTAL banc -> image avec le dossier', 'image_avec_dossier', $null),
    @('(fenetre vue par le banc, sondage 5 ms)', 'fenetre_vue_par_le_banc', $null),
    @('main -> pilote graphique pret (fil de prechauffage)', 'gpu_pret', 'main'),
    @('main -> premiere image', 'image_1', 'main')
)
$ordre = 'main', 'migration', 'journal', 'depart', 'reglages', 'ole', 'theme_menus', 'classe', 'app', 'fabrique_d2d', 'fabrique_dwrite',
    'formats_texte', 'etat_fenetre', 'creation_fenetre', 'icones', 'lectures_lancees', 'amovibles', 'session_windows', 'abonnements', 'dwm', 'favoris', 'showwindow', 'boucle',
    'paint', 'paint_prepare', 'cible_rt', 'cible_trame', 'cible_icones', 'cible_d2d', 'dessin_tout', 'image_1', 'disques_lus', 'dossier_lu', 'image_2', 'image_avec_dossier'
for ($k = 1; $k -lt $ordre.Count; $k++) { $phases += , @("  $($ordre[$k-1]) -> $($ordre[$k])", $ordre[$k], $ordre[$k-1]) }
foreach ($sorte in 'froid', 'chaud') {
    "--- $sorte ---"
    foreach ($ph in $phases) {
        $v = $essais | ? { $_.sorte -eq $sorte } | % {
            $a = $_.($ph[1]); $b = if ($ph[2]) { $_.($ph[2]) } else { 0 }
            if ($a -ne $null -and $b -ne $null) { [double]$a - [double]$b }
        }
        "{0,-45} {1}" -f $ph[0], (Texte-Resume (Resume-Valeurs $v) ' ms')
    }
}
Fermer-Bureau
Remove-Item $racine -Recurse -Force -ErrorAction SilentlyContinue
