<p align="right"><a href="README.md">English</a> · <b>Français</b></p>

<p align="center">
  <img src="docs/readme/titre.svg" alt="SpaceFiles, dessiné en points" width="854">
</p>

<h3 align="center">L'explorateur de fichiers pour Windows 11 qui se lit d'un coup d'œil.</h3>

<p align="center">
  Double panneau. Palette de commandes. Vraie annulation. Nettoyage du disque. Look matrice de points.<br>
  <sub>Rust, Win32 natif, Direct2D · pas de framework d'interface · pas de télémétrie · gratuit et open source</sub>
</p>

<p align="center">
  <a href="https://github.com/nicoo-o/SpaceFiles/releases/latest/download/SpaceFiles-Setup.exe"><img src="https://img.shields.io/badge/%E2%AC%87%20T%C3%89L%C3%89CHARGER%20POUR%20WINDOWS%2011-Setup.exe-111111?style=for-the-badge&labelColor=d71921" alt="Télécharger SpaceFiles-Setup.exe" height="44"></a>
</p>

<p align="center">
  <sub><a href="https://github.com/nicoo-o/SpaceFiles/releases/latest">Tous les fichiers, zip portable, empreintes</a></sub>
</p>

<p align="center">
  <img src="https://img.shields.io/github/v/release/nicoo-o/SpaceFiles?style=flat-square&color=111111&label=version" alt="Dernière version">
  <img src="https://img.shields.io/badge/Windows-11-555555?style=flat-square" alt="Windows 11">
  <img src="https://img.shields.io/badge/Rust-2021-b7410e?style=flat-square&logo=rust&logoColor=white" alt="Rust">
  <img src="https://img.shields.io/badge/t%C3%A9l%C3%A9m%C3%A9trie-aucune-2ea043?style=flat-square" alt="Aucune télémétrie">
  <a href="LICENSE"><img src="https://img.shields.io/badge/licence-MIT-555555?style=flat-square" alt="MIT"></a>
</p>

<p align="center">
  <img src="docs/readme/demo.gif" alt="Tour : liste, grille, double panneau, palette, coup d'œil" width="880"><br>
  <sub>L'appli réelle, sur un dossier de démonstration : liste, grille, double panneau, palette (<kbd>Ctrl</kbd>+<kbd>K</kbd>), coup d'œil (<kbd>Espace</kbd>). Filmée en v0.1.0.</sub>
</p>

---

## Installer en trois étapes

