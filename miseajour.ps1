# Recherche d'une nouvelle version de SpaceFiles. Lance en cache par le resident (src/miseajour.rs), une fois par jour au plus.
# Rien ne s'installe sans un accord donne dans la fenetre ; le Setup.exe telecharge doit avoir le SHA-256 annonce par GitHub.
# En script plutot qu'en Rust : l'exe est a 15 Ko de son plafond de taille.
# Essais : -Api <url locale> -VersionLocale 0.0.1 -Capture <png> (dessine la fenetre dans un PNG et s'arrete).
param(
  [string]$Api = "https://api.github.com/repos/nicoo-o/SpaceFiles/releases/latest",
  [string]$VersionLocale = "",
  [string]$Etat = (Join-Path $env:LOCALAPPDATA "SpaceFiles\mise-a-jour.txt"),
  [string]$Capture = "",
  [switch]$Verifier
)
$ErrorActionPreference = "Stop"
$essai = $PSBoundParameters.ContainsKey("Api")
$ici = Split-Path $PSCommandPath

# Etat : "jamais" (bouton NE PLUS VERIFIER) ou la date de la derniere recherche
if (-not $essai -and (Test-Path -LiteralPath $Etat)) {
  $e = Get-Content -LiteralPath $Etat -TotalCount 1
  if ($e -eq "jamais") { return }
  if ((Get-Item -LiteralPath $Etat).LastWriteTime -gt (Get-Date).AddHours(-24)) { return }
}
function Set-Etat([string]$texte) {
  New-Item -ItemType Directory -Force (Split-Path $Etat) | Out-Null
  Set-Content -LiteralPath $Etat -Value $texte -Encoding ASCII
}

