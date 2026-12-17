; Installeur Setup.exe de SpaceFiles (Inno Setup 6.6 ou plus récent, pour le style sombre).
; Il ne réécrit pas l'installation : il dépose un paquet dans {tmp} et lance installer.ps1, le même script que pour une
; installation depuis les sources. Une seule logique (registre, icône, raccourci, résident), déjà essayée.
; Ne pas compiler à la main : tools\installeur\construire.ps1 prépare le paquet et passe Version et Paquet.
; Essai sans toucher au PC : SpaceFiles-Setup-x.exe /ESSAI=C:\chemin\factice (dossier et registre factices, rien n'est lancé).

#ifndef Version
  #error Passer par construire.ps1
#endif

[Setup]
AppId=SpaceFiles
AppName=SpaceFiles
AppVersion={#Version}
AppPublisher=SpaceFiles
VersionInfoVersion={#Version}
PrivilegesRequired=lowest
CreateAppDir=no
; L'entrée « Applications installées » et le désinstalleur sont ceux de installer.ps1
Uninstallable=no
ArchitecturesAllowed=x64compatible
MinVersion=10.0
Compression=lzma2/max
SolidCompression=yes
OutputDir=..\..\dist
OutputBaseFilename=SpaceFiles-Setup-{#Version}
SetupIconFile=..\..\assets\spacefiles.ico
; spacefiles.vsf : le style « Windows11 Modern Dark » fourni avec Inno Setup, pixels bleus passés en gris. Le style
; d'origine peint le bouton principal et les cases cochées en bleu Windows, et aucune directive ne change cet accent.
WizardStyle=modern dark hidebevels includetitlebar
WizardStyleFile=spacefiles.vsf
WizardBackColor=#000000
WizardImageFile={#Paquet}\..\images\grande.png
WizardSmallImageFile={#Paquet}\..\images\petite.png
WizardImageBackColor=#000000
WizardSmallImageBackColor=#000000
DisableWelcomePage=no
DisableReadyPage=yes
DisableProgramGroupPage=yes
ShowLanguageDialog=no
SetupLogging=yes

[Languages]
Name: "fr"; MessagesFile: "compiler:Languages\French.isl"

[Messages]
SetupWindowTitle=%1
ClickNext=
SetupAppTitle=SpaceFiles
WelcomeLabel1=SPACEFILES
WelcomeLabel2=L'explorateur de fichiers au style Nothing.%n%nVERSION {#Version}%n%n·  Aucun droit administrateur%n·  Vos réglages sont gardés%n·  Se désinstalle depuis Paramètres > Applications
WizardSelectTasks=OPTIONS
SelectTasksDesc=Une seule question.
SelectTasksLabel2=Vous pourrez changer d'avis plus tard.
WizardInstalling=INSTALLATION
InstallingLabel=SpaceFiles s'installe, quelques secondes.
FinishedHeadingLabel=C'EST PRÊT
FinishedLabelNoIcons=SpaceFiles est installé. Vous le trouverez dans le menu Démarrer.
FinishedLabel=SpaceFiles est installé. Vous le trouverez dans le menu Démarrer.
ClickFinish=
ButtonNext=SUIVANT
ButtonBack=RETOUR
ButtonInstall=INSTALLER
ButtonFinish=TERMINER
ButtonCancel=ANNULER

[Tasks]
Name: "miseajour"; Description: "Me prévenir quand une nouvelle version sort (rien ne s'installe sans mon accord)"

[Files]
Source: "{#Paquet}\*"; DestDir: "{tmp}\paquet"; Flags: recursesubdirs ignoreversion
Source: "..\..\assets\fonts\Doto.ttf"; Flags: dontcopy

[Run]
Filename: "{localappdata}\Programs\SpaceFiles\spacefiles.exe"; Description: "Ouvrir SpaceFiles"; Flags: postinstall nowait skipifsilent; Check: PeutOuvrir

[Code]
var
  Echec: Boolean;

function AddFontResourceEx(Fichier: String; Drapeaux: DWORD; Reserve: Integer): Integer;
  external 'AddFontResourceExW@gdi32.dll stdcall';

function Essai: String;
begin
  Result := ExpandConstant('{param:ESSAI|}');
end;

function PeutOuvrir: Boolean;
begin
  Result := (not Echec) and (Essai = '');
end;

procedure InitializeWizard;
begin
  ExtractTemporaryFile('Doto.ttf');
  // FR_PRIVATE : la police ne vaut que pour ce processus, rien n'est installé dans Windows
  if AddFontResourceEx(ExpandConstant('{tmp}\Doto.ttf'), $10, 0) > 0 then begin
    WizardForm.WelcomeLabel1.Font.Name := 'Doto';
    WizardForm.WelcomeLabel1.Font.Size := 26;
    WizardForm.FinishedHeadingLabel.Font.Name := 'Doto';
    WizardForm.FinishedHeadingLabel.Font.Size := 22;
    WizardForm.PageNameLabel.Font.Name := 'Doto';
    WizardForm.PageNameLabel.Font.Size := 14;
  end;
  WizardForm.WelcomeLabel2.Font.Name := 'Cascadia Mono';
  WizardForm.FinishedLabel.Font.Name := 'Cascadia Mono';
end;

procedure CurStepChanged(CurStep: TSetupStep);
var
  Params, D: String;
  Code: Integer;
begin
  if CurStep <> ssPostInstall then exit;
  Params := '-NoProfile -NonInteractive -ExecutionPolicy Bypass -File "' + ExpandConstant('{tmp}\paquet\installer.ps1') + '"';
  if not WizardIsTaskSelected('miseajour') then
    Params := Params + ' -SansMiseAJour';
  D := Essai;
  if D <> '' then begin
    // Un vrai HKCU a déjà ces deux clés ; la racine factice non
    RegWriteStringValue(HKCU, 'Software\SpaceFilesEssaiSetup\Microsoft\Windows\CurrentVersion\Run', 'Essai', '1');
    RegWriteStringValue(HKCU, 'Software\SpaceFilesEssaiSetup\Microsoft\Windows\CurrentVersion\Uninstall', 'Essai', '1');
    ForceDirectories(D + '\Menu');
    ForceDirectories(D + '\Epingles');
  end;
  if D <> '' then
    Params := Params + ' -SansLancement -RacineRegistre "HKCU:\Software\SpaceFilesEssaiSetup"'
      + ' -DossierInstall "' + D + '\Programs\SpaceFiles" -MenuDemarrer "' + D + '\Menu" -DossierEpingles "' + D + '\Epingles"';
  if not ExecAndLogOutput(ExpandConstant('{sys}\WindowsPowerShell\v1.0\powershell.exe'), Params, '', SW_HIDE, ewWaitUntilTerminated, Code, nil) then
    Code := -1;
  if Code <> 0 then begin
    Echec := True;
    Log('installer.ps1 a echoue, code ' + IntToStr(Code));
    WizardForm.FinishedHeadingLabel.Caption := 'ÉCHEC';
    SuppressibleMsgBox('SpaceFiles n''a pas pu s''installer.' + #13#10#13#10
      + 'Fermez les fenêtres de SpaceFiles, puis relancez cet installeur.', mbCriticalError, MB_OK, IDOK);
  end;
end;

procedure CurPageChanged(CurPageID: Integer);
begin
  if (CurPageID = wpFinished) and Echec then begin
    WizardForm.FinishedHeadingLabel.Caption := 'ÉCHEC';
    WizardForm.FinishedLabel.Caption := 'SpaceFiles n''est pas installé. Fermez les fenêtres de SpaceFiles, puis relancez cet installeur.';
  end;
end;

function GetCustomSetupExitCode: Integer;
begin
  if Echec then Result := 10 else Result := 0;
end;