1. **Télécharger** [`SpaceFiles-Setup.exe`](https://github.com/nicoo-o/SpaceFiles/releases/latest/download/SpaceFiles-Setup.exe).
2. **Double-cliquer dessus.** Windows dira *« Windows a protégé votre PC »*, parce que l'appli n'est pas signée : cliquer sur **Informations complémentaires**, puis **Exécuter quand même**. ([Pourquoi, et comment vérifier le fichier](#peut-on-lui-faire-confiance-))
3. **Cliquer sur Suivant.** SpaceFiles est dans le menu Démarrer. Quand une nouvelle version sort, elle vous le demande avant de télécharger quoi que ce soit.

> Sans installer ? Prenez `SpaceFiles-v…-portable.zip` dans les [releases](https://github.com/nicoo-o/SpaceFiles/releases/latest), décompressez, lancez `spacefiles.exe`.

## Ce que vous obtenez

<table>
<tr>
<td width="33%" valign="top">

**🪟 Double panneau**<br>
<kbd>F6</kbd> coupe la fenêtre. Comparer deux dossiers, les synchroniser, copier les écarts en Markdown.

</td>
<td width="33%" valign="top">

**⌨️ Palette de commandes**<br>
<kbd>Ctrl</kbd>+<kbd>K</kbd> et on tape. Chaque commande à une frappe.

</td>
<td width="33%" valign="top">

**👁 Coup d'œil**<br>
<kbd>Espace</kbd> sur un fichier l'affiche : images, documents, code, médias. Sur un dossier, calcule sa taille.

</td>
</tr>
<tr>
<td valign="top">

**↩️ Vraie annulation**<br>
Copier, déplacer et mettre à la corbeille passent par `IFileOperation` de Windows : <kbd>Ctrl</kbd>+<kbd>Z</kbd> / <kbd>Ctrl</kbd>+<kbd>Y</kbd>. File d'opérations avec pause et reprise.

</td>
<td valign="top">

**🔎 Recherche**<br>
Taper pour filtrer, <kbd>Ctrl</kbd>+<kbd>F</kbd> pour chercher en dessous. Index maison avec filtres : `ext:` `taille>` `modif:` `contenu:`.

</td>
<td valign="top">

**💽 Où est passée ma place ?**<br>
Dossiers par taille, carte du disque, nettoyage sans risque, programmes installés, applis au démarrage, mémoire. Rien n'est effacé sans demander.

</td>
</tr>
<tr>
<td valign="top">

**💻 Terminal intégré**<br>
Un terminal dans la même fenêtre, dans le dossier que vous regardez, avec complétion par <kbd>Tab</kbd>.

</td>
<td valign="top">

**🧰 Corvées de fichiers**<br>
Renommage en lot par expressions régulières, recherche de doublons, archives, SHA-256, étiquettes et épingles.

</td>
<td valign="top">

**🎨 Trois vues, deux thèmes**<br>
Liste, grille, colonnes Miller. Sombre, clair ou auto. Le mouvement réduit coupe toute animation.

</td>
</tr>
</table>

## Voir

<table>
<tr><td width="50%"><img src="docs/readme/vitrine-sombre-liste.png" alt="Vue liste, sombre" width="100%"></td><td width="50%"><img src="docs/readme/vitrine-sombre-grille.png" alt="Vue grille, sombre" width="100%"></td></tr>
<tr><td width="50%"><img src="docs/readme/vitrine-sombre-double.png" alt="Double panneau, sombre" width="100%"></td><td width="50%"><img src="docs/readme/vitrine-sombre-palette.png" alt="Palette de commandes, sombre" width="100%"></td></tr>
</table>

<details>
<summary><b>Le thème clair</b></summary>
<br>
<table>
<tr><td width="50%"><img src="docs/readme/vitrine-clair-liste.png" alt="Vue liste, clair" width="100%"></td><td width="50%"><img src="docs/readme/vitrine-clair-grille.png" alt="Vue grille, clair" width="100%"></td></tr>
<tr><td width="50%"><img src="docs/readme/vitrine-clair-double.png" alt="Double panneau, clair" width="100%"></td><td width="50%"><img src="docs/readme/vitrine-clair-apercu.png" alt="Coup d'œil sur une image, clair" width="100%"></td></tr>
</table>
</details>

## Les touches à connaître

| Touches | Effet |
|---|---|
| <kbd>Ctrl</kbd>+<kbd>K</kbd> | Palette de commandes : si vous n'en retenez qu'une, c'est celle-ci |
| <kbd>Espace</kbd> | Coup d'œil |
| <kbd>F6</kbd> | Double panneau |
| <kbd>Ctrl</kbd>+<kbd>L</kbd> | Taper un chemin |
| <kbd>Ctrl</kbd>+<kbd>T</kbd> | Nouvel onglet |
| <kbd>Ctrl</kbd>+<kbd>Z</kbd> | Annuler une copie, un déplacement, une mise à la corbeille |
| <kbd>Win</kbd>+<kbd>E</kbd> | Ouvrir SpaceFiles (une fois activé dans les réglages) |

## Face à l'Explorateur Windows

Pas un verdict : une liste de ce qui diffère. L'Explorateur de Windows est mieux intégré au shell et au nuage.

| | Explorateur (Windows 11) | SpaceFiles |
|---|---|---|
| Double panneau | non | **oui**, avec comparaison de dossiers |
| Colonnes Miller | non | **oui** |
| Palette de commandes | non | **oui** |
| Terminal intégré | non (ouvre une autre appli) | **oui** |
| Carte de l'espace disque | non | **oui** |
| Langue | celle de votre système | français seulement |
| Signé par Microsoft | **oui** | non |

## Peut-on lui faire confiance ?

On vous demande de lancer un programme venu d'un inconnu. Voici ce qui est vrai, et comment le vérifier.

<details>
<summary><b>Ouvrir la liste</b></summary>

- **Windows vous avertira.** Il n'y a pas de certificat de signature de code (il est payant ; voir
  [`docs/release/signature-et-mises-a-jour.md`](docs/release/signature-et-mises-a-jour.md)). Si Smart App Control est
  actif, il peut refuser le fichier net ; c'est la règle de Windows, pas quelque chose à contourner ici.
- **Fabriqué à la vue de tous.** Les fichiers d'une release sont compilés par GitHub depuis ce code source, par
  [ce workflow](.github/workflows/release.yml). Son journal se lit dans l'onglet *Actions*.
- **Vérifier le fichier.** Chaque release porte `SHA256SUMS.txt`. Dans PowerShell,
  `Get-FileHash .\SpaceFiles-Setup.exe -Algorithm SHA256` doit afficher l'empreinte qui y est écrite.
- **Aucune télémétrie, aucun compte.** La version installée demande à GitHub une fois par jour si une version est sortie
  (un bouton arrête cela) ; le zip portable ne le fait pas.
- **Ce qu'il écrit.** Réglages et caches dans `%APPDATA%\SpaceFiles` et `%LOCALAPPDATA%\SpaceFiles` ; l'installeur ajoute
  un raccourci, une entrée de démarrage et une entrée de désinstallation. Détails dans [`docs/installation.md`](docs/installation.md).
- **Désinstaller** depuis les paramètres de Windows comme n'importe quelle appli. Vos données sont gardées sauf demande contraire.

</details>

## En chiffres

| Quoi | Valeur |
|---|---|
| Toute l'appli | un seul exécutable d'environ **6 Mo** (6 187 520 octets sur le build de l'auteur, 17 décembre 2026) |
| L'installeur | environ **4 Mo** |
| Tests automatiques | **2 048** (`cargo test` sur le PC de l'auteur, décembre 2026) |
| Dossier de 200 000 entrées | listé en **0,9 s** (une seule mesure, novembre 2026) |
| Index de 2,5 millions d'éléments | environ 4 min 30 s, 110 Mo (novembre 2026) |

## Dans la suite Space

- **SpaceFiles** : vos fichiers. Vous y êtes.
- [**SpaceNotch**](https://github.com/nicoo-o/SpaceNotch) : la Dynamic Island de Windows 11.
- [**SpaceHub**](https://github.com/nicoo-o/SpaceHub) : le point de rencontre de la suite.

Elles se parlent par des tubes nommés réservés à votre compte, et aucune n'a besoin des autres
([protocole](docs/ecosystem/protocol.md)).

## Le compiler soi-même

Windows 11 et une chaîne Rust.

```powershell
cargo build --release                        # target\release\spacefiles.exe
cargo test                                   # les tests
./tools/installeur/construire.ps1            # dist\SpaceFiles-Setup-<version>.exe (demande Inno Setup 6.7)
```

## Limites connues

- Pas signé, donc SmartScreen avertit. Testé sur Windows 11 seulement.
- Français seulement : interface, commentaires et documentation.
- SFTP, WebDAV, sauvegarde NAS et MTP sont derrière un réglage `experimental`, désactivé par défaut.
- WebView2 ne sert qu'à une chose, l'aperçu HTML, et il est facultatif.
- Les tests automatiques ne couvrent pas ce qui demande une vraie souris, un second écran ou le plein écran.
- Historique et limites plus anciennes : [`CHANGELOG.md`](CHANGELOG.md).

## À propos

Fait par une personne, avec beaucoup d'aide d'agents de code ; [`AGENTS.md`](AGENTS.md) est leur règlement, et une
visite du code correcte pour les humains aussi. [MIT](LICENSE). Les polices de `assets/fonts` gardent leurs propres licences.

<p align="center"><sub>Si ce genre d'outil vous plaît, une ⭐ aide les autres à le trouver.</sub></p>
