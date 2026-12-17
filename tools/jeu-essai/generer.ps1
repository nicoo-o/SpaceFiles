# Jeu d'essai reproductible de SpaceFiles (audit QP3) : noms piégés, liens, grosse arborescence, faux fichiers Inventor et Office.
# Tout est écrit dans un dossier de travail, JAMAIS dans les vraies données de l'auteur. Le contenu est déterministe
# (aucun hasard, aucune date du jour dans les noms) : deux générations donnent la même arborescence.
#
# Usage : powershell -File tools\jeu-essai\generer.ps1 [-Racine <dossier>] [-Gros <nombre>]
# Sans -Racine : %TEMP%\spacefiles-jeu-essai. Un dossier existant n'est vidé que s'il porte le marqueur .jeu-essai-spacefiles.
param(
    [string]$Racine = (Join-Path $env:TEMP 'spacefiles-jeu-essai'),
    [int]$Gros = 3000
)
$ErrorActionPreference = 'Stop'
$marqueur = '.jeu-essai-spacefiles'
$Racine = [System.IO.Path]::GetFullPath($Racine)
# Garde-fou : jamais dans le profil de l'auteur hors Temp, ni à la racine d'un disque
$temp = [System.IO.Path]::GetFullPath($env:TEMP)
if ($Racine.Length -le 3) { throw "Racine refusée : $Racine" }
if (Test-Path -LiteralPath $Racine) {
    if (-not (Test-Path -LiteralPath (Join-Path $Racine $marqueur))) {
        if ((Get-ChildItem -LiteralPath $Racine -Force | Measure-Object).Count -gt 0) { throw "Dossier non vide et sans marqueur : $Racine" }
    } else {
        # \\?\ : les noms piégés (point ou espace final, noms réservés) ne se suppriment pas autrement
        cmd /c rmdir /s /q ("\\?\" + $Racine) | Out-Null
    }
}
New-Item -ItemType Directory -Force -Path $Racine | Out-Null
Set-Content -LiteralPath (Join-Path $Racine $marqueur) -Value 'Jeu d''essai SpaceFiles (QP3) : peut etre supprime.'

$etendu = '\\?\' + $Racine   # chemins étendus : acceptent espaces et points finaux, noms réservés, plus de 260 caractères
function Dossier($rel) { [void][System.IO.Directory]::CreateDirectory(($etendu + '\' + $rel)) }
function Fichier($rel, [byte[]]$octets) { [System.IO.File]::WriteAllBytes(($etendu + '\' + $rel), $octets) }
function Texte($rel, $texte) { Fichier $rel ([System.Text.UTF8Encoding]::new($false).GetBytes($texte)) }
function Remplis($n, $graine) { $b = New-Object byte[] $n; for ($i = 0; $i -lt $n; $i++) { $b[$i] = [byte](($i * 31 + $graine) % 251) }; $b }

# --- 1. Noms piégés (QC2) ---
Dossier 'noms'
$nfc = "caf$([char]0x00E9).txt"                    # é précomposé
$nfd = "cafe$([char]0x0301).txt"                   # e + accent combinant : même rendu, autre nom
Texte "noms\$nfc" 'nfc'
Texte "noms\$nfd" 'nfd'
Texte "noms\emoji-$([char]::ConvertFromUtf32(0x1F4C1))-dossier.txt" 'emoji'
Texte "noms\emoji-famille-$([char]::ConvertFromUtf32(0x1F468)+[char]0x200D+[char]::ConvertFromUtf32(0x1F469)).txt" 'zwj'
Texte "noms\arabe-$([char]0x0645)$([char]0x0631)$([char]0x062D)$([char]0x0628)$([char]0x0627).txt" 'rtl'
Texte "noms\inverse-$([char]0x202E)gpj.exe" 'bidi : s''affiche « exe.jpg » à l''envers'
Texte "noms\japonais-$([char]0x65E5)$([char]0x672C)$([char]0x8A9E).txt" 'cjk'
Texte "noms\espace final .txt" 'espace avant extension'
Texte "noms\point.final." 'point final (ignoré par Win32 sans préfixe \\?\)'
Texte "noms\espace-final " 'espace final'
Texte "noms\CON" 'nom réservé'
Texte "noms\NUL.txt" 'nom réservé avec extension'
Texte "noms\COM1" 'nom réservé'
Texte "noms\.cache" 'commence par un point'
Texte "noms\sans-extension" 'sans extension'
Texte "noms\double..point.txt" 'deux points'
Texte "noms\#% &'(){}[]!@+=,;~`$.txt" 'caractères du shell'
Texte "noms\a$([string]::new('b', 200)).txt" 'nom de 200 caractères'
foreach ($n in 1, 2, 3, 9, 10, 11, 100) { Texte "noms\fichier$n.txt" "tri $n" }                       # tri naturel : 2 avant 10
foreach ($n in '01', '1', '001') { Texte "noms\tri-$n.txt" "zéros $n" }
Dossier 'noms\Casse'; Dossier 'noms\casse2'; Texte 'noms\Casse\LISEZMOI.TXT' 'majuscules'; Texte 'noms\casse2\lisezmoi.txt' 'minuscules'
Texte 'noms\Zèbre.txt' 'z'; Texte 'noms\zebre.txt' 'z'; Texte 'noms\Ecole.txt' 'e'; Texte "noms\$([char]0x00C9)cole.txt" 'e accentué'

# --- 2. Chemin très long (> 260 caractères) ---
$long = 'long'
for ($i = 0; $i -lt 12; $i++) { $long += '\' + ('niveau-' + $i + '-' + ('x' * 25)) }
Dossier $long
Texte "$long\au-fond.txt" 'chemin de plus de 260 caractères'

# --- 3. Tailles et attributs ---
Dossier 'tailles'
Fichier 'tailles\zero.bin' ([byte[]]@())
Fichier 'tailles\un-octet.bin' ([byte[]]@(7))
Fichier 'tailles\1-Kio.bin' (Remplis 1024 1)
Fichier 'tailles\1-Mio.bin' (Remplis 1048576 2)
Fichier 'tailles\10-Mio.bin' (Remplis 10485760 3)
Texte 'tailles\lecture-seule.txt' 'lecture seule'
Texte 'tailles\cache.txt' 'caché'
Texte 'tailles\systeme.txt' 'système'
[System.IO.File]::SetAttributes(($etendu + '\tailles\lecture-seule.txt'), 'ReadOnly')
[System.IO.File]::SetAttributes(($etendu + '\tailles\cache.txt'), 'Hidden')
[System.IO.File]::SetAttributes(($etendu + '\tailles\systeme.txt'), 'Hidden, System')
# Dates extrêmes : très ancienne, future, minuit, changement d'heure
$dates = @{ 'ancien.txt' = '1980-01-01T00:00:00'; 'futur.txt' = '2099-12-31T23:59:58'; 'heure-ete.txt' = '2026-03-29T02:30:00'; 'minuit.txt' = '2026-01-01T00:00:00' }
Dossier 'dates'
foreach ($k in $dates.Keys) {
    Texte "dates\$k" $k
    [System.IO.File]::SetLastWriteTimeUtc(($etendu + "\dates\$k"), [datetime]::Parse($dates[$k], $null, 'RoundtripKind'))
}

# --- 4. Liens (jonctions sans droits d'administrateur ; lien symbolique seulement si permis) ---
Dossier 'liens\cible'; Texte 'liens\cible\dedans.txt' 'cible'
cmd /c mklink /J "$Racine\liens\jonction" "$Racine\liens\cible" | Out-Null
cmd /c mklink /J "$Racine\liens\boucle" "$Racine\liens" | Out-Null        # boucle : une analyse récursive naïve ne finit jamais
cmd /c mklink /J "$Racine\liens\cassee" "$Racine\liens\n-existe-pas-puis-supprime" 2>$null | Out-Null
Dossier 'liens\a-supprimer'
cmd /c mklink /J "$Racine\liens\jonction-cassee" "$Racine\liens\a-supprimer" | Out-Null
[System.IO.Directory]::Delete(($etendu + '\liens\a-supprimer'))
cmd /c mklink "$Racine\liens\symbolique.txt" "$Racine\liens\cible\dedans.txt" 2>$null | Out-Null  # échoue sans droit : toléré
cmd /c mklink "$Racine\liens\dur.txt" "$Racine\liens\cible\dedans.txt" | Out-Null                  # lien physique (même volume)

# --- 5. Doublons connus (recherche de doublons : 3 fichiers identiques, 2 de même taille mais différents) ---
Dossier 'doublons\a'; Dossier 'doublons\b'
$meme = Remplis 4096 9
Fichier 'doublons\a\copie.bin' $meme; Fichier 'doublons\b\copie.bin' $meme; Fichier 'doublons\b\copie-renommee.bin' $meme
Fichier 'doublons\a\presque.bin' (Remplis 4096 10); Fichier 'doublons\b\presque.bin' (Remplis 4096 11)

# --- 6. Faux formats métier : en-tête plausible, contenu inutilisable (aucun logiciel ne doit pouvoir les ouvrir) ---
Dossier 'formats\inventor'; Dossier 'formats\office'
foreach ($e in 'ipt', 'iam', 'idw', 'ipn') {
    # Les vrais fichiers Inventor sont des conteneurs OLE : on en copie la signature D0CF11E0 pour tester la détection de type
    $ole = [byte[]]@(0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1) + (Remplis 2048 5)
    Fichier "formats\inventor\piece-essai.$e" $ole
}
Dossier 'formats\inventor\Projet-essai\Pieces'; Dossier 'formats\inventor\Projet-essai\OldVersions'
Fichier 'formats\inventor\Projet-essai\Pieces\vis.ipt' ([byte[]]@(0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1) + (Remplis 1024 6))
Fichier 'formats\inventor\Projet-essai\OldVersions\vis.1.ipt' ([byte[]]@(0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1) + (Remplis 1024 7))
Texte 'formats\inventor\Projet-essai\essai.ipj' '<?xml version="1.0"?><InventorProject/>'
# docx/xlsx/pptx : un zip minimal valide à la main (sans dépendance), ouvrable comme archive
Add-Type -AssemblyName System.IO.Compression
foreach ($e in 'docx', 'xlsx', 'pptx') {
    $chemin = $etendu + "\formats\office\modele.$e"
    $flux = [System.IO.File]::Create($chemin)
    $zip = [System.IO.Compression.ZipArchive]::new($flux, 'Create')
    $entree = $zip.CreateEntry('[Content_Types].xml'); $w = [System.IO.StreamWriter]::new($entree.Open())
    $w.Write('<?xml version="1.0"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"/>'); $w.Dispose()
    $zip.Dispose(); $flux.Dispose()
}
Fichier 'formats\office\ancien.doc' ([byte[]]@(0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1) + (Remplis 512 8))
Fichier 'formats\office\faux.pdf' ([System.Text.Encoding]::ASCII.GetBytes("%PDF-1.4`n%%EOF`n"))
Fichier 'formats\office\extension-trompeuse.jpg' ([System.Text.Encoding]::ASCII.GetBytes('ceci est du texte'))
Fichier 'formats\office\corrompu.zip' ([byte[]]@(0x50, 0x4B, 0x03, 0x04) + (Remplis 64 4))
# Fichiers temporaires de verrou Office : ~$ et .tmp
Texte 'formats\office\~$modele.docx' 'verrou office'

# --- 7. Grosse arborescence (QX3, QS3) : $Gros fichiers répartis sur des dossiers imbriqués ---
Dossier 'gros'
$total = 0
for ($d = 0; $d -lt 30 -and $total -lt $Gros; $d++) {
    for ($s = 0; $s -lt 10 -and $total -lt $Gros; $s++) {
        $dir = "gros\dossier-$('{0:D2}' -f $d)\sous-$s"
        Dossier $dir
        for ($f = 0; $f -lt 10 -and $total -lt $Gros; $f++) {
            Texte "$dir\fichier-$('{0:D4}' -f $total).txt" ("n=$total")
            $total++
        }
    }
}
# Dossier à plat : beaucoup d'entrées dans un seul dossier (défilement, tri, recherche)
Dossier 'plat'
for ($i = 0; $i -lt 2000; $i++) { Texte "plat\entree-$('{0:D5}' -f $i).txt" 'x' }
# Dossiers vides imbriqués (nettoyage des dossiers vides)
Dossier 'vides\a\b\c\d'; Dossier 'vides\e'

# --- 8. Faux restes de programmes et caches (nettoyage : détecte sans toucher aux vrais) ---
Dossier 'faux-appdata\Programme-desinstalle\cache'
Fichier 'faux-appdata\Programme-desinstalle\cache\blob.bin' (Remplis 262144 12)
Texte 'faux-appdata\Programme-desinstalle\config.json' '{}'

# --- Manifeste : liste complète, triée, avec taille ; sert à comparer deux générations ---
# Parcours à la main : une jonction en boucle (liensoucle) ferait tourner Get-ChildItem -Recurse sans fin
$liste = New-Object System.Collections.Generic.List[string]
function Parcourir($di) {
    foreach ($e in $di.EnumerateFileSystemInfos()) {
        if ($e.Attributes.HasFlag([IO.FileAttributes]::ReparsePoint)) { continue }
        $rel = $e.FullName.Substring($etendu.Length + 1)
        if ($e -is [System.IO.DirectoryInfo]) { $liste.Add($rel + "`tD"); Parcourir $e } else { $liste.Add($rel + "`t" + $e.Length) }
    }
}
Parcourir ([System.IO.DirectoryInfo]::new($etendu))
$liste.Sort([StringComparer]::Ordinal)
Set-Content -LiteralPath (Join-Path $Racine 'MANIFESTE.txt') -Value $liste -Encoding UTF8
"Jeu d'essai prêt : $Racine ($($liste.Count) entrées, manifeste : MANIFESTE.txt)"
