# Preuve du garde-fou (O5) : montre que garde-fou.ps1 répond TENU, DÉPASSÉ, DÉGRADÉ, MANQUÉE avec le bon code de sortie.
# Aucun lancement de l'app : taille d'un exe copié (gonflé d'octets) et mesures fournies par json. Travaille dans un dossier
# temporaire (budgets.json réel jamais touché), retiré à la fin. Sortie 0 si tous les cas donnent ce qui est attendu.
param([string]$Exe = (Join-Path $PSScriptRoot '..\..\target\release\spacefiles.exe'))
$ErrorActionPreference = 'Stop'
$garde = Join-Path $PSScriptRoot 'garde-fou.ps1'
$tmp = Join-Path $env:TEMP "ne-preuve-garde-fou-$PID"; New-Item -ItemType Directory -Force $tmp | Out-Null
$exeAbs = (Resolve-Path $Exe).Path; $taille = (Get-Item $exeAbs).Length
$normal = Join-Path $tmp 'normal.exe'; Copy-Item $exeAbs $normal
$gonfle = Join-Path $tmp 'gonfle.exe'; Copy-Item $exeAbs $gonfle
$f = [IO.File]::Open($gonfle, 'Append'); $f.Write([byte[]]::new(2048), 0, 2048); $f.Dispose()   # +2 048 octets : budget encore tenu
function Json-Test([string]$nom, $budgetExe, $refs) {
    $c = [IO.File]::ReadAllText((Join-Path $PSScriptRoot 'budgets.json'), [Text.Encoding]::UTF8) | ConvertFrom-Json
    foreach ($m in $c.mesures) {
        if ($m.id -eq 'exe_taille' -and $budgetExe) { $m.budget = $budgetExe }
        if ($refs.ContainsKey($m.id)) { $m.reference = [pscustomobject]@{ valeur = $refs[$m.id]; date = 'test'; commit = 'test'; rapport = 'test' } }
        else { $m.reference = $null }
    }
    $p = Join-Path $tmp $nom; [IO.File]::WriteAllText($p, ($c | ConvertTo-Json -Depth 8), [Text.UTF8Encoding]::new($false)); $p
}
$echecs = 0
function Cas([string]$titre, [int]$attendu, [string[]]$arguments) {
    "=== $titre (attendu : code $attendu)"
    $sortie = & powershell.exe -NoProfile -ExecutionPolicy Bypass -File $garde @arguments 2>&1 | % { "$_" }
    $code = $LASTEXITCODE
    $sortie | ? { $_ -match '^(Taille|Demarrage|Démarrage|Memoire|Mémoire|Working|Defilement|Défilement|Durée|Aucun|Un chiffre|Une mesure|Mesure )|^-{5}' } | % { "  $_" }
    "  -> code $code : " + $(if ($code -eq $attendu) { 'OK' } else { $script:echecs++; 'ÉCHEC' })
}
$refExe = @{ exe_taille = $taille }
# 1. exe normal, référence = sa taille, budget 5 800 000 : TENU, sortie 0
Cas 'exe normal, référence = sa taille : TENU' 0 @('-Rapide', '-Exe', $normal, '-Budgets', (Json-Test 'a.json' $null $refExe))
# 2. exe gonflé de 2 048 octets : le budget est tenu mais la référence (marge 0 %) est dépassée : DÉGRADÉ, sortie 1
Cas 'exe gonflé de 2 048 octets, budget encore tenu : DÉGRADÉ' 1 @('-Rapide', '-Exe', $gonfle, '-Budgets', (Json-Test 'b.json' $null $refExe))
# 3. budget absolu sous la taille mais référence = taille : DÉPASSÉ non dégradé, sortie 0
Cas 'budget 5 000 000 o sous la taille, référence = taille : DÉPASSÉ, ne bloque pas' 0 @('-Rapide', '-Exe', $normal, '-Budgets', (Json-Test 'c.json' 5000000 $refExe))
# 4. budget déjà dépassé ET recul : DÉGRADÉ l'emporte
Cas 'budget dépassé et exe gonflé : DÉGRADÉ l''emporte' 1 @('-Rapide', '-Exe', $gonfle, '-Budgets', (Json-Test 'd.json' 5000000 $refExe))
# 5. mesures fournies sur toutes les mesures : référence de démarrage abaissée de 20 % (200 -> mesuré 250 ms, marge 10 %)
$four = Join-Path $tmp 'mesures.json'
@{ exe_taille = @{ valeur = $taille; n = 1 }; demarrage_main_image = @{ valeur = 250; n = 5 }; memoire_fenetre_prive_10000 = @{ valeur = 140; n = 5 }
   memoire_fenetre_ws_prive_10000 = @{ valeur = 26.6; n = 5 }; memoire_resident_ws = @{ valeur = 1.3; n = 5 }
   defilement_grille_1000_p95 = @{ valeur = 4.1; n = 3 }; defilement_grille_10000_p95 = @{ valeur = 5.0; n = 3 }
   defilement_liste_1000_p95 = @{ valeur = 2.7; n = 3 }; defilement_liste_10000_p95 = @{ valeur = 3.1; n = 3 } } | ConvertTo-Json | Set-Content $four -Encoding UTF8
$refs = @{ exe_taille = $taille; demarrage_main_image = 250 * 0.8; memoire_fenetre_prive_10000 = 140; memoire_fenetre_ws_prive_10000 = 26.6; memoire_resident_ws = 1.3
           defilement_grille_1000_p95 = 4.1; defilement_grille_10000_p95 = 5.0; defilement_liste_1000_p95 = 2.7; defilement_liste_10000_p95 = 3.1 }
Cas 'toutes les mesures, référence du démarrage abaissée de 20 % : DÉGRADÉ' 1 @('-Complet', '-MesuresFournies', $four, '-Budgets', (Json-Test 'e.json' $null $refs))
$refs.demarrage_main_image = 250
Cas 'toutes les mesures, références = chiffres du jour : DÉPASSÉ possibles, aucun DÉGRADÉ' 0 @('-Complet', '-MesuresFournies', $four, '-Budgets', (Json-Test 'f.json' $null $refs))
# 6. une mesure demandée mais absente : jamais « tenue », sortie 2
'{"exe_taille": {"valeur": 5581312, "n": 1}}' | Set-Content (Join-Path $tmp 'partiel.json') -Encoding UTF8
Cas 'mode complet avec une seule mesure fournie : les autres sont MANQUÉES' 2 @('-Complet', '-MesuresFournies', (Join-Path $tmp 'partiel.json'), '-Budgets', (Json-Test 'g.json' $null $refExe))
Remove-Item $tmp -Recurse -Force
if ($echecs) { "$echecs cas en échec."; exit 1 }
'Tous les cas donnent le verdict et le code attendus.'
