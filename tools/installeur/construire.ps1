# Fabrique dist\SpaceFiles-Setup-<version>.exe a partir du build release deja fait (cargo build --release).
# Le paquet imite la disposition du depot, pour que installer.ps1 y tourne sans modification de ses chemins.
$ErrorActionPreference = 'Stop'
$projet = Split-Path (Split-Path (Split-Path $PSCommandPath))
$iscc = Join-Path ${env:ProgramFiles(x86)} 'Inno Setup 6\ISCC.exe'
if (-not (Test-Path -LiteralPath $iscc)) { throw "Inno Setup 6 introuvable : $iscc" }
$m = Select-String -LiteralPath (Join-Path $projet 'Cargo.toml') -Pattern '^version\s*=\s*"([^"]+)"' | Select-Object -First 1
if (-not $m) { throw 'version introuvable dans Cargo.toml' }
$version = $m.Matches[0].Groups[1].Value

$dist = Join-Path $projet 'dist'
$paquet = Join-Path $dist 'paquet'
$images = Join-Path $dist 'images'
if (Test-Path -LiteralPath $paquet) { Remove-Item -LiteralPath $paquet -Recurse -Force }
New-Item -ItemType Directory -Force $paquet, $images | Out-Null
$fichiers = 'target\release\spacefiles.exe', 'installer.ps1', 'desinstaller.ps1', 'miseajour.ps1', 'Cargo.toml', 'LICENSE', 'THIRD-PARTY.md',
  'assets\spacefiles.ico', 'assets\fonts\OFL.txt', 'assets\fonts\OFL-Doto.txt', 'assets\fonts\Doto.ttf'
foreach ($f in $fichiers) {
  $src = Join-Path $projet $f
  if (-not (Test-Path -LiteralPath $src)) { throw "Fichier introuvable : $src" }
  $dst = Join-Path $paquet $f
  New-Item -ItemType Directory -Force (Split-Path $dst) | Out-Null
  Copy-Item -LiteralPath $src $dst
}

# Images de l'assistant : noir, trame de points, nom en Doto, un point d'accent (memes couleurs que theme.rs)
Add-Type -AssemblyName System.Drawing
$polices = New-Object System.Drawing.Text.PrivateFontCollection
$polices.AddFontFile((Join-Path $projet 'assets\fonts\Doto.ttf'))
$doto = $polices.Families[0]
function New-Image([int]$l, [int]$h, [string]$sortie, [scriptblock]$dessin) {
  $b = New-Object System.Drawing.Bitmap $l, $h
  $g = [System.Drawing.Graphics]::FromImage($b)
  $g.SmoothingMode = 'AntiAlias'; $g.TextRenderingHint = 'AntiAliasGridFit'
  $g.Clear([System.Drawing.Color]::Black)
  & $dessin $g
  $b.Save($sortie, [System.Drawing.Imaging.ImageFormat]::Png)
  $g.Dispose(); $b.Dispose()
}
$point = New-Object System.Drawing.SolidBrush ([System.Drawing.Color]::FromArgb(38, 38, 38))
$blanc = New-Object System.Drawing.SolidBrush ([System.Drawing.Color]::White)
$accent = New-Object System.Drawing.SolidBrush ([System.Drawing.Color]::FromArgb(0xE8, 0xA6, 0x6B))
New-Image 328 628 (Join-Path $images 'grande.png') {
  param($g)
  for ($x = 14; $x -lt 328; $x += 20) { for ($y = 14; $y -lt 628; $y += 20) { $g.FillEllipse($point, $x, $y, 4, 4) } }
  $f = New-Object System.Drawing.Font $doto, 64, ([System.Drawing.FontStyle]::Bold), ([System.Drawing.GraphicsUnit]::Pixel)
  $g.FillRectangle([System.Drawing.Brushes]::Black, 24, 378, 280, 184)
  $g.DrawString('SPACE', $f, $blanc, 26, 390)
  $g.DrawString('FILES', $f, $blanc, 26, 466)
  $g.FillEllipse($accent, 36, 120, 56, 56)
  $f.Dispose()
}
New-Image 116 116 (Join-Path $images 'petite.png') {
  param($g)
  foreach ($i in 0..2) { foreach ($j in 0..2) {
    $p = if ($i -eq 2 -and $j -eq 0) { $accent } else { $blanc }
    $g.FillEllipse($p, 18 + 30 * $i, 18 + 30 * $j, 20, 20)
  } }
}

& $iscc /Qp "/DVersion=$version" "/DPaquet=$paquet" (Join-Path $projet 'tools\installeur\spacefiles.iss')
if ($LASTEXITCODE -ne 0) { throw "ISCC a echoue (code $LASTEXITCODE)" }
$setup = Join-Path $dist "SpaceFiles-Setup-$version.exe"
"{0}`n{1:N0} octets`nSHA-256 {2}" -f $setup, (Get-Item -LiteralPath $setup).Length, (Get-FileHash -LiteralPath $setup -Algorithm SHA256).Hash.ToLower()