try {
  [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
  $r = Invoke-RestMethod -Uri $Api -Headers @{ "User-Agent" = "SpaceFiles" } -TimeoutSec 15
} catch {
  # Hors ligne, ou aucune version publiee : on reessaiera au prochain passage
  if ($essai) { "recherche impossible : $($_.Exception.Message)" }
  return
}
if (-not $essai) { Set-Etat (Get-Date -Format "yyyy-MM-dd") }

if (-not $VersionLocale) {
  $VersionLocale = (Get-Item -LiteralPath (Join-Path $ici "spacefiles.exe")).VersionInfo.ProductVersion
  $cle = Get-ItemProperty "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\SpaceFiles" -ErrorAction SilentlyContinue
  if ($cle -and $cle.DisplayVersion) { $VersionLocale = $cle.DisplayVersion }
}
$annoncee = ([string]$r.tag_name) -replace '^[vV]', ''
if ($annoncee -notmatch '^\d+(\.\d+){1,3}$' -or $VersionLocale -notmatch '^\d+(\.\d+){1,3}$') { if ($essai) { "version illisible" }; return }
if ([version]$annoncee -le [version]$VersionLocale) { if ($essai) { "a jour ($VersionLocale)" }; return }

$fichier = @($r.assets) | Where-Object { $_.name -match '^SpaceFiles-Setup-[\d.]+\.exe$' } | Select-Object -First 1
if (-not $fichier -or [string]$fichier.digest -notmatch '^sha256:([0-9a-fA-F]{64})$') { if ($essai) { "pas de Setup verifiable" }; return }
$sha = $Matches[1]
$url = [string]$fichier.browser_download_url
if (-not $essai -and $url -notmatch '^https://github\.com/nicoo-o/SpaceFiles/releases/download/') { return }
if ($Verifier) { "nouvelle version $annoncee, sha256 $sha"; return }

Add-Type -AssemblyName PresentationFramework, PresentationCore, WindowsBase
# Accents par code : ce fichier reste en ASCII
$E = [char]0xC9; $A = [char]0xC0; $e2 = [char]0xE9; $a2 = [char]0xE0
$xaml = @"
<Window xmlns="http://schemas.microsoft.com/winfx/2006/xaml/presentation" xmlns:x="http://schemas.microsoft.com/winfx/2006/xaml"
  Title="SpaceFiles" Width="460" SizeToContent="Height" WindowStyle="None" ResizeMode="NoResize" AllowsTransparency="True"
  Background="Transparent" WindowStartupLocation="CenterScreen">
  <Window.Resources>
    <Style TargetType="Button">
      <Setter Property="Foreground" Value="#FFFFFF"/><Setter Property="Background" Value="#141414"/>
      <Setter Property="FontFamily" Value="Cascadia Mono, Consolas"/><Setter Property="FontSize" Value="12"/>
      <Setter Property="Template"><Setter.Value>
        <ControlTemplate TargetType="Button">
          <Border x:Name="b" Background="{TemplateBinding Background}" BorderBrush="#2A2A2A" BorderThickness="1" CornerRadius="17" Padding="16,9">
            <ContentPresenter HorizontalAlignment="Center"/>
          </Border>
          <ControlTemplate.Triggers>
            <Trigger Property="IsKeyboardFocused" Value="True"><Setter TargetName="b" Property="BorderBrush" Value="#E8A66B"/></Trigger>
            <Trigger Property="IsMouseOver" Value="True"><Setter TargetName="b" Property="BorderBrush" Value="#E8A66B"/></Trigger>
            <Trigger Property="IsEnabled" Value="False"><Setter TargetName="b" Property="Opacity" Value="0.4"/></Trigger>
          </ControlTemplate.Triggers>
        </ControlTemplate>
      </Setter.Value></Setter>
    </Style>
  </Window.Resources>
  <Border x:Name="fond" Background="#000000" BorderBrush="#2A2A2A" BorderThickness="1" CornerRadius="14" Padding="28,24">
    <StackPanel>
      <Ellipse Width="12" Height="12" Fill="#E8A66B" HorizontalAlignment="Left"/>
      <TextBlock x:Name="titre" Margin="0,16,0,0" Foreground="#FFFFFF" FontSize="26" FontWeight="Bold" TextWrapping="Wrap"/>
      <TextBlock x:Name="versions" Margin="0,10,0,0" Foreground="#E8A66B" FontFamily="Cascadia Mono, Consolas" FontSize="13"/>
      <TextBlock x:Name="texte" Margin="0,12,0,0" Foreground="#9A9A9A" FontFamily="Cascadia Mono, Consolas" FontSize="12" TextWrapping="Wrap"/>
      <StackPanel Orientation="Horizontal" Margin="0,22,0,0">
        <Button x:Name="oui" Background="#FFFFFF" Foreground="#0A0A0A"/>
        <Button x:Name="tard" Margin="10,0,0,0" IsCancel="True"/>
      </StackPanel>
      <Button x:Name="jamais" Margin="0,10,0,0" HorizontalAlignment="Left"/>
    </StackPanel>
  </Border>
</Window>
"@
$f = [Windows.Markup.XamlReader]::Parse($xaml)
$c = @{}; foreach ($n in "fond", "titre", "versions", "texte", "oui", "tard", "jamais") { $c[$n] = $f.FindName($n) }
$police = Join-Path $ici "spacefiles-doto.ttf"
if (-not (Test-Path -LiteralPath $police)) { $police = Join-Path $ici "assets\fonts\Doto.ttf" }
if (Test-Path -LiteralPath $police) {
  $famille = [Windows.Media.Fonts]::GetFontFamilies($police) | Select-Object -First 1
  if ($famille) { $c.titre.FontFamily = $famille }
}
$c.titre.Text = "MISE ${A} JOUR"
$c.versions.Text = "$VersionLocale  >  $annoncee"
$c.texte.Text = "Une nouvelle version de SpaceFiles est pr${e2}te.".Replace("pr${e2}te", "pr" + [char]0xEA + "te") +
  " Rien ne sera t${e2}l${e2}charg${e2} ni install${e2} sans votre accord. Vos r${e2}glages sont gard${e2}s."
$c.oui.Content = "INSTALLER"
$c.tard.Content = "PLUS TARD"
$c.jamais.Content = "NE PLUS V${E}RIFIER"
$f.Add_MouseLeftButtonDown({ try { $f.DragMove() } catch {} })
$c.tard.Add_Click({ $f.Close() })
$c.jamais.Add_Click({ if (-not $essai) { Set-Etat "jamais" }; $f.Close() })
$c.oui.Add_Click({
  $c.oui.IsEnabled = $false; $c.jamais.IsEnabled = $false
  $c.texte.Text = "T${e2}l${e2}chargement" + [char]0x2026
  $f.Dispatcher.Invoke([Action]{}, "Render")
  $dossier = Join-Path $env:TEMP ("SpaceFiles-maj-" + [guid]::NewGuid().ToString("N"))
  try {
    New-Item -ItemType Directory $dossier | Out-Null
    $setup = Join-Path $dossier $fichier.name
    $ProgressPreference = "SilentlyContinue"
    Invoke-WebRequest -UseBasicParsing -Uri $url -OutFile $setup -Headers @{ "User-Agent" = "SpaceFiles" }
    if ((Get-FileHash -LiteralPath $setup -Algorithm SHA256).Hash -ne $sha) { throw "empreinte" }
    Start-Process -FilePath $setup -ArgumentList "/SILENT", "/SUPPRESSMSGBOXES", "/NORESTART"
    $f.Close()
  } catch {
    $c.oui.IsEnabled = $true; $c.jamais.IsEnabled = $true
    $c.texte.Text = if ("$($_.Exception.Message)" -eq "empreinte") {
      "Le fichier re${([char]0xE7)}u n'est pas celui annonc${e2}. Rien n'a ${e2}t${e2} install${e2}. R${e2}essayez plus tard.".Replace('${([char]0xE7)}', [string][char]0xE7)
    } else {
      "Le t${e2}l${e2}chargement a ${e2}chou${e2}. V${e2}rifiez la connexion, puis r${e2}essayez."
    }
    if ((Test-Path -LiteralPath $setup)) { Remove-Item -LiteralPath $setup -Force -ErrorAction SilentlyContinue }
  }
})

if ($Capture) {
  $racine = $f.Content
  $f.Content = $null
  $racine.Resources = $f.Resources
  $racine.Width = 460
  $racine.Measure((New-Object Windows.Size 460, ([double]::PositiveInfinity)))
  $racine.Arrange((New-Object Windows.Rect $racine.DesiredSize))
  $racine.UpdateLayout()
  $b = New-Object Windows.Media.Imaging.RenderTargetBitmap ([int]$racine.ActualWidth), ([int]$racine.ActualHeight), 96, 96, ([Windows.Media.PixelFormats]::Pbgra32)
  $b.Render($racine)
  $enc = New-Object Windows.Media.Imaging.PngBitmapEncoder
  $enc.Frames.Add([Windows.Media.Imaging.BitmapFrame]::Create($b))
  $flux = [IO.File]::Create($Capture); $enc.Save($flux); $flux.Close()
  "capture : $Capture"
  return
}
[void]$f.ShowDialog()
