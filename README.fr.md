<p align="right"><a href="README.md">English</a> · <b>Français</b></p>

<p align="center">
  <img src="docs/readme/v2-banniere-fr.png" alt="SpaceFiles. Rapide, noir, précis. La fenêtre de l'application, sur un dossier de démonstration." width="100%">
</p>

<p align="center">
  <a href="https://github.com/nicoo-o/SpaceFiles/releases/latest/download/SpaceFiles-Setup.exe"><img src="docs/readme/v2-bouton-fr.png" alt="Télécharger SpaceFiles pour Windows 11" width="460"></a>
</p>

<p align="center">
  <sub>Gratuit · open source · aucune télémétrie · <a href="https://github.com/nicoo-o/SpaceFiles/releases/latest">version portable</a></sub>
</p>

<br>

<img src="docs/readme/v2-titre-fr-01.png" alt="01 Double panneau (F6)" width="100%">

Deux dossiers côte à côte dans la même fenêtre. <kbd>F6</kbd> pour ouvrir, <kbd>Tab</kbd> pour passer de l'un à l'autre.

<img src="docs/readme/v2-double.png" alt="Le double panneau : Projets à gauche, Voyage-Islande à droite" width="100%">

<br>

<img src="docs/readme/v2-titre-fr-02.png" alt="02 Palette de commandes (Ctrl+K)" width="100%">

Un fichier, un dossier ou une commande : <kbd>Ctrl</kbd>+<kbd>K</kbd>, tapez, <kbd>Entrée</kbd>.

<img src="docs/readme/v2-palette.png" alt="La palette de commandes ouverte sur le dossier Projets" width="100%">

<br>

<img src="docs/readme/v2-titre-fr-03.png" alt="03 Où est passée ma place" width="100%">

Tout le disque sur une carte : le plus gros rectangle est ce qui pèse le plus. Le nettoyage est juste à côté, et rien ne part sans vous demander.

<img src="docs/readme/v2-place.png" alt="La carte du disque dans Santé du PC, sur des données de démonstration" width="100%">

<br>

<img src="docs/readme/v2-titre-fr-04.png" alt="04 Coup d'œil (Espace) et terminal" width="100%">

<kbd>Espace</kbd> montre un fichier sans l'ouvrir. <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>T</kbd> ouvre un terminal dans le dossier que vous regardez.

<img src="docs/readme/v2-coup-oeil-terminal.png" alt="Coup d'œil sur une image, et le terminal intégré ouvert sous la liste" width="100%">

<br>

<img src="docs/readme/v2-titre-fr-05.png" alt="05 Le reste" width="100%">

<details>
<summary><b>Ce qu'il sait faire d'autre</b></summary>
<br>

- Annuler une copie, un déplacement ou une mise à la corbeille : <kbd>Ctrl</kbd>+<kbd>Z</kbd>
- File d'opérations avec pause et reprise
- Liste, grille ou colonnes Miller ; thème sombre, clair ou automatique
- Onglets (<kbd>Ctrl</kbd>+<kbd>T</kbd>), chemin au clavier (<kbd>Ctrl</kbd>+<kbd>L</kbd>), ouverture par <kbd>Win</kbd>+<kbd>E</kbd>
- Recherche avec filtres : `ext:` `taille>` `modif:` `contenu:`
- Comparaison et synchronisation de dossiers
- Renommage en lot, doublons, archives, SHA-256, étiquettes
- Programmes installés, applis au démarrage, mémoire
- Fonctionne avec [SpaceNotch](https://github.com/nicoo-o/SpaceNotch) et [SpaceHub](https://github.com/nicoo-o/SpaceHub)

</details>

<details>
<summary><b>En chiffres</b></summary>
<br>

| Quoi | Valeur |
|---|---|
| Toute l'appli | un seul exécutable d'environ **6 Mo** (6 201 856 octets, 17 décembre 2026) |
| L'installeur | environ **4 Mo** |
| Tests automatiques | **2 048** (décembre 2026) |
| Dossier de 200 000 entrées | listé en **0,9 s** (une seule mesure, novembre 2026) |
| Index de 2,5 millions d'éléments | environ 4 min 30 s, 110 Mo (novembre 2026) |

</details>

<details>
<summary><b>Le compiler soi-même</b></summary>
<br>

Rust, Win32 natif, Direct2D, sans framework d'interface. Il faut Windows 11 et une chaîne Rust.

```powershell
cargo build --release                        # target\release\spacefiles.exe
cargo test                                   # les tests
./tools/installeur/construire.ps1            # dist\SpaceFiles-Setup-<version>.exe (demande Inno Setup 6.7)
```

Visite du code : [`AGENTS.md`](AGENTS.md). Historique : [`CHANGELOG.md`](CHANGELOG.md).

</details>

<br>

<img src="docs/readme/v2-titre-fr-06.png" alt="06 Questions" width="100%">

<details>
<summary><b>Windows affiche une alerte ?</b></summary>
<br>

C'est normal : l'appli n'est pas signée. Cliquez sur **Informations complémentaires**, puis **Exécuter quand même**. (Si Smart App Control est actif, Windows peut refuser le fichier.)

Les fichiers de chaque release sont compilés par GitHub depuis ce code, avec [ce workflow](.github/workflows/release.yml), et leurs empreintes sont dans `SHA256SUMS.txt`.

</details>

<details>
<summary><b>Et mes données ?</b></summary>
<br>

Elles restent sur votre PC. Pas de compte, pas de télémétrie. Réglages et caches sont dans `%APPDATA%\SpaceFiles` et `%LOCALAPPDATA%\SpaceFiles`. La version installée demande à GitHub une fois par jour si une mise à jour existe (ça se coupe d'un bouton).

</details>

<details>
<summary><b>Comment le désinstaller ?</b></summary>
<br>

Paramètres de Windows → Applications → SpaceFiles → Désinstaller. Vos données sont gardées sauf demande contraire. Détails : [`docs/installation.md`](docs/installation.md).

</details>

<br>

<p align="center">
  <a href="https://github.com/nicoo-o/SpaceFiles/releases/latest/download/SpaceFiles-Setup.exe"><img src="docs/readme/v2-bouton-fr.png" alt="Télécharger SpaceFiles pour Windows 11" width="460"></a>
</p>

<p align="center"><sub><a href="LICENSE">MIT</a> · Rust · Suite Space : SpaceFiles · <a href="https://github.com/nicoo-o/SpaceNotch">SpaceNotch</a> · <a href="https://github.com/nicoo-o/SpaceHub">SpaceHub</a></sub></p>
