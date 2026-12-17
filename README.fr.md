<p align="right"><a href="README.md">English</a> · <b>Français</b></p>

<picture>
  <source media="(max-width: 600px)" srcset="docs/readme/v3/titre-tel-fr.svg">
  <img src="docs/readme/v3/titre-fr.svg" alt="SpaceFiles. L'explorateur de fichiers que Windows aurait dû avoir." width="100%">
</picture>

<p align="center">
  <a href="https://github.com/nicoo-o/SpaceFiles/releases/latest/download/SpaceFiles-Setup.exe"><img src="docs/readme/v3/bouton-fr.svg" alt="Télécharger SpaceFiles pour Windows 11, gratuit" width="420"></a>
</p>

<p align="center">
  <sub>Windows 11 · 4 Mo · open source · sans compte · sans pub · <a href="https://github.com/nicoo-o/SpaceFiles/releases/latest">version portable</a></sub>
</p>

<img src="docs/readme/v3/film.webp" alt="SpaceFiles en action : aperçu d'une photo, recherche, double panneau, carte du disque" width="100%">

<br><br>

<picture>
  <source media="(max-width: 600px)" srcset="docs/readme/v3/section-double-tel-fr.svg">
  <img src="docs/readme/v3/section-double-fr.svg" alt="F6. Deux dossiers côte à côte." width="100%">
</picture>

<img src="docs/readme/v3/double-panneau.webp" alt="F6 ouvre un second panneau, quatre photos passent d'un dossier à l'autre avec F5" width="100%">

<br><br>

<picture>
  <source media="(max-width: 600px)" srcset="docs/readme/v3/section-recherche-tel-fr.svg">
  <img src="docs/readme/v3/section-recherche-fr.svg" alt="Ctrl+K. Tape quelques lettres, c'est trouvé." width="100%">
</picture>

<img src="docs/readme/v3/recherche.webp" alt="Ctrl+K, on tape « vacances », Entrée : le dossier est ouvert" width="100%">

<br><br>

<picture>
  <source media="(max-width: 600px)" srcset="docs/readme/v3/section-apercu-tel-fr.svg">
  <img src="docs/readme/v3/section-apercu-fr.svg" alt="Espace. Regarde sans ouvrir." width="100%">
</picture>

<img src="docs/readme/v3/apercu.webp" alt="Espace affiche une photo en grand, les flèches passent à la suivante" width="100%">

<p align="center">Et quand il te faut un terminal, il s'ouvre déjà dans le bon dossier : <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>T</kbd></p>

<img src="docs/readme/v3/terminal.webp" alt="Ctrl+Alt+T ouvre un terminal sous la liste des fichiers, dans le dossier affiché" width="100%">

<br><br>

<picture>
  <source media="(max-width: 600px)" srcset="docs/readme/v3/section-place-tel-fr.svg">
  <img src="docs/readme/v3/section-place-fr.svg" alt="Mais qu'est-ce qui remplit mon PC ?" width="100%">
</picture>

<img src="docs/readme/v3/carte-du-disque.webp" alt="La carte du disque : on entre dans Vidéos, puis on voit les types de fichiers et les plus gros" width="100%">

<br><br>

<picture>
  <source media="(max-width: 600px)" srcset="docs/readme/v3/grille-tel-fr.svg">
  <img src="docs/readme/v3/grille-fr.svg" alt="Et aussi : Ctrl+Z, des onglets, un installeur de 4 Mo, thème sombre ou clair, ni pub ni compte ni pistage, recherche de doublons, renommage en lot." width="100%">
</picture>

<br><br>

<picture>
  <source media="(max-width: 600px)" srcset="docs/readme/v3/etapes-tel-fr.svg">
  <img src="docs/readme/v3/etapes-fr.svg" alt="Prêt en 30 secondes : télécharge, double-clique, c'est à toi." width="100%">
</picture>

<p align="center">
  <a href="https://github.com/nicoo-o/SpaceFiles/releases/latest/download/SpaceFiles-Setup.exe"><img src="docs/readme/v3/bouton-fr.svg" alt="Télécharger SpaceFiles pour Windows 11, gratuit" width="420"></a>
</p>

<br>

### Tu te demandes peut-être

<details>
<summary><b>Windows affiche un avertissement, c'est normal ?</b></summary>
<br>

Oui : l'appli n'est pas signée. Clique sur **Informations complémentaires**, puis **Exécuter quand même**. (Si Smart App Control est actif, Windows peut refuser le fichier.)

Les fichiers de chaque version sont compilés par GitHub depuis ce code, avec [ce workflow](.github/workflows/release.yml), et leurs empreintes sont dans `SHA256SUMS.txt`.

</details>

<details>
<summary><b>Est-ce que ça touche à mes fichiers ?</b></summary>
<br>

Seulement quand tu le demandes. Copies, déplacements et suppressions passent par le moteur de Windows, avec la corbeille et <kbd>Ctrl</kbd>+<kbd>Z</kbd>.

</details>

<details>
<summary><b>Et mes données ?</b></summary>
<br>

Elles restent sur ton PC. Pas de compte, pas de télémétrie. Réglages et caches sont dans `%APPDATA%\SpaceFiles` et `%LOCALAPPDATA%\SpaceFiles`. La version installée demande à GitHub une fois par jour si une mise à jour existe (ça se coupe d'un bouton).

</details>

<details>
<summary><b>Et si je veux le désinstaller ?</b></summary>
<br>

Paramètres de Windows → Applications → SpaceFiles → Désinstaller. Tes données sont gardées sauf demande contraire. Détails : [`docs/installation.md`](docs/installation.md).

</details>

<br>

### Pour les curieux

<details>
<summary><b>Tout ce qu'il sait faire d'autre</b></summary>
<br>

- File d'opérations avec pause et reprise
- Liste, grille ou colonnes Miller
- Onglets (<kbd>Ctrl</kbd>+<kbd>T</kbd>), chemin au clavier (<kbd>Ctrl</kbd>+<kbd>L</kbd>), ouverture par <kbd>Win</kbd>+<kbd>E</kbd>
- Recherche avec filtres : `ext:` `taille>` `modif:` `contenu:`
- Comparaison et synchronisation de dossiers
- Archives, SHA-256, étiquettes
- Nettoyage, programmes installés, applis au démarrage, mémoire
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

<p align="center"><sub><a href="LICENSE">MIT</a> · Rust · Suite Space : SpaceFiles · <a href="https://github.com/nicoo-o/SpaceNotch">SpaceNotch</a> · <a href="https://github.com/nicoo-o/SpaceHub">SpaceHub</a></sub></p>
